# Infiltrator oracle — five defects

Status: **analysis** (this document only records the oracle and the port gap; it
changes no code).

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

## Cross-cutting fix order

1. Add the derived-rank helper (§2) — it is a prerequisite for §4 and §5.
2. Fix §4 (stealth chance + disable turns) — pure logic, covered by unit tests.
3. Add §5 (rank text) and §3 (busted frame) — presentation.
4. Add §1 (walk clock) — presentation, frame-only, golden-safe.
