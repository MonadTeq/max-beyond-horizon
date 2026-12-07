# Owner bug list — 2026-12-07 (batch b): air targeting and pursuit reset

Date: 2026-12-07. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust port,
`game-client/crates/`), QA (repro/frames), Coordinator (escalations).

Sources of truth (project priority order): **Interplay Oracle** (the original game data,
`origins/max-original/*`, disassembly artifacts `origins/max-original-dasm/*`), then **Klei
Oracle** (`origins/max-cpp-port/src/*` — "file:line"). The oracles were not modified.

Scope: two owner items of 2026-12-07 (the follow-up "b" batch). For every item: the oracle
rule with file:line, the port status with file:line, what to change, and a test idea. The
summary table below is the short form; the sections after it carry the evidence.

## Summary

| # | Defect | Oracle rule (Klei, file:line) | Port status | What to change |
|---|---|---|---|---|
| 1 | AI ground units (not AA) shoot hovering aircraft (0 damage, shot at the cell) | The "who may target air" gate is `Access_GetValidAttackTargetTypes` (`access.cpp:1841-1888`): non-AA ground/naval/stationary types get `MOBILE_SEA_UNIT\|MOBILE_LAND_UNIT\|STATIONARY` (no `MOBILE_AIR_UNIT`), only `FASTBOAT`/`FIGHTER`/`SP_FLAK`/`ANTIAIR` get `MOBILE_AIR_UNIT`. The instance gate is `Access_IsValidAttackTarget` (`access.cpp:1968-1993`): a landed air target (`MOBILE_AIR_UNIT && !HOVERING`) is reclassified to `MOBILE_LAND_UNIT` (any ground unit), a hovering one keeps `MOBILE_AIR_UNIT` (only AA matches). Enforced at `UnitsManager_CheckReaction` (`units_manager.cpp:4715`), `AiAttack_CanAttack` (`aiattack.cpp:468`), `AiAttack_SelectTargetToAttack` (`aiattack.cpp:595`), `AiAttack_EvaluateAttack` (`aiattack.cpp:716-718`), `TaskAttack_CanStrikeThisTurn` (`taskattack.cpp:335`), `UnitInfo::Attack` (`unitinfo.cpp:2742`) | The gate is ported correctly: `valid_attack_target_types` (`access/attack_targets.rs:11-23`) and `is_valid_attack_target_point` (`access/attack_targets.rs:73-99`); applied in `check_reaction` (`combat/reactions.rs:102`), `can_attack` (`ai/attack/attack_capability.rs:43`), `select_target_to_attack` (`:121`), `evaluate_attack` (`attack_evaluation.rs:103-109`), `attack` (`combat/angles.rs:232-262`). **Gap:** the issue→fire chain does not re-validate the live `HOVERING` flag — `kill_unit_execute` (`kill_unit.rs:270`) → `process_attack` (`attack_order.rs:174-183`) sets `enemy_unit`+`MoveToAttack` with only a range/sabotage check; `pursue_enemy` (`orders_move.rs:345-355`) and the active branch of `check_delayed_reactions` (`combat/reactions.rs:165-195`) fire from that `enemy_unit` without `is_valid_attack_target` | Re-validate `access::is_valid_attack_target` against the **current** target in `pursue_enemy` (`unit_order/orders_move.rs`) before the fire branch, and in `process_attack` (`ai/attack/attack_order.rs`) before writing `enemy_unit`; when invalid, drop the order (`Await`/`ClearPath`), mirroring `units_manager.cpp:3582-3593` |
| 2 | A pursuer keeps chasing an enemy that left the radar/visibility zone | `UnitsManager_PursueEnemy` (`units_manager.cpp:3516-3603`): the keep gate is `:3528-3530` — keep only `hits > 0 && ammo > 0 && team != enemy_team && order != ORDER_IDLE && (IsVisibleToTeam(team) \|\| base ATTRIB_SPEED == 0)`; a **mobile invisible** enemy fails it → `:3540-3543` `ScheduleDelayedTasks(true)` + `enemy = nullptr`, then the drop branch `:3582-3593` clears `SetEnemy(nullptr)`, sets `ORDER_AWAIT`/`CLEAR_PATH`, `ScheduleDelayedTasks(false)` — the only branch that removes the order | `pursue_enemy` (`unit_order/orders_move.rs:263-360`) **already has** the gate: `can_pursue` (`:291-299`) = `hits > 0 && ammo > 0 && team != target.team && orders != Idle && (is_visible_to_team \|\| base ATTRIB_SPEED == 0)` — 1:1 with `:3528-3530`; drop branch `:318-326` mirrors `:3582-3593`. **Remaining divergence:** the turn-close helper `unit_attack_ready_to_fire` (`game/turn_orders.rs:203-233`) uses the **current** `enemy.speed != 0` (`:222`) where the oracle uses the **base** `ATTRIB_SPEED == 0` | Align `unit_attack_ready_to_fire` (`game/turn_orders.rs:222`) with the base-speed check of `units_manager.cpp:3530`; confirm the fog clears `visible_to_team` (the `pursue_enemy` gate itself needs no change) |

