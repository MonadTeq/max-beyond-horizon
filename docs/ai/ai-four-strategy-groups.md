# AI four strategy groups — economy, scouting, defense, attack

Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust port,
`game-client/crates/`), Architect (layer purity), Coordinator (escalations).

Purpose: the owner's complaint that the AI is "comprehensively broken — it does not
plan a base, does not start production, moves units arbitrarily, and places scattered
mines" is decomposed into **four strategy groups** and audited against **both oracles**.
Each group gets: (a) the oracle behaviour with line-precise citations, (b) what is
ported, (c) what is broken / not ported / divergent, (d) the concrete root cause of the
owner's symptom. The document ends with a summary matrix and the recommended
implementation order (**economy first**).

## Canon

- **Interplay Oracle** (primary, read-only): `origins/max-original/*` (the original game
  data) and `origins/max-original-dasm/*` (the `MAXRUN.EXE` disassembly). The binary is a
  flat DOS/32A LE image — the AI task logic has **no line-precise `file:line`** there;
  the recoverable artifacts are function addresses with source-file sets and string
  anchors (`origins/max-original-dasm/functions-named.md`, `maxrun.flat.info`). Where the
  original binary confirms a mechanism, the Interplay citation is an address/string
  anchor; where it does not, the **Klei** citation carries the line.
- **Klei Oracle** (secondary, read-only, the `file:line` source): `origins/max-cpp-port/src/*`
  — `ai.cpp`, `aiplayer.cpp`, `task.cpp`, `task_manager.cpp`, `task.hpp`, and the
  `task*.cpp` set.
- **Port (builtin):** `game-client/crates/max_core/src/ai/` — a 1:1 port of the C++
  task system, phases A.1–A.6 closed (see [ai-port-status.md](../analysis/ai-port-status.md)).
- **Port (driver):** `game-client/crates/max_drivers/src/bt/` — the **live** strategic-layer
  executor the owner actually plays against. It models the same behaviour as **data**,
  not as a 1:1 port, and is where most owner-visible gaps remain.

> **Naming note (read first).** The owner's working names (`TaskRecon`, `FindEnemy`,
> `Ai_Search`) have no symbol in either oracle. The Klei port splits the same intent into
> concrete tasks (`TaskExplore`, `TaskSurvey`, `TaskAutoSurvey`, `TaskRadarAssistant`,
> `TaskAttack::UpdateReconUnit`, …). This document cites the Klei names; the mapping is
> stated once per group. "Complex" = the connected set of stationary buildings +
> connectors sharing one `Complex` stock pool; "connector"/"pipe" = `CNCT_4W`.

---

## 1. The four groups and the two-layer split

The original AI is **one task manager**, not four modules. The four groups are a
decomposition of the ~44 task classes (`task.hpp:33-82`) by *intent*:

| Group | Oracle tasks / managers | Priority band (`task.hpp`) |
|---|---|---|
| **Economy** | `TaskManageBuildings` + `TaskCreateBuilding`/`TaskCreateUnit`/`TaskObtainUnits`, `TaskGetMaterials`/`TaskGetResource`/`TaskRendezvous`, the assistants (`TaskConnectionAssistant`, `TaskPowerAssistant`, `TaskHabitatAssistant`, `TaskRadarAssistant`, `TaskMineAssistant`, `TaskDefenseAssistant`, `TaskFrontierAssistant`) | `0x0500`…`0x1D00` |
| **Scouting** | `TaskSurvey`, `TaskAutoSurvey`, `TaskExplore`, `TaskFindMines`, `TaskSearchDestination`, `TaskAbstractSearch`, `TaskRadarAssistant`, fog reveal (`Access_UpdateMapStatus`, `Ai_UnitSpotted`) | `0x1B00`…`0x2200` |
| **Defense** | `TaskDefenseReserve` (8 `DefenseManager`s), `TaskDefenseAssistant`, `TaskPlaceMines`/`TaskRemoveMines` | `0x1200`…`0x1A00` |
| **Attack** | `TaskAttack`, `TaskKillUnit`, `TaskFrontalAttack`, `TaskWaitToAttack`, `TaskSupportAttack`, `TaskAttackReserve`, `TaskEscort`, `TaskRetreat`; the `aiattack.cpp` free functions | `0x0400`…`0x2600` |

**The split that explains the owner's symptoms.** The builtin (`max_core/src/ai`) is a
faithful port and has all four groups wired (phases A.1–A.6 closed). The **driver**
(`max_drivers/src/bt`) is a separate behaviour-tree executor that re-implements the four
groups as a `StrategyProfile` data table + tree branches (`bt/tree/economy.rs`,
`combat.rs`, `construction.rs`, `endgame.rs`, `actions.rs`, `conditions.rs`), driven by
`bt/driver.rs`. The driver reads only the fair-play `PlayerView` and its own
heuristics (`bt/heuristics/`), **not** `AiState`. Most "AI is broken" reports are
driver-layer gaps, not builtin regressions — see [build-strategy-oracle.md](build-strategy-oracle.md) §1
for the channel-by-channel split (B1–B5).

