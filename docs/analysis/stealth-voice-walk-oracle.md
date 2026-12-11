# Stealth, voice and walk oracle — three behaviours

Status: **analysis** (the oracle record and the port-gap analysis).

Scope, three behaviours of the original tied to the infiltrator/infantry class and
the presentation layer:

1. the **stealth complexity** — how the target type and the infiltrator rank shape
   the capture/disable chance and the disable duration;
2. the **walk-animation bug** — an infiltrator forced to retreat never leaves the
   walk phase;
3. the **voice inventory** — every advisor voice (`V_M###`) of the oracle and what
   the port already wires versus what is still missing.

Terminology per `docs/domain-map.md` and `docs/object-classifier.md`. The Klei
Oracle is the C++ port (`origins/max-cpp-port/`); the Interplay Oracle is read-only.
The port files are under `game-client/crates/`.

### Implementation status (2026-12-11)

* §1 — already ported 1:1 (the target type through `ATTRIB_TURNS`, the derived
  rank in the chance and the disable turns); the formula/disable tables are now
  pinned by `combat_tests.rs` and `access_tests.rs`.
* §2 — fixed presentation-only: `walk_animation_active` requires a **movement
  order** on top of the pending route, so a route left installed by the task layer
  after a forced retreat returns the sprite to the standing pose. Pinned by
  `max_app/tests/infiltrator_animation.rs`.
* §3 — the missing `V_M###` inventory is wired: the `Sfx` variants of every
  §3.1/§3.2/§3.3 event, the team-dependent ids, and the call sites (radar ping,
  spotted/under-attack/destroyed reaction, submarine, gold, ecosphere, ammo,
  blocked path, match start, turn timer, saved game, victory/defeat). Pinned by
  `max_app/tests/voice_inventory.rs` and the economy/reaction unit tests.

---

## 1. Stealth complexity

### 1.1 Target type → chance (capture / disable)

**Oracle** — `UnitsManager_GetStealthChancePercentage`
(`origins/max-cpp-port/src/units_manager.cpp:1354-1368`):

```cpp
int32_t UnitsManager_GetStealthChancePercentage(UnitInfo* unit1, UnitInfo* unit2, int32_t order) {
    int32_t unit_turns = UnitsManager_GetCurrentUnitValues(&UnitsManager_TeamInfo[unit2->team], unit2->GetUnitType())
                             ->GetAttribute(ATTRIB_TURNS);
    int32_t chance = ((unit1->GetExperience() * 12) * 8 + 640) / unit_turns;

    if (order == ORDER_AWAIT_STEAL_UNIT) {
        chance /= 4;
    }

    if (chance > 90) {
        chance = 90;
    }

    return chance;
}
```

There is **no per-unit-type bonus table** for stealth. The target type enters the
formula through a single attribute: `ATTRIB_TURNS` — the **turns to build** of the
target type (`ATTRIB_TURNS` = `RESEARCH_TOPIC_COST`,
`origins/max-cpp-port/src/unitvalues.hpp:79`; populated from `SC_ATTRI` in
`teamunits.cpp:50`). The rule is monotone:

* **cheaper target (fewer `ATTRIB_TURNS`) → higher chance**; **more expensive
  target (more `ATTRIB_TURNS`) → lower chance**;
* capture (`ORDER_AWAIT_STEAL_UNIT`) is **one quarter** of the disable chance
  (`chance /= 4`, integer division);
* both are capped at **90**.

Concrete `ATTRIB_TURNS` values (`game-client/crates/max_core/src/unit_values_tables.in`,
generated from `SC_ATTRI`):

| target | `ATTRIB_TURNS` | disable chance, rank 0 = `640 / turns` | notes |
|---|---|---|---|
| `INFANTRY` | 2 | 320 → capped 90 | trivial for any rank |
| `ADUMP`/`FDUMP`/`GOLDSM` | 2 | 320 → 90 | |
| `COMMANDO` | 9 | 71 | a hard target |
| `MININGST` | 12 | 53 | |
| `SHIPYARD`/`LANDPLT` | 20 | 32 | |
| `SHIELDGN` | 30 | 21 | the hardest building |

