# Manual run check 2026-11-29: diagonal, amphibians on water, `sentry` in the menu — **no divergences from the oracle**

Source: three remarks from the owner's manual run (1 — "a calculated diagonal step costs
1 speed instead of 2", 2 — "an amphibian's water movement is no costlier than land", 3 —
"a non-combat unit has a `sentry` menu item"). Cross-check — `origins/max-cpp-port` (Klei Oracle) and
`origins/max-original` / `origins/max-original-dasm` (Interplay Oracle); the oracles were not modified.

Format: **Oracle** → **Divergence** → **Fix** → **Test**.

**Outcome for all three items: the port code already matches the oracle; the behavior did
not change, so CRC and golden are unaffected.** Instead of behavior fixes, four locking
regression tests were added (see each item). The only change in the repository is these
tests.

---

## 1. A diagonal step: speed consumption

**Oracle.** `Paths_CalculateStep` (`origins/max-cpp-port/src/paths.cpp:292-374`) receives the quarter-points
from `Access_IsAccessible` and first normalizes them: `normalized_cost = (cost + 3) / 4`
(`:328`) — i.e. on ordinary land `cost = 4` costs **1** movement point. The diagonal is
multiplied **before** the normalization: `if (is_diagonal_step) cost = cost * 3 / 2;` (`:318-320`),
so `4 → 6 → (6 + 3) / 4 = 2` points. The remainder goes into `move_fraction`
(`:322-328` and `:368`: `move_fraction = normalized_cost * 4 - cost`), so diagonal steps
alternate 2 and 1 points and average 1.5 — that is what "a diagonal is costlier" means.

The same rule is repeated by all cost consumers:

* `GroundPath::Execute` (`groundpath.cpp:317-329`): `cost = Access_IsAccessible(...)`,
  `is_diagonal_step = offset_x && offset_y` — from `DIRECTION_OFFSETS[angle]`, then
  `Paths_CalculateStep`;
* `GroundPath::GetPosition` (`:118-127`) and `GetMovementCost` (`:196-203`) — `* 3 / 2`;
* `GroundPath::Draw` (`:486-492`) — the route preview pays the same;
* the turn budget — `Access_IsWithinMovementRange` (`access.cpp:1355-1375`):
  `path->GetMovementCost(unit) < unit->speed * 4 + unit->move_fraction`.

`group_speed` is consumed by the same `normalized_cost` and never drops below 1
(`paths.cpp:334-336`, `:347-355`).

**Divergence.** None. The port repeats each of these points:

* `max_core/src/unit_order.rs:1173-1247` (`paths_calculate_step`) — `cost * 3 / 2`
  (`:1194-1197`), `move_fraction` (`:1199-1203`, `:1243`), `(cost + 3) / 4` (`:1205`),
  the "not enough speed" branch (`:1207-1217`), `speed` (`:1225`), `group_speed`
  with the lower bound 1 (`:1227-1230`);
* `max_core/src/unit_order.rs:1638-1656` (`ground_path_execute`) — `is_diagonal_step`
  from `DIRECTION_OFFSETS` and the `paths_calculate_step` call;
* `max_core/src/pathfinding.rs:590-592` (`ground_path_position`), `743-745` (the step
  cost in `A*`), `1097-1099` (`ground_path_movement_cost`),
  `max_core/src/unit_order.rs:1100-1108` (`path_markers` — turn markers);
* the turn budget — `max_core/src/access.rs:2153-2179` (`is_within_movement_range`,
  a port of `Access_IsWithinMovementRange`); the same formula
  `speed * 4 + move_fraction` in the step check when iterating directions
  (`access.rs:1359`).

**Measurement (not "by eye").** A regression test walks the whole order pipeline
(`ORDER_MOVE` → route request → `GroundPath::Execute` → a pixel cell transition):
a tank with `speed = 6` after one diagonal cell has `speed = 4`
(**Δ = 2**, `move_fraction = 2`), after an orthogonal one — `speed = 5` (**Δ = 1**,
`move_fraction = 0`).

