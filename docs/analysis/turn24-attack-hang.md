# Breakdown of two owner defects: "on turn 24 the turns stopped being handed over" and "ATTACKING without a shot"

Date: 2026-12-05. Author: Analyst (DeepSeek v4 Pro). Sources: Interplay Oracle
(primary) — `origins/max-cpp-port` (Klei), the port — `game-client` (commits `41935852`,
`44b7d8e5`, `1a17d71d`, `68427f6e`), the disassembler was not used: the behavior
is fully covered by the C++ oracle. All references are file:line; no code is
quoted.

Related documents: `ai-port-status.md` (the "2026-12-04 (evening)" and
"(evening, 2)" sections — the history of the same fixes), `golden-triage.md`;
the open blocker **QA-SOAK-CLOSE-HANG** (soak quarantine, commit `ad41a609`).

---

## 0. Port fixes under suspicion

| Fix | What it changed | Regression points |
|---|---|---|
| `1a17d71d` | `task_events_pending` started holding the turn close for `Fire`/`Explode` and for a `MoveToAttack`/`ExecutingOrder` that "will fire on the next pass" (`game.rs:2950-2952`, `3034-3064`) | The "will fire" clause is a port addition; the oracle predicate has no such clause (`access.cpp:2273-2280`) |
| `44b7d8e5` | Freezing foreign teams (`order_pass_frozen`, `game.rs:3014-3023`), per-team close drain, `pursue_enemy` 1:1, `renew_attack_orders`, two fixes of close hangs | The freeze exceptions (`Fire`/`Explode`/`Destroy`) produce **frozen foreign particles** |
| `41935852` | speed-per-shot: a shot consumes a share of the speed (`combat.rs:515-534` = oracle `unitinfo.cpp:4195-4211`), after the salvo `speed == 0` | Interaction with `renew_attack_orders` (the `speed > 0` threshold) |
| `68427f6e` | (context) the predicate was made oracle-global, then `44b7d8e5` returned the per-team one per the owner decision 2026-12-04 | Reverted; the build fixes stayed |

---

## 1. BUG 1. "On turn 24 the turns stopped being handed over"

### 1.1 The oracle: what holds the turn handover

The turn handover is the close-drain loop: Turn Based —
`while (Access_AreTaskEventsPending()) GameManager_ProgressTurn();`
(`game_manager.cpp:488-490`), a concurrent round — `:549-558`. The oracle has no
safety net: the loop spins while the predicate is true; every `ProgressTurn` is
one full `ProcessTick(false)` (`game_manager.cpp:2586`).

The predicate `Access_AreTaskEventsPending` (`access.cpp:2270-2319`) walks all
five lists of **all teams** and returns true if there is:

* an order `FIRE`/`EXPLODE`/`ACTIVATE`/`AWAIT_TAPE_POSITIONING`/`AWAIT_DISABLE_UNIT`/
  `AWAIT_STEAL_UNIT`/`AWAIT_SCALING` in any state, the state `DESTROY`
  (`:2273-2276`);
* movement not in `EXECUTING_ORDER`: `MOVE`/`MOVE_TO_UNIT`/`MOVE_TO_ATTACK`
  (`:2277-2279`), plus the generic `ORDER_STATE_INIT` clause (`:2280`);
* the special `NEW_ORDER` handling (`:2281-2300`): a player's team unit without a
  path request and without a path re-requests the path or is moved to
  `ISSUING_PATH`, a group — through `Access_ProcessNewGroupOrder`; an air unit —
  through `Access_ProcessGroupAirPath`; otherwise — `Paths_RequestPath`;
* a non-empty `UnitsManager_DelayedAttackTargets[team]` for **any** team
  (`:2308-2312`).

A "hung task" = a unit in a state the order machine never leaves: the predicate
is then true forever, and the `:488-490` loop never ends — this is exactly what
is observed as "the turns stopped being handed over". The oracle relies on every
state transitioning to the next within a finite number of passes (aiming — a
bounded number of angle steps, recoil — a frame counter, growth/shrink — the
`scaler_adjust` counter, the tape — the `moved` counter, the route — spending
`speed` down to zero).