The same `ATTRIB_TURNS` value is what `BuildMenu_GetTurnsToBuild` displays, so a
player can read the difficulty straight off the build menu.

**Port status** — ported 1:1 in
`game-client/crates/max_core/src/combat/stealth.rs:19-51`
(`get_stealth_chance_percentage`): it reads the target team's current
`ATTRIB_TURNS`, computes `(rank() * 12 * 8 + 640) / unit_turns`, applies the `/4`
for `AwaitStealUnit` and the `min(90)` cap. One guard is added (a zero
`ATTRIB_TURNS` returns 90) because C++ would divide by zero; `ATTRIB_TURNS == 0`
is unreachable for game types. The target-validity predicate is
`is_valid_stealth_target` (`stealth.rs:59-92`), a direct port of
`UnitsManager_IsValidStealthTarget` (`units_manager.cpp:1370-1396`) — the same
`ELECTRONIC_UNIT`, `STATIONARY`, adjacency, transport-`storage` and
`ORDER_DISABLE` gates.

### 1.2 Rank → chance and disable turns

The rank is **not** the raw counter. `UnitInfo::GetExperience`
(`origins/max-cpp-port/src/unitinfo.cpp:3608-3616`) derives it:

```cpp
int32_t result = std::sqrt(experience * 10) - 2.0;
if (result < 0) result = 0;
```

i.e. `rank = max(0, floor(sqrt(10 * raw_experience)) - 2)`. The raw counter is
`UnitInfo::experience` (`unitinfo.hpp:447`), seeded by the clan "Experience"
bonus and incremented by every successful sabotage (`units_manager.cpp:4277`) and
by combat `GainExperience` for `REGENERATING_UNIT` (`unitinfo.cpp:1620-1625`).

**Stealth chance** (`units_manager.cpp:1354-1368`, above) — the chance is linear
in the rank:

```text
chance_disable = (rank * 96 + 640) / ATTRIB_TURNS(target)
chance_steal   = chance_disable / 4
chance         = min(chance, 90)
```

**Disable turns** — `UnitsManager_DisableUnit`
(`origins/max-cpp-port/src/units_manager.cpp:4395-4413`), where `unit` is the
infiltrator and `parent` is the target:

```cpp
if (parent->GetBaseValues()->GetAttribute(ATTRIB_SPEED)) {
    turns_disabled =
        ((parent->GetBaseValues()->GetAttribute(ATTRIB_SPEED) * (unit->GetExperience() + 8)) -
         (parent->GetBaseValues()->GetAttribute(ATTRIB_TURNS) * parent->speed)) /
        (parent->GetBaseValues()->GetAttribute(ATTRIB_TURNS) * parent->GetBaseValues()->GetAttribute(ATTRIB_SPEED));
} else {
    turns_disabled = (unit->GetExperience() + 8) / parent->GetBaseValues()->GetAttribute(ATTRIB_TURNS);
}

if (turns_disabled < 1) {
    turns_disabled = 1;
}
```

Expanded:

* **stationary target** (`ATTRIB_SPEED == 0`, a building/turret):
  `turns = (rank + 8) / ATTRIB_TURNS`, minimum 1 — the cheaper the target, the
  longer it stays disabled, and a higher rank disables longer.
* **mobile target** (`ATTRIB_SPEED != 0`):
  `turns = (rank + 8) / ATTRIB_TURNS - parent->speed / ATTRIB_SPEED`, minimum 1 —
  `parent->speed` is the **current** movement allowance, so a damaged (slowed)
  target is disabled longer than a full-health one, and the duration grows with
  the rank and shrinks with the target's build cost.

Resolution — `UnitsManager_AttemptStealthAction`
(`units_manager.cpp:4254-4337`): success when
`unit->stealth_dice_roll <= stealth_chance` (the dice is
`Randomizer_Generate(101)`, `aiattack.cpp:421` / `game_manager.cpp:4686/4702`).
On success `CaptureUnit` (`:4339-4366`) / `DisableUnit` (`:4395-4488`) run; on
failure the infiltrator is revealed (`SpotByTeam`) and notified.