Already correct in the port (do not touch): the `Access_IsValidAttackTarget`/`Access_GetValidAttackTargetTypes`
gate (`access/attack_targets.rs:11-99`), the reaction gate `check_reaction`
(`combat/reactions.rs:94-104`), the AI target-selection gate `select_target_to_attack`/`can_attack`
(`ai/attack/attack_capability.rs`), the per-turn re-validation in `evaluate_attack`
(`ai/attack/attack_evaluation.rs:103-109`), the shot-resolution re-validation `attack`
(`combat/angles.rs:232-262`), and the pursuit visibility gate in `pursue_enemy`
(`unit_order/orders_move.rs:291-299`).

---

## 1. AI ground units shoot hovering aircraft

### 1.1 Oracle rule

The "who may target an air unit" rule is two stacked predicates; both must pass for a shot to
be legal.

**Type gate.** `Access_GetValidAttackTargetTypes(unit_type)` (`access.cpp:1841-1888`) returns the
attackable flag set of an attacker type:

```cpp
// access.cpp:1862-1871
case SCOUT: case COMMANDO: case INFANTRY: case CORVETTE: case BATTLSHP:
case SUBMARNE: case MSSLBOAT: case BOMBER: case JUGGRNT: case ALNTANK:
case ALNASGUN: case TANK: case ARTILLRY: case ROCKTLCH: case MISSLLCH:
case GUNTURRT: case ARTYTRRT: case ANTIMSSL:
    target_types = MOBILE_SEA_UNIT | MOBILE_LAND_UNIT | STATIONARY;   // no MOBILE_AIR_UNIT
...
case FASTBOAT: case FIGHTER: case SP_FLAK: case ANTIAIR:
    target_types = MOBILE_AIR_UNIT;                                   // AA only
case ALNPLANE:
    target_types = MOBILE_AIR_UNIT | MOBILE_SEA_UNIT | MOBILE_LAND_UNIT | STATIONARY;
```

A non-AA ground/naval/stationary attacker therefore has **no** `MOBILE_AIR_UNIT` in its valid
set, so a `MOBILE_AIR_UNIT` target never matches it. Only the anti-air family (`FASTBOAT` the
escort, `FIGHTER`, `SP_FLAK` the mobile AA, `ANTIAIR` the AA turret) and `ALNPLANE` may attack
air.

**Instance (flight-state) gate.** `Access_IsValidAttackTarget(UnitInfo*, UnitInfo*, Point)`
(`access.cpp:1968-1993`) folds the target's flight state into the flag set:

```cpp
// access.cpp:1976-1989
if (!(attacker->flags & MOBILE_AIR_UNIT) || (attacker->flags & HOVERING)) {
    if ((target_flags & MOBILE_AIR_UNIT) && !(target_flags & HOVERING)) {
        target_flags &= ~MOBILE_AIR_UNIT;      // landed aircraft → land target
        target_flags |= MOBILE_LAND_UNIT;
    }
    ...
    result = Access_IsValidAttackTargetEx(...);
} else {
    result = false;                             // a landed aircraft never attacks
}
```

`HOVERING` is the "in the air" bit (`unit.hpp:90`); `Land()` clears it (`unitinfo.cpp:3841`),
`Take()` sets it (`unitinfo.cpp:3874`). So a **landed** aircraft is reclassified as a land unit
— any ground unit may target it; a **hovering** aircraft keeps `MOBILE_AIR_UNIT`, and only an
attacker whose valid types contain `MOBILE_AIR_UNIT` (the AA family / `ALNPLANE`) may target it.

