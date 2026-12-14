# Construction site (LRGTAPE/LRGSLAB/LRGCONES) placement — oracle

Date: 2026-12-14. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust port,
`game-client/crates/`), QA (repro/frames), Coordinator (escalations).

Sources of truth (project priority order): **Interplay Oracle** (the original game data,
`origins/max-original/*`, disassembly `origins/max-original-dasm/*`), then **Klei Oracle**
(`origins/max-cpp-port/src/*` — "file:line"). The oracles were read only and not modified.

Scope: the construction site (`LRGTAPE`/`LRGSLAB`/`LRGCONES` for a 2×2 building,
`SMLTAPE`/`SMLSLAB`/`SMLCONES` for a 1×1 build) must **not** be drawn at all on a cell that
cannot be built on — (a) the cell is occupied/water/out of reach, (b) the complex lacks the
resources. Both stages: the ghost under the cursor **and** the site itself after the click.

Terminology (per `glossary.md`): the "site" = the `LRGTAPE` (tape) + `LRGCONES` (cones) +
`LRGSLAB` (slab) decals laid by a mobile builder (`CONSTRCT`/`ENGINEER`); the "ghost" = the
temporary tape `GameManager_TempTape` that follows the cursor during `ORDER_STATE_SELECT_SITE`.

## Summary

