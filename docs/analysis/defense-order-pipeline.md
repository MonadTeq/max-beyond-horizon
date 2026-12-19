# Defense order, builder assignment and the under-pipeline build — three AI defects

Date: 2026-12-19. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust
port, `game-client/crates/`), QA (repro/frames), Coordinator (escalations).

Sources of truth: **Klei Oracle** (`origins/max-cpp-port/src/*` — "file:line";
read only), the Interplay Oracle for cross-checks. The oracles were not modified.

Terminology (per `glossary.md` / `docs/ai/glossary.md`): "connector"/"pipeline" =
`CNCT_4W` (Klei) = `UnitType::Connector` (DSL); "mine" = `MININGST` (Klei) =
`UnitType::MiningStation` (DSL); "ecosphere" = `HABITAT` (Klei) =
`UnitType::EcoSphere` (DSL); "Score game (colonists)" = the `VICTORY_TYPE_SCORE`
mode (`task.cpp:354`). The port has **two** AI order sources: the built-in
`AiPlayer` (`max_core::ai`, `SlotDriver::Builtin` — the default) and the
behavior-tree driver (`max_drivers::bt`, `plugin.bt-tree`). Both are relevant to
problem 1; problems 2 and 3 live in `max_core` (tasks + production).

---

## Summary

| # | Symptom (owner) | Oracle root (file:line) | Port divergence | Fix essence |
|---|---|---|---|---|
| 1 | Defense placed "diagonally"/chaotically; should ring mines first, factories second, mines+ecosphere in Score | `TaskManageBuildings::FindDefenseSite` (`taskmanagebuildings.cpp:2675-2752`) with `MarkDefenseSites`/`ClearDefenseSites` (`:1501-1600`); `TaskDefenseAssistant::BeginTurn` (`taskdefenseassistant.cpp:42-54`) | `FindDefenseSite` not ported (`build.rs:44-47`), `DefenseAssistant` is a no-op stub (`assistants.rs:259-281`); the BT driver places turrets by the generic `E_build` (`scoring.rs:351-446`) | Port the fire-coverage site search (`MarkDefenseSites`/`ClearDefenseSites`) into both order sources; route turrets through it |
| 2 | Only 1 engineer builds; the 2nd repeatedly starts and cancels | One-shot builder search at `Init` (`taskobtainunits.cpp:234-288`, `if (init)`); single `builder` slot (`taskcreatebuilding.cpp:588-602`); `FindTaskForUnit` skips a committed unit (`task_manager.cpp:435`) | `obtain_units_end_turn` re-runs `find_unit` every `EndTurn` (documented deviation, `obtain_units.rs:124-133`) and re-steals a committed builder via `is_valid_candidate` (`:53-59`) | Restore one-shot search + `RequestUnits` (factory build); never re-steal a `CreateBuilding` whose `builder` slot is set |
| 3 | Building does not appear when built under a pipeline (connector) | A friendly connector does **not** block a stationary building (`access.cpp:151-156,216-224`) and is removed by `Access_DestroyUtilities(..., remove_connectors)` (`units_manager.cpp:3813-3817`) | `site_is_free`/`site_is_free_except` treat a connector as an obstacle (`site_geometry.rs:36-73,365-390`), so `spawn_new_unit` drops the build (`manager_production.rs:432-461`) | Exempt a friendly connector from the placement gates and remove it when the building spawns |

---

## 1. Defense priority and placement ("diagonal" turrets)

### 1.1 Oracle — the defense site is chosen for **fire coverage**, not by the generic site score

The owner's hint names `SelectSiteForTurret`/`EvaluateSite` in `aiplayer.cpp`; those
do not exist. The defense-specific site search is **`TaskManageBuildings::FindDefenseSite`**
(`taskmanagebuildings.cpp:2675-2752`), dispatched from `ChangeSite` for the four
stationary weapons (`taskmanagebuildings.cpp:2760-2768`):

```c
} else if (unit_type == GUNTURRT || unit_type == ANTIMSSL || unit_type == ARTYTRRT || unit_type == ANTIAIR) {
    is_site_found = FindDefenseSite(unit_type, task, site, 5, task->GetPriority());
}
```

`FindDefenseSite` builds an **access map** and a construction map and selects the cell
that is (a) adjacent to a building and (b) **least already covered** by the fire range
of the turrets that stand, so consecutive turrets spread into a uniform ring:

- `MarkDefenseSites` (`taskmanagebuildings.cpp:1501-1557`) stamps every building (and
  `RADAR`) with `access_map = value` (`5`; `6` for `RADAR`) on its `±2` ring — the
  "place defense **around** buildings" term.
