# Infiltrator oracle — five defects

Status: **analysis** (the oracle record and the port-gap analysis; the
implementation status is recorded below).

Scope: the two infantry-class ground units of the original —
**Infiltrator** and **Infantry**. Terminology is per `docs/domain-map.md` and
`docs/object-classifier.md`:

| DSL name | C++ `ResourceID` | Original resource | Frame header (`D_*`) |
|---|---|---|---|
| Infiltrator | `COMMANDO` (`0x42`) | `INFILTRATR` (`INFIL14/15/16.SPW`) | `D_COMMAN` |
| Infantry | `INFANTRY` (`0x43`) | `INFANTRY` (`INFAN14/15/16.SPW`) | `D_INFANT` |

Both types share the same hard-coded walk/firing/death block bases (§1); the
`D_*` frame counters are read as signed `int8_t` (`unit.cpp:58`, see §1). The
infiltrator additionally carries the stealth actions (capture/disable), a
hidden "busted" appearance and a rank.

Summary of the five defects and their single root cause:

| # | Defect | Root cause |
|---|---|---|
| 1 | Infantry/infiltrator walk animation is missing | the `Move()` `image_index + 8` walk cycle has no port |
| 2 | Rank is never shown / never advances visibly | the derived `GetExperience()` is not ported |
| 3 | A spotted infiltrator is not drawn as "busted" | the `angle + 200` frame is never selected |
| 4 | Capture/disable chance ignores the rank | the stealth/disable formulas use raw `experience`, not `GetExperience()` |
| 5 | Rank is not drawn in the corner portrait | no rank line under the name; no derived value |

Defects 2, 4 and 5 share one missing primitive: the oracle's
`UnitInfo::GetExperience()` — `floor(sqrt(experience * 10)) - 2`, clamped to 0.

### Implementation status (2026-12-11)

Defects 1–5 are ported in `82fda9ae` (the derived rank for the stealth/disable
formulas) and `e58d493b` (the `Move()` walk clock, the busted pose and the rank
row); defects 6–7 — the stealth-chance cursor bar and the death-frame animation
— in the `feat(cursor)`/`feat(render)` changes of 2026-12-11. The sections below
keep the oracle reference and the gap analysis that drove the port.

---

## 1. Infantry / infiltrator animation

### Oracle

The hull sprite of `COMMANDO`/`INFANTRY` is a multi-frame `ImageMultiHeader`
(`INFIL15.SPW` / `INFAN15.SPW`) whose frames are grouped in blocks of eight —
one frame per `angle` (`0..7`). The block bases are hard-coded in the unit
logic, not in `D_*`:

* **stand** — `image_base + angle` (the constructor sets `image_base` from
  `D_INFANT.image_base = 0`), `origins/max-cpp-port/src/unitinfo.cpp:285`.
* **walk** — `UnitInfo::Move()` advances the stored frame by `+8` on every
  pixel step and wraps back to the standing pose after the last walk block
  (`unitinfo.cpp:1826-1833`):

  ```cpp
  if (unit_type == COMMANDO || unit_type == INFANTRY) {
      if (image_index + 8 > image_index_max) {
          DrawSpriteFrame(image_base + angle);   // wrap to stand
      } else {
          DrawSpriteFrame(image_index + 8);      // next walk phase
      }
  }
  ```

* **walk bound** — `image_index_max` is hard-coded to `103` for both types
  (`unitinfo.cpp:288-294`). The walk region is therefore 13 blocks of 8
  (indices `0..103`); the walk phases for a given `angle` are
  `angle, angle+8, …, angle+96`, then back to `angle`.
* **stop** — `MoveFinished()` resets the frame to the standing pose
  `UpdateSpriteFrame(0, image_index_max)` and, for `COMMANDO`, re-checks the
  busted appearance (`unitinfo.cpp:3668-3674`).
* **fire** — `PrepareFire()` draws `unit_angle + 104` for both types and sets
  `firing_recoil_frames = 8`; each `ProgressFire()` tick advances `+8`
  (`unitinfo.cpp:4732-4742`, `4831-4832`).
* **death** — the hull sprite is reused: `image_base = 168 + (angle/2)*8`
  (`units_manager.cpp:3932-3946`).