**Port status** — fully ported, bit-exact. The derived rank is
`max_core::unit::derived_experience` (`unit.rs:357-362`, `max(0, isqrt(10*raw) - 2)`,
the integer root keeps the `f64` out of the snapshot) and `UnitInfo::rank()`
(`unit.rs:529-531`). The chance uses `unit.rank()` (`combat/stealth.rs:44`) and the
disable turns use `infiltrator.rank()` (`access/helpers.rs:547-572`), matching the
two oracle formulas including the `/4`, the `90` cap, the `min 1` clamp and the
`target.speed`/`ATTRIB_SPEED` term. `attempt_stealth_action`
(`combat/stealth.rs:107-163`) reproduces the `stealth_dice_roll <= chance`
comparison and the `+1 experience` on success.

One note worth flagging: the oracle computes `std::sqrt(...)` in `double` and
truncates; the port uses integer `isqrt`. For a perfect-square operand the `f64`
root can theoretically truncate one short, so `derived_experience` documents the
choice as "bit-exact and free of `f64` rounding" (`unit.rs:353-354`). If a
byte-for-byte parity run ever disagrees at a perfect square, this is the one line
to re-check.

---

## 2. Walk-animation bug — a retreating infiltrator stays in the walk phase

### 2.1 The stop condition of `walk_step`

The walk clock is presentation-only. Its gate is `walk_animation_active`
(`game-client/crates/max_app/src/render/frames.rs:103-105`):

```rust
pub fn walk_animation_active(unit: &max_core::unit::UnitInfo) -> bool {
    matches!(unit.unit_type, UnitType::Infiltrator | UnitType::Infantry) && unit.route_pending()
}
```

`route_pending()` is `path.is_some()` (`max_core/src/unit.rs:570-572`). The clock
itself is advanced and reset in `App::update_unit_animations`
(`game-client/crates/max_app/src/visuals.rs:99-109`):

```rust
let walk = crate::render::walk_animation_active(unit);
...
if walk {
    anim.walk_elapsed += dt;
    while anim.walk_elapsed >= ORDER_TICK_SECONDS {
        anim.walk_elapsed -= ORDER_TICK_SECONDS;
        anim.walk_step = (anim.walk_step + 1) % crate::render::INFANTRY_WALK_BLOCKS;   // 13
    }
} else {
    anim.walk_elapsed = 0.0;
    anim.walk_step = 0;                                                               // stand pose
}
```

So `walk_step` returns to `0` (the standing pose) **only** when `walk` is false,
i.e. when `path == None`. The oracle resets the walk frame differently — in
`UnitInfo::MoveFinished` (`origins/max-cpp-port/src/unitinfo.cpp:3654-3674`):

```cpp
if (unit_type == INFANTRY) {
    UpdateSpriteFrame(0, image_index_max);        // back to image_base + angle
} else if (unit_type == COMMANDO) {
    UpdateSpriteFrame(0, image_index_max);
    TestBustedVisibility();
}
```

while the per-step advance lives in `UnitInfo::Move`
(`unitinfo.cpp:1826-1833`, `image_index + 8`, wrap at `103`).

### 2.2 Why it does not reset on retreat

The port's `move_finished` (`max_core/src/unit_order/orders.rs:185-200`) is the
port of `UnitInfo::MoveFinished`, but it only resets `velocity`, `moved`,
`in_transit` and (conditionally) `delayed_reaction` — it **neither clears `path`
nor resets the walk pose**. The `UpdateSpriteFrame(0, image_index_max)` of the
oracle was moved into the presentation predicate above, keyed to `path.is_none()`.

The path is cleared only by three paths:

* `blocked_on_path_request` (`orders.rs:160-174`, `unit.path = None` at `:161`);
* `paths_finish_move` (`unit_order/movement.rs:445-480`, `ctx.unit.path = None`
  at `:448`);
* the emergency `stop_movement` / `Stop`-button handlers.

