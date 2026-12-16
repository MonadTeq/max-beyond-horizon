# AI scouting and reconnaissance oracle (resource + enemy)

Author: Analyst (DeepSeek v4 Pro). Purpose: record, with line-precise Klei-oracle
(`origins/max-cpp-port`) citations, (1) how the AI **finds and explores resource
deposits** (the surveyor, the Auto-Survey pass, the gold/raw/fuel scan), and (2)
how the AI **reconnoitres the enemy** (scouts, radar/scan, the enemy-base search,
the fog-of-war reveal, the recon priority); then map each rule onto the Rust port
(`max_core/src/ai` builtin + `max_drivers/src/bt` driver) and state exactly what
is missing or wired differently.

## Canon

- Oracle (read-only): `origins/max-cpp-port/src/` — `survey.cpp`, `ai.cpp`,
  `aiplayer.cpp`, `taskautosurvey.cpp`, `tasksurvey.cpp`, `taskexplore.cpp`,
  `taskfindmines.cpp`, `taskabstractsearch.cpp`, `tasksearchdestination.cpp`,
  `taskradarassistant.cpp`, `taskmanagebuildings.cpp`, `taskattack.cpp`,
  `access.cpp`, `units_manager.cpp`, `transportermap.{hpp,cpp}`, `task.hpp`,
  `enums.hpp`.
- Port (builtin): `game-client/crates/max_core/src/ai/tasks/search/`
  (`auto_survey.rs`, `search_destination.rs`, `abstract_search.rs`,
  `dispatch.rs`), `ai/tasks/build/assistants.rs`,
  `ai/build_orders/strategic.rs`, `ai/tasks/combat/attack_lifecycle.rs`,
  `ai/tasks/combat/attack_targets.rs`, `ai/tasks/combat/attack_leadership.rs`,
  `pathfinding/costs.rs`.
- Port (driver, the live executor): `game-client/crates/max_drivers/src/bt/`
  (`driver.rs`, `tree/economy.rs`, `profile.rs`, `profile/strategy.rs`,
  `profile/tables.rs`).
- Related: [ai-port-status.md](ai-port-status.md) (phases A.3/A.4/A.6),
  [ai-production-threat-oracle.md](ai-production-threat-oracle.md),
  [bt-tree-difficulty-strategy-oracle.md](bt-tree-difficulty-strategy-oracle.md).

> **Naming note (read first).** The owner's working names `TaskRecon`, `FindEnemy`
> and `Ai_Search` have **no symbol** in the Klei oracle (or in the RE artifacts
> `origins/max-original-dasm`). The Klei port splits the same intent into four
> concrete mechanisms: map/enemy-base exploration — **`TaskExplore`** +
> `TaskSearchDestination`; fog reveal — **`Access_UpdateMapStatus`**/
> `Ai_SetInfoMapPoint`; scan upgrades — **`CheckReconnaissanceNeeds`**; radar —
> **`TaskRadarAssistant`**/`EvaluateNeedForRadar`; and per-attack spotting —
> **`TaskAttack::UpdateReconUnit`**. This document cites the Klei names; the
> mapping is stated once per section.

---

## 1. Resource scouting

### 1.1 Oracle — the survey action and the value scan

**`Survey_SurveyArea(unit, radius)`** (`survey.cpp:84-121`) is the actual
"survey" that happens when a surveyor (or mine layer / commando) moves: for every
non-air cell in the `radius` square around the unit it calls
`Ai_MarkMineMapPoint(Point(i, j), team)` (`survey.cpp:102`), spots an enemy mine
on sentry (`Access_GetEnemyMineOnSentry`, `:101-106`), and — for a `SURVEYOR`
only — sets `ResourceManager_CargoMap[...] |= team_units->hash_team_id`
(`survey.cpp:116`). That bit is the team's "we know this tile's deposit value"
flag: once set, the gold/raw/fuel amount of the cell is revealed to the team.
The trigger is `Access_UpdateMapStatus` (`access.cpp:762-768`), which calls
`Survey_SurveyArea(unit, 1)` for `SURVEYOR`/`MINELAYR`/`SEAMNLYR`/`COMMANDO`
when the unit's map status is refreshed on a move.