- `ClearDefenseSites` (`taskmanagebuildings.cpp:1559-1600`) walks the `ZoneWalker` of
  every existing turret of the same type (and, for `GUNTURRT`/`ARTYTRRT`, also
  `ANTIMSSL`, `:2704-2706`) over `ATTRIB_RANGE` and **decrements** the access map inside
  it — the "uniform coverage" term: a cell already inside another turret's range scores
  lower, so the next turret lands on an uncovered arc.
- The selection loop (`:2708-2725`) picks the maximum `access_map` value among
  `construction_map < AREA_FREE` cells, ties broken by the distance to
  `AiPlayer_Teams[team].GetTargetLocation()`, gated by `IsSafeSite`.

The **trigger** that requests a turret at all is `TaskDefenseAssistant::BeginTurn`
(`taskdefenseassistant.cpp:42-54`), which calls `manager->FindDefenseSite(unit_type,
nullptr, site, 1, TASK_PRIORITY_BUILDING_DEFENSE)` and spawns a `TaskCreateBuilding`;
the reserve sizing that decides *how many and which* turrets is
`TaskDefenseReserve::EndTurn` → `DefenseManager::PlanDefenses`
(`taskdefensereserve.cpp:301-418`, `defense_manager.cpp:151-209`), whose `AddRule`
tables already list `GUNTURRT`/`ARTYTRRT`/`ANTIMSSL`/`ANTIAIR` (`taskdefensereserve.cpp:190,206-207,218`).

Net rule: **the oracle never places a turret by the ordinary building score. It places
it on the building's ring, and it actively avoids overlapping an existing turret's fire
range.**

### 1.2 Port — both order sources drop the coverage search

**Built-in AI.** `FindDefenseSite` is explicitly not ported (`ai/tasks/build.rs:44-47`:
"NOT ported … the defense-site search (`FindDefenseSite`); ordinary sites come from
`find_build_site`"), and the defense assistant is a no-op (`ai/tasks/build/assistants.rs:259-281`
— `defense_assistant_begin_turn` only evaluates `let _ = (unit_type,
TASK_PRIORITY_BUILDING_DEFENSE);`). `TaskManageBuildings::find_site_for_task`
(`ai/tasks/build/radar.rs:497-538`) dispatches only `Radar` → `find_site_for_radar`;
**every other type, including `GunTurret`/`Artillery`/`MissileLauncher`/`AntiAir`,
falls through to `find_build_site_for_task`** — the generic `EvaluateSite`/`IsSafeSite`
equivalent. The reserve half (`TaskDefenseReserve`, `defense_manager.rs`) is ported and
does request the turrets, but they are then placed like any economy building.

**BT driver.** `bt/tree/defense.rs:34-45` lists the countermeasure structures
(`GunTurret`/`Artillery`/`MissileLauncher`/`AntiAir`/`TrainingHall`/`Shipyard`) and
`defense_type_branch` (`:93-125`) raises them through `build_building_leaf` →
`construction.rs::build_building` (`:322-438`) → `best_build_site`
(`bt/heuristics/scoring.rs:351-446`). That site score is the **generic building value**

```rust
// value.rs:139-143 — E_build(c)
self.threat * features.threat          // -2
  + self.proximity * features.proximity // -4 (Chebyshev to the moving team hub)
  + self.connectivity * features.connectivity // +8 (ring-1 own-building share ×10)
```

with no fire-range term whatsoever.

### 1.3 Root cause and why it looks "diagonal"

Both order sources have **removed the coverage term** and replaced it with a
connectivity/proximity gradient:

- `connectivity(c)` is the share of the **Chebyshev ring-1** occupied by an own
  building (`scoring.rs:195-208`), i.e. it counts **diagonal** neighbours as
  "connected"; `proximity(c)` is the Chebyshev distance to the team hub, which is the
  centroid of all own units (`value.rs:36-37`) and **drifts** as a builder walks. The
  argmax over a cell-ordered ring walk, tie-broken by `(hub distance, x, y)`
  (`scoring.rs:436,445`), therefore chains successive corner cells — a diagonal/zigzag
  line around the base instead of a uniform ring.
- The built-in AI has the same defect for a different reason: it simply **has no**
  `FindDefenseSite`, so `find_build_site_for_task` reuses the ordinary site score, and
  `TaskDefenseAssistant` never fires, so the only turret demand comes from the reserve
  pool — without the coverage spread.