A **forced retreat** is the AI `TaskRetreat` → `TaskMove` chain
(`max_core/src/ai/tasks/combat/minor_tasks.rs:256-322` finds a safe cell and
appends a `TaskKind::move_to`; `move_tasks/move_orders.rs:55-105` issues
`Move`/`Init`). The task layer finishes its move through `move_finished_self`
(`move_orders.rs:27-53`) when `is_at_destination` holds
(`move_orders.rs:237-239`), or when the task is cancelled/removed — **none of
these touch `unit.path`**. Because `move_finished` (the unit-level one) also
leaves `path` intact, any retreat that ends through the task layer without the
movement layer ever reaching `blocked_on_path_request`/`paths_finish_move` leaves
`route_pending()` true. `walk_animation_active` then keeps returning `true` and
`walk_step` keeps advancing forever — the infiltrator is frozen mid-walk.

In the oracle this cannot happen: `MoveFinished()` unconditionally resets the walk
frame at the moment the move ends, independent of what `path` points to, and the
walk advance is `Move()`-driven (per order tick), not `path`-driven.

### 2.3 What to change

Make the walk clock mirror the oracle's `MoveFinished` rather than a `path`
lifetime:

1. reset the walk pose where the move ends — in `move_finished`
   (`orders.rs:185-200`) set the standing pose for `Infiltrator`/`Infantry`, or
   have `move_finished` clear `path` (matching `UpdateSpriteFrame(0, ...)` being a
   *move-end* effect, not a "no path" effect);
2. narrow `walk_animation_active` (`frames.rs:103-105`) so it is true only while
   the unit is actually stepping a route (order `Move` + `InProgress`/
   `InTransition` + `path`), not for any installed path — the same tightening the
   `ClosingTurn` drain already applied to `route_pending` elsewhere;
3. pin a regression: an infiltrator whose `TaskRetreat` move ends via
   `is_at_destination` must return to `walk_step == 0` (extend
   `game-client/crates/max_app/tests/infiltrator_animation.rs`).

The fix is presentation-only (`FrameAnimation::walk_step` never enters the
snapshot/CRC), so `dt = 0` still yields `walk_step = 0` and the goldens stay
deterministic.

---

## 3. Advisor voice inventory (`V_M###`)

`PlayVoice(id1, id2)` (`origins/max-cpp-port/src/sound_manager.cpp:556-603`) plays
one male/female variant (`V_M###`/`V_F###`, `.spw` PCM16) chosen at random; the
port collapses this to the first id (documented in `sfx.rs:31-35`). The `V_*`
resource ids are `origins/max-cpp-port/src/resourcetable.hpp:940-1156`; the texts
are `origins/max-cpp-port/assets/language.json` (referenced by hex id through
`_(...)`).

### 3.1 Combat / sabotage events

| event | voice (male/female) | resource id | text (`language.json`) | oracle file:line |
|---|---|---|---|---|
| enemy spotted (off-screen) | `V_M070`/`V_F071` | `0x40A`/`0x40D` | «Enemy %s in radar range.» (`a2a6`/`7ccc`/`1f7a`) | `game_manager.cpp:3465-3467` |
| unit under attack | `V_M229`/`V_F232` | `0x3F6`/`0x3FD` | «%s under attack!» (`fd20`) | `game_manager.cpp:3477-3479` |
| unit destroyed | `V_M234`/`V_F236` | `0x402`/`0x405` | «%s has been destroyed!» (`73cc`) | `game_manager.cpp:3484-3485` |
| capture (attacker) | `V_M243`/`V_F243` | `0x3D5`/`0x3D6` | «%s has been captured!» (`3206`) | `game_manager.cpp:3489-3494` |
| capture (victim) | `V_M239`/`V_F242` | `0x3D1`/`0x3D4` | «Enemy unit captured.» (`8c00`) | `units_manager.cpp:4347-4350` |
| disable (attacker) | `V_M249`/`V_F249` | `0x3DB`/`0x3DC` | «%s has been disabled!» (`20c3`) | `game_manager.cpp:3496-3501` |
| disable (victim) | `V_M244`/`V_F244` | `0x3D7`/`0x3D8` | «Enemy unit disabled for 1 turn.» (`ea13`) / «… for %i turns.» (`836d`) | `units_manager.cpp:4418-4433` |
| failed attempt (revealed saboteur) | `V_M007`/`V_F012` | `0x3CB`/`0x3D0` | «Unable to capture/disable enemy unit.» (`f876`/`a939`) | `units_manager.cpp:4316-4327` |
| failed attempt (victim) | `V_M012`/`V_F012` | `0x3CF`/`0x3D0` | «Attempt to capture %s!» (`f900`) / «Attempt to disable %s!» (`eb6c`) | `game_manager.cpp:3503-3515` |
| reaction fire / attack off-screen | `V_M250`/`V_F251` | `0x406`/`0x409` | (reaction text, `UnitsManager_ReactionsToEnemy`) | `units_manager.cpp:4737`, `:4914` |
| submarine spotted (own) | `V_M201`/`V_F201` | `0x3EA`/`0x3EB` | — (spoken only) | `unitinfo.cpp:2836-2837` |