### 1.2 The port: the same construction

* the drain opens in `end_local_turn_with_timer` (`universe.rs:2434-2467`):
  packet `06` (`refresh_orders`), the `END_TURN` phase, `begin_end_turn_movement`;
* the app ticks while `turn_close_pending()` (`local.rs:2000-2011`,
  `universe.rs:1399-1403`, `2475-2477`) — with no pass limit;
* the predicate is `task_events_pending` (`game.rs:2920-2983`), **only the units
  of the closing team** (owner decision 2026-12-04, `game.rs:2925-2929`); the
  clauses: the orders `:2933-2946` (oracle ones), "will fire on the next pass"
  `:2950-2952`, the builder's route `:2954-2960` (a port addition),
  `delayed_attack_targets[team]` `:2966-2972`, `units_active[team]` `:2974-2980`;
* the drain pass counter — `closing_turn_passes` (`game.rs:2803-2808`,
  `universe.rs:2489-2491`) — a ready-made trace for diagnostics;
* the app log marker — "End Turn: waiting for units to finish moving"
  (`hud.rs:2069-2075`).

### 1.3 Candidates "holding the turn forever" in the port (THE LIST)

| # | State/clause | Converges? | Status and references |
|---|---|---|---|
| 1 | `Fire` without a target / any `Fire` state | Yes | `process_order_fire` (`unit_order.rs:2887-2933`) = `units_manager.cpp:2781-2825`; aiming converges within ≤7 passes (`combat.rs:674-719` = `unitinfo.cpp:5207`), recoil — a counter (`combat.rs:544-557`), `restore_orders` returns the order (`unit_order.rs:205-220` = `unitinfo.cpp:3783-3801`); `PendingAttacks` is drained when `OrdersPending` is absent (`game.rs:2516-2518` = `units_manager.cpp:1884-1929`); particle units set `OrdersPending` (`unit_order.rs:4431-4434` = `units_manager.cpp:3268-3271`) — bounded by the flight time |
| 2 | Movement in `NEW_ORDER` without a path / with a stale path | Yes (after `44b7d8e5`) | The path re-request and the group barrier (`unit_order.rs:2608-2629`); a search failure → `blocked_on_path_request` (`pathfinding.rs:240-255`, `unit_order.rs:358-372` = `unitinfo.cpp:3628-3652`); `MOVE_TO_ATTACK` in range without a path → `ExecutingOrder` (`pathfinding.rs:240-252`) |
| 3 | `AwaitScaling` / building growth | Yes (after `44b7d8e5`) | The fix of the degenerate `prior == IDLE/BUILDING_READY` (`building_ready`, `unit_order.rs:3403-3497`) and of the `AwaitScaling`-into-itself parking (`unit_order.rs:4164-4204`); the `scaler_adjust` counter is bounded |
| 4 | `AwaitTapePositioning` | Yes (after `68427f6e`) | The tape is bounded (`position_in_tape`, `unit_order.rs:849-928`); the builder outside the tape no longer sticks (`site_covers_builder` + the refusal in `apply_packet_08`) |
| 5 | `AwaitDisableUnit`/`AwaitStealUnit` | Yes | A 16-step shake → `ExecutingOrder` → attempt → `Await` (`unit_order.rs:4214-4261`) |
| 6 | `delayed_attack_targets` / `units_active` (baton) | Yes | `assess_attacks` round-robin over all teams (`combat.rs:968-1016` = `units_manager.cpp:4490-4611`) → `clear_delayed_reactions` (`game.rs:2465-2487` = `units_manager.cpp:3456-3466`); the baton is cleared at the start of every pass (`game.rs:2503-2504` = `units_manager.cpp:1867-1869`) |
| 7 | `Sentry` | Not in the predicate | The oracle's generic `INIT` clause is deliberately not ported — the driver sends `Sentry`/`INIT` (`game.rs:2912-2919`); sentry does not change the state (`unit_order.rs:3901-3911` = `units_manager.cpp:3029-3041`) |
| 8 | **"Will fire on the next pass" + a frozen foreign particle** | **NO** | The main candidate, breakdown below |
| 9 | The builder's route + a foreign missile pin | **NO** (a special case of #8) | Breakdown below |

