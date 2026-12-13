# Mine build: the builder is displaced off the site, the building stays

Date: 2026-12-13. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust port,
`game-client/crates/`), QA (repro/frames).

Source of truth: **Klei Oracle** (`origins/max-cpp-port/src/*` — "file:line"), the
Interplay Oracle for cross-checks. The oracles were not modified.

## Summary

| Aspect | Rule (Klei, file:line) | Port (file:line) | What to change |
|---|---|---|---|
| A building is placed, the builder is moved off — never the reverse | Site start: `UnitInfo::StartBuilding` (`unitinfo.cpp:2751-2794`) → `DeployConstructionSiteUtilities` (`:3802-3827`) → `PrepareConstructionSite` (`:4122-4145`) + `UnitInfo_GetUnitsToDisplace`/`StepMoveUnit` (`:4085-4104`/`:4041-4082`). Completion: `SpawnNewUnit` (`unitinfo.cpp:3520-3592`) places the building on the **tape cell** (`:3529-3534`), the builder leaves (`units_manager.cpp:2916-2926`, `:3407-3418`), the building unfolds in place (`units_manager.cpp:4183-4252`) | The site is placed by `deploy_construction_site` (`production/construction_site.rs:113-176`); the completed building by `spawn_new_unit` (`production/manager_production.rs:316-589`); the exit by `issue_builder_exit` (`unit_order/orders_build.rs:350-384`). The historical inversion — the building spawned at the builder's `target_grid` instead of the tape — is fixed in HEAD; the building now spawns on the tape (`construction_utility_for_builder`, `construction_site.rs:75-96`) | The placement/exit chain is correct in HEAD. If "the mine shifts, not the constructor" is still seen, re-assert the invariant below against the live save; the unported `StepMoveUnit` displacement is a separate parity gap (hidden units only) |

## 1. Oracle rule — the original never moves a placed building

### 1.1 Site placement (build start)

`UnitInfo::StartBuilding`, mobile branch (`unitinfo.cpp:2776-2793`):

- `DeployConstructionSiteUtilities(unit_to_build)` (`unitinfo.cpp:2777` →
  `:3802-3827`) places the tape and the cones **on the site cell**
  (`move_to_grid_x/move_to_grid_y`, `:3820/3824`); the tape's parent is the builder
  (`:3826`). The builder's `grid`/`x`/`y` do not change.
- `PrepareConstructionSite(unit_to_build)` (`unitinfo.cpp:4122-4145`): the site tape is
  found at the builder's own cell (`Access_GetConstructionUtility(team, grid_x, grid_y)`,
  `:4124`), and `UnitInfo_GetUnitsToDisplace(position, unit_flags, &units)`
  (`unitinfo.cpp:4085-4104`) collects the units standing on the 2×2 footprint
  (`position.x..position.x+2`); each is then moved off the site by
  `StepMoveUnit(position)` (`unitinfo.cpp:4041-4082`) — a spiral search for the nearest
  cell passable for **that unit**, then `grid_x/grid_y = position`. The displaced unit is
  the one standing on the site (for a building it is the hidden types
  `COMMANDO`/`SUBMARNE`/`CLNTRANS`, `unitinfo.cpp:4095-4097`); the tape, the cones and the
  slab stay where they were placed.
- The `CONSTRCT` does not call `PrepareConstructionSite` directly from
  `StartBuilding`: it is first put into `ORDER_AWAIT_TAPE_POSITIONING`/`INIT`
  (`unitinfo.cpp:2784-2785`) and calls it from `PositionInTape`
  (`unitinfo.cpp:4414-4483`) once it has driven into the tape center
  (`:4444-4449`, `PrepareConstructionSite(GetConstructedUnitType())` at `:4449`).

### 1.2 Completion (the building is placed, the builder parks)

`UnitInfo::SpawnNewUnit`, mobile-builder branch (`unitinfo.cpp:3520-3592`):

- the building is placed on the **construction tape's** cell, not on the builder's
  movement goal: `Access_GetConstructionUtility(team, this->grid_x, this->grid_y)` →
  `utility_unit->grid_x/grid_y` (`unitinfo.cpp:3529-3534`);
- the building gets `ORDER_IDLE`/`ORDER_STATE_BUILDING_READY` and is **not drawn** while
  its builder is on the site (`:3543`);
- mutual parents are set (`:3540-3541`); the builder gets
  `ORDER_BUILD`/`ORDER_STATE_UNIT_READY` and keeps standing (`:3585-3586`).

### 1.3 Exit (the builder leaves, the building unfolds in place)

- `UnitsManager_ProcessOrderActivate` (`units_manager.cpp:2916-2926`): for `CONSTRCT` —
  `ORDER_STATE_BUILD_IN_PROGRESS` + `ORDER_AWAIT_TAPE_POSITIONING`/`DEINIT`, i.e. the
  **builder** drives off through the tape LEAVE;
- `UnitsManager_ActivateEngineer` (`units_manager.cpp:3407-3418`) then issues
  `ORDER_MOVE`/`ORDER_STATE_INIT` to the **builder**;
- `UnitsManager_BuildingReady` (`units_manager.cpp:4183-4252`) waits until the builder is
  outside the 2×2 bounds (`:4197-4199`), then `RestoreOrders(); scaler_adjust = 4;
  ScaleUnit(ORDER_STATE_EXPAND)` (`:4240-4244`) — the building **grows in place**; its
  `grid`/`x`/`y` are set once at deploy and never change again.