**Fix.** Not needed: changing `* 3 / 2` to "×2 before normalization" or removing the
multiplier would move the port away from `paths.cpp:318-320` (and would break
`group_speed`/the budget, which are computed from the same `normalized_cost`).

**Test.** `max_core/src/unit_order_tests.rs::a_diagonal_cell_costs_two_movement_points`,
`::an_orthogonal_cell_costs_one_movement_point`; the pre-existing
`paths_calculate_step_spends_speed`, `paths_calculate_step_cost_classes_and_fraction`,
`pathfinding_tests::ground_path_position_boundaries` stay green.

---

## 2. Amphibians: entering water is costlier

**Oracle.** `Access_IsAccessible` (`origins/max-cpp-port/src/access.cpp:107-257`), the loop start:
`result = 4` (`:114`), then the water penalty:

```c
if ((surface_type & SURFACE_TYPE_WATER) && (unit_flags & MOBILE_LAND_UNIT) && unit_type != SURVEYOR) {
    result = 4 + 8;          // access.cpp:119-121
}
```

So **12** quarter-points = 3 movement points per water cell (diagonal:
`12 * 3 / 2 = 18 → (18 + 3) / 4 = 5`). The `MOBILE_LAND_UNIT` bit is set on amphibians
too (they have `MOBILE_SEA_UNIT | MOBILE_LAND_UNIT`), so the water penalty applies
exactly to them; the exception is `SURVEYOR`: "Unlike most amphibious units, surveyors are just as fast on water
as on land" (`docs/unit-name-review.md:62`, the description from `SC_UNITS`).

An ordinary ground unit cannot enter water at all: after the penalty
`if (!(GetLandType() & surface_type)) result = 0;` fires (`access.cpp:247-249`), and the
ground types' `land_type` is `SURFACE_TYPE_LAND` (`PATCHES.RES:SC_UNITS`).

The AI's cost map (`AccessMap::Init`, `accessmap.cpp:383`) is deliberately cheaper —
`water_value = 8`, a separate value of the same rule (`surface_types & SURFACE_TYPE_LAND
&& unit_type != SURVEYOR`).

**Divergence.** None: `max_core/src/access.rs:413-423` — `surface & SURFACE_TYPE_WATER != 0
&& (is_ground() || is_amphibious()) && unit_type != Surveyor → 4 + 8`; the check
`land_type & surface == 0 → 0` (`:543-545`); `AccessMap` — `pathfinding.rs:335-341`
(`water_value = 8` for `land_type & SURFACE_TYPE_LAND`, except `SURVEYOR`).
The amphibian set matches `SC_UNITS`: `SCOUT`, `CONSTRCT`, `ENGINEER`, `SURVEYOR`,
`CLNTRANS` (`land_type = LAND|WATER|COAST`).

**Measurement.** `Constructor`, `ArmouredPersonnelCarrier`, `Scout`, `Engineer` — 4 on
land and **12** on water; `Surveyor` — 4 on water (the exception); `Tank` — 0 (does not
enter); `Corvette` — 4.

**Fix.** Not needed.

**Test.** `max_core/src/access_tests.rs::amphibious_units_pay_the_water_surcharge`;
the end-to-end check of the rule already exists in `max_core/tests/phase4_classification.rs:166-181`
(an independent formula for all 93 types) and in
`pathfinding_tests::access_cost_map_surface_classes` (`AccessMap`: 8 for an amphibian,
4 for `SURVEYOR`).

---

## 3. `sentry` in the unit menu

**Oracle.** `UnitsManager_Popup_InitCommons` (`origins/max-cpp-port/src/units_manager.cpp:543-586`):

```c
if (unit->flags & SENTRY_UNIT) {                       // :570
    if (unit->GetUnitType() != COMMANDO) {             // :571
        if (unit->GetOrder() == ORDER_SENTRY)      { /* sentry, pressed  */ }  // :572-574
        else if (unit->GetOrder() == ORDER_AWAIT)  { /* sentry, released */ }  // :575-577
    }
    UnitsManager_RegisterButton(..., _(2b7d) /* Done */, '9', ...);            // :580
}
```