#### Candidate #8 (main): the closing team's salvo + a frozen foreign missile

The chain:

1. `44b7d8e5` froze foreign orders (`order_pass_frozen`, `game.rs:3014-3023`),
   but **excluded** the engine combat states: a foreign `Fire` (sentry reaction),
   `Explode`/`Destroy`. This is deliberate — a sentry must respond to movement
   (`ai-port-status.md`, "evening, 2", item 1).
2. A foreign sentry's reaction issues `Fire` (`check_reaction`,
   `combat.rs:801-828` = `units_manager.cpp:4709-4747`) during another team's
   active turn — including **directly in the close drain**: `assess_attacks`
   walks all teams (`combat.rs:912-945`).
3. If the sentry is armed with missiles, `prepare_fire` spawns a particle unit
   **of the foreign team** with the `Move` order (`combat.rs:570-628` =
   `unitinfo.cpp:4788-4803`).
4. The particle is not `Fire`/`Explode`, so `order_pass_frozen` **freezes** it
   (`game.rs:3019-3022`): the whole active turn and the whole drain it hangs in
   the air, its pass is skipped (`game.rs:2553-2555`), no movement budget is
   issued to it (`game.rs:2819-2823`). It unfreezes only on its own team's turn —
   which will not come until the current one closes.
5. The `pursue_enemy` fire branch is blocked **globally**: the particle list is
   non-empty — nobody fires (`unit_order.rs:2746-2756`, the gate `:2749`; the
   oracle — `units_manager.cpp:3566-3569`, likewise without a team distinction).
6. The predicate meanwhile counts the closing team's attacker as "ready to
   fire": the `unit_attack_ready_to_fire` clause (`game.rs:2950-2952`,
   `3034-3064`, fix `1a17d71d`) mirrors the conditions of the `PursueEnemy` fire
   branch, but **without the particle gate**. The predicate is true, the shot is
   impossible — the drain never ends (`universe.rs:1399-1403` keeps ticking,
   there is no limit).

Why the oracle does not hang in the same position: (a) the oracle has no freeze —
`ProcessTick` processes all lists, the foreign missile **flies to the end** in
the drain, the gate opens, the salvo plays out; (b) the oracle predicate has no
`MoveToAttack`/`ExecutingOrder` clause at all (`access.cpp:2273-2280`) — even
with a stuck particle the oracle would close the turn and the salvo would play
out later.

The typical "turn 24" picture: mid-match, the AI has missile units, a sentry
responded to another team's movement — the missile hung, the active team's salvo
stalled, the turn close never ends. Before turn 24 the defect does not show,
because it needs the combination "a foreign sentry's missile reaction + an
attacker in range with remaining shots on the closing team".

The trace signature: `closing_turn_passes` grows without a bound; the particle
list is non-empty and contains a foreign team's unit (missile/trail) with
`parent_unit` — a foreign sentry; the closing team has a
`MoveToAttack`/`ExecutingOrder` with `shots > 0` in the target's range; the app
log endlessly prints "End Turn: waiting for units to finish moving"
(`hud.rs:2071-2072`).

#### Candidate #9: the builder's route + a foreign missile pin (the same root)