* `UnitInfo::Animate()` itself only adds draw bounds for hover/water bob; it
  does **not** flip frames (`unitinfo.cpp:5056-5092`). The walk cycle lives in
  `Move()`.

`D_INFANT[1]` holds `0xC8` (200); the C++ constructor reads the `D_*` counter
as `int8_t` (`unit.cpp:58`), so `image_count` becomes `-56`. The walk region is
**not** derived from that signed counter — it is the hard-coded `103` above.

### Port status

The frame selection is `max_app::render::frames::unit_frame_index_with_animation`
(`game-client/crates/max_app/src/render/frames.rs:703-750`). It resolves only:

* the static `image_base + angle` (`unit_frame_index_for_angle`,
  `frames.rs:454-511`);
* the builder `+8`/`-16` cycle (`builder_animation_active`);
* the `ANIMATED` sentry cycle;
* the firing frame via `firing_body_frame_index`
  (`frames.rs:551-577`) — `104 + angle + 8·(8 - firing_recoil_frames)`.

There is **no walk cycle**: nothing advances a frame by `+8` per movement step,
so a moving infantryman/infiltrator is drawn with the standing pose the whole
route. The simulation paces the route with the movement budget and the frame
draws on the simulation pixel (`anim.rs:165-175`), but the walk "sprite clock"
of `Move()` was not ported. The death block (`image_base = 168`) **is** ported
(`plays_own_death_animation`, `frames.rs:379-382`); the firing block **is**
ported (`firing_body_frame_index`); the walk block is the only one missing.
`docs/analysis/visual-1to1-status.md:2745` records the `Move()` rule as a C++
fact, not as a ported feature.

### What to change

Add a walk-phase clock for `Infiltrator`/`Infantry` in the render layer
(presentation-only, like the builder/sentry counters in `FrameAnimation`):
per movement-budget step the phase advances `+8`, wrapping at `image_index_max
= 103`, i.e. the drawn frame is `angle + 8·phase` with `phase = 0..12`, and the
unit returns to `angle` when the route ends (`MoveFinished`). The clock must be
frame-only and `dt = 0` → phase 0 (goldens deterministic), following the same
policy as `builder_step`/`sentry_step`. The `103` bound must stay hard-coded
(do **not** derive it from the signed `D_INFANT.image_count`).

---

## 2. Infiltrator rank system

### Oracle

The "rank" is not a named field; it is the integer **experience** of the unit,
stored in `UnitInfo::experience` (`int16_t`, `unitinfo.cpp:447`):

* **seed** — at deploy `experience = base_values[ATTRIB_AGENT_ADJUST]`
  (`units_manager.cpp:2387`), the clan "Experience" bonus
  (`docs/domain-map.md:314`).
* **gain by sabotage** — a successful stealth action increments it:
  `++unit->experience` on capture/disable success, except against an already
  disabled target (`units_manager.cpp:4275-4278`).
* **gain by combat** — `UnitInfo::GainExperience()` is called on the attacker
  when it damages an enemy (`unitinfo.cpp:1620-1625`); it only accumulates for
  units with the `REGENERATING_UNIT` flag (`unitinfo.cpp:1468-1470`). At `>= 15`
  points it spends them on a random research upgrade (`unitinfo.cpp:1472-1544`).
* **storage** — in the V70 save, `COMMANDO`/`REGENERATING_UNIT` store the value
  in the `storage` field (`unitinfo.cpp:2439-2445`).

The **derived** rank value, used everywhere the rank is consumed, is
`UnitInfo::GetExperience()` (`unitinfo.cpp:3608-3616`):

```cpp
int32_t result = std::sqrt(experience * 10) - 2.0;
if (result < 0) result = 0;
```

i.e. `max(0, floor(sqrt(10 * raw_experience)) - 2)`. The thresholds (game text)
are `docs/analysis/infiltrator-oracle.md` §5.

### Port status

`max_core` stores the **raw** value in `UnitInfo::experience`
(`game-client/crates/max_core/src/unit.rs:236`) and exposes it verbatim through
`UnitInfo::experience()` (`unit.rs:496-498`). The seed
(`game/spawn.rs:154`), the sabotage `+1` (`combat/stealth.rs:116`), the combat gain
(`combat/damage.rs:132-146`) and the V70 `storage` alias
(`save/writer_units.rs:81-85`, `save/reader_units.rs:99-104`) are all present.
The derived `GetExperience()` (`sqrt(experience*10) - 2`) is **not implemented
anywhere** — no `isqrt`-based helper exists, so every consumer (§4, §5) reads
the raw count instead of the rank.