**`Survey_GetResourcesInArea(grid_x, grid_y, radius, resource_limit, …)`
(`survey.cpp:157-204`)** is the *counting* side: it sums the gold/raw/fuel of the
cells in the `radius` square that the team knows
(`value & hash_team_id`, `:181`) and that are not air, each capped at
`CARGO_MASK` (16, `:182-188`), then caps the three totals at `resource_limit`
(`:193-203`). It is the display/mine-placement estimator, not an AI decision;
it documents the "scan a cell for gold/raw/fuel" semantics the AI relies on.

### 1.2 Oracle — `TaskSurvey` (the team surveyor)

`TaskSurvey` (`tasksurvey.cpp:42-140`) is created in `AiPlayer::BeginTurn`'s
`need_init` block with `position = GetTeamClusterCoordinates(player_team)` — the
centroid of the team's stationary units (the base), falling back to mobile units
(`aiplayer.cpp:2234`, `:2318-2328`; `GetTeamClusterCoordinates` `:184-192`,
`GetUnitClusterCoordinates` `:162-181`). Every existing own `SURVEYOR` is handed
to the task (`aiplayer.cpp:2321-2326`). Its priority is
`TASK_PRIORITY_AUTO_SURVEY = 0x2200` (`task.hpp:161`).

- **`TaskSurvey::Execute`** (`tasksurvey.cpp:51-129`): scans the `grid ± 5`
  bounds (`:68-71`) for a cell the team **already surveyed that has materials**
  (`cargo & hash_team_id && cargo & 0x1F`, `:79`); accepts it only if the
  damage-potential map is `<= 0` there (`:83`) and
  `Access_IsAccessible(SURVEYOR, team, site, AccessModifier_EnemySameClassBlocks)`
  (`:84-85`), and only if a 3×3 neighbour is **unsurveyed and non-air**
  (`:86-99`). It then drives the surveyor **onto the surveyed deposit cell**
  (`best_site = site`, `:94`) with `TaskMove(…, CAUTION_LEVEL_AVOID_ALL_DAMAGE)`
  (`:107-110`). If nothing matches → `FindDestination(unit, 1)` (`:113`).
- **`IsVisited`** (`tasksurvey.cpp:131-134`): `CargoMap & hash_team_id` — the
  deposit value is already known.
- **`ObtainUnit`** (`tasksurvey.cpp:136-140`): `TaskObtainUnits` → `SURVEYOR`.

So the surveyor's job is **not** to wander the whole map; it finishes the
un-surveyed edge around deposits the team already knows, then spirals outward one
ring at a time.

### 1.3 Oracle — `TaskAutoSurvey` (the single-unit Auto mode)

`TaskAutoSurvey` (`taskautosurvey.cpp:35-257`) is the "Auto" button / automatic
survey of **one** surveyor. It is created by `Ai_EnableAutoSurvey(unit)`
(`ai.cpp:184-188`), which `UnitsManager_PerformAutoSurvey`
(`units_manager.cpp:2584-2604`) calls when a human/remote surveyor finishes a
move with the `auto_survey` flag on (the computer path simply clears the flag and
never auto-surveys — `units_manager.cpp:2589-2591`). The constructor centres the
search on the **nearest own `MININGST`** (`taskautosurvey.cpp:49-57`); priority
`TASK_PRIORITY_AUTO_SURVEY = 0x2200`.

`Execute` (`taskautosurvey.cpp:68-238`) builds a reachability map
`TransporterMap map(&*unit, 2, CAUTION_LEVEL_AVOID_ALL_DAMAGE)` (`:77`) and then:

- **`radius == 0` — the known-deposit pass** (`:172-231`): over the `grid ± 5`
  square look for a surveyed cell with materials (`cargo & hash_team_id &&
  cargo & 0x1F`, `:189`); if a 3×3 neighbour is unsurveyed and non-air
  (`:198-199`) and `map.Search(position)` (`:200`), drive onto the **deposit
  cell** (`:201-203`, `SetNewOrder(ORDER_MOVE, ORDER_STATE_INIT)` `:219`).