`route_pending` (`game.rs:2954-2960`) — a port addition (the oracle predicate has
no clause for `ORDER_BUILD`, `access.cpp:2273-2280`). Path execution is blocked
while the unit is "engaged" (`is_engaged` — an attack pin or an infiltrator's
hold: `unit_order.rs:1471-1473` = `unitinfo.cpp:1638-1639`; the port
`access.rs:1209-1211` = `units_manager.cpp:1422-1426`). The pin is held by a
**flying missile** aimed at the unit. If this missile is a frozen foreign
particle (candidate #8), the closing team's builder stays in `InProgress` with a
path — `route_pending` is true forever. In the oracle the missile flies to the
end, the pin lifts, and the oracle would not count the builder in the predicate
anyway.

### 1.4 How to localize (the turn-close trace on turn 24)

1. Reproduce the match up to turn 24 (an auto-run/replay); at the hung close
   record `closing_turn_passes` (`universe.rs:2489-2491`) — if it grows without
   stopping, the drain does not converge.
2. Dump each clause of `task_events_pending` (`game.rs:2920-2983`): which one
   exactly returns true (order/state, "will fire", route, delayed targets,
   baton).
3. Dump the particle list **with each particle's team** and its `parent_unit`;
   dump the closing team's units (`orders`/`state`/`shots`/`speed`/`enemy_unit`);
   dump the `delayed_attack_targets` and `units_active` of all teams.
4. The expected candidate #8 picture: a foreign particle in the list + an
   attacker in range with `shots > 0`; candidate #9: a builder with a path and a
   pin from a foreign missile.
5. Cross-check with the oracle: the same position in Klei (the same team order,
   the same units) — the missile flies to the end in the drain, the salvo plays
   out, the turn is handed over.
6. If the picture is different (e.g. `AwaitScaling`/`NEW_ORDER`) — return to the
   §1.3 table: rows 2–7 have ready fixes and tests, rows 8–9 do not.

---

## 2. BUG 2. "ATTACKING without a shot"

### 2.1 The attack machine in the oracle

`ORDER_MOVE_TO_ATTACK` → `UnitsManager_PursueEnemy` (`units_manager.cpp:3516-3603`)
→ in range with `shots > 0` — the `UnitsManager_Units[team]` baton + the delayed
reaction flag (`:3570-3574`) → `UnitsManager_CheckDelayedReactions` (`:4888-4921`)
moves the unit to `ORDER_FIRE`/`INIT` (`:4910`) → `UnitsManager_ProcessOrderFire`
(`:2781-2825`): `INIT` → the `PendingAttacks`/`ATTACK_PENDING` queue, then
`ATTACK_BEGINNING` → `AimAtTarget` (`unitinfo.cpp:5207`) → `PrepareFire`
(`unitinfo.cpp:4709-4822`: ammo and shot consumption — `:4805-4818`, for missile
units — particle spawning `:4788-4803`) → `FIRE_IN_PROGRESS` → `ProgressFire`
(`:4824-4865`: at the recoil end — `Attack` + `RestoreOrders` `:4849`) → back to
`MOVE_TO_ATTACK`/`EXECUTING_ORDER` → the next `PursueEnemy` pass — this is how a
salvo of `ATTRIB_ROUNDS` shots goes in one turn.

### 2.2 The conditions "the unit REACHED the firing spot and does NOT fire" (oracle)

| Condition | Behavior | Reference |
|---|---|---|
| Not in the `PursueEnemy` branch: the order/state are wrong, `delayed_reaction` != 0 (waiting for its own missile), the baton is held by another unit of its team | The shot is postponed | `units_manager.cpp:3519-3520` |
| Invalid target: `hits == 0`, the attacker's `ammo == 0`, a same-team target, an `IDLE` target, a target invisible **and** moving | The order is **reset** to `AWAIT`/`CLEAR_PATH` — "standing without a shot" is also explained by this | `:3528-3530`, `:3582-3593` |
| The attacker is a computer or a stationary unit out of range; the team is eliminated | No pursuit | `:3531-3538` |
| Out of range, but the approach is not performed on this pass (the target is moving and did not stop) | The order is kept, a retry on the next pass | `:3546-3562` |
| `shots == 0` — the turn's shot budget is spent | The order is kept until the next turn (`UpdateProduction` restores) | `:3565`, `:3577-3579`; `unitinfo.cpp:2939-2954` |
| **At least one particle is in flight (of any team)** | The shot is postponed globally | `units_manager.cpp:3566-3569` |
| `OrdersPending` (a shot animation, a flying particle) | The `PendingAttacks` queue and `AssessAttacks` wait | `units_manager.cpp:1884-1929`, `:3268-3271` |

### 2.3 The link to the new port fixes

**Freezing inactive teams (`order_pass_frozen`, `44b7d8e5`).** The main suspect.
A foreign missile sentry's reaction during the active turn spawns a foreign
team's particle; the particle freezes (see §1.3, candidate #8) and hangs the
whole turn. The particle gate in `pursue_enemy` does not distinguish teams
(`unit_order.rs:2746-2756`; the oracle — the same, `units_manager.cpp:3566-3569`),
so **all** the active team's attackers that reached the firing spot do not fire
for the whole turn. The oracle has no freeze — the missile flies to the end in
the same turn and the gate opens. Result: "ATTACKING without a shot" — the same
root as bug 1, but in the active-turn phase where the predicate is not yet
involved. The existing TB sentry reaction test uses a tank without missiles
(`turn_based_combat.rs::a_turn_based_sentry_fires_all_of_its_rounds_at_a_moving_target`)
and does not catch the defect.

**Speed-per-shot (`41935852`).** `update_info_display` (`combat.rs:515-534`) is an
exact port of `unitinfo.cpp:4195-4211`, called from `prepare_fire` for
non-`MOVE_AND_FIRE` in turn-based mode (`combat.rs:636-641` =
`unitinfo.cpp:4812-4818`). After the salvo's last shot `speed == 0`.
`renew_attack_orders` requires `speed > 0` (`access.cpp:1186-1189`; the port
`game.rs:3160-3167`) — the approach is not renewed in the drain. This is **1:1
with the oracle**, not a regression; the resumption happens after the
`speed`/`shots` restoration at the next turn's start (`game.rs:3531-3548` =
`unitinfo.cpp:2939-2954`). It is exactly the restoration that must be checked:
if it does not run for some unit, "the shot is already spent" becomes eternal
and the unit stands without a shot every turn.

