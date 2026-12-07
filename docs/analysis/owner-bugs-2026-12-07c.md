# Owner bug list — 2026-12-07 (batch c): constructor death leaves the site, factory speed reset

Date: 2026-12-07. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust port,
`game-client/crates/`), QA (repro/frames), Coordinator (escalations).

Sources of truth (project priority order): **Interplay Oracle** (the original game data,
`origins/max-original/*`, disassembly artifacts `origins/max-original-dasm/*`), then **Klei
Oracle** (`origins/max-cpp-port/src/*` — "file:line"). The oracles were not modified.

Scope: two owner items of 2026-12-07 (the follow-up "c" batch). For every item: the oracle
rule with file:line, the port status with file:line, what to change, and a test idea. The
summary table below is the short form; the sections after it carry the evidence.

Terminology (per `object-classifier.md`): "site" = the `LRGTAPE`/`SMLTAPE` tape + the
`LRGCONES`/`SMLCONES` cones + the `LRGSLAB`/`SMLSLAB` slab; "constructor" = `CONSTRCT` (the
mobile builder of buildings), "engineer" = `ENGINEER`; "platform" = the slab; "ghost tape" =
the temporary site-selection tape `GameManager_TempTape` (a UI/order ghost, not a world unit).

## Summary

| # | Defect | Oracle rule (Klei, file:line) | Port status | What to change |
|---|---|---|---|---|
| 1 | Killing a constructor mid-build leaves the tape/platform | `units_manager.cpp:3759-3778` (the site-clearing condition, `is_build_unfinished` captured at `:3656`), `access.cpp:1583-1627`; the non-clearing window is the `ORDER_AWAIT_TAPE_POSITIONING` **enter** animation (`unitinfo.cpp:2784-2785`), where `RestoreOrders` (`:3783-3794`) returns the dead builder to `ORDER_AWAIT_TAPE_POSITIONING`, not `ORDER_BUILD` | `build_clearing` (`access/helpers.rs:416-420`) accepts only `orders == Build && build_time != 0`; the constructor is in `AwaitTapePositioning` during the enter (`unit_order/build.rs:52-57`), so a death in that window skips `destroy_utilities`. The CONSTRCT anchor search is cell-based (`construction_site.rs:58-64`) while the cancel path is parent-based (`unit_order/tape.rs:238-251`) — the two disagree after `8e0450ba` | Treat "unfinished construction" by the builder's non-empty queue + `build_time != 0` (order `Build` **or** `AwaitTapePositioning`); make the CONSTRCT anchor search parent-first, falling back to the cell |
| 2 | Changing a factory's speed resets the invested progress | `buildmenu.cpp:1158-1169` (`FactoryBuildMenu::GetTurnsToBuild`: `unit->build_time` for the same queue head, full `ATTRIB_TURNS` for a new one) + `buildmenu.cpp:1189/1191` (`build_time = GetTurnsToBuild(...)`, then `SetBuildRate`); the per-turn decrement `game_manager.cpp:8080-8090` (`build_time -= build_rate`) | `build_order_command` (`max_app/src/buildmenu.rs:227,252`) always recomputes `build_time` as the full `turns_to_build`, and `ProductionManager::commit` (`production/manager_queue.rs:163,189`) does the same — the same-head preservation of `turns_and_consumption` (`production/build_rules.rs:280-281`) is not reused for the order | Compute `build_time` as the remaining `unit.build_time` when the queue head is unchanged (`unit.build_time > 0 && unit.build_list.first() == Some(head)`), otherwise the full `turns_to_build` |

---

## 1. Killing a constructor mid-build leaves the tape/platform

### 1.1 Oracle rule

**The site-clearing rule.** `UnitsManager_BuildClearing` (`units_manager.cpp:3646-3805`) is the
**only** place a dying unit removes a placed site. Before `UnitsManager_DestroyUnit` (`:3753`)
it captures two facts (`units_manager.cpp:3654-3656`):

```cpp
// units_manager.cpp:3654-3656
int32_t unit_orders = unit->GetOrder();
...
const bool is_build_unfinished = unit->build_time != 0;
```

and then applies the removal condition (`units_manager.cpp:3759-3778`):