- **`radius > 0` — the outward spiral** (`:79-171`): walk the ring
  `direction`/`current_radius` around the mine; prefer an unsurveyed, reachable
  cell "away from" the approach direction (`direction2`, `:132-142`), nudge the
  destination one cell further from the mining station while reachable
  (`:151-161`); after a full ring either move (`location_found`), widen the ring
  (`continue_search`, `:108-114`) or **give up** — `auto_survey = false` +
  `RemoveTasks()` (`:115-122`).
- The C++ time budget `TickTimer_HaveTimeToThink() || loop_count < 20` (`:85`)
  may defer the search to the next frame.

The reachability gate `map.Search(site)` (`transportermap.cpp:40`) is a flood
fill with `AccessModifier_SameClassBlocks` (`= 0x02`, `enums.hpp:338`) plus the
chained transports — the "can the surveyor actually drive here" test that the
follow-up move path request must satisfy.

### 1.4 Oracle — the shared search (what `FindDestination` does)

`TaskAbstractSearch` (`taskabstractsearch.cpp`) is the base of
`TaskSurvey`/`TaskExplore`/`TaskFindMines`:

- `FindDestination(unit, radius)` (`:33-43`) retreats from danger first
  (`Task_RetreatFromDanger`), then spawns `TaskSearchDestination`.
- `EndTurn` (`:79-110`) reminds ready units of the finished move, hands a damaged
  unit (`hits <= base/2`, opponent ≥ `APPRENTICE`) to `TaskRepair`, and requests
  a unit (`ObtainUnit`) when the list is empty and `requestors == 0`.

`TaskSearchDestination` (`tasksearchdestination.cpp:37-429`) is the spiral cursor
walk: `Init` (`:64-84`) aims the spiral at `search_task->GetPoint()`;
`Search` (`:171-248`) steps the two cursors around Chebyshev rings and accepts a
cell only when it is not dangerous (`damage_potential_map < 1`, `:220`) and
`sub_3DFCF` (`:327-342`) — not `IsVisited` and
`Access_IsAccessible(…, AccessModifier_EnemySameClassBlocks)` (`:334-335`) — and
`TransporterMap map(&*unit, 1, …).Search(site)` (`:180-182`, `:222`);
`SearchTrySite` (`:250-325`) walks the accepted cell **away from the task point**
up to `radius` cells and moves the unit there (with a same-type unit-swap
optimisation `:286-318`). `IsVisited` is the subclass's own predicate.

### 1.5 Port status — resource scouting

**Implemented and wired (phase A.6 closed):**

| Oracle | Port (`max_core/src/ai`) |
|---|---|
| `Survey_SurveyArea` / `CargoMap` bit | `threat/map_status.rs`, `threat/visibility.rs` (the `hash_team_id` visibility bit) |
| `TaskSurvey` (Execute/IsVisited/ObtainUnit) | `tasks/search/abstract_search.rs` (`obtain_unit` `:87-90`), `tasks/search/search_destination.rs` (`survey_is_visited` `:122-132`) |
| `TaskAutoSurvey` (both passes + give-up) | `tasks/search/auto_survey.rs::auto_survey_execute` (`:107-236`), `auto_survey_spiral` (`:239-363`) |
| `TaskAbstractSearch::EndTurn` | `tasks/search/abstract_search.rs::abstract_search_end_turn` (`:15-75`) |
| `TaskSearchDestination` ring walk + `SearchTrySite` | `tasks/search/search_destination.rs::find_search_destination` (`:215-309`) |
| reachability flood fill | `pathfinding/costs.rs::ReachableMap` (`:92-137`) — replaces `TransporterMap::Search` |
| priorities | `tasks/search/dispatch.rs::SEARCH_PRIORITIES` (`:305-309`) = `FIND_MINES`, `AUTO_SURVEY`, `EXPLORE` |

**Documented deviations (accepted in phase A.6):**

1. **`TransporterMap` → `ReachableMap`.** `TransporterMap` (with chained
   transports) is not ported; `ReachableMap::new` (`costs.rs:100-131`) is a
   plain `AccessModifier_SameClassBlocks` flood fill. For `TaskAutoSurvey`/
   `TaskSurvey` (ground surveyor, no transport chain) the decision is
   equivalent — `auto_survey_can_reach` (`auto_survey.rs:34-51`) requires the
   same-flag reachability the follow-up move path uses, which fixed the
   `ORDER_MOVE/ORDER_STATE_INIT` loop (`QA-UAT-SAVE5-CLOSE-HANG`).