**Enforcement points.** The gate is checked at every place a target is turned into fire:

- reaction fire — `UnitsManager_CheckReaction` (`units_manager.cpp:4709-4747`), the `Access_IsValidAttackTarget` at `:4715`;
- AI capability — `AiAttack_CanAttack` (`aiattack.cpp:455-471`), `:468`;
- AI per-unit target choice — `AiAttack_SelectTargetToAttack` (`aiattack.cpp:554-680`), `:595`;
- AI strike-this-turn test — `TaskAttack_CanStrikeThisTurn` (`taskattack.cpp:332-354`), `:335`;
- per-turn re-validation of an in-flight `MOVE_TO_ATTACK` — `AiAttack_EvaluateAttack`
  (`aiattack.cpp:701+`), `:716-718` `if (ORDER_MOVE_TO_ATTACK && !Access_GetAttackTarget(unit, move_to)) → ORDER_AWAIT`;
- shot resolution — `UnitInfo::Attack` (`unitinfo.cpp:2700-2749`), `:2742`.

The last two are the backstop: even if a stale `MOVE_TO_ATTACK`/shot reaches an aircraft that
took off, `Access_GetAttackTarget` and `Access_IsValidAttackTarget` make the shot miss (the
explosion lands on the cell, `unitinfo.cpp:2713-2723`), and the order is dropped next pass.

### 1.2 Port status

The two gates are ported correctly and are **not** where the filter is missing:

- `valid_attack_target_types` (`game-client/crates/max_core/src/access/attack_targets.rs:11-23`)
  mirrors `access.cpp:1841` (same split, `MOBILE_AIR_UNIT` only for `Escort | Fighter |
  MobileAntiAir | AntiAir`, `AlienPlane` = all).
- `is_valid_attack_target_point` (`attack_targets.rs:73-99`) mirrors `access.cpp:1968`: a landed
  air attacker returns `false` (`:82-84`), a landed air target is reclassified (`:86-89`), a
  hovering target keeps `MOBILE_AIR_UNIT`.
- The gate is applied at the reaction path `check_reaction` (`combat/reactions.rs:94-104`,
  `is_valid_attack_target` at `:102`), at the AI capability path `can_attack`
  (`ai/attack/attack_capability.rs:43`) and `select_target_to_attack` (`:121`), at the per-turn
  re-validation `evaluate_attack` (`ai/attack/attack_evaluation.rs:103-109` via
  `get_attack_target`), and at the shot resolution `attack` (`combat/angles.rs:232-262`).

**The gap is the issue→fire chain, which never re-reads the live `HOVERING` flag.**

1. `kill_unit_execute` (`ai/tasks/combat/kill_unit.rs:244-302`) calls
   `attack::process_attack(tm, world, unit, target_id)` (`:270`) with the kill task's spotted
   target and **no** `is_valid_attack_target` check against the attacker.
2. `process_attack` (`ai/attack/attack_order.rs:33-186`) tests only the active turn, the delayed
   reaction, sabotage adjacency and `Access_IsWithinAttackRange`; it then writes
   `info.enemy_unit = Some(target)` and `MoveToAttack`/`ExecutingOrder` (`:174-183`) — **no**
   `is_valid_attack_target`.
3. `pursue_enemy` (`unit_order/orders_move.rs:263-360`) checks visibility/ammo/team/order
   (`:291-299`) and, in range, commits the unit to fire (`:345-355`) — **no**
   `is_valid_attack_target`.
4. `check_delayed_reactions` active branch (`combat/reactions.rs:165-195`) turns that active unit
   into `ORDER_FIRE` against its `enemy_unit` — **no** `is_valid_attack_target` (parity with
   `units_manager.cpp:4895-4921`, but the last live defence before the shot).

A ground unit that acquired an aircraft while it was **landed** (or joined a kill task whose
target later takes off) therefore keeps firing after the aircraft sets `HOVERING`: the shot goes
through `attack` (`combat/angles.rs:227`), which correctly finds no valid target (`:232-262`) and
deals **0 damage** while still spending a round at the cell — exactly the "0 damage, shot at the
cell" symptom. The per-turn backstop `evaluate_attack` (`attack_evaluation.rs:103-109`) drops the
order only on the **next** attack-evaluation pass, so within the same turn the stale order keeps
firing.

