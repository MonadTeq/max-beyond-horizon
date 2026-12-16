# AI disconnected base — connector wiring, complex production and the port

Date: 2026-12-16. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust
port, `game-client/crates/`), QA (repro/frames), Coordinator (escalations).

Sources of truth (project priority order): **Interplay Oracle** (the original game data,
`origins/max-original/*`, disassembly `origins/max-original-dasm/*`), then **Klei Oracle**
(`origins/max-cpp-port/src/*` — "file:line"). The oracles were read only and not modified.

Scope: one owner defect — by turn 40+ the AI built nothing coherent: the **gold refinery
is disconnected** (no connector links it), the **mine is not connected**, and **production
is 0**. This document records, with line-precise Klei-oracle citations, (1) how the AI
wires a base into one complex (`TaskCreateBuilding`/`TaskConnectionAssistant`/connectors:
before/after the buildings, the connector plan, the connectivity priority), (2) why a
disconnected base produces nothing (the build order "complex first, then factories" and
what a split complex blocks), and (3) what the Rust port has (`ai/tasks/build/connection.rs`,
resume-after-load) and where connectivity/production breaks.

Terminology (per `object-classifier.md` / `glossary.md`): "complex" = the connected group of
stationary buildings/`CONNECTOR_UNIT`/`STANDALONE` that share one `Complex` pool
(`raw`/`fuel`/`gold`/`power`/`workers`); "connector"/"pipe" = `CNCT_4W`; `MININGST` = mine,
`POWERSTN` = power station, `POWGEN` = power generator, `COMMTWR` (the port's `GoldRefinery`)
= the communications tower / gold consumer; `CONSTRCT`/`ENGINEER` = the mobile builder.

## Summary

| Aspect | Oracle rule (Klei, file:line) | Port status | What to change / check |
|---|---|---|---|
| Connectivity is a **post-placement repair**, run every turn | `taskconnectionassistant.cpp:37` → `taskmanagebuildings.cpp:2441-2519` | `ai/tasks/build/connection.rs` (full pass) | verify the save's split, not the pass — §1, §3 |
| Connector plan = a full orthogonal `CNCT_4W` chain ordered in one pass, cell by cell | `taskmanagebuildings.cpp:1982-2061`, `:1912-1920`, `:1352-1381` | `route.rs:150-210, 462-531` | faithful; the `route_connector` BFS fallback is a deliberate improvement — §1.4 |
| Connector priority `0x0800` is **above power/radar/habitat/heavy plant**, below first mine/light plant | `task.hpp:118-120,122,125,138` | `ai/task.rs:237,239,241,245,251,263` | no change; this ordering is the connectivity priority — §1.3 |
| Build order: mine → light plant → connectors → power → … → heavy plant | `taskmanagebuildings.cpp:2239-2248,1383-1423,1011-1218,2552` | `plan.rs:73`, `demand.rs:192`, `assistants.rs:59` | faithful — §2.1 |
| 0 production = a **split complex**: the mine's complex has no producer, the factory's complex has no raw | `production_manager.cpp:729-774,877-881`, `access.cpp:912-934`, `taskcreateunit.cpp:212-340` | `demand.rs:275`, `complex.rs` | symptom; fix connectivity first, do not change the production gates — §2.2 |
| Resume after load re-registers the base and resumes a mid-build builder | `aiplayer.cpp:2335-2355`, `taskmanagebuildings.cpp:2180-2186` | `strategy_turn.rs:202-238`, `lifecycle.rs:253` | check `orders == Idle` skip on resume — §3.2 |

---

## 1. BASE CONNECTIVITY — how the AI wires a base

### 1.1 Connectors come after the buildings, as a deferred repair

The original never chooses a build site for connectivity (see
`docs/ai/connected-sites-oracle.md` §2.3: the only proximity term is
`-distance(site, building_site)` to the fixed initial base, `taskmanagebuildings.cpp:617`;
mining stations are chosen by resources alone, `:593-612`). The contract is **"place, then
connect"**: a building is laid anywhere valid, and a separate pass attaches it to the base
complex afterwards.

That pass is `TaskConnectionAssistant::BeginTurn`
(`taskconnectionassistant.cpp:37`), which calls `manager->ReconnectBuildings()` **every
turn**. There is no event-driven hook on unit death or build completion; the whole board is
recomputed from scratch each AI turn (`taskmanagebuildings.cpp:2441-2519`).

### 1.2 The connector plan (`ReconnectBuildings`, `taskmanagebuildings.cpp:2441-2519`)

1. Fresh `AccessMap` board from the live world (`:2446`).
2. `MarkBuildings` (`:2449`, body `:1727-1810`) marks every **live** built square
   `MARKER_BUILT_SQUARE`, every active construction `MARKER_CONSTRUCTION_SQUARE`, and the
   connectors by their cell (`:1793-1807`). It also picks the flood **anchor** — "the mining
   station of the largest complex, else the first building" (`:1744-1750`, `:1753-1757`).
3. `MarkConnections(anchor, MARKER_BUILT_SQUARE)` (`:2452`, body `:1812-1910`) flood-fills
   the anchor's connected component as `MARKER_CONNECTED_SQUARE` (`:1843-1848`).
4. The construction pass (`:2454-2473`) flood-fills active-construction squares that touch a
   connected square.
5. For every finished building and every active construction that is **not** a
   connector/platform/bridge/static weapon (`:2477-2506`), `ReconnectBuilding`
   (`:2063-2132`).
6. `ReconnectBuilding` returns immediately if the footprint's top-left is already
   `MARKER_CONNECTED` (`:2072-2074`); otherwise it calls `ConnectBuilding` (`:1982-2061`) on
   the footprint and its edge cells (`:2076-2129`).
7. `ConnectBuilding` ray-marches four orthogonal directions via `GetConnectionDistance`
   (`:1922-1980`); the direction with the shortest reach to a connected square wins, and the
   cell at that endpoint is ordered as a connector through `UpdateConnectors`
   (`:1912-1920`) → `MakeConnectors` (`:1352-1381`) — one
   `TaskCreateBuilding(CNCT_4W, site)` at `TASK_PRIORITY_BUILDING_CONNECTOR` (`:1375-1378`).

The `ConnectBuilding` loop (`do … while (is_site_found)`, `:1997-2058`) orders **one
connector cell per iteration** and continues until the chain reaches the connected set
(`minimum_distance == 0`, `:2030-2031`). The whole chain is therefore **planned in full in a
single `ReconnectBuildings` pass**; the builders then execute those `CNCT_4W` plans over the
following turns. (This is the ordinary path; the port's one-cell-per-turn BFS fallback only
applies when a straight ray is blocked — §1.4.)

### 1.3 Connectivity priority

The connector plan is `TASK_PRIORITY_BUILDING_CONNECTOR = 0x0800`
(`task.hpp:120`). In the task manager, lower value = more urgent. The relevant order:

| Priority | Task | `task.hpp` |
|---|---|---|
| `0x0500` | first `MININGST` of a new base | `:118` |
| `0x0700` | `LIGHTPLT` | `:119` |
| **`0x0800`** | **connector (`CNCT_4W`)** | **`:120`** |
| `0x0B00` | `POWERSTN`/`POWGEN` | `:122` |
| `0x0C00` | `HABITAT` | `:123` |
| `0x0D00` | `RADAR` | `:124` |
| `0x0E00` | replacement `MININGST` | `:125` |
| `0x1300` | first heavy factory / training hall | `:138` |
| `0x1500` | research / `COMMTWR` (gold consumer) | `:143` |

So a connector is **more urgent than power, habitat, radar and the heavy factories**, and
less urgent than the first mine and the light plant. When a detached building needs a chain,
its `CNCT_4W` cells get builders before the power station and before heavy production ramp —
this is the connectivity priority the defect name asks about. The port reproduces the same
table (`ai/task.rs:237,239,241,245,251,263,269`).

### 1.4 The connector build itself (`TaskCreateBuilding` for `CNCT_4W`)

- The connector's site is **fixed**: `MakeConnectors` passes the exact cell. `FindBuildSite`
  (`taskcreatebuilding.cpp:928-980`) special-cases `CNCT_4W`/`WTRPLTFM` — the
  `manager && unit_type != CNCT_4W && unit_type != WTRPLTFM` gate at `:937` is false for a
  connector, so it falls to `Abort()` at `:971-975`: a connector whose cell became invalid is
  **aborted, never relocated**.
- `BuildRoad` (`:143-190`) is **not** a connector: it makes the `ENGINEER` lay a `ROAD` cell
  while walking to a distant site (only at `MASTER`+ or `storage >= 26`, `:148-150`). It is
  terrain, unrelated to complex wiring, and it is deliberately **not ported**
  (`ai/tasks/create.rs:32-34`, `ai/tasks/build.rs:44-49`).
- The build itself goes through `BeginBuilding` (`:192-249`: `CheckMaterials` →
  `ORDER_BUILD`) and `Activate`/`Finish` (`:912-926`, `:317-360`); a finished connector is
  handed to the manager via `AddUnit` (`:326-334`).

### 1.5 Port status — connectivity

`ai/tasks/build/connection.rs` is the full pass: `reconnect_buildings` (`:176-231`),
`mark_buildings` (`:273-347`), the stack flood fill replacing the recursive `MarkConnections`
(`:363`), `find_marked_site` (`:386`), `mark_construction_connections` (`:420`) and
`is_connection_ignored` (`:236-248`). `connection/route.rs` mirrors the cell-level march —
`reconnect_building` (`:83`), `connect_building` (`:150`), `get_connection_distance`
(`:389`), `update_connectors` (`:462`), `plan_connector` (`:475`).

The split-reconnect behaviour is already locked by a test
(`ai_connectors.rs::a_destroyed_connector_splits_the_complex_and_is_replaced_on_the_next_turn`,
`ai-port-status.md` 2026-12-08). The merge bug that kept a correctly-wired chain split across
two complexes (`complex.rs::attach_to_primary_complex`) is fixed
(`complex-connectivity-power-gold-oracle.md` §5.1/§5.2, Resolution 2026-12-14).

Deliberate deviations (keep, do not revert):

- `route_connector` (`route.rs:241-386`) is a port-only BFS that orders one `CNCT_4W` per
  turn around a blocked/occupied line. The oracle's `ConnectBuilding` simply fails on such a
  line (`GetConnectionDistance` returns `1000`, `taskmanagebuildings.cpp:1937,1941-1953`),
  leaving the building detached forever (QA-4AI-01). The port is more capable; the
  straight-ray path (no obstacle) still matches the oracle cell-for-cell.
- The anchor is "first mine, else first building" (`connection.rs:292-295`) versus the
  oracle's "largest mine complex" (`taskmanagebuildings.cpp:1744-1750`) — functionally
  equivalent for one base (`connected-sites-oracle.md` §3.4).
- The connected-site bonus in `create_building_plan.rs:61-66` is an owner-approved tie-breaker
  (2026-12-08), not an oracle rule.

### 1.6 What to change / check (connectivity)

None of the connectivity logic is missing. The defect is therefore **not** "the AI never
plans connectors"; it is that the planned chain did not merge the base in the specific save.
Check, in priority order:

1. Dump the complex partition (per stationary unit: `complex_ref` + `connectors`), exactly as
   `complex-connectivity-power-gold-oracle.md` §6 does for `save4.dta`. Decide whether the
   refiner/mine are in a separate complex with **set** connector bits (a merge bug — already
   fixed live) or with **no connector plans at all** (the pass never saw them, §3.3).
2. Confirm the gold refiner (`COMMTWR`/`GoldRefinery`) and the mine are **not** in
   `is_connection_ignored` (`connection.rs:236-248`) — they are not — and are members of
   `manager_units` (§3.3 S3).

---

## 2. PRODUCTION — why a disconnected base produces nothing

### 2.1 The oracle order: complex first, then factories

The base manager's turn (`TaskManageBuildings::BeginTurn`, `taskmanagebuildings.cpp:2239-2248`)
runs `CheckNeeds` (`:1383-1423`), which calls `PlanNextBuildJob` first (`:1011-1218`) and,
only when that returns false, `UpdateMiningNeeds` (`:1237-1350`) → `CreateBuilding(MININGST)`
(`:1407-1417`). In parallel, the child assistants run their own turns (created in `Init`,
`:2189-2237`): `TaskPowerAssistant` → `CheckPower` (`:2552`, `POWERSTN`/`POWGEN`),
`TaskHabitatAssistant` → `CheckWorkers` (`:2521`, `HABITAT`), `TaskRadarAssistant` →
`RADAR`, and `TaskConnectionAssistant` → connectors (§1).

The **execution** order is governed by the priorities of §1.3, not by the planning order:

```text
first MININGST (0x0500) → LIGHTPLT (0x0700) → CNCT_4W (0x0800)
→ POWERSTN/POWGEN (0x0B00) → HABITAT → RADAR → LANDPLT/AIRPLT/SHIPYARD/TRAINHAL (0x1300)
```

So the base skeleton — mine, connectors, power — is completed **before** the heavy factories
start. Unit production itself is `TaskAttackReserve::AddUnit`'s factory branch
(`taskattackreserve.cpp:136-164`): a type is rolled from
`GetFilteredWeightTable(INVALID_ID, 3)` and ordered through `TaskObtainUnits` →
`TaskCreateUnit`, whose `WaitForMaterials` (`taskcreateunit.cpp:212-340`) funds the build
from the factory's **own complex** (`materials.raw >= 10`).

The port reproduces all of this: `plan.rs:73` (`plan_next_build_job`), `demand.rs:192`
(`check_needs`), `demand.rs:28` (`update_mining_needs`, `COMMTWR` at `:174-182`),
`assistants.rs:59` (`check_power`), `assistants.rs:7` (`check_workers`), `demand.rs:238`
(`plan_unit_production`).

### 2.2 The blocker: a split complex starves every consumer

Power and raw/fuel/gold are **per-complex**: `Access_UpdateResourcesTotal`
(`access.cpp:912-934`) sums each connected component separately. The per-unit rates
(`complex-connectivity-power-gold-oracle.md` §1):

- `MININGST` produces `gold/raw/fuel` **only** under `ORDER_POWER_ON`/`ORDER_NEW_ALLOCATE`
  (`cargo.cpp:105-126`) and consumes 1 power;
- `POWERSTN` produces 6 power / consumes 6 fuel; `POWGEN` produces 1 / consumes 2;
- `COMMTWR` consumes 1 power and **5 gold** (`cargo.cpp:257-271`).

If the gold refiner sits in one complex, the mine in another, and the power station in a
third, then:

- the mine's complex has no producer, so the optimizer's deficit loop
  `ProductionManager_OptimizeProduction` (`production_manager.cpp:830-901`) forces the mine
  `ORDER_POWER_OFF` via `OptimizeMiningIndustry` (`:729-774`, the shutdown order `:877-881`)
  — rendered "More power needed, Mining Station turned off." — so **no raw/fuel/gold is
  mined**;
- the factory's complex has no raw/fuel, so the port's `plan_unit_production` gate
  `material <= 10 || fuel <= 10` (`demand.rs:275`) skips it and `WaitForMaterials`
  (`raw >= 10`) would block it;
- the refiner's complex has no mine, so **gold never enters the economy** — the exact
  "gold refinery disconnected, 0 production" symptom.

This is the same root cause as `save4.dta` (`complex-connectivity-power-gold-oracle.md`
§2/§4): the chain is wired but the complexes are split, or the chain is absent. The
production "order" (complex first, then factories) is intact; the **complex is what is
missing**.

### 2.3 What to change / check (production)

Do **not** change the production gates (`demand.rs:275`, `WaitForMaterials`, the
`OptimizeMiningIndustry` shutdown order) — they are faithful and they are the *symptom*, not
the cause. Fix the connectivity (§1.6); once mine + power + refiner share one complex, the
mine powers on, the gold reaches the refiner, and the factory sees raw and starts. The
regression guard to assert after the fix is the same as §6 of
`complex-connectivity-power-gold-oracle.md`: after the merge, assert the mine is
`ORDER_POWER_ON`, the refiner sees gold, and the factory's `plan_unit_production` no longer
hits the `material <= 10` early-out.

---

## 3. PORT — what exists and where it breaks

### 3.1 `ai/tasks/build/connection.rs` (present, full)

The whole `ReconnectBuildings` pass is ported and wired: the assistant is created in
`manage_buildings_begin_turn` (`lifecycle.rs:56-61`), dispatched in `build.rs:150-152`, and
executes `reconnect_buildings` (`connection.rs:176-231`) every turn. The marker board
(`MarkerMap`, `connection.rs:80-116`), the flood fill, and the ray/route cell logic are all
present (`route.rs`). There is no missing connection module; §1.5 lists the deliberate
deviations.

### 3.2 resume-after-load

The AI task queue is **not** part of the V70 save (`Ai_FileLoad`, `ai.cpp:164`). On load the
port clears it and sets `need_init = true` (`ai/setup.rs:36-50`). The first `Ai_BeginTurn`
rebuilds the queue in `init_tasks` (`strategy_turn.rs:152`), re-registering the base:
`AiPlayer::AddBuilding` for every non-idle stationary building and the mobile builders already
in `ORDER_BUILD` (`strategy_turn.rs:202-238`, `strategy_management.rs:175`). A builder that
was mid-construction at save time keeps its `ORDER_BUILD` order (the simulation state is
saved), so `resume_builder_construction` (`lifecycle.rs:253`) recreates a `TaskCreateBuilding`
for it; otherwise the builder would finish and hang in
`ORDER_BUILD`/`ORDER_STATE_UNIT_READY` forever (`lifecycle.rs:238-252`).

### 3.3 Where connectivity/production breaks — the concrete suspects

The connectivity **logic** is present and the merge bug is fixed. The remaining ways a base
can still end up "refiner + mine disconnected, 0 production" at turn 40+ are, in order of
likelihood:

- **S1 — connector plan aborts on an occupied cell.** `create_building_work.rs:117-120`
  (mirroring `taskcreatebuilding.cpp:971-975`) aborts a `CNCT_4W` whose exact cell is
  occupied when the builder arrives. The oracle has the same abort, and the chain is re-planned
  only on the next `ReconnectBuildings`; if the occupant is persistent (a parked unit, another
  plan's tape), the gap never closes. The port's plan-time `route_connector` steps around an
  occupied cell, but the build-time abort path remains.
- **S2 — `plan_connector` dedup guards.** `route.rs:483-518` skips a connector on a cell that
  another plan already occupies or that already carries a connector. When the only free path
  to the base crosses another plan's footprint, no connector is ordered for that direction.
- **S3 — a building outside `manager_units` is invisible to the pass.** `ReconnectBuildings`
  iterates `manager_units`/`manager_tasks` only (`connection.rs:193-228`). A building never
  handed to the manager is never marked and never connected. On resume, `init_tasks` skips
  `orders == Idle` (`strategy_turn.rs:215`) — a building that ended `ORDER_IDLE` at save time
  is not re-registered. The `create_building_finish` handover (`create_building_work.rs:280-282`)
  is more permissive than the oracle's order guard (`taskcreatebuilding.cpp:331-333`), but the
  resume skip is the load-specific suspect.

### 3.4 What to change / check (summary)

| # | Suspect | Where | Action |
|---|---|---|---|
| 1 | Complex split (chain wired but not merged) | `complex.rs::attach_to_primary_complex` | already fixed; re-run the save and confirm the split is gone |
| 2 | Chain absent → connector plan aborted / not ordered | `create_building_work.rs:117-120`, `route.rs:483-518` | QA repro: assert a `CNCT_4W` plan exists for every detached non-ignored building |
| 3 | Building not registered (resume skip on `Idle`) | `strategy_turn.rs:215`, `lifecycle.rs:253` | QA: load the save, assert the refiner + mine are in `manager_units` |
| 4 | Production gates (symptom, do not change) | `demand.rs:275`, `taskcreateunit.cpp:212-340` | confirm they clear after the connectivity fix |

**Status (2026-12-16, Developer).** S1, S2 and S3 are closed: a blocked connector
keeps its plan and retries (`create_building_work.rs`), only actively building plans
occupy a connector cell (`connection/route.rs`), and a placed idle building is
re-registered after a load (`strategy_turn.rs`). The construction-map spacing
(`MarkMiningAreas`/`MarkBuildingAreas`) is ported as well. The implementation, the
CRC re-pins and the QA triage are in
[ai-port-status.md](ai-port-status.md) 2026-12-16.

---

## Appendix A. Priorities (the connectivity order)

`task.hpp:118-145` (port `ai/task.rs:237-285`): `MININGST`(first) `0x0500` → `LIGHTPLT`
`0x0700` → **`CNCT_4W` `0x0800`** → `ADUMP/FDUMP/GOLDSM` `0x0A00` → `POWERSTN/POWGEN`
`0x0B00` → `HABITAT` `0x0C00` → `RADAR` `0x0D00` → `MININGST`(replacement) `0x0E00` →
`LANDPLT/AIRPLT/SHIPYARD/TRAINHAL` `0x1300` → `DEPOT/HANGAR/DOCK/BARRACKS` `0x1400` →
`RESEARCH`/`COMMTWR` `0x1500`.

## Appendix B. Rates and constants (for the repro assertions)

`POWERSTN` power −6 / fuel +6; `POWGEN` power −1 / fuel +2; `MININGST` power +1, mined
`gold/raw/fuel` only under `POWER_ON|NEW_ALLOCATE`; `COMMTWR` power +1, gold +5
(`cargo.cpp:183-271`, `complex-connectivity-power-gold-oracle.md` Appendix A). A factory's
unit build needs `raw >= 10` in its own complex (`taskcreateunit.cpp:212-340`); the port's
factory gate is `material <= 10 || fuel <= 10` (`demand.rs:275`).

## Appendix C. Cross-checked first-hand

`taskconnectionassistant.cpp` (full), `taskmanagebuildings.cpp:926-1423, 1727-2160,
2189-2259, 2441-2552`, `taskcreatebuilding.cpp:78-249, 317-360, 600-980, 1033-1086`,
`task.hpp:105-149`, `taskattackreserve.cpp:136-164`, `taskcreateunit.cpp:212-340`,
`production_manager.cpp:729-774, 830-901`, `access.cpp:912-934`, `cargo.cpp:105-138,
183-271`. Port: `ai/tasks/build.rs`, `…/build/{connection.rs, connection/route.rs, plan.rs,
demand.rs, assistants.rs, census.rs, lifecycle.rs}`, `…/create/create_building_work.rs`,
`…/create/create_building_plan.rs`, `ai/strategy/strategy_turn.rs`,
`ai/strategy/strategy_management.rs`, `ai/setup.rs`, `ai/task.rs`. Related:
`docs/ai/connected-sites-oracle.md`, `docs/analysis/complex-connectivity-power-gold-oracle.md`,
`docs/analysis/ai-port-status.md`. The oracles were not modified.