2. **Spiral cursors → ring walk.** `find_search_destination`
   (`search_destination.rs:241-273`) walks Chebyshev rings instead of the C++
   `spiral_cursors`; `TaskSurvey` additionally takes the ring cell **closest to
   the task point** (`:256-266`) to reproduce the C++ spiral's starting side
   (`QA-4AI-SURVEY-CORNER`). The candidate set and radius order match.
3. **No time budget.** `TickTimer_HaveTimeToThink` is not modeled; both searches
   run synchronously (noted in `auto_survey.rs:104-106` and the module docs).

### 1.6 What to change — resource scouting

| # | Gap | Oracle | Where |
|---|---|---|---|
| R1 | none blocking — `TaskSurvey`/`TaskAutoSurvey` are 1:1 modulo the accepted deviations | — | — |
| R2 | (optional, quality) `TransporterMap` chained transports are not modeled; a water-crossing surveyor search would differ | `transportermap.cpp` | `pathfinding/` |
| R3 | (optional, fidelity) the per-frame time budget is absent; long searches run in one tick | `TickTimer_HaveTimeToThink` `taskautosurvey.cpp:85`, `tasksearchdestination.cpp:231` | `tasks/search/` |

Items R2/R3 are recorded, **not** blockers; they are the same deliberate
deviations already pinned in [ai-port-status.md](ai-port-status.md) §A.6.

---

## 2. Enemy reconnaissance

### 2.1 Oracle — `TaskExplore` (the map / enemy-base exploration)

`TaskExplore` (`taskexplore.cpp:36-148`) is the Klei equivalent of the original
"recon" task. Created once per team at `need_init` with the same base-centroid
`position` as `TaskSurvey` (`aiplayer.cpp:2330-2332`); priority
`TASK_PRIORITY_EXPLORE = 0x1B00` (`task.hpp:150`).

- **Requested types** (`taskexplore.cpp:40-45`): `SCOUT` always; `AWAC` when
  buildable; `SUBMARNE` when buildable and opponent ≥ `AVERAGE`; `COMMANDO` when
  buildable and opponent ≥ `EXPERT`. (`FASTBOAT` is read in `ObtainUnit`
  `:135-137` but **never set** in the C++ constructor — the port sets it on
  purpose, documented deviation.)
- **`IsUnitUsable`** (`:50-79`): only a requested type; `SCOUT`/`FASTBOAT` up to
  three, the rest exactly one.
- **`Execute`** (`:85-100`): `FindDestination(unit, ATTRIB_SCAN)` — the spiral
  continues along the unit's own scan radius.
- **`IsVisited`** (`:108-122`): a surface filter (water-only for
  `FASTBOAT`/`SUBMARNE`, land-only for the rest) then
  `info_map[point] & INFO_MAP_EXPLORED` — the team has already seen the cell.
- **`OnUnitReleased`** (`:102-106`): when the type has nowhere to go, stop
  requesting it and free the unit.

The `info_map` (the fog-of-war memory the explore task consumes) is initialised
from the team's heat map at `need_init` (`aiplayer.cpp:2309-2316`:
`info_map[x][y] = INFO_MAP_EXPLORED` for every heat-map-complete cell).

### 2.2 Oracle — fog-of-war reveal and spotting

- **`Access_UpdateMapStatus`** (`access.cpp:762-872`) is the per-unit visibility
  pass: it runs `Survey_SurveyArea` for surveyor/mine-layer/commando (`:762-768`)
  and, for a `SELECTABLE` unit, scans the `ATTRIB_SCAN` square
  (`:789-825`), drawing/revealing units via `Access_DrawUnit`/`UnitInfo::Draw`.
- **`Access_OnCellRevealed`** (`access.cpp:542-574`) is called per revealed
  cell: `Ai_SetInfoMapPoint` (`:547`) sets `info_map |= INFO_MAP_EXPLORED`
  (`ai.cpp:122-126` → `aiplayer.cpp:3411-3415`), and every hidden unit on the
  cell is drawn and its target class accumulated (`:554-571`).