### 1.3 What to change

1. `game-client/crates/max_core/src/unit_order/orders_move.rs` — in `pursue_enemy`, before the
   fire branch (`:345`), re-validate the live target:
   `if !crate::access::is_valid_attack_target(ctx.world, &ctx.unit, &enemy) { /* drop the order */ }`.
   Route it through the same `!is_remote` branch as the "target gone" path (`:318-326`) so it
   clears `enemy_unit`, sets `Await`/`ClearPath` and unschedules delayed tasks, mirroring
   `units_manager.cpp:3582-3593`.
2. `game-client/crates/max_core/src/ai/attack/attack_order.rs` — in `process_attack`, after
   loading `target_info` (`:54-60`), return `false` when
   `!crate::access::is_valid_attack_target(world, &attacker_info, &target_info)`, so the AI never
   issues a fresh `MoveToAttack` against a live-invalid target (an airborne aircraft for a
   non-AA attacker).

Both edits stay in `max_core`; neither touches the oracle or the (correct) `access/attack_targets.rs`.

### 1.4 Test idea

- **Unit** (`#[cfg(test)]` in `combat_tests.rs` or `unit_order_tests.rs`): spawn a ground `Tank`
  (range ≥ the distance) with `enemy_unit = Fighter` and `orders = MoveToAttack` /
  `state = ExecutingOrder`; start the fighter **landed** (no `HOVERING`), then set `HOVERING`
  on it and call `pursue_enemy` (or `check_delayed_reactions`). Assert **no** `ORDER_FIRE` is
  issued, `enemy_unit` is cleared and the order becomes `Await`/`ClearPath`.
- **Regression guard**: the same geometry with the fighter **landed** must still fire, and a
  `MobileAntiAir`/`AntiAir` attacker must still fire at a **hovering** fighter (the AA path must
  not be broken by the added gate).

---

## 2. A pursuer keeps chasing an enemy that left the radar/visibility zone

### 2.1 Oracle rule

`UnitsManager_PursueEnemy` (`units_manager.cpp:3516-3603`) is the only function that may drop the
`MOVE_TO_ATTACK` pursuit. Its keep gate is `:3528-3530`:

```cpp
// units_manager.cpp:3528-3530
if (enemy_unit->hits > 0 && unit->ammo > 0 && unit->team != enemy_unit->team &&
    enemy_unit->GetOrder() != ORDER_IDLE &&
    (enemy_unit->IsVisibleToTeam(unit->team) || !enemy_unit->GetBaseValues()->GetAttribute(ATTRIB_SPEED))) {
```

i.e. the pursuit continues only while the enemy is alive, the pursuer has ammo, the enemy is
hostile, not idle, and **either** the enemy is visible to the pursuer's team **or** the enemy's
**base** `ATTRIB_SPEED == 0` (a building/turret — immobile, so it is pursued "blind"). A
**mobile** (`ATTRIB_SPEED > 0`) enemy that has left visibility fails the gate; the code falls to
`:3540-3543` (`ScheduleDelayedTasks(true)` + `enemy_unit = nullptr`), and then the drop branch
`:3582-3593`:

```cpp
// units_manager.cpp:3582-3593
unit->SetEnemy(nullptr);
UnitsManager_SetNewOrder(unit, ORDER_AWAIT, ORDER_STATE_CLEAR_PATH);
unit->ScheduleDelayedTasks(false);
```

— the **only** branch that removes the pursuit order.

### 2.2 Port status

The owner's premise ("no visibility check in `pursue_enemy`") no longer holds — the gate is
present and correct:

```rust
// game-client/crates/max_core/src/unit_order/orders_move.rs:291-299
let can_pursue = target.hits > 0
    && ctx.unit.ammo > 0
    && team != target.team
    && target.orders != UnitOrder::Idle
    && (target.is_visible_to_team(team)
        || target.base_values.get_attribute(crate::unit_values::ATTRIB_SPEED) == 0);
```

`is_visible_to_team` is `UnitInfo::IsVisibleToTeam` (`unit.rs:446-451`), and the base-speed
fallback is the same `ATTRIB_SPEED` constant. The drop branch `:318-326` mirrors
`units_manager.cpp:3582-3593`.