| # | Requirement | Oracle rule (Klei, file:line) | Port status | What to change |
|---|---|---|---|---|
| 1 | Validate placement **before** the site exists | `units_manager.cpp:4998-5025` `UnitsManager_IssueBuildOrder`; `buildmenu.cpp:889` + `:921-925` — the tape is spawned only after the check passes; refusal returns `false`, no tape | `production/site_geometry.rs:145-165` `initial_build_site` mirrors the check; `buildsite.rs:558-609` `open_build_site` returns `false` → menu stays open. The `build_rate == 1 && storage < rate × turns` pre-check is **missing** in the player path | add the `build_rate == 1` on-hand-raw pre-check (`buildmenu.cpp:903-906`) to the player path |
| 2 | No ghost on an invalid cell | `game_manager.cpp:5845-5925` + `units_manager.cpp:1447-1482`: the tape moves only when `UnitsManager_MoveUnitAndParent` passes; otherwise `CURSOR_UNIT_NO_GO` and the tape stays on the last valid anchor | validity (`cursor/window.rs:483-488`, `cursor/context.rs:25-26`) is correct, but `render/units.rs:466-484` + `buildsite.rs:287-317` draw the ghost at the anchor **unconditionally** → ghost appears on occupied/water cells | stick the anchor (and the ghost) to the last valid cell: commit `self.anchor` only when `is_valid_at` passes |
| 3 | Resource shortage must not show the site | `buildmenu.cpp:903-906` (builder's own `storage`, `build_rate == 1` — only pre-tape gate); `unitinfo.cpp:2751-2794` site deploy has **no** complex-resource check; the shortage stops construction later (`production_manager.cpp:677-711` `ValidateIndustry` → `ORDER_STATE_BUILD_ABORT`, factories only) | the site deploys with no complex gate (`construction_site.rs:269-341` — matches the oracle), but the player path skips the `build_rate == 1` on-hand check, so the ghost/site opens without on-hand raw | restore the on-hand-raw refusal (item 1); do **not** add a complex-wide gate — the oracle has none for mobile builders |

---

## 1. Placement validation happens before the site exists

### 1.1 Oracle rule

`MobileBuildMenu::Build` (`buildmenu.cpp:872-957`) is the single entry: the player picks a
building and presses `Done`. The order is not issued until the placement check passes:

```cpp
// buildmenu.cpp:880-925
if (Builder_IsBuildable(unit->team, unit_type)) {       // can this builder make this type
    grid_x = unit->grid_x;
    grid_y = unit->grid_y;
    if (UnitsManager_IssueBuildOrder(unit, &grid_x, &grid_y, unit_type)) {   // ← placement
        ...
        if ((base_unit.GetFlags() & BUILDING) || event_click_path_build) {
            UnitsManager_SetNewOrderInt(unit, ORDER_BUILD, ORDER_STATE_SELECT_SITE);
            GameManager_TempTape = UnitsManager_SpawnUnit(
                (base_unit.GetFlags() & BUILDING) ? LRGTAPE : SMLTAPE,
                GameManager_PlayerTeam, grid_x, grid_y, unit);               // ← site ghost only now
```

`UnitsManager_IssueBuildOrder` (`units_manager.cpp:4998-5025`) is the validator. For a
mobile builder of a `BUILDING` it probes four 2×2 anchors and passes the **first** passable
one back through `grid_x`/`grid_y` (the side effects `--*grid_y`/`--*grid_x`):

```cpp
// units_manager.cpp:5011-5015
if (base_unit.GetFlags() & BUILDING) {
    result = UnitsManager_IsAccessible(team, unit_type, *grid_x, *grid_y) ||
             UnitsManager_IsAccessible(team, unit_type, *grid_x, --*grid_y) ||
             UnitsManager_IsAccessible(team, unit_type, --*grid_x, *grid_y) ||
             UnitsManager_IsAccessible(team, unit_type, *grid_x, ++*grid_y);
}
```

`UnitsManager_IsAccessible` (`units_manager.cpp:4982-4996`) checks the whole footprint: the
cell must be inside the map (`grid_x/y <= MapSize - 2`) and each of the four cells must pass
`Access_IsAccessible(..., AccessModifier_SameClassBlocks)`. That is the occupied/water check —
a class-blocking building/site/slab or impassable water/coast fails it; own mobile units do
**not** block a building (`Access_IsAccessible` `STATIONARY` branch).

**The refusal returns `false`** → the `if` body never runs → no `ORDER_BUILD`/`SELECT_SITE`,
no `GameManager_TempTape` spawn. The site (and even its ghost) does not exist until the
placement is validated.

### 1.2 Port status

`App::open_build_site` (`buildsite.rs:558-609`) calls `initial_build_site`
(`max_core/src/production/site_geometry.rs:145-165`), which reproduces
`UnitsManager_IssueBuildOrder` exactly — the same four anchors in the same order, the same
`is_site_accessible_ignoring` 2×2 passability. `None` → `open_build_site` returns `false`,
`commit_build_menu_with` keeps the menu open with the `NoSite` status
(`buildmenu/session.rs:85-95`). The initial anchor is therefore already correct.

**Gap:** the C++ `MobileBuildMenu::Build` also refuses **before** the tape when the builder
cannot pay even one turn at 1× speed:

```cpp
// buildmenu.cpp:903-906
if (build_rate == 1 &&
    unit->storage < Cargo_GetRawConsumptionRate(unit->GetUnitType(), 1) * turns_to_build) {
    MessageManager_DrawMessage(_(c529), MESSAGE_BOX_WARNING, MESSAGE_BOX_MODELESS);
} else {
    // ... issue the order and spawn the tape
```

The port's player path has no such gate: `site_selection_target`
(`buildmenu.rs:717-743`) checks only `can_build` and `head.is_quad()`, and
`build_order_command` (`buildmenu.rs:225-269`) / `open_build_site` perform no storage check.
`BuildError::NotEnoughMaterials` exists but is only returned by the AI/factory
`ProductionManager::commit` (`production/manager_queue.rs:182-188`), which the player's
build menu does not call. `max_rate` (`buildmenu.rs:409-435`) caps the speed to 1× when the
storage is short, but never refuses — so the ghost opens and the site can be placed on zero
on-hand raw, where C++ shows `_(c529)` and spawns no tape.

### 1.3 What to change

Add the `build_rate == 1 && unit.storage < raw_rate(1) × turns` refusal to the player's
build-menu path before `open_build_site` (or inside `open_build_site`/`site_selection_target`),
mirroring `buildmenu.cpp:903-906`. On refusal, keep the menu open with the
`NotEnoughMaterials` status and do **not** open the ghost.

---

## 2. Preview cursor — the ghost must not appear on an invalid cell

### 2.1 Oracle rule

`GameManager_GetWindowCursor` routes an `ORDER_BUILD`/`ORDER_AWAIT_TAPE_POSITIONING` mobile
builder to `GameManager_GetBuilderUnitCursor` (`game_manager.cpp:4356-4360`). Its
`ORDER_STATE_SELECT_SITE` branch (`game_manager.cpp:5845-5925`) is the preview logic for the
constructor (non-`MASTER`, non-`ENGINEER`):

```cpp
// game_manager.cpp:5900-5925
} else if (UnitsManager_MoveUnitAndParent(&*GameManager_TempTape, target_grid_x, target_grid_y)) {
    UnitsManager_MoveUnit(&*GameManager_TempTape, target_grid_x, target_grid_y);   // ← move only when valid
    if (target_grid_x <= grid_x && target_grid_x + 1 >= grid_x &&
        target_grid_y <= grid_y && target_grid_y + 1 >= grid_y) {
        result = CURSOR_MAP2;           // valid + cursor inside the 2×2
    } else {
        result = CURSOR_UNIT_NO_GO;
    }
} else {
    result = CURSOR_UNIT_NO_GO;         // invalid cell — the tape is NOT moved
}
```

`UnitsManager_MoveUnitAndParent` (`units_manager.cpp:1447-1482`) re-checks
`UnitsManager_IsAccessible(unit->team, unit_type, grid_x, grid_y)` (the builder and the tape
are removed from the hash first, `:1455-1461`). Two consequences:

1. **The tape is moved only onto a valid anchor.** On an occupied/water/out-of-reach cell the
   `MoveUnit` call is skipped and the tape **stays on the last valid anchor** — it is never
   drawn over an unbuildable cell.
2. The cursor is `CURSOR_MAP2` only when the anchor is passable **and** the pointer is inside
   its 2×2; otherwise `CURSOR_UNIT_NO_GO` (`game_manager.cpp:5916-5924`). The `ENGINEER`
   branch (`:5900-5909`) and the `MASTER` branch (`:5884-5898`) keep the same invariant
   (tape moves only when `MoveUnitAndParent`/`IsMasterBuilderPlaceable` pass).

The click handlers are consistent with the cursor: `CURSOR_MAP2` → `GameManager_PathBuild`
(`game_manager.cpp:6948-6950`), which destroys the temp tape and starts the build;
`CURSOR_UNIT_NO_GO` → `GameManager_ManagePlayerAction` (`:6903-6904`) →
`GameManager_SelectBuildSite` (`:3529-3560`) — cancel, no site.

### 2.2 Port status

The validity/cursor side is correct: `cursor/window.rs:483-488` computes
`is_valid_at` and `cursor/context.rs:25-26` maps `BuildSite{valid}` to
`Map2`/`UnitNoGo`; `BuildSiteSelect::is_valid_at` (`buildsite.rs:215-248`) reproduces
`MoveUnitAndParent` (`site_covers` + `is_site_accessible_ignoring`, ignoring the builder).

The ghost side is **not** faithful. `update_cursor` (`buildsite.rs:180-192`) always moves
`self.anchor` to the cursor's anchor (`site_anchor_for_cursor`), and the renderer draws the
ghost at that anchor **unconditionally**:

```rust
// render/units.rs:479-483
let anchor = site.anchor_at(self.state_ref(), site.cursor);
if site.draw_ghost(frame, assets, viewport, anchor).is_some() { ... }
```

`draw_ghost` (`buildsite.rs:287-317`) has no validity gate. The result: the `LRGTAPE` ghost is
painted over an occupied/water cell (and a click there only then cancels), while C++ keeps the
tape on the last valid anchor and never shows it on the unbuildable cell.

### 2.3 What to change

Make the ghost "sticky" like the C++ tape: in `BuildSiteSelect::update_cursor` (or a new
`anchor_for_ghost` used by `draw_ghost` and `draw_build_site_ghost`), only commit `self.anchor`
to the cursor's anchor when `is_valid_at(state, new_anchor, cursor)` is `true`; otherwise keep
the previous anchor (the last valid one). `draw_ghost` then draws only valid anchors by
construction. `confirm_build_site`'s "invalid click → cancel" (`buildsite.rs:655-670`) is
already correct and needs no change.

---

## 3. Resource shortage — the original does not block the site, it blocks later

### 3.1 Oracle rule

The site decals are deployed by `UnitInfo::StartBuilding` (`unitinfo.cpp:2751-2794`), the
**mobile** branch:

```cpp
// unitinfo.cpp:2776-2793
} else {
    DeployConstructionSiteUtilities(unit_to_build);   // LRGTAPE + LRGCONES (unitinfo.cpp:3802-3827)
    Redraw();
    moved = 0;
    state = ORDER_STATE_BUILD_IN_PROGRESS;
    ...
    PrepareConstructionSite(unit_to_build);           // LRGSLAB, if REQUIRES_SLAB (unitinfo.cpp:4122-4144)
    DrawSpriteFrame(image_index + 16);
    ClearUnitList();
}
```

Neither `DeployConstructionSiteUtilities` nor `PrepareConstructionSite` reads any
`complex->material/fuel/gold/power/workers` — **the site is placed regardless of the complex
balance**. The only resource pre-check in the whole placement flow is the builder's **own**
on-hand storage at 1× speed (`buildmenu.cpp:903-906`, §1.1), and it fires before the tape is
spawned, not on the complex pool.

The complex-resource shortage stops construction **later**, and only for **factories**
(stationary builders that produce units, not sites). At the start of production the factory
deducts the complex stocks (`unitinfo.cpp:2757-2759`:

```cpp
// unitinfo.cpp:2757-2759 (STATIONARY branch)
complex->material -= Cargo_GetRawConsumptionRate(unit_type, GetMaxAllowedBuildRate());
complex->power   -= Cargo_GetPowerConsumptionRate(unit_type);
complex->workers -= Cargo_GetLifeConsumptionRate(unit_type);
```

and `GameManager_OptimizeProduction` (`game_manager.cpp:2555-2584`) then calls
`ProductionManager::ValidateIndustry` (`production_manager.cpp:677-711`), which on a deficit
issues `ORDER_STATE_BUILD_ABORT` (`:702`). `ValidateIndustry` iterates
`UnitsManager_StationaryUnits` only (`production_manager.cpp:671/718`) and matches
`ORDER_BUILD` — the mobile constructor/engineer is not in that list, so it is never
`BUILD_ABORT`ed; its construction drains the on-hand `storage` per turn
(`Cargo_ApplyUnitConsumption` for `SHIPYARD`/`LIGHTPLT`/`LANDPLT`/`TRAINHAL`/`AIRPLT`,
`cargo.cpp:87-90`).

**Conclusion:** for the construction site, the original does **not** gate on complex resources.
The site appears even in a complex shortage; the shortage stops the work (a factory's
production aborts; a mobile builder runs out of loaded raw) only after the site is laid.

### 3.2 Port status

The site deployment is faithful here: `deploy_construction_site`
(`max_core/src/production/construction_site.rs:269-341`) places tape/cones/slab with no
complex-resource check — the port correctly does **not** invent a complex gate. The factory
shortage path is also faithful (the port refuses up front via `optimize_complex` +
`BuildError::NotEnoughPower/...` in `manager_queue.rs:212-256`, instead of losing the queue to
`BUILD_ABORT`, by design — see `shortage-interrupt-oracle.md`).

The only divergence is the same missing pre-check as §1.2: the player's build menu can open
the ghost and place the site with zero on-hand raw, where C++ refuses at
`buildmenu.cpp:903-906`.

### 3.3 What to change

Restore the on-hand-raw refusal (§1.3). Do **not** add a complex-wide (power/fuel/workers/
gold) gate to the site placement or to the ghost: the oracle has none for mobile builders,
and such a gate would be a port invention that hides a site the original shows. If the owner
wants the site hidden on a *complex* shortage (as the requirement text can be read), that is a
deliberate divergence from the Interplay/Klei oracle and must be signed off by the owner
before implementation — flag it, do not implement silently.