- **`Ai_UnitSpotted`** (`ai.cpp:347-353`) → `AiPlayer::UnitSpotted`
  (`aiplayer.cpp:3606-3646`): adds a `SpottedUnit` to `spotted_units`,
  invalidates the threat maps, and — for an enemy key facility (`MININGST`,
  `GREENHSE`, `SHIPYARD`, `LIGHTPLT`, `LANDPLT`, `AIRPLT`, `IsKeyFacility`
  `:326-329`) or a `CONSTRCT` when no key facility is known — immediately
  `DetermineAttack(…, TASK_PRIORITY_ATTACK_DEFAULT)` (`:3640-3643`). Enemy
  mines trigger `MineSpotted` → `TaskFindMines` (`:3627-3629`,
  `aiplayer.cpp:1078-1094`). `Ai_UnitHidden` (`aiplayer.cpp:3648-3658`) flips
  the entry back to invisible.

So "find the enemy base" is exactly: reveal cells → spot the enemy `MININGST` →
`spotted_units` → `DetermineAttack`/`DetermineTargetLocation`.

### 2.3 Oracle — the target location (enemy-base anchor)

**`DetermineTargetLocation`** (`aiplayer.cpp:298-324`) runs every `BeginTurn`
(`:2236`): with spotted units it sets `target_location` to the **last known
position of the nearest spotted `MININGST`** (preferring a mining station,
`:307-315`, `:318`); with none it defaults to the map centre (`:321-322`).
`GetTargetLocation` (`:2133`) feeds `TaskManageBuildings::FindDefenseSite`
(`taskmanagebuildings.cpp:2687-2713`) — the direction the defensive structures
face. Note: the **exploration** anchor is still the own base (`GetTeamCluster
Coordinates`), not `target_location`; the target location only orients the
defense placement.

### 2.4 Oracle — scan upgrades driven by the enemy's range

**`CheckReconnaissanceNeeds(build_orders, unit_type, mode)`**
(`aiplayer.cpp:1656-1684`): for every spotted armed enemy unit that the recon
type can attack (`Access_IsValidAttackTargetType`, `:1669`) and that is not "in
another league" (`:1670-1673`), it takes the enemy's `range + 1`
(`:1675`) and, when that exceeds the team's current `scan` for the recon type
(`:1680-1682`), adds a `ATTRIB_SCAN` build order. `GetMaxSpottedScan`
(`:1686-1698`) returns the highest spotted enemy scan of a type.
`ChooseStrategicBuildOrders` (`:1700-1738`) wires it: in the strategic (`mode`)
path — `SCANNER` for Missiles/CombinedArms, `AWAC` for Air, `FASTBOAT` for Sea
(`:1703-1717`); in the generic path — `SCANNER`/`AWAC`/`FASTBOAT`/`SCOUT`
(`:1720-1723`), plus `COMMANDO`/`SUBMARNE` scan when the corresponding spotted
enemy out-scans them (`:1725-1735`).

### 2.5 Oracle — radar

**`TaskRadarAssistant::BeginTurn`** (`taskradarassistant.cpp:38-50`): when
`Task_EstimateTurnsTillMissionEnd()` ≥ the RADAR's `ATTRIB_TURNS`, it calls
`FindSiteForRadar` and, if a site exists, spawns `TaskCreateBuilding(RADAR,
TASK_PRIORITY_BUILDING_RADAR)`.

**`EvaluateNeedForRadar`** (`taskmanagebuildings.cpp:1664-1725`) marks an
`AccessMap`: for every own armed building/unit whose attack range does **not**
already cover it (`IsSiteWithinRadarRange`, `:1674`, `:1696-1697`), it walks the
ring between `scan` and `range` (`ZoneWalker`, `:1675`, `:1698`) and increments
every non-valuable, non-air cell (`:1680-1683`, `:1703-1706`), then clears areas
near buildings and evaluates dangers (`:1714-1716`). **`FindSiteForRadar`**
(`:2627-2668`) picks the marked cell with the best
`(255 - access_map_value) << 16 + distance_to_building_site` score
(`:2644-2659`).