---

## 2. Economy (foundation) — detailed

The economy is the group the owner named "the foundation": base planning, development,
and resource search. It is the largest and most important group.

### 2.1 Oracle — the full task/manager inventory

| Task / manager | Role | Oracle |
|---|---|---|
| `TaskManageBuildings` | the base manager: owns `units` (the base) + `tasks` (active build plans), runs `PlanNextBuildJob`/`UpdateMiningNeeds`/`CheckNeeds` and the assistants | `taskmanagebuildings.cpp:2189-2552` |
| `TaskCreateBuilding` | one building plan: site search, material check, `ORDER_BUILD`, handover of the finished building | `taskcreatebuilding.cpp` |
| `TaskCreateUnit` | one factory unit build, funded from the factory's own complex | `taskcreateunit.cpp:212-340` |
| `TaskObtainUnits` | requests a builder/plant for a wanted type (`builder_count * 2 + 1` census) | `taskobtainunits.cpp:295-343` |
| `TaskGetMaterials` / `TaskGetResource` | haul raw to a builder whose own cargo cannot cover the construction | `taskgetmaterials.cpp`, `taskgetresource.cpp` |
| `TaskRendezvous` | bring two units together (builder ↔ warehouse/truck) for a cargo transfer | `taskrendezvous.cpp` |
| `TaskConnectionAssistant` | the every-turn `ReconnectBuildings` connector pass | `taskconnectionassistant.cpp:37` |
| `TaskPowerAssistant` / `TaskHabitatAssistant` / `TaskRadarAssistant` / `TaskMineAssistant` / `TaskDefenseAssistant` / `TaskFrontierAssistant` | per-resource/per-site assistants, created in `TaskManageBuildings::Init` | `taskmanagebuildings.cpp:2189-2237` |

### 2.2 The base plan chain (`TaskManageBuildings`)

The **planning** order is a fixed decision cascade; the **execution** order is the
priority table (lower value = more urgent), which is what the owner sees as "the base
plan".

**Planning** — `TaskManageBuildings::BeginTurn` (`taskmanagebuildings.cpp:2239-2248`)
runs `CheckNeeds` (`:1383-1423`), which calls `PlanNextBuildJob` (`:1011-1218`) first
and, only when it returns false, `UpdateMiningNeeds` (`:1237-1350`) →
`CreateBuilding(MININGST)` (`:1407-1417`). `PlanNextBuildJob` is the development plan:

1. **Bootstrap** (`:1015-1021`): `LIGHTPLT` (`0x0700`) **then** `LANDPLT` (`0x1300`),
   once each — every strategy, before any strategy arm.
2. **Civil development** (`:1032-1069`, only once both plants exist): `AIRPLT`, then
   `HABITAT`, `GREENHSE`, `RESEARCH`; with an air plant, mass `GREENHSE` by
   `RollGreenhouseRatio`, mass `RESEARCH` by the greenhouse count, and the supreme-team
   greenhouse race (`IsSupremeTeam` `:945-965`).
3. **Strategy arm** (`:1071-1142`), demand = `total_unit_count / 3` (`:1071`): Defensive/
   ScoutHorde → more `LIGHTPLT`; TankHorde/CombinedArms → more `LANDPLT`; Air → `AIRPLT`
   (one first `:1084-1085`, then mass); Sea → `SHIPYARD`; FastAttack → halved `LIGHTPLT`+
   `LANDPLT` (`:1118,1122`); Espionage → `TRAINHAL`; Missiles → none.
4. **Repair shops** (`:1145-1162`): `DEPOT`/`HANGAR`/`DOCK`/`BARRACKS` by the plant the
   team owns, then capacity-scaled extras (`:1166-1209`).

**Resource demand** — `UpdateMiningNeeds` (`:1237-1350`) computes a per-cargo deficit:
builder storage reserve (engineer `-20`, constructor `-40`, `:1244-1253`), the raw/fuel/
gold consumption of every stationary building and active plan (`:1263-1296`), `COMMTWR`
gold (`:1259-1261`), then credits each mine's `*_mining_max` up to capacity 16
(`UpdateCargoDemand` `:1220-1235`, `:1298-1333`). A negative deficit → `CheckNeeds`
orders a replacement/first `MININGST` (`:1397-1416`, `0x0500` first / `0x0E00`
replacement). A `COMMTWR` gold surplus also triggers a `COMMTWR` build (`:1347-1349`).

**Execution** — the priority table (`task.hpp:118-145`, port `ai/task.rs:237-285`):

```text
first MININGST (0x0500) → LIGHTPLT (0x0700) → CNCT_4W (0x0800) → dumps (0x0A00)
→ POWERSTN/POWGEN (0x0B00) → HABITAT (0x0C00) → RADAR (0x0D00) → replacement MININGST (0x0E00)
→ heavy plant (0x1300) → repair shop (0x1400) → RESEARCH/COMMTWR (0x1500) → GREENHSE (0x1600)
```