### What to change

Add one derived helper, e.g. `UnitInfo::rank()` /
`max_core::unit::derived_experience(unit)`, computing
`max(0, isqrt(10 * i32::from(experience)) - 2)` with the existing integer
`isqrt` (`max_core::pathfinding::isqrt`; `research.rs` already uses
`isqrt_u128` for a similar fixed-point root). Use it in §4 and §5. Keep the raw
field as-is: it is the serialized state, and the `+1` increments stay on the
raw field.

---

## 3. Spotted-infiltrator indication

### Oracle

There is no separate icon/frame/halo. The infiltrator is drawn with a distinct
"busted" (revealed) hull frame while an enemy sees it:

* `UnitInfo::SpotByTeam()` — when a team spots a hidden infiltrator that is
  standing (`orders == ORDER_AWAIT`), it draws the busted pose
  `DrawBustedCommando()` (`unitinfo.cpp:2810-2823`).
* `DrawBustedCommando()` selects `angle + 200` (`unitinfo.cpp:5013`) — a
  separate 8-frame block in the `INFIL` sprite (the revealed power-suit).
* `TestBustedVisibility()` re-applies that frame for every non-own team that
  sees the unit (`unitinfo.cpp:5015-5023`), called on move end
  (`unitinfo.cpp:3673`) and on visibility re-evaluation (`unitinfo.cpp:4845`).
* `UnitInfo::Draw(team)` hides the infiltrator again and, when it becomes unseen
  by the last enemy, returns to the normal pose `DrawSpriteFrame(angle)`
  (`unitinfo.cpp:2842-2870`, the `2863-2865` branch).
* `DrawStealth()` is the gating entry that decides spot vs hide from the
  land-stealth heat map (`unitinfo.cpp:2872-2883`); the `COMMANDO`/`INFANTRY`
  presence feeds that map (land-stealth layer).

The same `image_base >= 8` convention is used for a surfaced submarine/APC
(`unitinfo.cpp:2825-2829`, `2844-2855`).

### Port status

The state flag is ported: `UnitInfo::spotted_by_team` / `spot_by_team()`
(`unit.rs:172, 461-476`) and the reveal paths (`combat/stealth.rs:123`,
`combat/fire.rs:206`, `ai/threat/visibility.rs`). The **visual** side is not:
no code selects `angle + 200`, and `unit_frame_index_with_animation` never looks
at `spotted_by_team`. The infiltrator sprite therefore looks identical whether
it is hidden or revealed. The observer/HUD uses `spotted_by_team` only for the
hit-bar/order icon (`observer.rs:350-362`), not for the hull frame.

### What to change