The condition is the **`SENTRY_UNIT` (`0x04000000`) flag from `SC_UNITS`**, not "has an
attack" (`weapon == 2`) and not the unit's kind: `language.json` confirms the labels
(`0cf6`/`524e` = `sentry`, `2b7d` = `Done`).

`PATCHES.RES:SC_UNITS` (the Interplay Oracle data, read by `Units::LoadResource`)
gives `SENTRY_UNIT` to **all mobile types** — including the non-combat `SURVEYOR`,
`SPLYTRCK`, `GOLDTRCK`, `ENGINEER`, `BULLDOZR`, `REPAIR`, `FUELTRCK`, as well as
`CONSTRCT`, `SCOUT`, `CLNTRANS`, transports and aircraft, — and, besides, to the
stationary turrets (`GUNTURRT`, `ANTIAIR`, `ARTYTRRT`, `ANTIMSSL`) and mines
(`LANDMINE`, `SEAMINE`). Buildings lack the flag (`MININGST`, `RADAR`, `DEPOT`,
`HANGAR`, `POWERSTN`, …): their menu has neither `sentry` nor `Done`.

**Divergence.** None: `max_app/src/unitmenu.rs:504-525` repeats the oracle's condition
(`flags & SENTRY_UNIT`, the `Infiltrator` = `COMMANDO` exception, only `Sentry`/`Await`,
`Done` inside the same `if`). The flag table `max_core/src/access.rs:125-312` is checked
against `SC_UNITS` for all 93 types — all bit masks matched (see "Observations").

**Conclusion.** The requirement "the `sentry` item only for combat units"
**contradicts the oracle** (both Klei and the Interplay data): for non-combat mobile
units the `sentry` order is regular, and `weapon == 2` is `ATTRIB_ATTACK != 0`
(`phase4_classification.rs:151-162`), a different concept. Such a change would remove
the item from `SURVEYOR`/`SPLYTRCK`/`BUILDER` and would add it to turrets not by the
flag — i.e. it would diverge from the original. **Not implemented.**

**Fix.** Not needed.

**Test.** `max_app/src/unitmenu_tests.rs::sentry_item_follows_the_sentry_unit_flag`
(a building — no `sentry`/`Done`; a turret — yes; `SURVEYOR`, `SPLYTRCK`, `CONSTRCT`,
`ENGINEER`, `BULLDOZR`, `REPAIR`, `FUELTRCK` — yes; the item disappears from a tank as
soon as the order stops being `AWAIT`/`SENTRY`).

---

## Validation

* `cargo check --workspace` — **0**; `cargo check --workspace --no-default-features` — **0**.
* `cargo nextest run -p max_core -p max_app --no-default-features` — **2142 tests, 0 failures**
  (including the four new ones).
* QA: `move-input` and `combat-tb` — **PASS** (`qa_run`, exit 0).
* Golden: `move-input` (7 frames) and `combat-tb` (11 frames) — **PASS**, drift 0.16–0.42 %
  (threshold 1 %); no re-pin was needed because the behavior did not change.
* CRC: unaffected — only test files changed
  (`max_core/src/access_tests.rs`, `max_core/src/unit_order_tests.rs`,
  `max_app/src/unitmenu_tests.rs`).

## Out-of-scope observations (owner/analyst decision)

1. **`sentry` for non-combat units** — if the owner still wants the item "only for
   combat units", that is a deliberate deviation from the oracle (Interplay `SC_UNITS`
   + Klei), not a defect fix: an owner decision is needed, after which `unitmenu.rs`
   and the `unit-menu` golden change.
2. **`land_type` of non-units.** In the port 12 types (5 explosions, the projectiles
   `ROCKET`/`TORPEDO`/`ALNMISSL`/`ALNTBALL`/`ALNABALL`, `RKTSMOKE`, `TRPBUBLE`) have
   `land_type = 0x0`, while `SC_UNITS` has `SURFACE_TYPE_ALL` (`0xF`). No gameplay
   impact: nobody queries the ground passability of these types (they fly along
   `AirPath` or are stationary), but the divergence from the oracle data formally
   exists — the alignment decision is the Analyst's.