The owner's "mines first, then factories; Score game: mines + ecosphere" priority is
**not** present in the oracle either — `MarkDefenseSites` scores every building `5`
(`RADAR` `6`). It is a deliberate refinement to layer on top of the restored coverage
search (see 1.4.3).

### 1.4 What to fix

1. **Port `FindDefenseSite` into the built-in AI.** Add a defense branch to
   `find_site_for_task` (`ai/tasks/build/radar.rs:497-538`) that, for
   `GunTurret`/`Artillery`/`MissileLauncher`/`AntiAir`, builds the `MarkDefenseSites`
   building-ring value and the `ClearDefenseSites` range decrement over `ATTRIB_RANGE`
   and picks the max-value safe cell — mirroring `taskmanagebuildings.cpp:1501-1600,
   2675-2752`. Un-stub `defense_assistant_begin_turn` (`assistants.rs:259-281`) to match
   `TaskDefenseAssistant::BeginTurn` (`taskdefenseassistant.cpp:42-54`).

2. **Add a defense site score to the BT driver.** Route the turret
   `build_building_leaf` through an `E_defense(c)` = `MarkDefenseSites`-style
   building-ring value − `ClearDefenseSites`-style fire-range overlap, instead of
   `E_build` (`value.rs:139-143`). This restores the "ring the buildings, spread to
   cover" behavior and kills the diagonal chain.

3. **Add the priority ranking (deliberate deviation, to sign off).** Weight the
   `MarkDefenseSites` building value by building class — mine (and ecosphere in
   `VICTORY_TYPE_SCORE`) highest, factories second — since the oracle treats them
   equally. This is a deliberate divergence from the oracle and must be signed off as
   such (like the connected-site bonus in `create_building_site.rs`), not shipped as a
   silent "fix".

4. **Regression guards.** (a) a turret placed next to an existing turret must land on
   an arc **outside** its fire range (`ClearDefenseSites` decrement), not on the same
   ring cell; (b) two turrets around one mine must not share an anchor; (c) in
   `VICTORY_TYPE_SCORE` a mine/ecosphere ring outranks a factory ring. Re-run the six
   `phase5_ai_determinism` pins and the `ai-build`/`production` suites.

---

## 2. Engineers stealing orders (one builds, the other starts and cancels)

### 2.1 Oracle — a builder is assigned once and held in a single slot

The oracle's builder handover is one-shot and committed:

- `TaskCreateBuilding::RequestBuilder` (`taskcreatebuilding.cpp:111-128`) creates
  **one** `TaskObtainUnits(this, site)` for the builder type.
- `TaskObtainUnits::EndTurn` (`taskobtainunits.cpp:234-288`) searches for the builder
  **once**, guarded by `if (init) { … FindUnit … init = false; }` (`:239,277`). If none
  is free, `RequestUnits` (`:273,295-343`) orders a factory to **build** a new builder
  instead of re-searching.
- `TaskObtainUnits::FindUnit` (`:83-146`) picks the nearest suitable candidate;
  `IsValidCandidate` (`:49-81`) allows taking a unit from an existing task **only** when
  `task->IsUnitTransferable(unit)` (default `true`, `task.cpp:571-579`) **and**
  `task->ComparePriority(GetPriority()) > 0` — i.e. the recruiter outranks the holder
  (`task.cpp:444-458`).
- `TaskCreateBuilding::AddUnit` (`taskcreatebuilding.cpp:535-605`) is the **builder
  slot**: `if (!builder) { builder = unit; builder->AddTask(this); … } else { "Already
  have builder." }` (`:588-602`). A second builder of the right type is **not** assigned.
- `TaskManager::FindTaskForUnit` (`task_manager.cpp:430-601`) only offers a unit that
  has **no task** (`if (!unit->GetTask() && unit->hits > 0)`, `:435`); it routes a
  matching `TaskObtainUnits` request (`:544-559`) and otherwise the nearest usable task
  (`:576-594`). A committed builder is therefore never re-offered.

### 2.2 Port — the one-shot search became a per-turn re-assignment

The builder slot itself is ported faithfully: `create_building_add_unit`
(`ai/tasks/create/create_building_plan.rs:269-338`) sets the slot only when
`builder.is_none() && op_state < BUILDING` (`:329-337`), and `find_task_for_unit`
(`ai/task_manager/creation.rs:146-308`) skips a unit with a task (`:176`). The
divergence is the **re-search**:

- `obtain_units_end_turn` (`ai/tasks/create/obtain_units.rs:134-237`) documents the
  deviation at `:124-133`: "the search for a ready unit is repeated on every `EndTurn`
  until the request is satisfied … in C++ the search is performed once at `Init`."
  The loop `:160-197` therefore re-runs `find_unit` every turn while the request is
  unsatisfied.
