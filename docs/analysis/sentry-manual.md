# SENTRY and MANUAL — a complete breakdown of the original mechanics

Version 0.1 (Analyst) · 2026-11-29. Sources: Klei (code), Interplay (SC_UNITS/SC_ATTRI, binary strings, readme).

## A. SENTRY

### What the order does by itself
`ORDER_SENTRY` → `ProcessOrderSentry` (units_manager.cpp:3029) — **animation only**. No movement, no scan, no shot. The difference from Await: Await calls `PerformAutoSurvey` + `Animate` every frame (:2606), sentry calls only `Animate` → **auto-survey is disabled on sentry**.

### Reaction fire — a separate machine
`CheckReaction` (units_manager.cpp:4709): the gates are — `shots > 0` (the first and main one), not in delayed, enemy in range, valid target, `ShouldAttack`. `ShouldAttack` (:4623):
- **TurnBased OR ORDER_SENTRY** → attack (:4653-4654);
- otherwise (SimMoves, not sentry) → only **return** fire: `unit2->shots > 0 && !disabled_reaction_fire` (:4660-4691) — Manual lives here.

### Sentry vs Await vs Idle
| | Await | Sentry | Idle |
|---|---|---|---|
| Per frame | AutoSurvey+Animate | Animate only | nothing |
| Auto-fire in SimMoves | no (return fire only) | **yes** (any visible unit in range) | no |
| Turn-based | shoots (like everyone) | the same | no |
| Tab selection | yes | **skipped** | skipped |

### Who can have it (and why non-combat units do)
The item comes from the `SENTRY_UNIT` (0x04000000) flag in `SC_UNITS`: present on **all mobile units** (including non-combat ones), turrets, mines; absent on buildings. The menu does NOT check for weapons.

**The answer to "why non-combat units":** this is the original's regular behavior, not a defect:
1. The flag is a unit-class flag (menu/behavior), not "has a weapon"; Interplay gave it to all mobile units.
2. Fire will never happen: the `shots > 0` gate in `CheckReaction` (:4712); for non-combat units shots=0.
3. The benefit for non-combat units: "freeze" a unit without auto-survey, exclude it from Tab, hand it to AI tasks (`Task_IsReadyToTakeOrders`).
4. For MINES sentry is the "armed" state (`Access_GetEnemyMineOnSentry`, access.cpp:2042).

## B. MANUAL
- The item exists only in SimMoves, `ammo > 0`, not an infiltrator (units_manager.cpp:544-548).
- Click: toggles `disabled_reaction_fire`; **if the unit is on sentry — switches it to AWAIT** (:536-538).
- The only combat read: the SimMoves branch of `ShouldAttack` (:4660) — disables only the auto RETURN fire. Movement/explicit attacks/the cursor are unaffected.

## C. Relationship
Mutually exclusive modes by UI construction: Manual clears sentry; a sentry click resets manual (:390), auto_survey (:391), the route (:389).

## D. Port: implemented / diverges
**Implemented:** the order/handler, the whole reaction machine, the field + P1 networking, the menu items for both, flags 93/93.

**Divergences (need a decision):**
1. Manual on a sentry unit: C++ switches sentry→AWAIT; the port keeps the order (the flag is inert — the sentry branch precedes the manual check).
2. A sentry click does not reset manual/auto_survey/the route (C++ resets them).
3. A deliberate owner deviation (documented): Manual turns an armed aircraft's click into a "hover".

**Status 2026-11-29 (Developer): items 1–2 closed, item 3 — unchanged.**
`Manual` on a sentry unit now switches the order to `AWAIT`/`EXECUTING_ORDER`
with a single flag toggle (`max_app::App::activate_unit_menu_item`); a sentry
click resets `disabled_reaction_fire`, `auto_survey` and the route —
`unit.path = nullptr` goes in packet 38 (as `Remote_SendNetPacket_38`,
`units_manager.cpp:394`), the flag and the order — in packet 08. Packet 08 is
assembled by the processor **from the new order** (`Remote_Init`,
`remote.cpp:661-724`; `unitmenu::order_with_reaction_fire`): P1 for `SENTRY`,
P3 for `AWAIT` — otherwise the core rejects it as malformed
(`events::apply_packet_08`). Regression tests:
`max_app/tests/unit_menu_actions.rs::{manual_item_leaves_sentry_for_await_and_toggles_the_flag, sentry_item_clears_the_manual_flag_auto_survey_and_the_route}`,
unit — `unitmenu::tests::reaction_fire_order_matches_the_processor_of_the_new_order`.
CRCs/digests are unchanged (AI scenarios do not open the menu): 2,145 tests
green, `unit-menu.qa` + golden PASS.
