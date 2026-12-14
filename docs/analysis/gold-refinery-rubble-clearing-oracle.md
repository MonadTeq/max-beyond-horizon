# Gold refinery placement and bulldozer large-rubble clearing — oracle

Date: 2026-12-14. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust port,
`game-client/crates/`), QA (repro/frames), Coordinator (escalations).

Source of truth (project priority order): **Interplay Oracle** (the original game data,
`origins/max-original/*`, disassembly `origins/max-original-dasm/*`), then **Klei Oracle**
(`origins/max-cpp-port/src/*` — "file:line"). The oracles were read only and not modified.

Two owner-reported defects are analyzed against the oracle: (1) the gold processing plant
(`GoldRefinery`, `COMMTWR`) — a suspected placement inversion of the same class as the recent
mine bug; (2) the bulldozer clearing of **large** rubble — the fence/zone marker and the
clearing animation. The repro-save `save4.dta` is analyzed by the Developer; this document
fixes the oracle rules and the exact port locations to check and change.

---

## 1. Gold processing plant — placement anchor

### Summary

| Aspect | Oracle rule (Klei, file:line) | Port (file:line) | What to change |
|---|---|---|---|
| The completed building is placed on the **tape cell**, never on the builder's movement goal | `SpawnNewUnit` mobile-builder branch (`unitinfo.cpp:3520-3592`): `position = this->grid_x/grid_y` (`:3522-3523`), `utility_unit = Access_GetConstructionUtility(team, position_x, position_y)` (`:3529`), the building is deployed at `utility_unit->grid_x/grid_y` (`:3533-3534`) | `spawn_new_unit` (`production/manager_production.rs:349-389`): `cell = construction_utility_for_builder(state, team, id, builder.grid)` (`:361`) → `spawn_unit(unit_type, team, cell, 0)` (`:391`) | Correct in HEAD (the mine fix is generic). No gold-specific inversion remains in the spawn path; assert the invariant against `save4.dta` |
| The site decals are placed at the builder's `move_to_grid` | `DeployConstructionSiteUtilities` (`unitinfo.cpp:3802-3827`): cones/tape at `move_to_grid_x/move_to_grid_y` (`:3820/3824`), tape parent = builder (`:3826`) | `start_building` (`unit_order/build.rs:46-47`) passes `unit.target_grid` to `deploy_construction_site` (`construction_site.rs:269-341`, tape at `:303`) | `target_grid` is the port's `move_to_grid`; correct, but the site anchor is the builder's movement goal — verify it did not drift before `StartBuilding` (see §1.2) |
| `COMMTWR` is a 2×2 `BUILDING`, flag-identical to the mine, born `ORDER_POWER_ON` | flags `0x0160_4210` (`SC_UNITS`); deploy switch `units_manager.cpp:2403-2410` | `spawn_unit` (`game/spawn.rs:175-180`, `:205-212`) | already mirrored; `PowerOn` prior-order must survive the `Idle/BuildingReady` wrap (`set_new_order_int`) |

### 1.1 Oracle rule — the anchor is the tape, the builder never decides the cell

The gold refinery is a 2×2 `BUILDING` whose `SC_UNITS` flags (`0x0160_4210`) are **identical to
the mine** (`MININGST`), so its placement is the same chain as the mine — there is no separate
gold-plant path in the oracle:

1. **Site deploy** — `UnitInfo::StartBuilding` (`unitinfo.cpp:2751-2794`), mobile branch
   (`:2776-2793`), calls `DeployConstructionSiteUtilities(unit_to_build)` (`:2777`), which for a
   `BUILDING` selects `LRGTAPE`/`LRGCONES` (`:3807-3810`) and places the cones and the tape on the
   builder's **`move_to_grid_x/move_to_grid_y`** (`:3820`/`:3824`), the tape parented to the
   builder (`:3826`). The `CONSTRCT` then enters `ORDER_AWAIT_TAPE_POSITIONING`/`INIT`
   (`:2784-2785`) and drives into the tape center via `PositionInTape` (`unitinfo.cpp:4414-4483`).
