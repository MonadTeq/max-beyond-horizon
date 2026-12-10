# Infiltrator actions oracle — five behaviours

Status: **analysis** (the oracle record and the port-gap analysis).

Scope: the end-to-end stealth action of the infiltrator
(`COMMANDO`, `origins/max-cpp-port` `ResourceID::COMMANDO` = `0x42`) — the target
shake while the action runs, the success and failure notices, the pursuit drop
and the Stop button of the unit menu. The terminology follows
`docs/domain-map.md` and `docs/object-classifier.md`; the Klei Oracle is the C++
port (`origins/max-cpp-port/`), the Interplay Oracle is read-only cross-check.

Summary:

| # | Behaviour | Port status |
|---|---|---|
| 1 | Target shake on capture/disable | ported (simulation + render offset) |
| 2 | Success notice (text + voice) | ported |
| 3 | Failure notice (text + voice) | ported |
| 4 | Pursuit drops on attack-range exit | ported 1:1, pinned by a test |
| 5 | Stop button in the unit menu | ported, pinned by a test |

The two former gaps are closed: §1 now draws the shake (`sabotage_shake_offset`)
and §3 now emits the failure report, message and voice. The action itself has no
dedicated sound in the oracle — the audio of §2/§3 is the outcome voice only.

---

## 1. Target shake on capture/disable

### Oracle

The infiltrator does not shake itself; it shakes its **target** (the parent) for
the whole action, *before* the success/failure roll. The shake is a pure sprite
offset — there is **no dedicated sound** (the only audio of the action is the
outcome voice of §2/§3).

* **drive** — `UnitsManager_ProcessOrderAwaitDisableStealUnit`
  (`units_manager.cpp:3189-3224`). The order state machine is
  `INIT` (shrink the saboteur) → `IN_PROGRESS` (shake the target) →
  `EXECUTING_ORDER` (roll the action):
  * `ORDER_STATE_INIT` — `SetOrderState(IN_PROGRESS)` and
    `UnitsManager_ScaleUnit(unit, ORDER_STATE_SHRINK)` (`:3195-3199`);
  * `ORDER_STATE_IN_PROGRESS` — `unit->GetParent()->ShakeSabotage()` (`:3215`);
    when the parent's `shake_effect_state` wraps back to `0`, the order advances
    to `EXECUTING_ORDER` and the saboteur expands (`:3217-3221`);
  * `ORDER_STATE_EXECUTING_ORDER` — `UnitsManager_AttemptStealthAction(unit)`
    and, on success, `CaptureUnit`/`DisableUnit` (`:3201-3212`).
* **the shake** — `UnitInfo::ShakeSabotage` (`unitinfo.cpp:4680-4700`):
  `++shake_effect_state; shake_effect_state &= 0x0F;` — a 16-step cycle. Unless
  the unit is a `BUILDING`, every step offsets the draw zones by
  `±DIRECTION_OFFSETS[shake_effect_state / 2]`, alternating the sign on odd/even
  steps (`shake_effect_state & 0x01`). `DIRECTION_OFFSETS` is the 8-way compass
  table (`path.hpp:51-52`).
* **the offset** — `UnitInfo::OffsetDrawZones` (`unitinfo.cpp:686-698`) shifts
  `x`/`y` and the sprite/shadow bounds by the offset.
* **interruption** — `UnitInfo::FinishShakeSabotage` (`unitinfo.cpp:4702-4707`)
  runs the cycle to its end so the offsets sum to zero;
  `UnitsManager_ProcessOrder` (`units_manager.cpp:3257-3260`) finishes the shake
  when the infiltrator that held the target is gone
  (`UnitsManager_IsEngagedByInfiltrator`, `units_manager.cpp:1408-1420`).

The shake therefore runs **16 order ticks** regardless of the outcome; the
success/failure is decided only after the cycle completes.

### Port status

The **simulation** is ported 1:1: `UnitInfo.shake_effect_state` (`max_core`
`unit.rs:260`), the save/load round-trip (`save/writer_units.rs:105`,
`save/reader_units.rs:125`), the `IN_PROGRESS` increment
`parent.shake_effect_state = parent.shake_effect_state.wrapping_add(1) & 0x0F`
and the wrap-to-`0` → `EXECUTING_ORDER` transition
(`unit_order/orders_misc.rs:185-207`), and the orphan cleanup
(`orders_misc.rs:370-373`).

The **render** is **not** ported. `max_app` has no `shake_sabotage` /
`shake_effect_state` reference; `render/sprites.rs` only applies the hover bob of
`ShakeWater`/`ShakeAir` (`anim.rs:247-272`). The target's sprite therefore stands
still while `shake_effect_state` advances in the state.

### Implemented