```cpp
// units_manager.cpp:3759-3778
if ((unit_flags & (BUILDING | STANDALONE)) || (unit_orders == ORDER_BUILD && is_build_unfinished) ||
    unit_orders == ORDER_CLEAR) {
    if (unit_type == CONSTRCT && unit_orders == ORDER_BUILD && rubble_type == SMLRUBLE) {
        // ... move the cell to the site anchor (Access_GetConstructionUtility, :3761-3774)
    }
    Access_DestroyUtilities(unit_grid_x, unit_grid_y, true, !skip_rubble_removal, false, false); // :3777
}
```

`Access_DestroyUtilities` (`access.cpp:1583-1627`) removes `SMLTAPE`/`LRGTAPE`/`SMLCONES`/
`LRGCONES` always (`:1591-1596`) and the slabs at `remove_slabs` (`:1604-1609`). So the site
(tape + cones + slab) is removed when the dying builder is a `BUILDING`/`STANDALONE`, is in
`ORDER_BUILD` with a non-zero `build_time`, or is a bulldozer in `ORDER_CLEAR`.

**The three death paths.**

1. **Explosion (the fixed path).** Lethal damage → `UnitInfo::AttackUnit` (`unitinfo.cpp:1612-1616`)
   moves the unit to `ORDER_EXPLODE`/`INIT`. `SetNewOrderInt` records the running construction
   as `prior_orders`. `UnitsManager_StartExplosion` (`units_manager.cpp:3915-4004`) calls **one**
   `unit->RestoreOrders()` (`:3993`); because `prior_orders == ORDER_BUILD` and `orders ==
   ORDER_EXPLODE` at that moment, the special case of `RestoreOrders` (`unitinfo.cpp:3783-3794`)
   does not fire and the dead builder returns to `ORDER_BUILD`. `UnitsManager_ProgressExplosion`
   (`units_manager.cpp:4006-4032`) then calls `UnitsManager_BuildClearing(parent, true)`
   (`:4015-4023`), which reads `unit_orders == ORDER_BUILD && build_time != 0` → the site is
   removed. This is the fix already landed 2026-12-04 (`f03059bc`).

2. **The non-cleaning window: death during the tape enter animation.** `StartBuilding`
   (`unitinfo.cpp:2784-2785`) puts a constructor into `ORDER_AWAIT_TAPE_POSITIONING`/`INIT` for
   the enter **before** `PositionInTape` restores `ORDER_BUILD`. During those frames
   `orders == ORDER_AWAIT_TAPE_POSITIONING` while `build_time` is still non-zero (set at
   `BuildOrder`, `unitinfo.cpp:1382`). A lethal hit there sets
   `prior_orders = ORDER_AWAIT_TAPE_POSITIONING`, so `StartExplosion`'s `RestoreOrders` returns
   the dead builder to `ORDER_AWAIT_TAPE_POSITIONING` — **not** `ORDER_BUILD`. `BuildClearing`'s
   `unit_orders == ORDER_BUILD` test is then false, `Access_DestroyUtilities` is not reached, and
   the site survives. This is the path that does **not** clean the platform.

   The **leave** animation (`SpawnNewUnit`, `unitinfo.cpp:3479`, and the exit transition
   `units_manager.cpp:2922`) also uses `ORDER_AWAIT_TAPE_POSITIONING`, but there `build_time == 0`
   (the construction is completed or cancelled), so the "unfinished construction" term is already
   excluded; a completed building's site is handled by `UnitsManager_BuildingReady`
   (`units_manager.cpp:4183`), not by `BuildClearing`.

3. **Direct `UnitsManager_DestroyUnit` (FileLoad/TempTape).** `UnitsManager_DestroyUnit`
   (`units_manager.cpp:2289-2293`) only removes the **ghost** tape whose parent is the dying
   unit (`GameManager_TempTape->GetParent() == unit`); it never removes a **placed** site. It is
   not how combat kills a constructor, but any direct removal (a script/load path that calls
   `DestroyUnit` instead of the explosion → `BuildClearing` chain) leaves the slab in place.

**The oracle result.** When the builder dies during `ORDER_BUILD` with unfinished construction,
the site is removed and rubble is left per the usual rules. The `ORDER_AWAIT_TAPE_POSITIONING`
window is an oracle-accurate gap: the Klei Oracle does not remove the site there either, so the
fix below is a deliberate, documented improvement over the oracle, not a bit-for-bit correction.