**`RenewAttackOrders` / INIT transition (`44b7d8e5`).** A stopped movement/attack
order (`ExecutingOrder`, `speed > 0`, `engine == 2`) in `refresh_orders` (packet
`06`, `events.rs:686`; oracle `game_manager.cpp:865-866`) transitions to `INIT`,
and the close drain plays out the approach and the salvo remainder on its own
turn (`game.rs:3110-3119`, `3140-3170`). Risks: (a) a unit stopped with
`speed == 0` and a route remainder is renewed only on the next turn — check that
`move_to` is updated and the path is re-requested, not "hanging" on a stale
point (`pathfinding.rs:97-111`, `240-252`); (b) the renewed `INIT` order holds
the drain through the movement clause (`state != ExecutingOrder`) — together
with candidate #8 this widens the hang surface.

---

## 3. Conclusions

### 3.1 Bug 1: the probable root

**A coupling of two fixes**: the "will fire on the next pass" clause
(`1a17d71d`, `game.rs:2950-2952`, `3034-3064`) + freezing foreign teams with the
`Fire` exception (`44b7d8e5`, `game.rs:3014-3023`). The exception lets a foreign
missile sentry launch a missile on a foreign turn; the missile (the `Move`
order) freezes and hangs the whole turn; the global particle gate in the
`pursue_enemy` fire branch (`unit_order.rs:2749`) makes the shot impossible, and
the predicate does not account for this gate — the close drain never ends. A
secondary manifestation of the same root — the builder's `route_pending` + a
foreign missile pin (§1.3, candidate #9). The oracle does not hang in either
position: particles always fly (no freeze), and the "will fire" and
`ORDER_BUILD`-route clauses are absent from its predicate (`access.cpp:2273-2280`).

**What the Developer must check:**

1. On the turn-24 repro — the §1.4 trace: which `task_events_pending` clause is
   true, each particle's team, the particle's `parent_unit`, `closing_turn_passes`.
2. `unit_attack_ready_to_fire` (`game.rs:3034-3064`) vs the `pursue_enemy` fire
   branch (`unit_order.rs:2746-2756`): the gates must match — the particle gate
   (`unit_order.rs:2749`) is missing now.
3. `order_pass_frozen` (`game.rs:3014-3023`): the fate of a foreign team's
   particle units (they freeze for the whole turn — in the oracle they always
   fly).
4. `route_pending` (`game.rs:2954-2960`) + `is_engaged`/pin: the close must not
   wait for a builder "held" by a foreign frozen missile.

**Regression tests:**

1. Integration (`tests/turn_based_combat.rs`): a RED missile sentry responds to
   GREEN's movement; GREEN has an attacker in range with `rounds > 1`; the GREEN
   turn close — assert the drain ends within a bounded number of passes
   (`closing_turn_passes`), the missile flies to the end, both salvos are fired.
   Currently — the hang repro.
2. Unit: `unit_attack_ready_to_fire` returns false with a non-empty particle
   list (the mirror of `unit_order.rs:2749`).
3. Integration: after the turn close the particle list contains no foreign
   missiles (a particle must not survive the whole active turn).
4. Integration: a closing team's builder held by a flying foreign missile's pin —
   the close does not hang.
5. QA: return the soak from the quarantine (ticket QA-SOAK-CLOSE-HANG,
   `ad41a609`) with missile units in the AI armies; the marker — the endless log
   "End Turn: waiting for units to finish moving" (`hud.rs:2071-2072`).

### 3.2 Bug 2: the probable root

**The same frozen foreign projectile**, but in the active-turn phase: the
particle gate in the fire branch is global, the foreign reaction missile hangs
the whole turn → the active team's attackers that reached the firing spot do not
fire (`order_pass_frozen`, `44b7d8e5` + `unit_order.rs:2749`; the oracle —
`units_manager.cpp:3566-3569` without the freeze). The other oracle causes ("the
shot is already spent", the target invisible/`IDLE`/dead → the order reset, the
baton held, the own missile in flight — §2.2) must be **distinguished by
tracing**, not taken for a regression: that is the oracle's regular behavior.
`41935852` (speed-per-shot) and `renew_attack_orders` — checked 1:1 with the
oracle; only the `speed`/`shots` restoration at the turn start
(`game.rs:3531-3548`) and the path re-request by the renewed order must be
checked.

**What the Developer must check:**

1. The `pursue_enemy` trace on the repro: which gate exactly rejected the shot
   (particles / baton / `shots` / invalid target / range) — by the branches of
   `unit_order.rs:2667-2761`.
2. Each particle's team in the list at the "ATTACKING without a shot" moment —
   a foreign reaction missile with `parent_unit` — a foreign sentry is expected.
3. The `speed`/`shots` restoration for **all** the team's units on turn 24
   (`game.rs:3228-3243`, `3531-3548`).
4. The shot position and range cross-check with the oracle for 2×2 targets
   (`access.rs:638-674` = `access.cpp:409+`; `access.rs:1214-1248` =
   `units_manager.cpp:4847-4886`).

**Regression tests:**

1. Extend the existing sentry test with a missile sentry type: a foreign
   reaction in TB must fire its salvo and **fly to the end** in the same turn.
2. An active team's attacker in range + a foreign missile in flight: after its
   fall the attacker's salvo plays out in the same turn (currently — it stands).
3. A salvo + speed-per-shot: `speed == 0` after the last shot,
   `renew_attack_orders` does not renew, the restoration at the turn start, a
   repeated salvo on the next turn.
4. An invalid target (invisible and moving / `IDLE` / dead): the order resets to
   `AWAIT`/`CLEAR_PATH` — locks the oracle behavior against a false "ATTACKING
   without a shot".

### 3.3 Owner forks (on candidate #8)

1. **Do not freeze foreign particles** (a missile/trail is an engine combat
   object, like `Fire`/`Explode`, not a player order): the oracle behavior (the
   projectile always flies), both bugs close with one exception.
2. **Mirror the particle gate in the predicate** (`unit_attack_ready_to_fire` +
   `route_pending`): the salvo/build play out on the next turn — a deviation
   from the "salvo in one turn" decision (`1a17d71d`), needs re-confirmation.
3. **Restrict the reactions in the close drain to the own team** (`assess_attacks`
   only for the closing team): does not cure the active-turn reaction, bug 2
   remains.

The Analyst's recommendation: option 1 (return to the oracle), with the §3.1
(items 1–3) and §3.2 (items 1–2) regression tests.