In the render layer, when `unit.unit_type == Infiltrator` and
`unit.is_detected_by_team(player_team)` (or the frame's observer team), select
frame `angle + 200` instead of the static `image_base + angle`, matching
`DrawBustedCommando()`/`TestBustedVisibility()`. The frame must be chosen from
the `INFIL` sprite (which carries the 200-block); guard with
`frame_at(index)`-style bounds like the firing path
(`render/sprites.rs:391-395`).

---

## 4. Capture / disable probability by rank

### Oracle

Two formulas consume the **derived** rank, not the raw count.

**Stealth chance** — `UnitsManager_GetStealthChancePercentage`
(`units_manager.cpp:1354-1368`):

```cpp
unit_turns = current_unit_values[target.team][target.type][ATTRIB_TURNS];
chance     = ((unit1->GetExperience() * 12) * 8 + 640) / unit_turns;
if (order == ORDER_AWAIT_STEAL_UNIT) chance /= 4;   // capture is a quarter
if (chance > 90) chance = 90;                        // cap
```

`GetExperience()` is the derived value from §2. Capture (`ORDER_AWAIT_STEAL_UNIT`)
is one quarter of the disable chance; both are capped at 90.

**Disable turns** — `UnitsManager_DisableUnit` (`units_manager.cpp:4395-4413`),
again `unit->GetExperience()` (derived):

```cpp
if (target speed) turns = (speed * (GetExperience() + 8) - turns * target.speed) / (turns * speed);
else              turns = (GetExperience() + 8) / turns;
if (turns < 1) turns = 1;
```

**Resolution** — `UnitsManager_AttemptStealthAction`
(`units_manager.cpp:4254-4330`): success when
`stealth_dice_roll <= stealth_chance` (then `++experience` unless the target is
already disabled); failure reveals the infiltrator (`SpotByTeam`) and notifies
the target's team.

The cursor preview `Cursor_DrawStealthActionChanceCursor`
(`cursor.cpp:533-552`) draws a `35`-px bar scaled by the chance; it is
downstream of the chance, so it is correct once the chance is.

### Port status

`get_stealth_chance_percentage` is ported but uses the **raw** field
(`combat/stealth.rs:33`):

```rust
let mut chance = (i32::from(unit.experience) * 12 * 8 + 640) / unit_turns;
```

and `disable_turns` does the same (`access/helpers.rs:550`). Both call sites are
the `experience` field, not the derived rank. The existing tests lock in the
raw formula (`combat_tests.rs:1023-1040`, `access_tests.rs:677-682`), so they
pass while the rank is ignored. The capture `/4` quarter and the `90` cap are
correct; only the operand is wrong.

For raw values `0..5` the derived rank equals the raw count, so the divergence
only appears from raw `6` (derived `5`) upward and grows: raw `16` → derived
`10`, raw `17` → derived `11` (Elite). A veteran infiltrator is therefore
under-rated in both its capture/disable chance and the disable duration.

### What to change

Replace the two `i32::from(unit.experience)` operands with the derived helper
from §2 (`stealth.rs:33`, `access/helpers.rs:550`). Update the two tests to
assert against `max(0, isqrt(10*raw) - 2)` instead of the raw count. Keep the
`stealth_dice_roll <= chance` comparison and the `/4`/`90` cap unchanged.

---

## 5. Rank in the corner portrait

### Oracle

The rank is drawn as **text** in the corner unit window (`WINDOW_CORNER_FLIC`),
below the unit name, and only for the infiltrator —
`GameManager_MenuUnitSelect` (`game_manager.cpp:7186-7221`). No medal or stars:

* name line — `GetDisplayName()` (`game_manager.cpp:7179-7184`);
* rank line — for `COMMANDO` only, `experience = GetExperience()` and the
  thresholds (`game_manager.cpp:7190-7216`):

  | derived | text id | EN |
  |---|---|---|
  | `== 0` | `ea0b` | Rookie |
  | `> 0` (`1..2`) | `b38a` | Average |
  | `> 2` (`3..5`) | `abcf` | Veteran |
  | `> 5` (`6..10`) | `13d9` | Crack |
  | `> 10` (`11+`) | `1d69` | Elite |

* the ` (+N)` suffix with the derived value when `> 0`
  (`game_manager.cpp:7214-7217`); the line is printed at
  `uly + Text_GetHeight() * 2` (`game_manager.cpp:7219-7220`).
* The localized strings are `assets/language.json:1724-1763`.

### Port status

The corner portrait and its name line exist (`portrait.rs`,
`panels/panel.rs:498`, `unit_names::unit_display_name`), but there is **no
rank line**: no `Rookie/Average/Veteran/Crack/Elite` strings in the port and no
call to any derived experience. The `Infiltrator`/`Infantry` name and the
`Mk <roman>` prefix are ported; the second text row is missing.

### What to change

In the corner portrait drawing (the selected-unit window), when
`unit.unit_type == Infiltrator`, add the second text row under the name:
derive the rank (§2), pick the localized name by the §5 thresholds, and append
` (+N)` when the rank is `> 0`. The five strings must be added to the port's
localization (`max_app/data/unit_names.json` or the language table), in English
("Rookie"/"Average"/"Veteran"/"Crack"/"Elite").

---

## 6. Stealth-chance probability bar under the cursor

### Oracle

When a commando hovers the capture/disable cursor over a valid target, the
original draws the success **probability** as a bar **under** the cursor — the
same bar mechanism as the attack-power preview, but with a single segment. The
bar is **not** team-coloured and **not** yellow: it is painted with fixed
system-palette indices.

* **where drawn** — `Cursor_DrawStealthActionChanceCursor`
  (`cursor.cpp:533-552`). It edits the cursor's indexed data at
  `lrx = ulx - 18`, `lry = uly + 15` — 18 px left of the hotspot and 15 px
  **below** it, so the bar sits on the bottom edge of the cursor art:
  * a 37×5 **black** frame — `draw_box(data, width, 0, 0, 36, 4, COLOR_BLACK)`
    (`COLOR_BLACK = 0x00`, `color.h:36`);
  * a 35×3 interior filled for `chance = chance_percent * 35 / 100` px with
    palette **index 1** (`COLOR_RED = 0x01`, `color.h:37`) — the same index the
    attack-power bar uses for its "damage" segment;
  * the remaining px are filled with the cursor's own transparent index
    (`data[0]`), so the empty part of the bar shows the map underneath.
* **value** — the parameter (misleadingly named `experience_level`) is the
  stealth **chance percentage** (`0..90`), passed by
  `GameManager_IsValidStealTarget` (`game_manager.cpp:6125-6126`, `CURSOR_STEAL`)
  and `GameManager_IsValidDisableTarget` (`game_manager.cpp:6141-6142`,
  `CURSOR_DISABLE`), computed by `UnitsManager_GetStealthChancePercentage`
  (`units_manager.cpp:1354-1368`). Capture (`ORDER_AWAIT_STEAL_UNIT`) is a
  quarter of the disable chance and both are capped at 90, so the bar is at most
  `90 * 35 / 100 = 31` px wide out of 35.
* **comparison** — the regular attack cursor uses the same geometry with two
  segments: `Cursor_DrawAttackPowerCursorHelper` (`cursor.cpp:202-240`, index 2
  = hits left, index 1 = damage).

### Port status

The steal/disable cursor **modes** are ported — `CursorId::Steal`/`Disable`
(`cursor.rs:114-117`) are returned by `military_cursor`
(`cursor/mode.rs:400-428`) and routed by `stealth_cursor_over`
(`ui/map_actions.rs:65-71`). The attack-power bar is ported
(`draw_cursor_bar`, `cursor/attack.rs:91-149`; `cursor_image_with_bar`). The
stealth-chance bar **was missing** at analysis time and is now ported:
`stealth_chance_under_cursor` (`cursor/stealth.rs`) computes the chance for
`CursorId::Steal`/`Disable`, `CursorBar::StealthChance` draws the single
index-1 segment, and `update_window_cursor` (`session_ops.rs`) attaches it to
the steal/disable cursor. The chance itself is read through the UI facade
`StateRef::stealth_chance_percentage`; the `get_stealth_chance_percentage`
helper stays `pub(crate)` because its `GameState` argument is crate-private.

### What to change

Add the stealth-chance bar for `CursorId::Steal`/`Disable`:

1. expose the chance to the UI — a `pub` wrapper (make
   `max_core::combat::stealth::get_stealth_chance_percentage` `pub`, or add a
   `stealth_chance_percentage` facade) taking the selected commando, the target
   under the cursor and the order (`AwaitDisableUnit`/`AwaitStealUnit`);
2. compute it under the cursor like `attack_power_under_cursor`
   (`cursor/attack.rs:73-82`) for `Steal`/`Disable`;
3. draw it as a single segment — the same 37×5 black frame at
   `(ulx - 18, uly + 15)` and a 35×3 interior filled with index 1 (`COLOR_RED`)
   for `chance * 35 / 100` px, transparent for the rest (reuse
   `draw_attack_power_bar` with a `remaining = 0, damage = chance` segment, or a
   dedicated single-segment helper);
4. wire it in `session_ops.rs` alongside the attack-power bar and extend the
   cache key with the chance segment.

---

## 7. Infiltrator / infantry death animation frames

### Oracle

The infantry-class death is **not** an FLC and **not** a separate `D_*` sprite.
`F_COMMAN`/`F_INFANT` are only the animated unit-preview films drawn in the
corner portrait and the build/stat menus (`flicsmgr_construct`,
`abstractupgrademenu.cpp:359`, `unitstats.cpp:511`); they are not the death
animation. The dying commando/infantryman **reuses its own hull sprite**
(`INFIL15.SPW` / `INFAN15.SPW`) and plays a hard-coded death block:

* `UnitsManager_StartExplosion` (`units_manager.cpp:3932-3946`), for
  `COMMANDO`/`INFANTRY` with `hits == 0`:
  `image_base = 168 + (angle / 2) * 8`, `image_index_max = image_base + 7`,
  then `DrawSpriteFrame(image_base)` and `ORDER_STATE_DESTROY`.
* `UnitsManager_ProgressExplosion` (`units_manager.cpp:4006-4033`) advances the
  frame by `+1` every **two** order ticks (`if (unit->moved & 0x01)`), until
  `image_index == image_index_max`; the unit is destroyed on the last frame.

The death animation is therefore **8 frames per pose** (a block of 8), and the
8 facing angles collapse to **4 poses** (`angle / 2 ∈ {0,1,2,3}`) — **32 frames
total**, indices **168..199**:

| pose (`angle / 2`) | angles | frame block |
|---|---|---|
| 0 | 0, 1 | 168..175 |
| 1 | 2, 3 | 176..183 |
| 2 | 4, 5 | 184..191 |
| 3 | 6, 7 | 192..199 |

The block is hard-coded (`168`), not read from `D_COMMAN`/`D_INFANT`. The sprite
carries it: `COMMANDO` (`INFIL15.SPW`) has **208** frames (0..207 — death
168..199, then the busted block 200..207), `INFANTRY` (`INFAN15.SPW`) has
**200** frames (0..199 — the death block ends exactly at the last frame).

### Port status

The **simulation** is ported 1:1: `start_explosion`
(`unit_order/orders_effects.rs:83-95`) sets `image_base = 168 + (angle / 2) * 8`,
`image_index = image_base`, `image_index_max = image_base + 7` and
`ORDER_STATE_DESTROY`; `progress_explosion` (`orders_effects.rs:209-243`)
advances `image_index` one frame per `EXPLOSION_FRAME_STEPS` (5) simulation
steps and destroys the unit at `image_index_max` (locked by
`unit_order_tests.rs:1199-1215`). The render keeps the dying hull drawn
(`plays_own_death_animation`, `render/frames.rs:438-441`;
`hull_sprite_drawn`/`dead_unit_sprite_drawn`, `frames.rs:457-473`) instead of
replacing it with an explosion.

The frame **was frozen** at analysis time: `unit_frame_index_with_animation`
read `unit.image_index` only for `EXPLODING` units, so a dying
commando/infantryman (no `EXPLODING` flag) fell through to
`unit_frame_index_for_angle`, which returns `image_base + angle` — a static
first death pose instead of the 8-frame sequence. The root is now ported:
`unit_frame_index_with_animation` (`render/frames.rs`) returns the stored
`image_index` for a unit that plays its own death animation
(`plays_own_death_animation`), exactly as the `EXPLODING` branch already did,
so the simulation's `ProgressExplosion` clock drives the eight frames. The
simulation (`start_explosion`/`progress_explosion`, `unit_order/orders_effects.rs`)
is unchanged, so this is presentation-only and `dt = 0` still draws the first
death frame (`image_index = image_base`) — the goldens stay deterministic.

### What to change

In `unit_frame_index_with_animation` (`render/frames.rs:639`), before the body
frame is derived, select the stored frame for a unit that plays its own death
animation — exactly as the `EXPLODING` branch already does:

```rust
if plays_own_death_animation(unit) {
    return usize::try_from(unit.image_index.max(0)).unwrap_or(0).min(last);
}
```

The simulation already advances `image_index` (`168 + (angle / 2) * 8` → `+7`),
so this is a presentation-only change: the 8-frame death sequence plays instead
of a frozen pose. `dt = 0` leaves `image_index = image_base` (the first death
frame), so golden frames stay deterministic.

---

## Cross-cutting fix order

1. Add the derived-rank helper (§2) — it is a prerequisite for §4 and §5.
2. Fix §4 (stealth chance + disable turns) — pure logic, covered by unit tests.
3. Add §5 (rank text) and §3 (busted frame) — presentation.
4. Add §1 (walk clock) — presentation, frame-only, golden-safe.
5. Add §6 (stealth-chance bar under the cursor) — presentation; expose the
   chance to the UI first, then wire the single-segment bar into
   `session_ops.rs`.
6. Add §7 (death frame animation) — presentation, frame-only, golden-safe.