### 3.2 Economy / build events

| event | voice | text (`language.json`) | oracle file:line |
|---|---|---|---|
| build site placed | `V_M049`/`V_F050` | — (spoken only) | `game_manager.cpp:4569`, `:3537` |
| path blocked (selected unit) | `V_M094`/`V_F095` | — (spoken only) | `pathrequest.cpp:181-182` |
| repair | `V_M210`/`V_F210` | — | `game_manager.cpp:4626` |
| refuel/recharge | `V_M085`/`V_F085` | — | `game_manager.cpp:4609` |
| cargo transfer | `V_M224`/`V_F224` | — | `game_manager.cpp:4675` |
| repair shop reload/repair all | `V_M089`/`V_F089`, `V_M211`/`V_F211` | — | `repairshopmenu.cpp:871`, `:892` |
| gold earned | `V_M276`/`V_F276` | — | `unitinfo.cpp:2924-2925` |
| enemy ecosphere first point | `V_M098+team*2` | — | `unitinfo.cpp:2933-2935` |
| ammo low (selected) | `V_M270`/`V_F271` | — | `unitinfo.cpp:2943-2944` |
| turn start | `V_M053`/`V_F053` | — | `game_manager.cpp:2510-2511` |
| new unit ready (one) | `V_M215`/`V_F217` | «%s is available this turn.» (`a8bd`+`e3cd`) | `game_manager.cpp:8158-8164` |
| new units ready (several) | `V_M206`/`V_F207` | «%s are available this turn.» (`2cd0`+`9753`) | `game_manager.cpp:8166-8172` |

Resource shortage has **no dedicated voice** — «More %s needed, %s turned off.»
(`b9d9`) and «Cannot turn %s on, %s needed.» (`cdcc`) are text-only.

### 3.3 Turn timer, victory/defeat, network

| event | voice | text (`language.json`) | oracle file:line |
|---|---|---|---|
| turn timer 20 s | `V_M272`/`V_F273` | — | `game_manager.cpp:2200` |
| turn timer expiry | `V_M275`/`V_F275` | — | `game_manager.cpp:2203` |
| select starting location | `V_M278`/`V_F177` | «Select starting location.» (`dfe1`) | `game_manager.cpp:1341-1342` |
| winner announced | `V_M118 + winner*2` | — | `game_manager.cpp:2126-2129` |
| victory (non-hot-seat) | `V_M283`/`V_F283` | — | `menu.cpp:484` |
| defeat (non-hot-seat) | `V_M010`/`V_F010` | — | `menu.cpp:487` |
| game over intro/outro | `V_START`/`V_END` | — | `menu.cpp:437` |
| game saved | `V_M013`/`V_F013` | «Game saved.» (`87d7`) | `saveloadmenu.cpp:621-624` |
| remote player left | `V_M025+team*4`/`V_F026+team*4` | «%s has left the game.» (`9a28`) | `remote.cpp:621-622` |
| remote turn ended | `V_M279+team*2`/`V_F279+team*2` | «%s has ended turn.» (`2abe`) | `remote.cpp:1968-1973` |