`max_app::render::sabotage_shake_offset` turns `shake_effect_state` into
`±DIRECTION_OFFSETS[shake_effect_state / 2]` — positive on odd states, negative
on even ones — and skips state `0` and `BUILDING` targets, exactly as
`OffsetDrawZones` does (`unitinfo.cpp:4685-4696`). `App::draw_units` adds the
offset to the sprite anchor next to the hover/sea bob. The counter is advanced by
the simulation, so this stays presentation-only; `dt = 0` leaves the state
frozen, so the golden frames do not drift. The unit test
`the_sabotage_shake_offset_follows_shake_sabotage` pins the table, the sign and
the building exclusion.

---

## 2. Successful action → notice (text + voice)

### Oracle

A successful capture/disable is reported to **two** players.

* **attacker's client** — `GameManager_NotifyEvent(unit, 2 | 3)`
  (`game_manager.cpp:3445-3527`), called by `UnitsManager_CaptureUnit`
  (`units_manager.cpp:4344-4345`) / `UnitsManager_DisableUnit`
  (`units_manager.cpp:4415-4416`):
  * capture — `_(3206)` «%s has been captured!» + `PlayVoice(V_M243, V_F243)`
    (`game_manager.cpp:3489-3494`); `3206` = `language.json:1404`;
  * disable — `_(20c3)` «%s has been disabled!» + `PlayVoice(V_M249, V_F249)`
    (`game_manager.cpp:3496-3501`); `20c3` = `language.json:1412`.
  * `NotifyEvent` appends « Press F1.» (`_(c719)`, `language.json:1436`) to the
    message (`game_manager.cpp:3518-3520`).
* **victim's client** — drawn directly, no « Press F1.» suffix:
  * capture — `_(8c00)` «Enemy unit captured.» + `PlayVoice(V_M239, V_F242)`
    (`units_manager.cpp:4347-4350`); `8c00` = `language.json:8484`;
  * disable — `_(ea13)` «Enemy unit disabled for 1 turn.» when
    `turns_disabled == 1`, else `_(836d)` «Enemy unit disabled for %i turns.»
    (sprintf of `turns_disabled`) + `PlayVoice(V_M244, V_F244)`
    (`units_manager.cpp:4418-4433`); `ea13` = `language.json:8492`,
    `836d` = `language.json:8500`.

`PlayVoice(id1, id2)` randomises one variant inside the range
(`sound_manager.cpp:556-603`). The `V_*` ids are resource-table entries
(`resourcetable.hpp:1000-1013`): `V_M243`=`0x3D5`, `V_F243`=`0x3D6`,
`V_M239`=`0x3D1`, `V_F242`=`0x3D4`, `V_M249`=`0x3DB`, `V_F249`=`0x3DC`,
`V_M244`=`0x3D7`, `V_F244`=`0x3D8`.

### Port status

Ported. The success is pushed as `SabotageReport` by `capture_unit` /
`disable_unit` (`combat/stealth.rs:154-160`, `223-229`; type
`game/types.rs:93-115`), drained into `GameEvent::Sabotage` and turned into the
message + voice by `App::report_sabotage` (`max_app` `sounds.rs:125-165`):

* attacker — «{name} has been captured!» → `Sfx::CaptureAttacker` (`V_M243`) /
  «{name} has been disabled!» → `Sfx::DisableAttacker` (`V_M249`);
* victim — «Enemy unit captured.» → `Sfx::CaptureVictim` (`V_M239`) /
  «Enemy unit disabled for {1|N} turns.» → `Sfx::DisableVictim` (`V_M244`);
* a third party hears nothing (`sounds.rs:155-159`).