### 1.2 Port status

`access::build_clearing` (`game-client/crates/max_core/src/access/helpers.rs:357-458`) mirrors
the oracle condition (`helpers.rs:416-420`):

```rust
// helpers.rs:416-420
if unit.is_quad()
    || flags & crate::enums::unit_flags::STANDALONE != 0
    || (unit.orders == UnitOrder::Build && unit.build_time != 0)
    || unit.orders == UnitOrder::Clear
{
    ... // helpers.rs:425-440: CONSTRCT anchor re-location
    destroy_utilities(state, rubble_grid, true, remove_rubble, false, false); // :442
}
```

The explosion chain is correct: `start_explosion` (`unit_order/orders_effects.rs:168-187`) makes
one `restore_orders` call, and `progress_explosion` (`orders_effects.rs:222-232`) forwards the
dead builder to `build_clearing`. The integration test
`tests/rubble.rs::dying_constructor_clears_the_construction_site_and_leaves_large_rubble` covers
the `orders == Build` case.

The gap is the same window as the oracle, reproduced exactly:

- `start_building` (`unit_order/build.rs:52-57`) sets `set_new_order_int(AwaitTapePositioning,
  TapePositioningInit)` for a constructor; the exit transition `process_order_activate`
  (`unit_order/orders_build.rs:106-111`) sets the same order with `TapePositioningDeinit`.
- `position_in_tape` (`unit_order/tape.rs:154-196`) ends both with `restore_orders` (`:174`),
  which returns `orders` to `prior_orders == Build` only after the animation completes.
- A lethal hit during the animation leaves `orders == AwaitTapePositioning`, so the
  `unit.orders == UnitOrder::Build` term in `build_clearing` is false and `destroy_utilities` is
  never called — the tape, cones and slab remain with the dead builder as parent.

**Secondary hardening (the `8e0450ba` inconsistency).** The CONSTRCT anchor re-location in
`build_clearing` finds the tape **by cell** — `production::construction_utility(state, team,
grid)` (`production/construction_site.rs:58-64`) — while the cancel cleanup that `8e0450ba`
introduced finds the tape **by parent** (`unit_order/tape.rs:238-251`,
`candidate.parent_unit == Some(unit.id)`). If the builder's `grid` ever drifts off the site cell
(the same drift class `8e0450ba` fixed for building placement and cancel), the cell search misses
and the site survives even in the `orders == Build` case. The death path should use the same
parent-first lookup as the cancel path, not the cell-only lookup.

### 1.3 What to change

1. `game-client/crates/max_core/src/access/helpers.rs:416-420` — broaden the "unfinished
   construction" test from `unit.orders == UnitOrder::Build && unit.build_time != 0` to also
   accept the tape-positioning order, keyed on the builder actually being mid-construction
   (non-empty queue, non-zero `build_time`):

   ```rust
   let unfinished = unit.build_time != 0 && !unit.build_list.is_empty()
       && matches!(unit.orders, UnitOrder::Build | UnitOrder::AwaitTapePositioning);
   // condition: unit.is_quad() || STANDALONE || unfinished || unit.orders == Clear
   ```

   This covers the enter (`TapePositioningInit`) death window, where the constructor already has
   a non-zero `build_time` and a non-empty queue. The leave (`TapePositioningDeinit`) is
   unaffected: there `build_time == 0` (completed or cancelled), so the `unfinished` term is
   false — exactly the desired behavior.

2. `game-client/crates/max_core/src/access/helpers.rs:425-440` — make the CONSTRCT anchor
   lookup parent-first (search the tape whose `parent_unit == Some(unit.id)` and whose team
   matches), falling back to the cell `construction_utility` when no parented tape is found —
   mirroring the cancel cleanup in `unit_order/tape.rs:238-251`. This removes the cell-drift
   asymmetry left by `8e0450ba`.

3. Re-verify the `orders == Build` case (the existing `rubble.rs` test must keep passing) and
   that the leave window (`TapePositioningDeinit` after a completed build) does **not** remove a
   finished building's site: `build_time == 0` there, so the broadened term stays false.

### 1.4 Test idea