So the base skeleton — **mine → light plant → connectors → power → … → heavy plant** —
is completed before the heavy factories ramp. The connector is **more urgent than power,
habitat and the heavy plant** (`0x0800` vs `0x0B00`/`0x0C00`/`0x1300`): a detached
building gets its pipe before the power station. This is the exact chain the owner named.

### 2.3 `TaskCreateBuilding` (site + materials + build)

- **Site search** — `FindBuildSite` (`taskcreatebuilding.cpp:928-980`) delegates to the
  manager's `ChangeSite` (`taskmanagebuildings.cpp:2754`): RADAR → `FindSiteForRadar`,
  turrets → `FindDefenseSite`, else `FindSite` (`:892-924`). `FindSite` scores via
  `EvaluateSiteValue` (`:590-636`): **MININGST is resources-only**
  (`raw + gold + fuel`, `:593-612`), everything else is `-distance(site, building_site)`
  to the **fixed initial base** plus water/reserved penalties (`:614-633`). Connectivity
  is **never** a site factor — the contract is "place, then connect" (see
  [connected-sites-oracle.md](connected-sites-oracle.md) §2.3). A `CNCT_4W`/`WTRPLTFM`
  whose exact cell became invalid is **aborted, never relocated** (`:937,971-975`).
- **Materials** — `CheckMaterials` (`:1033-1086`): the builder's own cargo must cover
  `BuildMenu_GetTurnsToBuild(unit_type) * Cargo_GetRawConsumptionRate(builder, 1)`, plus
  the reserve branch `TaskManager_NeedToReserveRawMaterials`. If short → **
  `TaskGetMaterials`** for the builder (`:1070-1078`), state `GETTING_MATERIALS`.
- **Build** — `BeginBuilding` (`:192-249`: `CheckMaterials` → `ORDER_BUILD`),
  `Activate`/`Finish` (`:912-926`, `:317-360`); a finished building is handed to the
  manager via `AddUnit` (`:326-334`) — **this handover is what lets `PlanNextBuildJob`
  see the base** (`taskmanagebuildings.cpp:1011-1014` guards on a non-empty `units`).
  `BuildRoad` (`:143-190`) is deliberately not a connector and is **not ported**.

### 2.4 `TaskGetMaterials` / `TaskGetResource` / `TaskRendezvous`

The haul chain (`taskgetresource.cpp` is the base of `taskgetmaterials.cpp`):

- `TaskGetResource::ChooseSource` (`:31-63`): `FindBuilding` (a raw-producing stationary
  building with `storage > 0`, `taskgetmaterials.cpp:177-199`) + `FindTruck`
  (a raw-carrying mobile unit, `:201-246`); `source` = the nearer of building/truck
  (`:46-57`).
- `TaskGetResource::EndTurn` (`:127-149`): if the source is adjacent → `DoTransfer`
  (`taskgetmaterials.cpp:130-175`, `ORDER_TRANSFER` from the source); else spawn
  **`TaskRendezvous`** (`:142-143`) to bring the requestor and the supplier together.
- `TaskRendezvous` (`taskrendezvous.cpp`): searches an accessible adjacent site
  (`TaskRendezvous_SearchLocation` `:36-70`, a `TransporterMap` flood), issues
  `TaskMove` for the mover (`:176-217`), and on arrival re-enters the parent's `EndTurn`
  (`RendezvousResultCallback` `taskgetresource.cpp:65-72`).
- `TaskGetMaterials::EndTurn`/`EventCargoTransfer` (`taskgetmaterials.cpp:86-128`):
  the requestor's storage reaching `materials_needed` releases the source and removes the
  task.

### 2.5 Complex, power, raw/gold, auto-allocation

Stock is **per-complex**, not per-team: `Access_UpdateResourcesTotal`
(`access.cpp:912-934`) sums each connected component separately. The per-unit rates
([ai-disconnected-base-oracle.md](../analysis/ai-disconnected-base-oracle.md) §2.2,
`cargo.cpp:105-138,183-271`):

- `MININGST` yields `gold/raw/fuel` **only** under `ORDER_POWER_ON`/`ORDER_NEW_ALLOCATE`
  and consumes 1 power;