The `Sfx` tags and the `V_*` mapping are in `max_app` `sfx.rs:84-188`
(the comment documents the `PlayVoice` randomisation as "the port plays the
first id"). `tests/sabotage_notice.rs` pins the success paths.

### Implemented

The core message/voice is ported as described. The attacker-side line now
carries the `NotifyEvent` suffix « Press F1.» (`_(c719)`,
`game_manager.cpp:3518-3520`); the victim-side line does not, because it is
drawn directly without `NotifyEvent`. `PlayVoice`'s variant randomisation stays
deliberately collapsed to the first id (documented in `sfx.rs`). The success
text is unconditional; the voice is queued as `Sfx` data and is only rendered by
the sound-enabled player (`AudioPlayer` is a silent no-op without the `sound`
feature), so a default/headless build keeps the messages and compiles unchanged.

---

## 3. Failed action → notice (text + voice)

### Oracle

A failed action is reported differently by target state, and **the voice is on
both sides** (unlike the success case).

* **already-disabled target** (`parent->GetOrder() == ORDER_DISABLE`) — the
  saboteur's client only, **no voice** (`units_manager.cpp:4287-4299`):
  * steal — `_(1141)` «Unable to capture enemy unit.» (`language.json:8452`);
  * disable — `_(1c5c)` «Unable to disable enemy unit.» (`language.json:8460`).
* **reveal** (target not yet disabled) — `UnitsManager_AttemptStealthAction`
  (`units_manager.cpp:4301-4332`):
  * `SpotByTeam(parent->team)` + `Access_DrawUnit` + `RefreshScreen`
    (`:4302-4306`);
  * **victim's client** — `GameManager_NotifyEvent(parent, 4 | 5)`
    (`:4308-4315`), `game_manager.cpp:3503-3515`:
    * steal — `_(f900)` «Attempt to capture %s!» + `PlayVoice(V_M012, V_F012)`
      (`language.json:1420`);
    * disable — `_(eb6c)` «Attempt to disable %s!» + `PlayVoice(V_M012, V_F012)`
      (`language.json:1428`);
  * **saboteur's client** — direct draw + one voice (`:4316-4327`):
    * steal — `_(f876)` «Unable to capture enemy unit.» (`language.json:8468`);
    * disable — `_(a939)` «Unable to disable enemy unit.» (`language.json:8476`);
    * `PlayVoice(V_M007, V_F012)` for both.

Voice ids (`resourcetable.hpp:1000-1005`): `V_M007`=`0x3CB`, `V_F012`=`0x3D0`,
`V_M012`=`0x3CF`.

### Port status

**Not ported.** `attempt_stealth_action` (`combat/stealth.rs:107-139`) resolves
failure in the `else` arm (`:130-138`) with only
`spot_by_team` + `set_visible_to_team` + `add_to_delayed_reaction_list`; it
pushes **no** `SabotageReport`, draws **no** message and plays **no** voice.
`SabotageReport` documents itself as "a successful sabotage action"
(`game/types.rs:93-101`), and `sfx.rs` has no `Sfx` for `V_M007`/`V_M012` — the
only `V_*` voices are the success ones of §2.

### Implemented

1. `attempt_stealth_action`'s failure branches push
   [`max_core::game::SabotageFailureReport`] (`attacker`, `team`, `unit_type`,
   `captured`, `already_disabled`); the facade drains it as
   `GameEvent::SabotageFailed`. It is a UI report and never part of the
   snapshot/CRC.
2. `App::report_sabotage_failed` renders the side-correct notice:
   * victim → «Attempt to capture {name}! Press F1.» / «Attempt to disable
     {name}! Press F1.» + `V_M012` (the `NotifyEvent` suffix included,
     `game_manager.cpp:3518-3520`);
   * saboteur (revealed) → «Unable to capture enemy unit.» / «Unable to disable
     enemy unit.» + `V_M007`;
   * already-disabled → the «Unable to …» line with **no** voice, saboteur only.
3. `sfx.rs` carries the two `Sfx` variants (`V_M007` → `SabotageFailedAttacker`,
   `V_M012` → `SabotageAttemptVictim`) and marks them `is_voice` (they obey
   `disable_voice`). The text lines are unconditional; the voice queue is
   consumed only by the `sound`-feature player.

`tests/sabotage_notice.rs` pins all three failure sides plus the existing success
sides; `combat_tests.rs` pins the report itself (revealed and already-disabled).

---

## 4. Pursuit stops when the target leaves the attack range

### Oracle

`UnitsManager_PursueEnemy` (`units_manager.cpp:3516-3603`) drives a
`ORDER_MOVE_TO_ATTACK` unit whose order is `EXECUTING_ORDER` and whose team has
no active attacker. The reach is **the weapon attack range**, never the scan:

* `unit_range = unit->GetBaseValues()->GetAttribute(ATTRIB_RANGE)` (`:3522`).
* **keep gate** (`:3528-3530`) — the enemy is kept only while
  `hits > 0 && ammo > 0 && team != enemy && order != IDLE &&
  (IsVisibleToTeam(team) || !ATTRIB_SPEED)`. Visibility (the scan) is only the
  *mobile* keep gate; an immobile target (a turret/building) is pursued blind.
* **drop on reach exit** (`:3531-3538`) — for a **computer** or a **stationary**
  (`!ATTRIB_SPEED`) attacker, `Access_GetSquaredDistance(unit, position) >
  unit_range * unit_range` drops the enemy (`enemy_unit = nullptr`), as does an
  eliminated team.
* **re-approach** (`:3546-3562`) — while the enemy is valid but beyond
  `unit_range`, and the approach condition holds (`!path || move_to !=
  enemy.grid`, and the enemy is not moving or has settled), the attacker
  re-paths: `SetOrder(AWAIT)` + `SetNewOrder(MOVE_TO_ATTACK, MOVE_INIT)` (a
  `TEAM_TYPE_REMOTE` attacker just returns `false`).
* **fire** (`:3564-3579`) — `shots > 0 && Access_IsWithinAttackRange(unit,
  position, unit_range)` queues the delayed reaction.
* **abandon** (`:3582-3593`) — a null enemy (dead, invisible-mobile, idle, or
  out of reach for computer/stationary) is the only branch that removes the
  order: `SetEnemy(nullptr)` + `SetNewOrder(AWAIT, CLEAR_PATH)` +
  `ScheduleDelayedTasks(false)`.

### Port status

Ported 1:1 in `pursue_enemy` (`unit_order/orders_move.rs:269-375`): the guard
(`:270-276`), `unit_range = ATTRIB_RANGE` (`:283-286`), the keep gate
(`:297-305`), the computer/stationary reach drop (`:316-319`), the re-approach
(`:351-357`), the fire branch (`:360-370`) and the abandon branch
(`:333-341`). The `Access_IsWithinAttackRange` helper (`access/passability.rs:316`)
uses `(range * 64)²` against the Euclidean cell distance, matching
`access.cpp:395`. The behaviour is frozen by `unit_order_tests.rs:2675-2912`
and the owner-defect tests for b/1 (aircraft take-off) and b/2 (pursue-blind).

### Verified

Nothing in the reach threshold — the port keys the drop and re-approach on
`ATTRIB_RANGE` (attack range), not the scan. The new test
`a_computer_pursuit_stops_when_the_target_leaves_the_attack_range` keeps a
visible target far beyond `ATTRIB_RANGE` and asserts the drop to
`AWAIT`/`CLEAR_PATH` (`units_manager.cpp:3531-3538`, `:3582-3593`). Two minor,
unrelated notes only:

* the re-approach branch calls `pathfinding::request_path` directly instead of
  the oracle's `SetNewOrder(MOVE_TO_ATTACK, MOVE_INIT)` and does not re-check
  `TEAM_TYPE_REMOTE` inline — confirm the remote path is a no-op at this layer
  (it is handled in `init_unit_path`, `orders_move.rs:423-426`);
* `get_attack_position` (`access/movement_transport.rs:157-195`) leaves the
  `CONSTRCT`-under-`BUILD` case as a P5 simplification (the oracle resolves the
  construction utility, `units_manager.cpp:4848-4854`).

---

## 5. Stop button in the unit menu

### Oracle

The unit popup menu (`popup->init(unit, &GameManager_PopupButtons)`,
`game_manager.cpp:3559-3649`) is built by the `UnitsManager_Popup_Init*`
callbacks; the generic **Stop** item is in `UnitsManager_Popup_InitCommons`
(`units_manager.cpp:543-586`):

* **shown when** the unit has a plotted route — `unit->path != nullptr &&
  order != ORDER_CLEAR && order != ORDER_BUILD` (`units_manager.cpp:561-563`).
  Caption `_(6c45)` «stop» (`language.json:8028`), hotkey `'7'`.
* **action** — `UnitsManager_Popup_OnClick_Stop` (`units_manager.cpp:513-516`):
  `UnitsManager_SetNewOrder(unit, ORDER_AWAIT, ORDER_STATE_CLEAR_PATH)` —
  cancels the current order and clears the path.

The order-specific "stop" variants (builder `StopBuild`, bulldozer `StopRemove`,
power `PowerOff`, …) are separate items; the generic Stop is only the
route-cancelling one.

### Port status

Ported. `init_commons` (`max_app` `unitmenu/init.rs:122-196`) registers the
item on the same condition — `unit.path.is_some() && order != Clear && order !=
Build`, caption `"stop"`, hotkey `'7'` (`:154-157`). The handler issues
`Await`/`ClearPath` (`menus_unit.rs:331-352`). Pinned by
`unitmenu_tests.rs:103-124` (`stop_appears_only_with_path`) and
`tests/hotkeys.rs:195-206` (key `7` → `Await`/`ExecutingOrder`).

### Verified

Nothing — the Stop button and its `ORDER_AWAIT`/`CLEAR_PATH` action are already
present for every unit with a route. `stop_appears_only_with_path` and the new
`stop_is_hidden_for_clear_and_build_orders` pin all three conditions of
`UnitsManager_Popup_InitCommons` (`units_manager.cpp:561-563`): a path plus an
order other than `ORDER_CLEAR`/`ORDER_BUILD`. `unit.path` is populated at the
same points the oracle sets `unit->path` (the `route_pending` predicate,
`unit.rs:570-576`, uses the same `path.is_some()` premise).

---

## Cross-cutting fix order

1. The sabotage **failure** report + message + voice (§3) — simulation +
   presentation, covered by the failure-side `sabotage_notice` tests.
2. The render **shake offset** (§1) — presentation-only, keyed off the
   already-ported `shake_effect_state`.
3. The « Press F1.» suffix on the attacker-side success line (§2) and the
   `V_M007`/`V_M012` `Sfx` variants (§3).

§4 (pursuit) and §5 (Stop button) needed no code change; their tests now freeze
the oracle behaviour.