2. **Completion** — `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3520-3592`), the non-stationary
   branch, takes the builder's **own cell** (`position_x = this->grid_x; position_y = this->grid_y`,
   `:3522-3523`), resolves the tape through `Access_GetConstructionUtility(team, position_x,
   position_y)` (`:3529`) and deploys the finished building at **`utility_unit->grid_x/grid_y`**
   (`:3533-3534`) — the tape's anchor cell. The builder's movement goal (`move_to_grid`) is **not
   consulted**; it can drift (a re-tasked builder, a multi-site path) without moving the building.
3. **The lookup is footprint-aware** — `Access_GetConstructionUtility` (`access.cpp:1773-1791`)
   searches only the exact cell passed to it, but the tape is a 2×2 `BUILDING` registered in all
   four cells of `Hash_MapHash`; `utility_unit->grid_x/grid_y` is its top-left anchor. So the
   building lands on the tape anchor whenever the builder's cell is anywhere inside the footprint.
4. **`COMMTWR` specifics (not placement)** — `UnitsManager_DeployUnit` puts a new `COMMTWR`
   (like `HABITAT`/`MININGST`) into `ORDER_POWER_ON`/`INIT` with `prior = ORDER_POWER_ON`/`INIT`
   (`units_manager.cpp:2403-2410`); `SpawnNewUnit` then wraps it with
   `SetNewOrderInt(ORDER_IDLE, ORDER_STATE_BUILDING_READY)` (`unitinfo.cpp:3543`), preserving the
   prior so `RestoreOrders` (`unitinfo.cpp:3783-3784`, the `COMMTWR/MININGST/HABITAT` exception)
   returns the refinery to `ORDER_POWER_ON` after the unfold.

Net rule: the unit that moves is the **builder**; the placed gold refinery never moves. Its cell is
set once — the tape anchor — and `SpawnNewUnit` is the only place that sets it.

### 1.2 Port root — where the inversion lives and where it was fixed

The completion path is shared by every mobile-built building, so the gold refinery already benefits
from the 2026-12-13 mine fix (see `mine-build-displacement-oracle.md`):

- `spawn_new_unit` (`production/manager_production.rs:316-589`) computes the spawn cell **only**
  from the tape — `construction_utility_for_builder(state, team, id, builder.grid)`
  (`:361`), which mirrors `Access_GetConstructionUtility`: it prefers the parented tape that
  **covers the builder's cell** (`construction_site.rs:111-113`), then the first parented tape,
  then a cell lookup (`:117-119`). The building is spawned there (`manager_production.rs:391`) and
  no other line in HEAD moves a placed building's `grid`/`x`/`y`.