Net rule: the unit that moves is the **builder** (and, at site placement, the hidden
units already on the footprint). A placed mine never moves.

## 2. Port root — where the placement/exit lives and where it was inverted

- Site placement: `production/construction_site.rs::deploy_construction_site`
  (`:113-176`) ports `DeployConstructionSiteUtilities` + the slab half of
  `PrepareConstructionSite`, and `unit_order/build.rs::start_building` (`:32-66`) calls it
  on `ORDER_BUILD`/`INIT`.
- Building placement at completion: `production/manager_production.rs::spawn_new_unit`
  (`:316-589`). The mobile-builder branch computes the spawn cell from the tape
  (`construction_utility_for_builder`, `construction_site.rs:75-96`), spawns the
  building there (`manager_production.rs:391`), gives it `Idle`/`BuildingReady`
  (`:544-562`) and parks the builder in `Build`/`UnitReady` (`:571-578`).
- Exit: `unit_order/orders_build.rs::issue_builder_exit` (`:350-384`) + `builder_exit_cell`
  → `activation_exit_cell` (`:298-338`) order the **builder** out; `position_in_tape`
  (`unit_order/tape.rs:154-288`) drives the builder off; `building_ready`
  (`unit_order/orders_build.rs:499-599`) only scales the building in place.

**The inversion** ("the mine shifts, not the constructor") was the completion
placement: `spawn_new_unit` used to spawn the completed building on
`builder.target_grid` — the builder's movement goal, which can drift off the site —
while the builder stayed on the site; the building therefore appeared one cell off (the
owner's "the building moves instead of the constructor") and the stale tape was left
behind. This is the same defect recorded in `owner-bugs-2026-12-06.md` §3.4.2 and fixed
2026-12-07: the spawn now anchors on the tape cell via `construction_utility_for_builder`
(parent-first, cell fallback), and the exit/leave is assigned to the builder in every
path. **No code in HEAD moves the building's `grid`/`x`/`y` after spawn.**

The remaining, unrelated gap: `deploy_construction_site` drops
`UnitInfo_GetUnitsToDisplace` + `StepMoveUnit`, so hidden units (`COMMANDO`/`SUBMARNE`/
`CLNTRANS`) are not pushed off a new 2×2 site. That is a parity gap about **hidden units**,
never the builder or the mine, and cannot produce the "mine shifts" symptom.

## 3. What to change

1. If the symptom reproduces on HEAD, capture the live frame sequence and assert the
   invariant: the completed `MININGST` must spawn on the tape cell
   (`construction_utility_for_builder`, `construction_site.rs:75-96`), the builder must
   go `Build/UnitReady` → `Activate/InTransition` → tape `Deinit`→`Leave` →
   `Move/Init`, and the mine must grow via `AwaitScaling`/`Expand` at a constant `grid`
   (`building_ready`, `orders_build.rs:499-599`). The existing guards
   (`max_core/tests/production.rs`, `max_app/tests/build_lifecycle_interactive.rs`)
   already pin this; re-run them against the repro save.
2. If a drift is found, the single point to correct is the spawn cell in
   `spawn_new_unit` (`manager_production.rs:361-389`): it must keep reading the tape
   (`construction_utility_for_builder`), never `builder.target_grid`. No other line moves
   the building.
3. Port the missing `UnitInfo_GetUnitsToDisplace` + `StepMoveUnit` (hidden-unit
   displacement off a new 2×2 site) for bit-for-bit parity — `unitinfo.cpp:4085-4104`
   + `:4041-4082` → a new helper in `production/construction_site.rs` called from
   `deploy_construction_site`. This is a separate, lower-priority gap and is **not** the
   "mine shifts" defect.

## 4. Implementation (2026-12-13, Developer)

The save's state is post-defect: the completed `MININGST` stands at the builder's
`target_grid` `(70,64)` with no `LRGSLAB` under it, the `LRGTAPE` stays at `(69,65)`
and the constructor stands on the tape. The completion anchored on a tape that was not
the current site; HEAD already reads the tape instead of `target_grid`, and the
remaining hole was the **choice among tapes**.

* `production/construction_site.rs` — `construction_utility_for_builder` now prefers the
  tape that **covers the builder's cell** (the oracle's own
  `Access_GetConstructionUtility(team, grid_x, grid_y)`, `unitinfo.cpp:3529-3534`) and
  only falls back to the first parented tape when the builder has walked off the
  footprint. A stale tape of an earlier site can no longer decide the completion cell.
* `production/construction_site.rs` — ported `UnitInfo_GetUnitsToDisplace`
  (`unitinfo.cpp:4085-4104`) and `UnitInfo::StepMoveUnit` (`:4041-4082`): hidden units
  (`COMMANDO`/`SUBMARNE`/`CLNTRANS`) standing on a new building's footprint are moved
  off it by the square spiral, while the tape, cones and slab stay on the site. The
  builder keeps its cell.
* Regression tests (`max_core/tests/production.rs`):
  `completion_anchors_on_the_tape_when_the_builder_stands_at_its_target`,
  `completion_ignores_a_stale_tape_of_the_same_builder`,
  `hidden_unit_on_a_new_site_is_displaced_and_the_site_stays`.
* Gates: `cargo nextest run --profile ci` 3762/3762; `production` golden 30 frames,
  0 px; no CRC/digest pin changed; fmt and clippy green.