**Remaining divergence (secondary).** The turn-close predicate
`unit_attack_ready_to_fire` (`game/turn_orders.rs:203-233`) re-states the same rule but uses the
**current** `enemy.speed` field instead of the **base** attribute:

```rust
// game/turn_orders.rs:219-225
if enemy.hits == 0
    || enemy.team == unit.team
    || enemy.orders == UnitOrder::Idle
    || (!enemy.is_visible_to_team(unit.team) && enemy.speed != 0)   // current speed
{
    return false;
}
```

`units_manager.cpp:3530` uses `GetBaseValues()->GetAttribute(ATTRIB_SPEED) == 0`. A mobile unit
that has spent all its movement this tick (`speed == 0` now, base `ATTRIB_SPEED > 0`) is treated
as "pursuable blind" by `unit_attack_ready_to_fire` while `pursue_enemy` correctly drops it. The
predicate can therefore hold the turn close (`task_events_pending`, `turn_orders.rs:102-106`)
waiting for a shot that `pursue_enemy` will never fire — the same class of turn-boundary mismatch
the module already documents around `unit_attack_ready_to_fire`.

If the "pursues through fog" symptom is still observed in play, the remaining suspects are the
visibility flag itself (a fog/scan transition that fails to clear `visible_to_team`) — the
`pursue_enemy` gate is correct.

### 2.3 What to change

1. `game-client/crates/max_core/src/game/turn_orders.rs:222` — replace `enemy.speed != 0` with
   the base-speed test, mirroring `units_manager.cpp:3530`:
   `!enemy.is_visible_to_team(unit.team) && enemy.base_values.get_attribute(crate::unit_values::ATTRIB_SPEED) != 0`.
   This makes the turn-close predicate agree with `pursue_enemy`.
2. `game-client/crates/max_core/src/unit_order/orders_move.rs` — **no change**; the visibility
   gate (`:291-299`) is already correct. Only re-verify if the symptom is reproduced that the
   fog transition clears `visible_to_team` (`unit.rs:446-451`) for the moving enemy.

### 2.4 Test idea

- **Unit** (`#[cfg(test)]` in `unit_order_tests.rs`): a mobile pursuer with `MoveToAttack`/
  `ExecutingOrder` and `enemy_unit` pointing at a **mobile, now-invisible** enemy (base
  `ATTRIB_SPEED > 0`, `visible_to_team` cleared) → run `pursue_enemy`, assert the order becomes
  `Await`/`ClearPath` and `enemy_unit` is cleared. The mirror case — an **immobile** invisible
  enemy (base `ATTRIB_SPEED == 0`, e.g. a turret) — must **keep** the order (pursued blind).
- **Unit** for the predicate (`turn_orders.rs`): `unit_attack_ready_to_fire` must return `false`
  for an invisible enemy whose base `ATTRIB_SPEED > 0` even when its current `speed == 0`, and
  `true` for the same enemy when visible and in range.

---

## Appendix A. Verification notes

- Cross-checked first-hand against the Klei Oracle: `access.cpp:1841-1993`,
  `units_manager.cpp:3516-3603 / 4623-4747 / 4847-4956`, `aiattack.cpp:314-471 / 554-680 / 701+`,
  `taskattack.cpp:331-354`, `unitinfo.cpp:2700-2749 / 3829-3889`; and the port files
  `access/attack_targets.rs`, `combat/reactions.rs`, `combat/angles.rs`,
  `ai/attack/attack_capability.rs`, `ai/attack/attack_order.rs`,
  `ai/attack/attack_evaluation.rs`, `ai/tasks/combat/kill_unit.rs`,
  `unit_order/orders_move.rs`, `game/turn_orders.rs`, `unit.rs`. The oracles were not modified.
- Terminology per the glossary: `HOVERING` = "in the air" (airborne), cleared on `Land()`, set on
  `Take()`; "AA" = the anti-air family (`ANTIAIR` turret, `SP_FLAK` mobile AA, `FASTBOAT` escort,
  `FIGHTER`); "pursuit" = the `ORDER_MOVE_TO_ATTACK` order driven by `UnitsManager_PursueEnemy`.
- Open question for QA: reproduce the exact "0 damage" frame — a landed aircraft targeted by a
  ground unit that then takes off (`Take()` sets `HOVERING`) — to confirm the shot lands on the
  cell with no damage before the fix, and that §1.4's guard does not regress the AA path.