- `find_unit` (`:65-122`) → `is_valid_candidate` (`:19-62`) preserves the C++ steal
  rule: a committed builder is stealable when its task is transferable **and**
  `task.compare_priority(request_priority) > 0` (`:53-59`).
- On a steal the port does `remove_unit_tasks` + `set_new_order(Await)` (`:182-187`),
  which **cancels the in-progress `ORDER_BUILD`/`TaskMove`** of the loser before
  `task_add_unit(parent, unit)` (`:190-191`).

The result: two `TaskCreateBuilding` plans of different priority that request the same
builder type keep re-evaluating every `EndTurn`; the higher-priority plan steals the
builder the lower-priority plan had already committed (its `builder` slot), cancelling
its build/move, and the loser re-requests next turn — the "one engineer builds, the
other starts and cancels and drives around" oscillation. In C++ the search runs once at
`Init`, so a plan that loses the race **requests a factory-built builder**
(`RequestUnits`, `taskobtainunits.cpp:295-343`) instead of re-stealing, and there is no
oscillation.

### 2.3 What to fix

1. **Restore the one-shot search.** Guard the builder search in `obtain_units_end_turn`
   with the `init` flag exactly as C++ does (`taskobtainunits.cpp:239` `if (init)`,
   `:277` `init = false`): search once, then fall back to `request_units` (a factory
   `TaskCreateUnit`) and the `TaskCreateUnit::AddUnit` handover. This removes the
   per-turn re-steal.

2. **Never re-steal a committed builder.** Make `CreateBuilding` non-transferable once
   its `builder` slot is set (`op_state < BUILDING`, `builder.is_some()`) — the
   structural twin of the oracle's `HasCommittedToSite`
   (`taskcreatebuilding.cpp:1458-1475`). Then `is_valid_candidate` (`obtain_units.rs:53-59`)
   returns `false` for it and `find_unit` skips it.

3. **Don't drain a request on an ignored handover.** When `find_task_for_unit`
   (`creation.rs:276-278`) offers a unit to a `TaskObtainUnits` whose parent already has
   a builder, the parent (`create_building_add_unit`, `:329-337`) silently drops the
   unit while the request is still drained (`create.rs:293-318`). The handover should
   report "already have a builder" so the request is not consumed and the unit is
   offered to the next request.

4. **Regression guards.** (a) two builders + two plans → each plan keeps its own
   builder and both build; (b) one builder + two plans of different priority → the
   higher-priority plan keeps it and the loser creates a `TaskCreateUnit` (no
   oscillation); (c) a `CreateBuilding` with a set `builder` is not re-assigned by a
   later `TaskObtainUnits` of equal priority. Re-run the `ai_build_chain` and
   `phase5_ai_determinism` suites.

---

## 3. Building under a pipeline (connector) — the building never appears

### 3.1 Oracle — a friendly connector is a build surface and is removed by the build

The oracle has two facts that together answer "what happens on a connector cell":

1. **Accessibility.** `Access_IsAccessible` does **not** let a friendly connector block
   a stationary building. The stationary-obstacle clause skips `CNCT_4W`
   (`access.cpp:151`: `if ((unit_flags & STATIONARY) && unit_type != CNCT_4W && …)`),
   and the connector case only blocks an **enemy** connector
   (`access.cpp:216-224`: `case CNCT_4W: if (unit_type == CNCT_4W) return 0; else if
   ((unit_flags & STATIONARY) && team != team && …) return 0;`). A friendly `CNCT_4W`
   under a friendly building is therefore passable.

2. **Removal.** When a builder lays a building (anything except `CNCT_4W`/`ROAD`/
   `BRIDGE`/`WTRPLTFM`), it destroys the connectors on its cell first —
   `UnitsManager_BuildNext` (`units_manager.cpp:3807-3824`):
   `remove_connectors = unit_type != CNCT_4W && …` then
   `Access_DestroyUtilities(grid, false, false, /*remove_connectors=*/true,
   /*remove_road=*/false)` (`:3813-3817`). The complex split is `UnitsManager_RemoveConnections`
   (`units_manager.cpp:1556`). Net: the building **replaces** the connector.

`UnitInfo::SpawnNewUnit` (mobile-builder branch, `unitinfo.cpp:3520-3541`) deploys the
finished building at the construction tape's cell (`:3529-3534`); it does not re-check
occupancy against a friendly connector, because the connector was already cleared or is
by definition passable.

### 3.2 Port — the placement gates treat the connector as an obstacle