### 2.6 Oracle — attack-time spotting (recon units)

`TaskAttack` keeps the assault target spotted (`taskattack.cpp`):

- **`UpdateReconUnit`** (`:1157-1200`): recomputes the safe distances
  (`GetSafeDistances`); if the current `recon_unit`'s scan is already enough it
  returns (`:1166-1177`); otherwise it finds/requests a spotter by the target's
  surface — sea → `FASTBOAT`/`AWAC` (`:1181-1185`), land →
  `SCOUT`/`SCANNER`/`AWAC` (`:1187-1192`), air → `AWAC` (`:1194-1197`).
- **`FindReconUnit`/`RequestReconUnit`** (`:971-1060`), **`MoveReconUnit`**
  (`:1526`), **`PlanMoveForReconUnit`** (`:1655`),
  **`IsReconUnitAvailable`** (`:1915`).

### 2.7 Port status — enemy reconnaissance

**Builtin `max_core` (1:1, phases A.4/A.6 closed):**

| Oracle | Port |
|---|---|
| `TaskExplore` requests / `IsUnitUsable` / `Execute` / `IsVisited` | `tasks/search/abstract_search.rs::explore_init_obtain_requests` (`:128-154`), `explore_is_unit_usable` (`:160-198`), `release_search_unit` (`:220-236`); `search_destination.rs::explore_is_visited` (`:98-118`) |
| `TaskAbstractSearch::EndTurn` + `ObtainUnit` | `abstract_search.rs::abstract_search_end_turn` (`:15-75`), `obtain_unit` (`:79-117`) |
| `CheckReconnaissanceNeeds`/`GetMaxSpottedScan` | `build_orders/strategic.rs::check_reconnaissance_needs`, `get_max_spotted_scan` (`:8-90`) |
| `TaskAttack` recon units (`UpdateReconUnit`/`FindReconUnit`/`RequestReconUnit`) | `tasks/combat/attack_lifecycle.rs::attack_update_recon_unit` (`:199-247`), `attack_find_recon_unit` (`:249`), `attack_request_recon_unit` (`:332`); `attack_targets.rs::attack_is_recon_unit_usable/available` (`:267-301`) |
| fog reveal (`info_map`, `spotted_units`) | `threat/map_status.rs`, `threat/visibility.rs`, `threat/map_status.rs` |

**`TaskRadarAssistant` — simplified (`max_core/src/ai/tasks/build/assistants.rs:214-261`).**
The port builds one radar when the mission still has enough turns and the team
has **no** radar; the full `EvaluateNeedForRadar`/`FindSiteForRadar` (the
`AccessMap` P7 site marking and the best-site score) is **not** ported. The
deviation is recorded in `tasks/build.rs:46-47` and
[ai-port-status.md](ai-port-status.md) §A.3.

**Driver `max_drivers` (the live bt-tree layer) — data, not a 1:1 port:**

| Concept | Port |
|---|---|
| surveyor recon | `bt/tree/economy.rs::survey_resource` (`:525-618`) — lowest-id idle surveyor walks to the nearest **known** unmined resource; under `FogOfWar` with nothing known it marches toward the map centre (`explore = aggression.fog_survey`) |
| scout recon | `bt/tree/economy.rs::scout_resources` (`:628-692`) — idle scouts walk to the nearest **known** unmined resource, one per scout in Chebyshev order |
| `ScoutHorde` strategy | `bt/profile/strategy.rs:322` (`scout_screen: matches!(strategy, AiStrategy::ScoutHorde)`), `bt/profile/tables.rs:280-302` (`SCOUT_HORDE_WEIGHTS` = `SCOUT ×10`; `SCOUT_HORDE_UPGRADES` = `SCOUT` ATTACK/ARMOR/HITS/SPEED) |
| recon branches | `bt/driver.rs:378-395` (`SurveyorIdle → SurveyResource`; `ScoutsIdle → ScoutResources` when `scout_screen`) |
| fog search | `bt/profile.rs:105-112` (`fog_search` — the army sweeps map waypoints when nothing is visible, except `Defensive`), wired into `AdvanceOnEnemy` (`bt/driver.rs:202-222`) |