- The site side is also anchored: `start_building` (`unit_order/build.rs:46-47`) places the site at
  `unit.target_grid` (the port's `move_to_grid`), and `ctx.build_order` (`ai/tasks/ctx.rs:176`) sets
  `target_grid = site` together with `OrderData::move_to = site` (`:182`).

**Where a gold-plant inversion could still originate** (to assert against `save4.dta`):

1. **Stale-tape fallback.** `construction_utility_for_builder` falls back to the *first parented
   tape* when no parented tape covers the builder's cell. If a builder carries a stale tape of a
   previous site (an interrupted exit, a completion whose `BuildingReady` never ran) and the current
   site's tape does not cover its cell, the building anchors on the stale tape — the same
   "stale `LRGTAPE`" class the mine fix addressed. The `covering` preference is the oracle's own
   `Access_GetConstructionUtility`; the fallback is a port convenience and is the only remaining
   non-cell anchor.
2. **Site anchor drift.** The site is laid at `target_grid` (the movement goal). If `target_grid`
   was rewritten between `deploy_construction_site` and completion (re-task, a path build), the tape
   stays at the original cell while the builder stands elsewhere; `covering` then misses and the
   `parented` fallback decides. Confirm in the save that `target_grid`, the tape cell and the
   builder's cell are the same at completion, as the oracle's `PositionInTape` guarantees.
3. **`COMMTWR` power-on (not placement, but visible in the save).** The refinery is born
   `PowerOn` (`game/spawn.rs:175-180`) and the `Idle/BuildingReady` wrap preserves `prior` via
   `set_new_order_int` (`manager_production.rs:556-560`); if the save shows the completed refinery
   in a non-`PowerOn` order, that is a prior-order regression, not a cell shift.

### 1.3 What to change

1. If the symptom reproduces on HEAD, capture the live sequence and assert: the completed
   `GoldRefinery` spawns on the tape anchor (`construction_utility_for_builder`,
   `construction_site.rs:83-120`), the builder goes `Build/UnitReady` → `Activate` → tape
   `Deinit`/`Leave` → `Move/Init`, and the refinery grows in place (`building_ready`,
   `orders_build.rs:499-599`) at a constant `grid`. Re-run the existing
   `completion_anchors_on_the_tape_*` guards against the repro save.
2. If a drift is found, the single point to correct is the spawn cell in `spawn_new_unit`
   (`manager_production.rs:361-389`): it must keep reading the tape (`construction_utility_for_builder`),
   never `builder.target_grid`. If the drift is a **stale tape**, tighten the `parented` fallback so
   it only accepts a tape that still covers the builder's cell (drop the first-parented convenience),
   matching `Access_GetConstructionUtility` exactly.
3. Do **not** add a gold-specific spawn path — the oracle has none. If the save shows the refinery in
   the wrong `order` (not `PowerOn`) rather than the wrong cell, that is a separate prior-order bug.

---

## 2. Bulldozer clearing large rubble — fence, center drive, animation

### Summary

| Aspect | Oracle rule (Klei, file:line) | Port (file:line) | What to change |
|---|---|---|---|
| The bulldozer drives onto the **center** of the rubble like a constructor | `TaskRemoveRubble::Execute` (`taskremoverubble.cpp:89-146`): exact-cell arrival `unit_.grid_x == target->grid_x && unit_.grid_y == target->grid_y` (`:102`), then `SetParent` + `build_time` (`:104-106`) + `ORDER_CLEAR`/`INIT` (`:108`); large rubble → `AWAIT_TAPE_POSITIONING`/`INIT` and `PositionInTape` (`units_manager.cpp:4120-4122`, `unitinfo.cpp:4414-4483`) | AI `remove_rubble_end_turn` (`ai/tasks/misc/clearance.rs:78-96`) triggers within `distance_squared <= 1`, not the exact cell; `process_order_clear` (`unit_order/orders_cargo.rs:113-120`) issues `AwaitTapePositioning` for a quad parent but the tape is never deployed, so `tape_enter_direction` returns `(0,0)` (`tape.rs:73-90`) | port `UnitsManager_StartClearing` (deploys the tape the positioning drives into); make the AI arrival check the exact cell |
| The clearing area is **fenced off** (cones + tape zone marker) | `UnitsManager_StartClearing` (`units_manager.cpp:4094-4129`): deploys `LRGCONES`/`SMLCONES` (fence) and `LRGTAPE`/`SMLTAPE` (zone, parented to the bulldozer) on the rubble cell (`:4111-4114`) | `process_order_clear` has a `TODO` and deploys **nothing** (`orders_cargo.rs:106-108`) | implement `StartClearing`: cones + tape at the rubble cell, tape parented to the bulldozer |
| Clearing animation (pose switch + glide) | `StartClearing`: `DrawSpriteFrame(image_index + 8)` (`:4124`); `SpawnNewUnit` BULLDOZR: `DrawSpriteFrame(image_index - 8)` (`unitinfo.cpp:3469`); `PositionInTape` 4×8 px glide (`:4473-4481`) | `finish_bulldozer_clearing` does `image_index - 8` (`manager_production.rs:299`) but the render derives the frame from orders (`render/frames.rs:573-578`) and has no `BULLDOZR`+`Clear` pose | add the `+8` clearing pose at start and the drive-off glide; keep the render derivation consistent with the simulation |

### 2.1 Oracle rule — clearing is a constructor-style drive onto the rubble, then a fenced "site"

The bulldozer clears rubble with the **same tape-positioning machinery a constructor uses**, not
with a bare destroy-on-arrival:

1. **Arrival (center).** `TaskRemoveRubble::Execute` (`taskremoverubble.cpp:89-146`) re-resolves the
   target each turn (`target = Access_GetRemovableRubble(...)`, `:94`) and moves the bulldozer to the
   rubble's cell (`TaskMove` to `Point(target->grid_x, target->grid_y)`, `:118-120`). It starts the
   order only when the bulldozer stands **exactly on** that cell (`:102`); then
   `unit.SetParent(&*target)` (`:104`), `build_time = (target->flags & BUILDING) ? 4 : 1` (`:106`)
   and `SetNewOrder(ORDER_CLEAR, ORDER_STATE_INIT)` (`:108`). The player path
   (`UnitsManager_Popup_OnClick_StopRemove`, `units_manager.cpp:1082-1121`) stages the same pair —
   parent, `build_time` 4/1 — before `ORDER_CLEAR`/`INIT` (`:1098-1109`).
2. **Fence / zone marker.** `UnitsManager_ProcessOrderClear` (`units_manager.cpp:3021-3027`) →
   `UnitsManager_StartClearing` (`:4094-4129`) chooses `LRGCONES`/`LRGTAPE` for a `BUILDING` parent
   (large rubble) or `SMLCONES`/`SMLTAPE` otherwise (`:4102-4109`), deploys the **cones** (the
   fence) and the **tape** (the zone marker) on the rubble's cell (`:4111-4112`), parents the tape
   to the bulldozer (`:4114`), clears the group list (`:4116`), sets `ORDER_STATE_IN_PROGRESS`
   (`:4118`) and, for the large tape, issues `ORDER_AWAIT_TAPE_POSITIONING`/`INIT` (`:4120-4122`) —
   exactly the constructor's drive-in.
3. **Center drive.** `UnitInfo::PositionInTape` (`unitinfo.cpp:4414-4483`) drives the bulldozer into
   the tape center in four 8 px `OffsetDrawZones` steps (`:4473-4481`); the `BULLDOZR` takes the
   generic `else` branch (`:4453-4470`) and re-derives its cell from the pixel
   (`grid_x = x / GFX_MAP_TILE_SIZE`, `:4458-4459`), snapping onto the center of the 2×2 rubble.
4. **Clearing animation.** `StartClearing` switches to the working pose `DrawSpriteFrame(image_index +
   8)` (`:4124`); the `build_time` counts down in `GameManager_SpawnNewUnits`
   (`game_manager.cpp:8076-8094`); on completion `UnitInfo::SpawnNewUnit` (BULLDOZR branch,
   `unitinfo.cpp:3441-3487`) demolishes `SMLRUBLE`/`LRGRUBLE` over the 1×1 (or, for `LRGRUBLE`,
   `+1` on both axes, `:3446-3447`) area (`:3449-3464`), takes the rubble `storage` and clamps
   (`:3467`), returns to the idle pose `DrawSpriteFrame(image_index - 8)` (`:3469`), goes
   `ORDER_AWAIT` (`:3471-3472`) and, for a `BUILDING` parent, issues
   `ORDER_AWAIT_TAPE_POSITIONING`/`DEINIT` (`:3475-3480`) — the constructor-style drive-off.
5. **No particle emitter.** The original has no particle effect for clearing: the "animation" is
   frame-based (the `±8` pose switch and the `PositionInTape` glide), and the "rubble displacement"
   is the rubble unit being destroyed with its `storage` moved into the bulldozer.

### 2.2 Port root — `UnitsManager_StartClearing` is not ported

- `process_order_clear` (`unit_order/orders_cargo.rs:103-122`) carries an explicit `TODO`
  (`:106-108`): it does **not** deploy the cones/tape, does **not** `ClearUnitList`, does **not** set
  the `+8` pose. It only sets `state = InProgress` and, for a quad parent,
  `AwaitTapePositioning`/`TapePositioningInit` (`:113-120`). Because the tape never exists,
  `tape_enter_direction` (`unit_order/tape.rs:73-90`) returns `(0, 0)` and the enter angle falls back
  to `unit.target_grid` (`:30-33`) — the "drive onto the center like a constructor" is therefore
  degraded to a plain move with no fence, no marker and no glide.
- `finish_bulldozer_clearing` (`production/manager_production.rs:248-310`) destroys the rubble and
  takes its storage (`:272-290`), clamps (`:297`), does `image_index - 8` (`:299`) and returns to
  `Await` (`:300-306`). Its own comment (`:246-247`) records that the `AWAIT_TAPE_POSITIONING`/`DEINIT`
  drive-off is skipped "because the port has no clearing tape". The `image_index - 8` is invisible in
  the port because the render derives the body frame from orders/state, not the stored `image_index`
  (`render/frames.rs:650-738`), and `unit_frame_index_for_angle` (`:573-578`) special-cases only
  `Engineer`/`Constructor` in `ORDER_BUILD`/`BUILD_IN_PROGRESS` — there is no `BULLDOZR`+`Clear` pose.
- The order **staging** is already correct on both entry points: the player's `RemoveRubble`
  (`max_app/src/menus_unit.rs:648-686`, via `removable_rubble` `unitmenu/orders.rs:11-49`) and the
  AI's `remove_rubble_end_turn` (`ai/tasks/misc/clearance.rs:78-96`) set the parent + `build_time`
  4/1 + `ORDER_CLEAR`/`INIT`. The only divergence in the AI is the arrival gate:
  `distance_squared(clearer, target) <= 1` (`clearance.rs:78`) instead of the exact-cell check
  (`taskremoverubble.cpp:102`).

### 2.3 What to change

1. **Port `UnitsManager_StartClearing` in `process_order_clear`** (`orders_cargo.rs:103-122`): on
   `Init`, deploy `LRGCONES`/`SMLCONES` + `LRGTAPE`/`SMLTAPE` at the rubble (parent) cell, parent the
   tape to the bulldozer, `ClearUnitList`, set `InProgress`, issue `AwaitTapePositioning`/`Init` only
   for `LRGTAPE`, and switch the working pose (`+8`). This restores the fence, the zone marker and the
   anchor the `position_in_tape` drive needs. Reuse `construction_utility_types`/
   `deploy_construction_site`'s decal helpers (`construction_site.rs:14-20`).
2. **Restore the clearing animation.** Give the render a `BULLDOZR`+`Clear` working pose (the `+8`
   block) at start and back to idle (`−8`) on completion, keeping it consistent with the simulation's
   stored `image_index` (or derive it from `orders == Clear`, like the `Engineer`/`Constructor` `+16`
   at `render/frames.rs:573-578`).
3. **Port the drive-off.** In `finish_bulldozer_clearing` (`manager_production.rs:300-306`), for a
   `BUILDING` (large) rubble, set `move_to = grid` and issue
   `AwaitTapePositioning`/`TapePositioningDeinit` (`unitinfo.cpp:3475-3480`) instead of dropping
   straight to `Await`; `position_in_tape` already has the `else` branch for the drive-off
   (`tape.rs:191-205`).
4. **Align the AI arrival gate** with `taskremoverubble.cpp:102`: replace `distance_squared <= 1`
   (`clearance.rs:78`) with the exact-cell equality, so the bulldozer starts clearing only on the
   rubble's center cell (for a 2×2 rubble, the tape-positioning step then centers it as the oracle does).

(End of file)