- `POWERSTN` produces 6 power / consumes 6 fuel; `POWGEN` produces 1 / consumes 2;
- `COMMTWR` (the port's `GoldRefinery`) consumes 1 power and 5 gold, crediting the
  treasury.

The power optimizer `ProductionManager_OptimizeProduction` (`production_manager.cpp:830-901`)
shuts an unpowered mine off via `OptimizeMiningIndustry` (`:729-774`, shutdown `:877-881`),
and `TaskCreateUnit::WaitForMaterials` (`taskcreateunit.cpp:212-340`) funds a factory
build only from `materials.raw >= 10` of its **own** complex. The mining split
(auto-allocation of `raw_mining`/`fuel_mining`/`gold_mining`) is the driver's
`MiningSplit` model (`bt/tree/economy.rs:41-52`, constants `:18-39`) — the builtin
follows the oracle's `UpdateMiningNeeds`/`UpdateCargoDemand` instead.

### 2.6 Ported (builtin, `max_core/src/ai`)

| Oracle | Port |
|---|---|
| `PlanNextBuildJob` | `tasks/build/plan.rs:73` (`plan_next_build_job`) |
| `UpdateMiningNeeds` / `CheckNeeds` / `plan_unit_production` | `tasks/build/demand.rs:28,192,238` |
| `CheckPower` / `CheckWorkers` | `tasks/build/assistants.rs:59,7` |
| `ReconnectBuildings` (full pass) | `tasks/build/connection.rs:176` + `connection/route.rs` |
| `EvaluateNeedForRadar` / `FindSiteForRadar` | `tasks/build/radar.rs` |
| `TaskCreateBuilding` materials + request | `tasks/create/production.rs:92` (`check_materials`), `tasks/create/create_building_work.rs:182` (`create_building_request_materials`) |
| `TaskGetMaterials`/`TaskGetResource` | `tasks/misc/supply.rs:25,201,255` (`get_materials_end_turn`, `do_transfer`, `get_resource_end_turn`), `tasks/misc/common.rs:67,112` |
| `TaskRendezvous` | `tasks/move_tasks/move_turn.rs:311,372` (`rendezvous_end_turn`, `rendezvous_site`) |
| build orders / weights / upgrades / loadout | `build_orders/{strategic,weights}.rs`, `weight_tables.rs`, `research.rs`, `supplies.rs` |

The chain is **connected** and test-pinned (`build_tests.rs`, `ai_build_chain.rs`,
`phase5_ai_production.rs`, `ai_connectors.rs`).

### 2.7 Ported (driver, `max_drivers/src/bt`)

| Concept | Port |
|---|---|
| mine allocation (`MiningSplit`) | `bt/tree/economy.rs:41-52` |
| factory branch + materials floor | `bt/tree/economy.rs` (`FACTORY_MATERIAL_FLOOR = 10`, `:39`) |
| `LIGHTPLT` + `LANDPLT` bootstrap | `bt/tree.rs::factory_branches` (G1 closed 2026-12-16) |
| plant expansion by demand | `Condition::PlantExpansionBelow { unit_type, divisor }` (G2 closed 2026-12-16) |
| production by weights | `profile.weights` → `production_weight` → `ProduceUnit` (`profile/strategy.rs:470-494`, `tree/economy.rs`) |
| surveyor/scout resource search | `tree/economy.rs:525-692` (`survey_resource`, `scout_resources`) |
| upgrades / purchases | `BuyUpgrade` (cycle 5, `driver.rs:229-234`), `pick_upgrade` |

### 2.8 Broken / not ported / diverges (economy)

| # | Gap | Oracle | Where | Status |
|---|---|---|---|---|
| G3 | **starting loadout + initial gold** absent from the driver (the fixture supplies the opening army) | `RollTeamMissionSupplies` `aiplayer.cpp:1305-1645`, `ChooseInitialUpgrades` `:2056-2073` | `max_drivers` (builtin has `supplies.rs`) | **closed 2026-12-16** (surface-derived starting posture forced for the `bt-tree` slot; see `build-strategy-oracle.md` §4 G3) |
| G5 | ScoutHorde's multi-table injection flattened to `Scout ×10` | `UpdateWeightTables` `aiplayer.cpp:125-131` | `max_drivers` | note only |
| E-marking | **`MarkBuildingAreas`/`MarkMiningAreas` spacing** (the `AREA_RESERVED`/`AREA_BLOCKED` corridors and the 10-tile mining clearance) | `taskmanagebuildings.cpp:162-259` | `max_core` (`tasks/create/site_marking.rs`) | **closed 2026-12-16** (the exit reservation `ClearPathways`/`LimitBlockSize`/`ClearBlocks` and the `IsSafeSite` ring were closed 2026-12-17; the water/terrain conversion remains unported and the port's validity checks stand in) |
| S1 | connector plan aborts on an occupied cell at build time | `taskcreatebuilding.cpp:971-975` | `tasks/create/create_building_work.rs:117-120` | **closed 2026-12-16** (the plan waits and retries at the occupied cell) |
| S2 | `plan_connector` dedup skips a connector on a plan's footprint | `route.rs:483-518` | `tasks/build/connection/route.rs` | **closed 2026-12-16** (only actively building plans block a connector cell) |
| S3 | a building outside `manager_units` (resume skip on `Idle`) is invisible to `ReconnectBuildings` | `strategy_turn.rs:215`, `lifecycle.rs:253` | `max_core` | **closed 2026-12-16** (a placed idle building is re-registered after a load) |
| — | connected-site bonus (owner-approved tie-breaker) | no oracle rule | `create_building_plan.rs:61-66` | deliberate deviation |
| — | `route_connector` BFS fallback (port-only, more capable than the oracle's fail-on-blocked-line) | `taskmanagebuildings.cpp:1937,1941-1953` | `connection/route.rs:241-386` | deliberate deviation |

S1–S3 are the concrete connectivity suspects from
[ai-disconnected-base-oracle.md](../analysis/ai-disconnected-base-oracle.md) §3.3.

### 2.9 Root causes of the owner's symptoms (economy)

- **"Does not plan a base"** — historically the builtin missed the finished-building
  handover (`AddUnit`) and the correct `CheckMaterials`, so the AI built the first mine
  and stopped (fixed 2026-11-24, see
  [ai-port-status.md](../analysis/ai-port-status.md) "Fixing the AI building"). In the
  **live** driver the base "plan" was the missing `LIGHTPLT`+`LANDPLT` bootstrap (G1,
  closed 2026-12-16) and the `count == 1` plant expansion (G2, closed 2026-12-16). The
  residual driver gap is G3 (no opening loadout), plus the driver's site choice not being
  the oracle's scored `FindSite`.
- **"0 production"** — the exact symptom is a **split complex**: the mine's complex has no
  producer and the factory's complex has no raw, so the power optimizer powers the mine
  off and `plan_unit_production` hits its `material <= 10 || fuel <= 10` early-out
  (`demand.rs:275`). The connectivity **logic** is ported; the remaining suspects are S1
  (connector abort), S2 (dedup) and S3 (unregistered building) — see
  [ai-disconnected-base-oracle.md](../analysis/ai-disconnected-base-oracle.md) §2.2/§3.3.
  A second, oracle-faithful cause: `plan_unit_production` is **reactive** — no spotted
  enemy ⇒ `GetWeightTable(INVALID_ID)` has no candidates ⇒ the factory stays idle
  ([ai-production-threat-oracle.md](../analysis/ai-production-threat-oracle.md) §1.2).
- **"Scattered mines"** — partly **oracle behaviour**: a `MININGST` is placed purely by
  resources (`EvaluateSiteValue` `:593-612`), so mines legitimately sit on deposits away
  from the base; the 10-tile spacing that keeps them apart (`MarkMiningAreas` `:162-197`)
  is **not ported** (E-marking). The driver's mine placement additionally diverges from
  the oracle's resource-only score.
- **"Arbitrary movement"** — unit assignment is driven by the driver's heuristics
  (`bt/heuristics/geometry.rs`/`scoring.rs`) and the `fog_search` waypoint sweep
  (driver-only, no oracle equivalent), not the oracle's priority-based task contention;
  see also the fixed diagonal "jerky movement" defect
  ([ai-port-status.md](../analysis/ai-port-status.md) 2026-12-01).

**Status (2026-12-16).** G3, E-marking and S1–S3 are closed: the driver's starting
posture/loadout is wired, the construction-map spacing is ported, and the connector
and resume suspects are fixed. The implementation, the CRC re-pins and the QA/golden
triage are recorded in [ai-port-status.md](../analysis/ai-port-status.md) 2026-12-16
and [golden-triage.md](../../qa/plans/golden-triage.md) 2026-12-16.

---

## 3. Scouting (reconnaissance)

### 3.1 Oracle

- **`TaskSurvey`** (`tasksurvey.cpp:42-140`): the team surveyor; created at `need_init` at
  the base centroid (`aiplayer.cpp:2318-2328`); walks onto a known deposit with an
  unsurveyed 3×3 edge (`:51-129`), `IsVisited` = `CargoMap & hash_team_id` (`:131-134`).
- **`TaskAutoSurvey`** (`taskautosurvey.cpp:35-257`): single-unit Auto mode, both passes
  (known-deposit `:172-231`, outward spiral `:79-171`).
- **`TaskExplore`** (`taskexplore.cpp:36-148`): map/enemy-base exploration; requests
  `SCOUT`/`AWAC`/`SUBMARNE`/`COMMANDO` by opponent level (`:40-45`); `IsVisited` =
  `info_map & INFO_MAP_EXPLORED` (`:108-122`).
- **`TaskSearchDestination`** / **`TaskAbstractSearch`** (`tasksearchdestination.cpp:37-429`,
  `taskabstractsearch.cpp:33-133`): the spiral cursor walk; `EndTurn` repairs damaged
  units and requests a replacement (`:79-110`).
- **Fog reveal + spotting** — `Access_UpdateMapStatus` (`access.cpp:762-872`),
  `Access_OnCellRevealed` (`:542-574`) → `Ai_SetInfoMapPoint` (`ai.cpp:122-126`),
  `Ai_UnitSpotted` → `spotted_units` + `DetermineAttack` on a key facility
  (`aiplayer.cpp:3606-3646`).
- **Radar** — `TaskRadarAssistant::BeginTurn` (`taskradarassistant.cpp:38-50`) +
  `EvaluateNeedForRadar`/`FindSiteForRadar` (`taskmanagebuildings.cpp:1664-1725,2627-2668`).
- **Scan upgrades** — `CheckReconnaissanceNeeds` (`aiplayer.cpp:1656-1684`) adds a
  `SCAN` order when a spotted enemy out-ranges the recon type.

Full detail: [ai-scouting-oracle.md](../analysis/ai-scouting-oracle.md).

### 3.2 Ported

Builtin 1:1 (`tasks/search/{auto_survey,search_destination,abstract_search}.rs`,
`tasks/build/radar.rs`, `build_orders/strategic.rs`, `threat/{map_status,visibility}.rs`);
driver data (`bt/tree/economy.rs:525-692`, `bt/tree/economy/scouting.rs`,
`bt/profile/tables.rs`). E1 (radar need/site), E2 (driver frontier exploration) and
E3 (driver scan upgrades) were **closed 2026-12-16**
([ai-scouting-oracle.md](../analysis/ai-scouting-oracle.md) §4).

### 3.3 Broken / not ported / diverges

| # | Gap | Oracle | Status |
|---|---|---|---|
| R2 | `TransporterMap` chained-transport reachability is replaced by a plain `ReachableMap` flood | `transportermap.cpp` | accepted deviation |
| R3 | the per-frame time budget (`TickTimer_HaveTimeToThink`) is absent; long searches run in one tick | `taskautosurvey.cpp:85` | accepted deviation |
| — | `fog_search` waypoint sweep is driver-only | — | documented, not a defect |

### 3.4 Root causes

No owner-visible "no scouting" symptom remains: the builtin `TaskExplore`/`TaskSurvey`
are ported and the driver's E2/E3 gaps are closed. The remaining R2/R3 are fidelity
notes, not behaviour losses for a ground-only base.

---

## 4. Defense

### 4.1 Oracle

`TaskDefenseReserve` owns **eight** `DefenseManager` pools
(`taskdefensereserve.cpp:34-45`: basic/advanced/anti-air/stealth × land/sea), built by a
per-strategy `AddRule` table (`:184-264`). Each pool is an independent
`units`/`weight_table`/`asset_value` budget (`defense_manager.cpp:51-106`); the turn-end
sizing `EndTurn` (`taskdefensereserve.cpp:301-418`) splits the team's buildings land/sea
(`IsAdjacentToWater` `:128-157`), maps spotted air/land/sea/stealth threats to budgets via
`GetBaseDistances`/`GetBaseThreat` (`:49-126`), and aims every pool at `GoalPercent = 50`
(`taskdefensereserve.hpp:30`). `PlanDefenses` (`defense_manager.cpp:151-209`) rolls the
rule table through `TaskObtainUnits`. Full detail:
[ai-combat-domains-oracle.md](../analysis/ai-combat-domains-oracle.md) §2.

### 4.2 Ported

Builtin **1:1** (`tasks/combat/defense_manager.rs`, `tasks/combat/defense_reserve.rs`);
driver data (`bt/profile/reserve.rs` + the `ReserveBelowQuota` branch in
`bt/tree/economy.rs`). Recruitment is the oracle's indirect path: `PlanDefenses` rolls
the manager weight table into the `TaskObtainUnits` demand list, and an available unit
reaches the reserve through `TaskManager::FindTaskForUnit` → `DefenseManager::IsUnitUsable`
(weight table + asset budget), never by a scan inside `defense_reserve_begin_turn`.
Pinned by `defense_reserve_tests.rs` and `phase5_ai_combat.rs`.

### 4.3 Broken / not ported / diverges

None. The former begin-turn direct recruit is closed (2026-12-17):
`defense_reserve_begin_turn` only schedules the turn-end pass
(`taskdefensereserve.cpp:295-299`), and the handover and demand paths above recruit
the reserve.

### 4.4 Root causes

None. Defense is the most complete group on both layers.

---

## 5. Attack

### 5.1 Oracle

- **`TaskAttackReserve`** — a **single** pool, no surface split
  (`taskattackreserve.cpp:27`); `IsUnitUsable`/`AddUnit` (`:75-130`) accept any armed
  mobile unit and offer it to the nearest accepting task; `Execute` (`:267-283`) runs
  `AiAttack_EvaluateAssault` then `ChaseAttacker`.
- **`TaskAttack`** — the target census (`AssessEnemyUnits`, `ChooseFirstTarget`), the
  land/sea domain switch (`EvaluateLandAttack` `taskattack.cpp:811-937`, wired in
  `BeginTurn` `:281-289`), the recon unit and safe distances by `access_flags`
  (`:1102-1200`). Attack merging (`AssessEnemyUnits` `taskattack.cpp:2105-2201`,
  `CopyTargets` `:1230-1240`, `Finish` `:939-969`) hands the kill tasks of a
  same-domain, same-priority attack to the surviving task.
- **`TaskSupportAttack`** — the supply/repair helpers of a large attack: created at
  more than five secondary targets (`taskattack.cpp:300-304`); `ObtainUnits`
  (`tasksupportattack.cpp:34-98`) keeps the CARGOSHP/SPLYTRCK/REPAIR members that
  match `access_flags` and the parent `GetHighestScan`, requests the missing types
  through `TaskObtainUnits`, and `AddUnit` (`:171-196`) requests materials below 5
  storage. `Execute`/`IssueOrders`/`MoveFinishedCallback` (`:100-144,210-242`)
  evaluate the assault and hand the unit to the parent's `MoveCombatUnit`;
  `IsUnitUsable` is false (`:150`) and `IsNeeded` follows the parent (`:169`).
- **`TaskKillUnit`** — one specific target: `FindVaildTypes` via
  `GetExtendedWeightTable(target, 0x01)` (`taskkillunit.cpp:91`), `UpdateDemand`
  (`:511-532`).
- **`TaskFrontalAttack::IssueOrders`** (`taskfrontalattack.cpp:67-290`) — the coordinated
  group assault with `unit_value = ((ARMOR × 4 + hits) × 12) / TURNS` (`:132`).
- **The assault/threat gate** — `AiAttack_EvaluateAssault` (`aiattack.cpp:852-1086`),
  `AiAttack_EvaluateAttack` (`:701-850`), `AiAttack_IsAttackProfitable` (`:514-544`),
  `AiPlayer_CalculateProjectedDamage`/`GetProjectedDamage` (`aiplayer.cpp:4271-4355`),
  `GetThreatMap` (`:761-939`). Full detail:
  [ai-production-threat-oracle.md](../analysis/ai-production-threat-oracle.md) §2 and
  [ai-combat-domains-oracle.md](../analysis/ai-combat-domains-oracle.md) §3.

### 5.2 Ported

Builtin: `tasks/combat/{attack_reserve,attack_lifecycle,attack_targets,attack_assessment,
frontal_attack,attack_land_sea,support_attack}.rs`, `attack/{attack_assault,attack_order,attack_evaluation,
target_value}.rs`, `build_orders/weights.rs`, `strategy/strategy_threat.rs`. The three
production-threat defects (assault gate, frontal attack, projected damage) were
**closed 2026-12-16** ([ai-production-threat-oracle.md](../analysis/ai-production-threat-oracle.md) §4),
and the attack land/sea switch A1/A2/A3 was **closed 2026-12-16**
([ai-combat-domains-oracle.md](../analysis/ai-combat-domains-oracle.md) §6).
Attack merging (`taskattack.cpp:1230-1240,2105-2201`) and `TaskSupportAttack`
(`tasksupportattack.cpp:34-273`, created at `taskattack.cpp:300-304`) were
**closed 2026-12-16**; the support task's group-move site search still uses the
port's `Access_IsAccessible` (no `TransporterMap`).

### 5.3 Broken / not ported / diverges

| # | Gap | Oracle | Status |
|---|---|---|---|
| — | no `TransporterMap`/march (reachability via `Access_IsAccessible`); this also bounds the support task's group-move destination search | `transportermap.cpp`; `taskattack.cpp:1288-1437` | accepted deviation |
| — | `attack_zone_reached` = "leader within firing range" (the oracle sets it in the unported `MoveUnit`/`MoveReconUnit` march) | `taskattack.cpp:1288-1437,1526-1593` | accepted deviation |
| — | `GetTotalProjectedDamage` uses the damage fixed at unit entry | `taskattack.cpp` | accepted deviation |

Attack merging (`taskattack.cpp:1230-1240,2105-2201`; `Finish` `:939-969`) and
`TaskSupportAttack` (`tasksupportattack.cpp:34-273`; spawn `taskattack.cpp:300-304`)
were closed 2026-12-16: same-domain, same-priority attacks merge their kill tasks,
and an attack with more than five secondary targets spawns the supply/repair
helper task.

### 5.4 Root causes

The "AI does not attack / attacks head-on and loses units" class was closed by the
assault gate and the frontal-attack loop (2026-12-16); attack merging and the
support attack were closed 2026-12-16. The remaining deviations are the
`TransporterMap` march (which also bounds the support task's group-move site
search) and the `attack_zone_reached` definition, which affect long-range
coordination, not the ability to engage.

---

## 6. Summary matrix

| Group | Oracle (file:line) | Port (builtin → driver) | Gap | Fix priority |
|---|---|---|---|---|
| **Economy** | `taskmanagebuildings.cpp:1011-1350,2189-2552`; `taskcreatebuilding.cpp`; `taskgetmaterials.cpp`; `taskgetresource.cpp`; `taskrendezvous.cpp`; `task.hpp:118-145` | `tasks/build/{plan,demand,assistants,connection,radar}.rs`; `tasks/create/*`; `tasks/misc/*`; `tasks/move_tasks/move_turn.rs` → `bt/tree/economy.rs`, `bt/tree.rs::factory_branches` | S1/S2/S3 (split complex), E-marking (`MarkBuildingAreas`/`MarkMiningAreas`), driver G3 — **all closed 2026-12-16** | **1 — closed** |
| **Scouting** | `taskexplore.cpp:36-148`; `tasksurvey.cpp:42-140`; `taskautosurvey.cpp:35-257`; `tasksearchdestination.cpp:37-429`; `taskmanagebuildings.cpp:1664-1725,2627-2668` | `tasks/search/*`; `tasks/build/radar.rs`; `threat/*` → `bt/tree/economy.rs:525-692` | R2/R3 (accepted) | 3 |
| **Defense** | `taskdefensereserve.cpp:34-45,184-264,301-418`; `defense_manager.cpp:51-209` | `tasks/combat/defense_{manager,reserve}.rs` → `bt/profile/reserve.rs` | none — begin-turn direct recruit **closed 2026-12-17** | 4 — closed |
| **Attack** | `taskattackreserve.cpp`; `taskattack.cpp:271-304,811-1240,2105-2201`; `tasksupportattack.cpp:34-273`; `taskkillunit.cpp`; `taskfrontalattack.cpp:67-290`; `aiattack.cpp:514-1086` | `tasks/combat/*`; `attack/*`; `build_orders/weights.rs` → `bt/tree/combat.rs` | march/transport, `attack_zone_reached`; attack merging/`TaskSupportAttack` — **closed 2026-12-16** | 2 (remaining) |

---

## 7. Recommended implementation order

**1. Economy (foundation) — do first.**

**Closed 2026-12-16:** items 1–3 below (S1/S2/S3, the spacing marking, G3) are
implemented; see [ai-port-status.md](../analysis/ai-port-status.md) 2026-12-16.

1. Close the split-complex suspects S1/S2/S3 from
   [ai-disconnected-base-oracle.md](../analysis/ai-disconnected-base-oracle.md) §3.4:
   assert a `CNCT_4W` plan exists for every detached non-ignored building; on load,
   assert the refiner + mine are in `manager_units`. Do **not** change the production
   gates (`demand.rs:275`, `WaitForMaterials`) — they are the symptom, not the cause.
2. Port the spacing marking `MarkBuildingAreas`/`MarkMiningAreas`
   (`taskmanagebuildings.cpp:162-259`) when the P5/P7 `AccessMap` marking lands — this
   addresses the "scattered mines" look while keeping the oracle's resource-only mine
   placement.
3. Driver G3 — closed 2026-12-16: the `bt-tree` slot's starting posture is derived
   from the surface and forced before the landing, so the builtin
   `RollTeamMissionSupplies` roll buys that posture's loadout (the full
   `SiteSelect`/`Deploy` driver phases remain a future extension).

**2. Attack.** Attack merging and `TaskSupportAttack` were **closed 2026-12-16**
(`taskattack.cpp:300-304,1230-1240,2105-2201`; `tasksupportattack.cpp:34-273`;
see [ai-port-status.md](../analysis/ai-port-status.md) 2026-12-16). The remaining
deliberate deviations are the `TransporterMap` march and the `attack_zone_reached`
definition — one Developer task each, cross-checked against `taskattack.cpp`.

**3. Scouting.** R2/R3 are optional fidelity (`TransporterMap` chains, per-frame time
budget) — port only when a water-crossing or long-search behaviour needs to be
bit-for-bit.

**4. Defense — closed 2026-12-17.** The begin-turn direct recruit was removed;
`defense_reserve_begin_turn` only schedules the turn-end pass, and recruitment goes
through `PlanDefenses` → `TaskObtainUnits` demand and the `TaskManager::FindTaskForUnit`
offering against the manager weight table and budget.

The order mirrors the phase A plan in [ai-port-status.md](../analysis/ai-port-status.md)
§Phase A, with the economy first because the owner's three named symptoms (no base plan,
0 production, scattered mines) all originate there.

---

## Appendix A. Priority tiers (the base-plan execution order)

`task.hpp:92-168` (port `ai/task.rs:237-285`): `0x0500` first `MININGST` → `0x0700`
`LIGHTPLT` → `0x0800` `CNCT_4W` → `0x0A00` dumps → `0x0B00` `POWERSTN`/`POWGEN` →
`0x0C00` `HABITAT` → `0x0D00` `RADAR` → `0x0E00` replacement `MININGST` → `0x1300` heavy
plant → `0x1400` repair shop → `0x1500` `RESEARCH`/`COMMTWR` → `0x1600` `GREENHSE`.

## Appendix B. Cross-checked first-hand

Klei: `task.hpp` (full), `taskmanagebuildings.cpp:926-1350,1383-1423,2189-2552`,
`taskcreatebuilding.cpp` (site/materials/build, cited in §2.3), `taskgetmaterials.cpp`
(full), `taskgetresource.cpp` (full), `taskrendezvous.cpp` (full), `taskattack*.cpp`,
`taskdefensereserve.cpp`, `defense_manager.cpp`, `taskexplore.cpp`, `tasksurvey.cpp`,
`taskautosurvey.cpp`, `aiplayer.cpp` (cited per §). Interplay:
`origins/max-original-dasm/functions-named.md` (function/string anchors confirm the
task framework in the original binary, e.g. the "Completed attack task"/"Init. attack
on"/"Attack" anchors of `taskattack.cpp`). Port: `max_core/src/ai/tasks/{mod.rs,
build/,create/,misc/,move_tasks/,search/,combat/}`, `max_core/src/ai/{build_orders,
weight_tables,research,supplies,strategy}.rs`, `max_drivers/src/bt/{driver.rs,tree/,
profile/,heuristics/,blackboard/}`. The oracles were not modified.