### 2.8 What to change — enemy reconnaissance

| # | Gap | Oracle to port | Where |
|---|---|---|---|
| E1 | **Radar is "build one if absent", not need/site-based.** `EvaluateNeedForRadar` (the out-of-range armed-unit scan-ring marking) and `FindSiteForRadar` (the `(255 − mark) << 16 + distance` best site) are missing | `taskmanagebuildings.cpp:1664-1725`, `:2627-2668` | `max_core/src/ai/tasks/build/assistants.rs` (`radar_assistant_begin_turn`) + the `AccessMap` P7 marking |
| E2 | **The driver's recon only walks to cells it already knows.** Under `FogOfWar` with no known deposit the surveyor marches to the map centre and the scouts do nothing (`scout_resources` returns `Failure` on empty resources); the oracle's `TaskExplore` explores outward via `info_map` even from a blank map | `taskexplore.cpp:85-122`, `tasksearchdestination.cpp` | `max_drivers/src/bt/tree/economy.rs` (`survey_resource`, `scout_resources`) |
| E3 | **No reactive scan-upgrade channel in the driver.** `SCOUT_HORDE_UPGRADES` has no `ATTRIB_SCAN` (`tables.rs:285-302`); the oracle's `CheckReconnaissanceNeeds` adds `SCOUT/SCAN` when a spotted enemy out-ranges the scout's scan (`aiplayer.cpp:1720-1723`). Same for `AWAC`/`FASTBOAT`/`SCANNER` in the other profiles | `aiplayer.cpp:1656-1684`, `:1700-1738` | `max_drivers/src/bt/profile/tables.rs` + a range-vs-scan condition in the tree |
| E4 | (informational) `fog_search` waypoint sweep is a driver-only mechanism with no oracle equivalent | — | documented, not a defect |

Items E2/E3 are driver-layer data gaps (the same class as the production gaps in
[ai-production-threat-oracle.md](ai-production-threat-oracle.md) §1.2); E1 is a
`max_core` port gap with a defined oracle.

---

## 3. Summary table

| Area | Oracle (`file:line`) | Port status | What to change |
|---|---|---|---|
| survey action + deposit scan | `survey.cpp:84-121`, `:157-204`; `access.cpp:762-768` | ported (`threat/map_status.rs`, `visibility.rs`) | — |
| `TaskSurvey` (team surveyor) | `tasksurvey.cpp:42-140`; created `aiplayer.cpp:2318-2328` | ported (`tasks/search/`) | — (accepted deviations R2/R3) |
| `TaskAutoSurvey` | `taskautosurvey.cpp:35-257`; `ai.cpp:184-188`, `units_manager.cpp:2584-2604` | ported (`auto_survey.rs`) | — (accepted deviations R2/R3) |
| shared search (`TaskAbstractSearch`/`TaskSearchDestination`) | `taskabstractsearch.cpp:33-133`, `tasksearchdestination.cpp:37-429` | ported (`abstract_search.rs`, `search_destination.rs`) | — (ring walk vs spiral cursors) |
| reachability | `transportermap.cpp:40` (`Search`), `enums.hpp:337-338` | `pathfinding/costs.rs::ReachableMap` (`:92-137`) | — (transport chains not modeled, R2) |
| `TaskExplore` (enemy/map recon) | `taskexplore.cpp:36-148` | ported (`abstract_search.rs`, `search_destination.rs`) | — |
| fog reveal + spotting | `access.cpp:542-574,762-872`; `ai.cpp:122-126,347-353`; `aiplayer.cpp:3411-3415,3606-3658` | ported (`threat/map_status.rs`, `visibility.rs`) | — |
| target location (enemy base) | `aiplayer.cpp:298-324,2133` | ported (`GetTargetLocation` → `FindDefenseSite`) | — |
| scan upgrades by enemy range | `aiplayer.cpp:1656-1684,1700-1738` | `max_core` ported (`build_orders/strategic.rs`); driver missing | E3 |
| radar | `taskradarassistant.cpp:38-50`, `taskmanagebuildings.cpp:1664-1725,2627-2668` | `max_core` simplified (`assistants.rs:214-261`) | E1 |
| attack recon units | `taskattack.cpp:971-1060,1157-1200,1526,1655,1915` | ported (`attack_lifecycle.rs`, `attack_targets.rs`, `attack_leadership.rs`) | — |
| driver surveyor/scout recon | — (driver data) | `bt/tree/economy.rs:525-692`, `bt/driver.rs:378-395` | E2 |
| `ScoutHorde` recon | `aiplayer.cpp:1149-1151` (clan), `:3851-3867` (score) | `bt/profile/strategy.rs:322`, `tables.rs:280-302` | E3 |