- **Integration** (`max_core/tests/rubble.rs`, extend the existing helper): a constructor with a
  running build (`build_time > 0`, site deployed) is put into
  `orders = AwaitTapePositioning` / `state = TapePositioningInit` (the enter window), then
  killed (`hits = 0` → `ORDER_EXPLODE` → ticks to the end of the explosion). Assert the map has
  **no** `LRGTAPE`/`LRGCONES`/`LRGSLAB`, the builder is removed and the rubble stands on the
  site anchor. The mirror case with `orders = Build` must keep passing.
- **Regression guard**: a constructor in `AwaitTapePositioning` with `build_time == 0` and an
  empty queue (the leave after a completed build) must **not** trigger the site removal, so a
  finished building's tape/cones/slab are untouched by the broadened condition.

---

## 2. Changing a factory's speed resets the invested progress

### 2.1 Oracle rule

`build_time` is the canonical "remaining 1×-equivalent work" counter. Every production tick
`GameManager_SpawnNewUnits` (`game_manager.cpp:8076-8094`) decrements it by the current rate:

```cpp
// game_manager.cpp:8080-8090
if ((*it).build_time <= (*it).GetBuildRate()) { (*it).build_time = 0; (*it).SpawnNewUnit(); }
else                                          { (*it).build_time -= (*it).GetBuildRate(); }
```

So "progress" is `total_turns - build_time`, and a speed change must touch **only** `build_rate`,
never `build_time`.

The factory's build menu enforces exactly that. `FactoryBuildMenu::GetTurnsToBuild`
(`buildmenu.cpp:1158-1169`) preserves the remainder for the unit already being built and only
uses the full `ATTRIB_TURNS` for a new queue head:

```cpp
// buildmenu.cpp:1158-1169
int32_t FactoryBuildMenu::GetTurnsToBuild(ResourceID unit_type) {
    if (unit_type == building_id) {          // building_id = GetConstructedUnitType() at menu open
        result = unit->build_time;           // ← the invested progress is kept
    } else {
        result = BuildMenu_GetTurnsToBuild(unit_type, unit->team);   // a new type: full turns
    }
    return result;
}
```

`FactoryBuildMenu::Build` applies it and then sets only the rate (`buildmenu.cpp:1189/1191`):

```cpp
// buildmenu.cpp:1189/1191
unit->build_time = GetTurnsToBuild(unit_type);
unit->SetBuildRate(build_rate);
```

The same preservation lives in `UnitInfo::GetTurnsToBuild` (`unitinfo.cpp:3393-3403`):

```cpp
// unitinfo.cpp:3398-3403
if (build_time > 0 && build_list.GetCount() > 0 && *build_list[0] == unit_type) {
    turns = build_time;                       // already building this type → keep the remainder
} else {
    turns = UnitsManager_GetCurrentUnitValues(...)->GetAttribute(ATTRIB_TURNS);
}
```

**The oracle result.** Changing ×1/×2/×4 on a factory re-issues `ORDER_BUILD` with
`build_time` equal to the **remaining** turns when the queue head is unchanged; the invested
progress is preserved and only the per-turn decrement (and the per-turn material cost) changes.

### 2.2 Port status

The speed change in the UI goes through `BuildMenu::command_at` →
`build_order_command` (`max_app/src/buildmenu.rs:217-257`), which recomputes `build_time` from
scratch:

```rust
// max_app/src/buildmenu.rs:227 / :252
let turns = state.turns_to_build(unit.team, head).max(1);   // full ATTRIB_TURNS, always
...
build_time: turns.min(i32::from(u8::MAX)) as u8,            // progress is reset
```

`head` is the (possibly unchanged) queue head, but the code never consults `unit.build_time`
or `unit.build_list.first()`, so confirming the menu with only a rate change discards the
invested progress. The `ProductionManager::commit` API has the same defect
(`production/manager_queue.rs:163` and `:189`):

```rust
// manager_queue.rs:163 / :189
let turns = self.turns_to_build(unit_type).max(1);   // full turns
...
unit.build_time = turns.min(i32::from(u8::MAX)) as u8;
```

The preservation logic already exists in the port — `turns_and_consumption`
(`production/build_rules.rs:280-281`) — but it is only used for the menu's `Turns`/`Cost`
display, not for the order's `build_time`:

```rust
// build_rules.rs:280-281
let mut turns = if builder.build_time > 0 && builder.build_list.first().copied() == Some(unit_type) {
    i32::from(builder.build_time)   // keep the remainder for the same head
} else {
    /* full ATTRIB_TURNS */
};
```

The lower-level `set_build_rate` (`production/manager_queue.rs:103-128`) is already correct — it
sets only `unit.build_rate` and leaves `build_time` alone — so the bug is specifically the
"Done"/commit path that re-issues the order.

### 2.3 What to change

1. `game-client/crates/max_app/src/buildmenu.rs:227` — compute the order's `build_time` from the
   **remaining** remainder when the head is unchanged, mirroring
   `buildmenu.cpp:1158-1169`/`unitinfo.cpp:3398-3403`:

   ```rust
   let turns = if unit.build_time > 0 && unit.build_list.first().copied() == Some(head) {
       i32::from(unit.build_time)                       // speed change: keep the progress
   } else {
       state.turns_to_build(unit.team, head).max(1)     // a new head: full turns
   };
   ```

   (`unit` is already loaded at `buildmenu.rs:225`; `head` at `:226`.)

2. `game-client/crates/max_core/src/production/manager_queue.rs:163` — apply the same rule in
   `commit`: `turns` = `unit.build_time` when `unit.build_time > 0 &&
   unit.build_list.first() == Some(&unit_type)`, otherwise `self.turns_to_build(unit_type)`.
   Reuse `build_rules::turns_and_consumption` (or a small shared helper) so the display and the
   order cannot diverge again.

3. The `max_rate` clamp (`max_app/src/buildmenu.rs:394-416`) also feeds the buttons the **full**
   `turns_to_build` instead of the remainder (`buildmenu.cpp:897` uses the remainder for a
   factory), so a mid-build factory shows an over-permissive speed cap. Align it with the same
   remainder so the ×2/×4 buttons reflect the remaining work.

### 2.4 Test idea

- **Integration** (`max_core/tests/production.rs`, next to `two_speed_build_costs_the_cpp_rate`):
  a factory starts a build (`build_time = T`), runs `N` production ticks so `build_time = T - N`
  (with `build_rate = 1`), then the build is re-issued with `build_rate = 2` through the same
  order path (the `command_at`/`build_order_command` equivalent, or `commit`). Assert
  `build_time == T - N` (not `T`) and `build_rate == 2`; run one more tick and assert
  `build_time == T - N - 2` (the remainder decrements by the new rate). The mirror case — a
  **new** queue head — must still reset `build_time` to the full `turns_to_build`.
- **Unit** (`max_app/tests/buildmenu_tests.rs`): `BuildMenu::command`/`command_at` for a factory
  with a non-empty queue and `build_time > 0` returns a `PayloadP4` whose `build_time` equals the
  unit's current `build_time` when the queue head is unchanged, and `turns_to_build` otherwise.

---

## Appendix A. Verification notes

- Cross-checked first-hand against the Klei Oracle: `units_manager.cpp:2289-2293 / 3646-3805 /
  3915-4004 / 4006-4032`, `unitinfo.cpp:1612-1616 / 2751-2794 / 3393-3430 / 3440-3595 / 3783-3794`,
  `access.cpp:1583-1627 / 1773-1791`, `buildmenu.cpp:1158-1206`, `game_manager.cpp:8076-8094`;
  and the port files `access/helpers.rs`, `production/construction_site.rs`,
  `production/build_rules.rs`, `production/manager_queue.rs`, `unit_order/build.rs`,
  `unit_order/tape.rs`, `unit_order/orders_build.rs`, `unit_order/orders_effects.rs`,
  `max_app/src/buildmenu.rs`. The oracles were not modified.
- The `ORDER_AWAIT_TAPE_POSITIONING` death window is **oracle-accurate** (the Klei Oracle does
  not clear the site there either); §1.3 is therefore a deliberate improvement over the oracle,
  not a bit-for-bit correction — flag for the owner's sign-off before the Developer implements
  it.
- `build_time` semantics for both items: remaining 1×-equivalent turns
  (`game_manager.cpp:8080-8090`); "progress preserved" == `build_time` unchanged, only
  `build_rate` (the per-turn decrement) changes.