### 3.4 Selected-unit status voice (`GameManager_PlayUnitStatusVoice`)

`game_manager.cpp:7959-8033` speaks the advisor's unit status: `V_START` first,
then one status line. The port keeps the full mapping in
`max_app/src/sfx.rs:459-515` (`unit_status_voice`): `V_M142` (ammo depleted),
`V_M138` (ammo low), `V_M145` (movement exhausted), `V_M154` (critical),
`V_M150` (damaged), `V_M191` (surveyor), `V_M196` (move-to-attack), `V_M181`/
`V_M186` (laying mines), `V_M171` (clear), `V_M158` (sentry), `V_M162`/`V_M166`/
`V_M284` (build), `V_M093` (research), `V_M001` (mobile default).

### 3.5 Port status and what is missing

**Wired** (`game-client/crates/max_app/src/`):

* `sfx.rs:88-201` — the `Sfx` enum with `tag()` and `is_voice()` covers the
  sabotage voices (`V_M243`/`V_M239`/`V_M249`/`V_M244`/`V_M007`/`V_M012`), the
  repair/reload/transfer/build-site voices (`V_M210`/`V_M085`/`V_M224`/`V_M049`)
  and the turn announcements (`V_M215`/`V_M206`);
* `sfx.rs:459-515` — `unit_status_voice` (the full §3.4 mapping);
* `sounds.rs:128-215` — `report_sabotage`/`report_sabotage_failed` turn the
  `SabotageReport`/`SabotageFailureReport` into message + voice;
* `sounds.rs:30-116` — combat sounds from the `SC_UNITS` table (`unit_sfx.json`)
  and the `EnemySpotted` log line; `sfx.rs:299-339` the unit sound table,
  `sfx.rs:356-431` the camera attenuation;
* `session_ops.rs:95-107` — `play_ui_sounds` consumes the queue per frame/input.

**Still missing (no `Sfx` variant / no call site):**

* `V_M070`/`V_M071` (enemy spotted), `V_M229`/`V_M232` (under attack),
  `V_M234`/`V_M236` (destroyed), `V_M250`/`V_M251` (off-screen reaction fire);
* `V_M201` (submarine spotted), `V_M276` (gold), `V_M098+team` (enemy ecosphere),
  `V_M270`/`V_M271` (ammo low), `V_M094`/`V_M095` (path blocked);
* `V_M053` (turn start), `V_M272`/`V_M275` (turn timer),
  `V_M278` (select starting location), `V_M283`/`V_M010`/`V_START`/`V_END`
  (victory/defeat/game-over), `V_M013` (game saved), `V_M118` (winner),
  `V_M025`/`V_M279` families (network), `V_M089`/`V_M211` (repair shop);
* the `RADRPING` SFX (`unitinfo.cpp:3714`) — the `EnemySpotted` handler in
  `sounds.rs:83-101` draws only the message, no sound.

**Audible output.** The data layer is complete, but "no voice at all" is real at
the output: `AudioPlayer` defaults to the silent `NoopBackend`
(`audio.rs:147-162`, `:196-199`), and a real device only appears behind the
`sound` feature (`audio.rs:223-244`, `Cargo.toml:72` `default = ["sdl-from-source",
"sound"]`, rodio/cpal). A headless/CI build or a failed device open therefore
drops every `V_*` clip; `play_ui_sounds` (`session_ops.rs:95-107`) still queues
and `play_once` still resolves the `.spw` tag, but the backend swallows it.

### 3.6 What to change

1. add the missing `Sfx` variants (`sfx.rs`) for the §3.1/§3.3 voices and their
   `is_voice` flags, with the `_(...)` texts added to the port's localization;
2. emit them at the corresponding events (extend `collect_facade_sounds` /
   `report_combat_notice` in `sounds.rs` for the spotted/attack/destroyed trio,
   and add the turn-start/timer/victory/save/network hooks);
3. add `RADRPING` to the `EnemySpotted` handler;
4. keep the `PlayVoice` male/female collapse to the first id (already documented)
   and confirm the default GUI build carries `sound` so the `.spw` decode path in
   `audio.rs` is exercised in a real launch.