`is_accessible` is ported faithfully (`access/passability.rs:142-151` and `:194-204`
mirror `access.cpp:151,216-224`), but the **placement gates in `production` do not use
it**:

- `site_is_free` (`production/site_geometry.rs:36-73`) and `site_is_free_except`
  (`:365-390`) reject any unit on the footprint that is not in `allowed` and is not an
  own water platform (`platform_is_build_surface`, `:25-33`). A friendly `Connector` is
  **not** in `allowed` and **not** a platform, so both return `false`.
- `spawn_new_unit` (`production/manager_production.rs:348-461`) runs this gate at the
  completion of a mobile build (`:432-461`): on violation it calls
  `destroy_utilities(self.state, cell, true, false, false, false)` (`:444` — note
  `remove_connectors=false`) and **cancels the build** (clears `build_list`, `AWAIT`,
  `:445-451`). The building never spawns.

So a building ordered on a cell already crossed by a connector is refused at the spawn
gate, its site decals are destroyed, and the builder is parked — "the building does not
appear". The oracle would place the building and remove the connector.

### 3.3 What to fix

1. **Exempt a friendly connector from the placement gates.** Add a
   `connector_is_build_surface(team, unit_type, other)` predicate mirroring
   `access.cpp:216-224` (own `Connector`, `unit_type` not `Connector`, not a foreign
   team) and let `site_is_free` (`site_geometry.rs:51-57`) and `site_is_free_except`
   (`:378-385`) accept it, exactly as `platform_is_build_surface` already accepts an own
   water platform.

2. **Remove the connector when the building spawns.** In `spawn_new_unit`
   (`manager_production.rs:463`), before `state.spawn_unit`, destroy a friendly
   connector on the footprint with `destroy_utilities(..., remove_connectors=true, ...)`
   (mirroring `UnitsManager_BuildNext`, `units_manager.cpp:3813-3817`) and let the
   spawned building re-run `update_connectors` (`game/spawn.rs:292-297`) so the complex
   merges. This is the "replace" half that the port's `remove_connectors=false` call
   (`:444`) currently omits.

3. **Keep the enemy-connector block.** A foreign connector must stay an obstacle (the
   `access.cpp:220-223` case); only an **own** connector is a build surface. The fix is
   the ownership check, not "ignore connectors".

4. **Regression guards.** (a) a friendly `Connector` on a 2×2 building footprint does
   not fail `site_is_free_except`/`spawn_new_unit`, the connector is destroyed and the
   building stands; (b) an **enemy** connector still blocks the same placement; (c) a
   connector built **after** the site (the "under a pipeline" owner scenario) is cleared
   at spawn, not refused. Re-run the `production`/`terrain-placement` suites and the six
   `phase5_ai_determinism` pins (the changed logic is the placement gate and the spawn
   tail).

---

## References

- Oracle: `taskmanagebuildings.cpp:1501-1557,1559-1600,2675-2752,2760-2768`;
  `taskdefenseassistant.cpp:42-54`; `taskdefensereserve.cpp:184-264,301-418`;
  `defense_manager.cpp:151-209`; `taskobtainunits.cpp:49-81,83-146,234-288,295-343`;
  `taskcreatebuilding.cpp:111-128,535-605,704-733,1458-1475`; `task_manager.cpp:430-601`;
  `task.cpp:444-458,571-579`; `access.cpp:151-156,216-224`; `units_manager.cpp:1556,
  2051,2354,3807-3824`; `unitinfo.cpp:3441-3541`.
- Port: `ai/tasks/build.rs:44-47`; `ai/tasks/build/assistants.rs:259-281`;
  `ai/tasks/build/radar.rs:497-538`; `ai/tasks/create/obtain_units.rs:19-62,65-122,
  124-133,134-237`; `ai/task_manager/creation.rs:146-308`;
  `ai/tasks/create/create_building_plan.rs:100-267,269-338`;
  `production/site_geometry.rs:25-33,36-73,365-390`; `production/manager_production.rs:348-461`;
  `access/passability.rs:142-151,194-204`; `access/helpers.rs:216-247`;
  `game/spawn.rs:51-300`; `bt/tree/defense.rs:34-45,93-125`;
  `bt/tree/construction.rs:322-438`; `bt/heuristics/scoring.rs:195-208,317-446`;
  `bt/blackboard/value.rs:106-117,138-143`.
- Prior analyses: `ai-port-status.md` (§Phase A.3/A.4),
  `ai-site-placement-root.md`, `site-placement-classification.md`,
  `constructor-site-root-cause.md`, `defense-conjuncture-strategy.md`.