---

## 4. Implementation status (2026-12-16)

- **R1 — verified, nothing to port.** The builtin survey path is 1:1 modulo the
  accepted R2/R3 deviations; the driver resource-search improvements below are
  deliberate driver data.
- **E1 — closed.** `EvaluateNeedForRadar` / `FindSiteForRadar` are ported in
  `max_core/src/ai/tasks/build/radar.rs`: the armed-building scan-ring marking,
  the `ClearAreasNearBuildings`/`EvaluateDangers`/`UpdateAccessMap` passes and
  the `(255 − mark) << 16 + approximate distance` site score.
  `radar_assistant_begin_turn` spawns the RADAR `TaskCreateBuilding` directly
  (`taskradarassistant.cpp:45`), and `CreateBuilding`/`ChangeSite` use the radar
  site search for `RADAR` (`taskmanagebuildings.cpp:2397-2398,2760-2762`).
- **E2 — closed.** `AiBlackboard` keeps the scan-square memory (`info_map`) and
  the survey-capable units' 3×3 memory (`Survey_SurveyArea`). Under `FogOfWar`
  the surveyor finishes the unsurveyed 3×3 edge of a known deposit and then
  explores the nearest unscouted ring around the hub (`TaskSurvey::Execute` →
  `FindDestination`); the scout explores the same frontier when the resource
  list is empty (`TaskExplore` → `TaskSearchDestination`) instead of returning
  `Failure`.
- **E3 — closed.** `pick_upgrade` appends the `CheckReconnaissanceNeeds` scan
  orders of the generic path (`SCANNER`/`AWAC`/`FASTBOAT`/`SCOUT` when a spotted
  armed enemy is not in another league and its range + 1 exceeds the team's
  current scan, plus the `COMMANDO`/`SUBMARNE` spy-scan counters).
- **R2/R3 remain accepted deviations** (`TransporterMap` transport chains and
  the per-frame time budget).
- **CRC triage.** The five phase-5 pins `strategy`, `production`, `combat`,
  `research` and `recon` moved only their `state_digest` (the AI task list):
  they have no armed stationary building, so the old simplification's RADAR
  plan disappears under the oracle need rule; `state_checksum` and
  `replay_digest_crc` are unchanged. `factory` is an unchanged control (mission
  time below the RADAR `ATTRIB_TURNS`). `SAVE1.CAM` moves `state_digest`
  `0xF576` → `0x5670` and snapshot 789965 → 790035 bytes: GREEN already owns
  three RADARs (so the old "no radar at all" guard skipped), while the need
  marking finds armed buildings outside their coverage and adds one RADAR
  `TaskCreateBuilding` with its child requests; the packet-45 checksum and
  replay digest stay.
- **Tests:** `phase5_ai_recon` (radar plan for an uncovered armed building, no
  plan without one, no plan when a standing radar covers it),
  `max_drivers::bt_scouting` (surveyor/scout frontier exploration, unsurveyed
  deposit edge, fully surveyed deposit, reactive scan upgrade).
- **QA re-baseline.** The built-in AI no longer spends its opening on an
  unconditional RADAR: `research.qa` fields six Missile Crawlers from the landing
  (the 12-turn build ended at turn 8) and re-shoots `research-done.png`,
  `save-load.qa`'s post-turn roster floor is 28 (the load itself loses nothing),
  and `sp-tb-turn4.png` is re-shot. The triage is in
  `qa/plans/golden-triage.md` 2026-12-16; the other QA scenarios and golden sets
  are unchanged.
