# Glow of powered buildings, the AI strategy by clan and the landing settlement

Date: 2026-12-05. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust
port, `game-client/crates`; the art bank regeneration — with the Graphics Programmer, if
needed).

Sources of truth (in the project's priority order): **Interplay Oracle** (the original
game's data: `origins/max-original/MAX.RES`, the palettes `COLOR.PAL`/`FRAMEPIC`/`.WRL`, the
parsed formats in `origins/max-original-dasm/`), then **Klei Oracle** (`origins/max-cpp-port/` —
"file:line"). The oracles were not modified. The port — `game-client/crates` (`max_core`,
`max_app`, `max_drivers`, `max_render`) and the art bank `qa/tools/art-bank`.

Related document: `analysis/tape-factory-anims.md` (the "blue smoke" defect, closed by
commit `f03059bc`; item 1 — a continuation of the same node).

---

## 0. Summary

| # | Symptom | Oracle rule (file:line) | Root in the port | Fix |
|---|---|---|---|---|
| 1 | Powered buildings "glow" strongly in HD | the `image_base + 1` frame draws the smoke/lights with the pixels of the cyclic slots 9–31 (`units_manager.cpp:2954`, `world.cpp:542-557`); the body slots 160–255 are not touched by the cycles | the quantizer's "smaller index" tie-break (`art-bank/src/scale.rs:270-275`) collapses body texels into the cyclic slots at the FRAMEPIC color duplicates (12,12,12 → slot 19/23; 84,80,80 → slot 30; 72,56,36 → slot 22) | the tie-break by the source pixel's anchor class (cyclic/static); a per-range distribution gate; regenerate the bank |
| 2 | The Chosen in the bt-tree masses tanks | at `strategy == RANDOM` the builtin derives the strategy from the clan (`aiplayer.cpp:2249-2275`): TheChosen→Air, CrimsonPath→Sea, AyersHand→Missiles, SacredEights→FastAttack, 7Knights→Defensive, the rest→CombinedArms | a bt-tree without an explicit strategy takes `default()` = CombinedArms (`settings.rs:1104-1116`, `profile.rs:766-771`); there is no profile derivation from the clan, the slot's clan is not passed to the driver (`drivers.rs:185-197`) | `StrategyProfile::for_clan` per the oracle table; for a BT slot without an explicit strategy pass the profile derived from the slot's clan; an explicit strategy wins |
| 3 | The landing settlement does not follow the rules | humans choose the site FIRST, the AI — AFTER (`game_manager.cpp:3076-3104`); the AI point: the continent + the Chebyshev ban \|dx\|, \|dy\| ≤ proximity_range+4 (17) from every occupied team (`continent.cpp:32-47, :49-75, :135-144`) | the AI point is chosen TWICE: first by the fallback rule (`lib.rs:6066-6088`, Euclidean 20 — the army lands by it), then by the primary roll (`lib.rs:6200-6206`), which does not see the humans (they are not in `world.mission_supplies`, `strategy.rs:2760-2766`) and whose result is not used | one point choice: the primary roll after filling the humans' `mission_supplies`; its point — into `TeamDeployment`; the fallback rule stays only as a fallback |

---

## 1. Powered buildings glow strongly

### 1.1 The oracle rule

**A powered building is the `image_base + 1` frame.** Building bodies do not flip
over time (closed per the oracle in `visual-1to1-status.md` §44, C1/C2): powering on
draws the `image_base + 1` frame (`UnitsManager_ProcessOrderPowerOn`,
`units_manager.cpp:2945-2962`, the `DrawSpriteFrame(image_base + 1)` call at
`:2954`), the construction start — likewise (`UnitInfo::StartBuilding`,
`unitinfo.cpp:2768`). Powering off/cancelling draws the `image_base` frame
(`SpawnNewUnit` `unitinfo.cpp:3517`, `CancelBuilding` `:4262`, `PowerDown`
`unitinfo.cpp:5132`). Frame 1 draws the "smoke" and "lights" — pixels with indices
of the cyclic ranges of the system palette; frame 0 contains no cyclic indices at
all (measured from `MAX.RES`, the table below). That is why it is exactly the
powered buildings that "glow".

**Palette cycles.** `World::InitColorCycles` (`world.cpp:542-557`) — 11 ranges:
9–12 @9 fps, 13–16 @6 fps, **17–20 @9 fps**, **21–24 @6 fps**, **25–30 @2 fps**,
31 @6 fps (a special case: `step_count == 0`, the green channel pulses
63→31→15→7→63, `world.cpp:223-231`), 96–102/103–109 @8 fps, 110–116 @10 fps,
117–122/123–127 @6 fps. `World::UpdateColorAnimations` (`world.cpp:190-240`) rotates
the colors inside a range by the timer and writes them into the DAC. Range 25–30 —
gray smoke, 21–24 — brown-orange lights, 17–20 — dark turquoise/slate/black (for
the power station this is the "light"), 13–16 — the beacon, 9–12 — a bluish glow.

**The game's system palette.** Slots 0–63 and 160–255 — the `FRAMEPIC` own palette
(`WindowManager_LoadPalette(FRAMEPIC)`, `game_manager.cpp:2964`), slots 64–159 are
overridden by the `.WRL` world palette at map load (`World::LoadTilesAndMetadata`,
`world.cpp:329-334`; `/4` — the translation of the file's 8-bit channels into the
internal 6-bit DAC, on screen again `×4`). `Color_MapColor` never returns slots
9–31 and 96–127 when remapping (`color.cpp:240-241`) — these ranges are reserved
for the animation. In `COLOR.PAL` slots 9–31 and 64–159 are the placeholder magenta
(53,1,63)·4 = (212,4,252); the real colors of these slots in the game come from
`FRAMEPIC`/`.WRL`.

**The expected colors of the cyclic slots** (measured from the `FRAMEPIC` palette,
the effective screen color = (channel/4)·4):

| Slots | File color (R,G,B) | Screen color | Role |
|---|---|---|---|
| 9–12 | (203,203,255)/(171,171,227)/(99,91,223)/(171,171,227) | (200,200,252)/(168,168,224)/(96,88,220)/(168,168,224) | a light-blue glow |
| 13–16 | (255,255,159)/(243,171,103)/(235,51,51)/(243,171,103) | (252,252,156)/(240,168,100)/(232,48,48)/(240,168,100) | beacon |
| 17–20 | (23,99,135)/(43,63,75)/(15,15,15)/(43,63,75) | (20,96,132)/(40,60,72)/(12,12,12)/(40,60,72) | dark turquoise/slate/black |
| 21–24 | (183,103,0)/(75,59,39)/(15,15,15)/(75,59,39) | (180,100,0)/(72,56,36)/(12,12,12)/(72,56,36) | orange-brown lights |
| 25–30 | (15,15,15)/(27,27,27)/(43,43,43)/(55,55,55)/(71,67,67)/(87,83,83) | (12,12,12)/(24,24,24)/(40,40,40)/(52,52,52)/(68,64,64)/(84,80,80) | gray smoke |
| 31 | (0,0,0) + the green channel pulse | (0,63·step,0) | flash |

**The frame brightness.** The darkening table (`world.cpp:513-530`, 7 levels) is
built so that slot 31 is forced to stay 31 and is never darkened; the other slots
darken by the `i/224` multiplier. By default the units draw at full brightness
(`brightness = 0xFF`, `unitinfo.cpp:99`; applied in `Gfx_DecodeSprite`, `gfx.cpp:213`);
only damaged units darken. This table has nothing to do with the building glow —
the glow comes exactly from the cyclic slots of frame 1.

**Measurement of the source frames 1 from `MAX.RES`** (an ImageMultiHeader format
decoder; pixels by ranges):

| Sprite | 9–12 | 13–16 | 17–20 | 21–24 | 25–30 | 31 | 96–127 |
|---|---:|---:|---:|---:|---:|---:|---:|
| `LIGHTPLT` | 15 | 10 | 196 | 181 | 696 | 0 | 0 |
| `LANDPLT` | 22 | 6 | 58 | 142 | 698 | 0 | 0 |
| `AIRPLT` | 7 | 8 | 71 | 81 | 614 | 0 | 0 |
| `POWERSTN` | 0 | 5 | 606 | 8 | 0 | 0 | 0 |
| `SHIPYARD` | 0 | 32 | 0 | 212 | 0 | 0 | 0 |
| `TRAINHAL` | 0 | 16 | 0 | 32 | 0 | 0 | 0 |
| `MININGST` | 0 | 32 | 0 | 45 | 0 | 0 | 0 |
| `COMMTWR` | 98 | 8 | 190 | 16 | 0 | 0 | 0 |
| `RESEARCH` | 9 | 20 | 13 | 65 | 0 | 0 | 0 |

The frames 0 of all these sprites contain not a single pixel in the ranges above —
the smoke and lights appear only on a powered building.

**The oracle result:** a powered building differs from a powered-off one by exactly
one frame (`image_base + 1`), in which a small number of pixels (`POWERSTN` — 606 of
9771) lies in the cyclic slots 17–31; the body (slots 160–255) is not animated by
the cycles. The expected picture: a static gray-brown body + point blinking
lights/smoke.

### 1.2 The root in the port: the quantizer's tie-break collapses the body into the cyclic slots

After `f03059bc` the bank quantizer's preview palette is the `FRAMEPIC` system
palette with the same 6-bit truncation as at runtime (`art-bank/src/data.rs:203-212`).
This cured the blue smoke: the smoke texels now stay in the gray slots 25–30 (in the
bank `LIGHTPLT` 25–30 = 3238, `LANDPLT` = 4175, `AIRPLT` = 2708). But a **second
defect of the same tie-break** appeared: in the `FRAMEPIC` palette the cyclic slot
colors have exact duplicates among the body slots:

| Color (on screen) | Cyclic slots | Body slots | Where it collapses (the smaller index) |
|---|---|---|---|
| (12,12,12) | 19, 23, 25 | 207 | 19 or 23 (by the frame's composition) |
| (84,80,80) | 30 | 213 | 30 |
| (72,56,36) | 22, 24 | 200 | 22 |
| (180,100,0) | 21 | 249 | 21 |
| (40,60,72) | 18, 20 | — | 18 |

The quantizer looks for the nearest index by the RGB distance, and on a tie takes
the **smaller index** ("Strictly smaller: a tie keeps the earlier (smaller) index",
`art-bank/src/scale.rs:270-275`). So every body texel whose color matched a cyclic
slot's color moves into the cyclic range. Measurement of the committed ×2 bank
(the R channel where A > 0):

| Sprite, frame 1 | Source → bank by the critical slots |
|---|---|
| `POWERSTN` | slots 19+23+207 (163+8+2105 pixels; no 25 in the frame) → **19 = 8576**; 18/20 (151+149) → 18 = 1222; 17: 143 → 549; slot 20 = 0 |
| `LANDPLT` | slots 23+25+207 (41+72+1866) → **23 = 7858**; 30+213 (197+406) → 30 = 2256; 22+24+200 (26+32+95) → 22 = 218 |
| `AIRPLT` | slots 19+25+207 (13+32+489) → **19 = 1980**; 30+213 (190+76) → 30 = 1061; 22+200 (81+95) → 22 = 665 |
| `LIGHTPLT` | 17–20: 196 → 1884; 21–24: 181 → 478; 25–30: 696 → 3238 |
| `SHIPYARD` | 21–24: 212 → **2030**; 13–16: 32 → 121 |
| `TRAINHAL` | 21–24: 32 → 102 |
| `MININGST` | 21–24: 45 → **671**; 13–16: 32 → 92 |
| `COMMTWR` | 9–12: 98 → 386; 17–20: 190 → 842; 21–24: 16 → 56 |
| `RESEARCH` | 17–20: 13 → **522**; 21–24: 65 → 183 |

At runtime the HD path colors the index map with the system palette with the
applied cycle frame — exactly like the original, without the double rotation
(`max_app/src/render.rs:1469-1496`, `HdRecolorState::with_cycles` at `:1529`; the
double-rotation fix — commit `6f0aa0ae`). So the runtime is correct, while the
bank's index map "glows": ~8600 body texels of `POWERSTN` lie in slot 19, and the
17–20 @9 fps cycle drives them through the turquoise (20,96,132); ~7900 `LANDPLT`
texels in slot 23 are driven through the bright orange (180,100,0) @6 fps. Hence
"the powered buildings glow strongly" — and the whole body glows, not just the
lights. Frame 0 (powered off) contains no cyclic slots — so the effect is visible
only on powered buildings, which matches the observation.

The "HD cycle recoloring" hypothesis did not confirm: the runtime recoloring does
exactly the same as 1:1; the "the light indices move into the bright slots"
hypothesis confirmed partially and with the opposite sign — it is the **body**
texels that move into the cyclic (dynamically bright) slots, not the lights
themselves.

**Why the gate did not catch it.** Gate G2''' (`art-bank/src/check.rs:949-1010`)
checks only the **presence** of each cyclic group in the bank, and the helper
`group_ties_elsewhere` (`check.rs:674-707`) explicitly declares the tie collapse
"harmless": it accounts only for the duplicates **between** the cyclic groups
(19/23/25), not for the "cyclic slot ↔ body slot" duplicates. It is exactly this
second case that is the defect: the color at rest is the same, but the cycle starts
rotating thousands of body pixels.

In 1:1 there is no defect — the original frames are drawn.

### 1.3 What the Developer must change

1. **The tie-break by the anchor class** (`art-bank/src/scale.rs`, `nearest_index`
   `:245-282` + the `quantize_rgba` loop `:331-357`): for every texel (x, y) the
   source pixel anchor (x/scale, y/scale) is known — the same nearest binding that
   is already used for the coverage (`nearest_coverage`, `scale.rs:224-238`). At an
   **equal** RGB distance prefer the candidates of the same class as the anchor:
   cyclic (9–31, 96–127) for a cyclic anchor, static — for a static one; inside the
   class — the previous smaller index. Then the body (207/213/200/249) stays static,
   and the smoke/lights stay in their groups.
2. **Strengthen gate G2'''** (`art-bank/src/check.rs`): add a distribution check — the
   number of bank texels in each cyclic range of a frame must not exceed the source
   count × scale² by more than a small factor (the measured defect gives ×9.6…×40,
   the norm — ≤×6); plus the rule "a static anchor ⇒ a static index" for the texels
   outside the frame's cyclic zones. Correct the `group_ties_elsewhere` comment: a
   tie with a static duplicate is a defect, not a "harmless" move.
3. **Regenerate the bank**: `extract` → `freeze` → `encode` → `check`; re-freeze
   `max-brh-assets/hd/meta/sources.sha256` (the sprite bytes will change). The ×4
   sources are built by the same quantizer and inherit the fix (the S=4 mode rebuilds
   by the same path).

### 1.4 Regression tests

- **Unit** (`art-bank/src/scale_tests.rs`): an RGB tie between a cyclic and a static
  candidate: a static anchor → a static index, a cyclic anchor → a cyclic index; both
  candidates cyclic → the previous smaller index.
- **Gate** (`check`): for the frames 1 of `POWERSTN`/`LANDPLT`/`AIRPLT`/`MININGST`/
  `SHIPYARD`/`RESEARCH` the bank's share in each 9–31 range is within the tolerance
  from the source ×scale²; texels with a static anchor do not fall into 9–31.
- **max_app** (`max_app/tests/hd_presentation.rs`): the HD frame of a powered
  `POWERSTN` at `dt > 0` — the body (the zone outside the lights) is static in color
  between the cycle phases (the cycle tolerance — only in the source frame's
  lights/smoke zones); at `dt = 0` the frame matches the source index distribution.
- **Visual** (User/owner): an A/B of the powered factory's HD frame against the
  original — only the lights/smoke blink, the body is static.

---

## 2. The scripted AI does not act by the clan bonuses

### 2.1 The oracle rule

**The builtin strategy choice.** `Ai_SetupStrategy(team)` (`ai.cpp:116-120`) is
called for every computer team from `GameManager_InitGame` (`game_manager.cpp:3088-3104`)
and starts `AiPlayer::SelectStrategy` (`aiplayer.cpp:3719`): the strategy gains
points by the map (continents, isolation, proximity), by the opponent's class
(`:3759-3880`); the explicit `menu_team_strategy_setting` setting overrides it
(`:3882-3906`); otherwise — a weighted random roll by the points (`:3909-3955`). If
after that the strategy is still `AI_STRATEGY_RANDOM`, **the strategy is derived
from the team's clan** (`AiPlayer::BeginTurn`, the `need_init` block,
`aiplayer.cpp:2249-2275`):

| Clan (`team_clan`) | Strategy |
|---|---|
| `TEAM_CLAN_THE_CHOSEN` | `AI_STRATEGY_AIR` |
| `TEAM_CLAN_CRIMSON_PATH` | `AI_STRATEGY_SEA` |
| `TEAM_CLAN_AYERS_HAND` | `AI_STRATEGY_MISSILES` |
| `TEAM_CLAN_SACRED_EIGHTS` | `AI_STRATEGY_FAST_ATTACK` |
| `TEAM_CLAN_7_KNIGHTS` | `AI_STRATEGY_DEFENSIVE` |
| the rest (Von Griffin, Musashi, Axis Inc., Random) | `AI_STRATEGY_COMBINED_ARMS` |

**How the clan acts further.** The clan bonuses change the team's unit attributes
(the clan trade-offs; in the port — `max_core::unit_values::team_base_values(clan)`),
and the builtin's production weight tables are **static** by the strategy
(`AiPlayer::ChooseStrategicBuildOrders`, `aiplayer.cpp:1700-1889+`; the strategy
upgrades — the same list). So in the original the clan affects the AI through two
things: (a) the strategy derivation from the clan at `RANDOM`; (b) the unit
attributes themselves in the game state. The strategy, in turn, defines the plants
and the unit types: for `AIR` it is `AIRPLT` + `FIGHTER`/`BOMBER` (`:1783-1799`),
for `SEA` — `SHIPYARD` + ships (`:1803-1830`), for `TANK_HORDE` — `TANK`
(`:1839-1851`) etc. The base's first plant is always `LIGHTPLT` (the port of this
queue — `game-client/crates/max_core/src/ai/tasks/build.rs:365-382`).

The Rust builtin port reproduces this rule: `max_core/src/ai/strategy.rs:1466-1475`
(`init_tasks`: `Random` → the clan table, the same as in the oracle).

### 2.2 The root in the port: the bt-tree does not derive the profile from the clan

The training tree is parameterized by `StrategyProfile`
(`max_drivers/src/bt/profile.rs:113-185`): `weights`, `upgrades`, `plants`, `mines`,
`aggression`, `defense`, `clan`. The profile is selected by the
`drivers.bt_tree.strategy` setting from `settings.jsonc`
(`max_app/src/settings.rs:1104-1116`): there is a token — the profile from
`StrategyProfile::requested` (`profile.rs:1247-1265`), **no token — `default()`**,
and `Default for StrategyProfile` is hardcoded `CombinedArms` (`profile.rs:766-771`).
The slot's clan does not participate anywhere in this chain:
`install_local_drivers_with` passes the driver only the settings text
(`max_app/src/drivers.rs:185-197`), `StrategyProfile::requested` understands only an
explicit strategy token. The tree does not read the `profile.clan` field (it is used
only in tests).

Hence the symptom: a slot with the The Chosen clan (aircraft bonuses) without an
explicit strategy gets the `CombinedArms` profile — a heavy machine plant
(`HEAVY_PLANT`, `profile.rs:960`) and tank weights — "The Chosen masses tanks",
while the oracle runs an air strategy for this clan.

**The check of the `plants` suspicion in `FactoryMissing`/`ProduceUnit`.** The
suspicion did not confirm, but needs clarification:

- `ProduceUnit` **is connected** to the profile: `produce_unit`
  (`max_drivers/src/bt/tree.rs:1869-1891`) selects the type through
  `UnitRole::unit_for(plant, profile)` — by the `profile.weights` among the
  plant's `BUILDABLE` menu (`tree.rs:1037-1057`).
- The plant expansion branch **is connected** to `profile.plants`
  (`max_drivers/src/bt/driver.rs:329-340`): after the base economy the tree builds
  the strategy plants (`AIRPLT` for Air, `SHIPYARD` for Sea, `LANDPLT` for tank
  ones etc.).
- `FactoryMissing` builds hardcoded `LightVehiclePlant` (`driver.rs:321-326`) —
  **this is not a defect**: the oracle always builds `LIGHTPLT` first (the build
  queue `build.rs:365-382` in the Rust builtin port; in C++ —
  `ChooseStrategicBuildOrders` does not touch the first plant). So `plants` must
  not be connected into `FactoryMissing`; what must be connected is the **profile
  choice from the clan** when there is no explicit strategy.

The clan bonuses themselves already reach the tree through the observation: the
tree reads the current and base unit attributes from the slot state (`PlayerView`),
not from the profile, so their handling does not need changing — only the profile
choice must change.

### 2.3 What the Developer must change

1. **`StrategyProfile::for_clan(clan)`** (`max_drivers/src/bt/profile.rs`): the
   oracle table (TheChosen→Air, CrimsonPath→Sea, AyersHand→Missiles,
   SacredEight→FastAttack, SevenKnights→Defensive, the rest→CombinedArms) →
   `Self::for_strategy(strategy)` with the `clan` field equal to the slot's actual
   clan. The table is exactly the builtin's one: `max_core/src/ai/strategy.rs:1466-1475`
   = `aiplayer.cpp:2249-2275`.
2. **Passing the profile by the clan** in the app: in `settings.rs:1104-1116`
   distinguish "an explicit strategy" (the token is set) from "not set" (a flag,
   e.g. `explicit` in `BtTreeSettings`); in `install_local_drivers_with`
   (`max_app/src/drivers.rs:185-197`) for `BT_DRIVER_ID` without an explicit
   strategy build the profile from the slot's clan (`setup.team_clans[index]` or
   `universe.snapshot().teams()[index].team_clan`) and pass `profile.settings()` as
   today. An explicit strategy always wins over the clan (as in the oracle: the
   setting overrides the clan derivation).
3. The weight tables and `plants` do not need changing — they are already consumed
   by the production branches; after the fix the `Air` profile itself brings
   `AIR_PLANT` and the air weights for The Chosen.

### 2.4 Regression tests

- **Unit** (`max_drivers/src/bt/profile_tests.rs`): `for_clan` — the clan→strategy
  table (8 clans), the `clan` field = the passed clan; an explicit strategy in
  `requested` still wins; `from_settings("")` = `default()` unchanged.
- **Integration** (`max_app/tests/`, e.g. `local_driver_slot.rs`): a slot with the
  `bt-tree` driver, the The Chosen clan, without `drivers.bt_tree.strategy` — the
  `Air` profile setting goes into the driver config; in the match the tree builds
  `AIRPLT` after `LIGHTPLT` (not `LANDPLT`) and the plant queue contains
  `FIGHTER`/`BOMBER` (not `TANK`). A control run with an explicit
  `"strategy":"tank_horde"` and the same clan — the TankHorde profile.
- **QA** (optional): the "The Chosen, scripted AI" scenario — after N turns the
  park has aircraft, not tanks; the aircraft clan bonuses are visible in the unit
  panel.

---

## 3. The landing settlement

### 3.1 The oracle rule

**The landing order** (`GameManager_InitGame`, `game_manager.cpp:3056-3124`):

1. **Humans choose the site FIRST**, in the descending slot order (`:3078-3082`,
   the `PLAYER_TEAM_MAX-1 … RED` loop): each one — mobilization (`CargoMenu`) and
   the point choice (`GameManager_SelectSite`).
2. The humans' proximity check (`:3084`, `GameManager_HandleProximityOverlaps`,
   `game_manager.cpp:4123-4150`): `GameManager_CheckLandingZones` (`:1495-1529`) —
   if another occupied team has |dx| ≤ `exclude_range` (default 3, `settings.cpp:42`)
   **and** |dy| ≤ `exclude_range` — a hard ban (re-choice); if both axes
   ≤ `proximity_range` (default 14, `settings.cpp:43`) — a warning with
   confirmation. A human has only this limitation: the cell validity is 4×4 of land
   around the point (`GameManager_IsValidStartingPosition`,
   `game_manager.cpp:4196-4213`).
3. **The AI settles AFTER**, by the RED→GRAY slots (`:3088-3104`):
   `Ai_SetupStrategy` → `SelectStrategy` → the strategy's continent choice →
   `Continent::SelectLandingSite` (`continent.cpp:135-144`): a random point of the
   continent for which `IsViableSite(test_proximity = true)` (`continent.cpp:49-75`)
   requires that `IsDangerousProximity` (`continent.cpp:32-47`) does **not** hold —
   a ban for every other team that already has supply units: `|dx| ≤ proximity_range + 4`
   **and** `|dy| ≤ proximity_range + 4` **simultaneously** (a Chebyshev square; by
   default 14 + 4 = 17, i.e. a point is invalid only if it is close on **both**
   axes). Since the humans choose first, their points are already written into
   `TeamMissionSupplies` — the AI base cannot fall into the 17×17-cell square around
   a human base (at least one axis must be farther than 17).
4. The fallback path (not the main one): `Ai_SelectStartingPosition` (`ai.cpp:105-114`)
   with `Ai_IsSafeStartingPosition` (`ai.cpp:80-103`) — a random map point, 5×5 of
   land around it and a Euclidean distance ≥ 20 from the occupied teams
   (`AI_SAFE_ENEMY_DISTANCE = 400`, `ai.cpp:41`); it is used in the site-choice
   confirmation branch (`game_manager.cpp:5421-5437`), not in the regular computer
   landing.
5. Then — the resource generation and the army landings (`:3106-3118`).

### 3.2 The root in the port

The port's phase order is formally correct: the humans pass the phases first
(`max_app/src/pregame.rs:88-101`, mobilization → the point for each team in the
descending order), the AI — after, at the world build. But the AI point is chosen
**twice**, by the wrong rule, and the results of the two choices diverge:

1. **The first choice — the C++ fallback rule** (`max_app/src/lib.rs:6066-6088`):
   for the computer teams without a ready deployment
   `ai_choose_starting_position` is called (`max_core/src/setup.rs:881-898` — a port
   of `Ai_SelectStartingPosition`/`Ai_IsSafeStartingPosition`: 5×5 land + Euclidean
   ≥ 20 from the occupied points). This point goes into
   `TeamDeployment::default_loadout` (`lib.rs:6082-6086`) — and it is exactly the
   point by which the army later lands (`deploy_starting_units_with` →
   `deploy_team_supplies(position = deployment.position)`,
   `max_core/src/deploy.rs:775-803`, `:799`).
2. **The second choice — the C++ primary rule** (`lib.rs:6200-6206`):
   `ai_setup_strategy` → `select_strategy` (`max_core/src/ai/strategy.rs:1149-1174`)
   honestly ports the continent choice and `SelectLandingSite` with the
   `IsDangerousProximity` ban (Chebyshev `proximity_range + 4`;
   `strategy.rs:2748-2777`, `:2807-2825`, `:2938-2967`) — but its result is written
   only into `world.mission_supplies[team].starting_position` and `target_location`
   (`strategy.rs:1170-1174`), and **not** into `TeamDeployment`. The army lands by
   the first point anyway.

Two consequences:

- **The actual distance rule is the fallback one** (Euclidean ≥ 20), not the
  primary one (the Chebyshev square 17): on the axes the fallback rule is even
  stricter (20 vs 17), but on the diagonal it admits points banned by the oracle —
  e.g. the point (14,15) from a human base passes the port (14²+15² = 421 ≥ 400),
  while the oracle bans it (both axes ≤ 17).
- **The second roll is blind to the humans**: `is_dangerous_proximity`
  (`strategy.rs:2760-2766`) looks at `world.mission_supplies[other team]`, and in a
  local match the humans' records are not filled at all (the packet-12 record exists
  only in the network path — `max_app/src/net.rs:2207`, `events.rs:1090`; the
  humans' data lives in `TeamDeployment`). So the AI's "correct" roll chooses the
  point without accounting for the human base (and without the human's continent
  restriction — `strategy.rs:1085-1110`, as in C++, accounts only for the
  computers). Besides, the point the AI "believes in" (`target_location`/
  `mission_supplies`) does not match the point where its base really stands — the
  clustering and target tasks are built from a wrong base.

Result: the phase order does not need changing (humans first — already so); what
must change is the **AI distance rule** (the primary one instead of the fallback),
the **single point choice** and the **humans' visibility to the roll**.

### 3.3 What the Developer must change

1. **One AI point choice — by the primary rule.** Remove the
   `ai_choose_starting_position` pre-choice for the computer teams from
   `build_world_into` (`max_app/src/lib.rs:6066-6088`). After the `ai_setup_strategy`
   loop (`lib.rs:6200-6206`) move the chosen point
   `world.mission_supplies[team].starting_position` into the computer team's
   `TeamDeployment.position` — then the landing (`deploy.rs:799`) and
   `target_location` will match, as in C++ (`SelectLandingSite` writes
   `TeamMissionSupplies[team].starting_position`, the army lands by it). Keep the
   fallback rule `ai_choose_starting_position` only for the case when
   `select_strategy` returned `false` (the team became `NONE` and does not land —
   as in C++).
2. **Let the roll see the humans.** Before the `ai_setup_strategy` loop fill the
   human teams' `world.mission_supplies` from `deployments` (`starting_position` +
   units/cargo) — in C++ by the AI roll moment the humans' records are already
   filled (`GameManager_PlayerMissionSetup` → `CargoMenu`/`SelectSite`). Then
   `is_dangerous_proximity` (`strategy.rs:2748-2777`) will start applying the
   `|dx| ≤ 17 and |dy| ≤ 17` ban to the humans — exactly the oracle rule.
3. **Do not change the phase order** — it is already oracle-like; the "roll after
   the resource generation" gap (C++ rolls before `PopulateMapWithResources`) is
   compensated in the port by the separate RNG streams (`lib.rs:6189-6194`) and does
   not affect the determinism. `GameManager_HandleProximityOverlaps` and the close
   human landing warnings stay unported (`pregame.rs:36-37`) — a separate task, not
   part of this defect.
4. **Account for the determinism change:** the AI points will change (a different
   rule) — update the golden frames and the CRC/vectors of the affected runs,
   recording this deliberately (the AI base positions are part of the snapshot).

### 3.4 Regression tests

- **Unit** (`max_core/src/ai/strategy_tests.rs`): with a filled human
  `mission_supplies` record `is_viable_site` rejects the points where
  simultaneously |dx| ≤ proximity_range+4 and |dy| ≤ proximity_range+4 (both axes —
  Chebyshev): (14,15) is rejected at range 17, while (10,18) and (18,18) are
  accepted. The existing test `viable_site_rejects_enemy_landing_proximity`
  (`strategy_tests.rs:113-115`) must be extended with the "the opponent is a human"
  case.
- **Integration** (`max_app/tests/` or `max_core/tests/`): a single match — a human
  chooses point P on a map with a guaranteed continent; after the start the AI base
  L does not fall into the Chebyshev square: |dx| ≤ 17 and |dy| ≤ 17 from P do not
  hold simultaneously; L == `mission_supplies[AI].starting_position` == the AI's
  `target_location`, and the AI units stand at L (one point, no double choice).
- **QA** (optional): the "a human in the map center → start" scenario — on the
  frame the AI base is not closer than 18 cells on both axes.

---

## 4. The source summary table

| Defect | Oracle rule | Root in the port | Fix | Regression |
|---|---|---|---|---|
| 1. The powered building glow | `units_manager.cpp:2945-2962` (`:2954`), `world.cpp:542-557`, `world.cpp:329-334`, the colors — the `FRAMEPIC` palette | the tie-break `art-bank/src/scale.rs:245-282` (`:270-275`) + the FRAMEPIC color duplicates (12,12,12 → 19/23/25/207; 84,80,80 → 30/213; 72,56,36 → 22/24/200); the gate `check.rs:674-707, 949-1010` blesses the ties | the tie-break by the source pixel's anchor class; the per-range distribution gate; the bank regeneration | unit: a cyclic/static tie; gate: the ×scale² tolerance; HD frame: the body is static |
| 2. The Chosen masses tanks | `aiplayer.cpp:2249-2275` (the clan table), `ai.cpp:116-120`, `aiplayer.cpp:3719-3955` | no profile derivation from the clan: `settings.rs:1104-1116` → `default()` = CombinedArms (`profile.rs:766-771`); `drivers.rs:185-197` does not pass the clan | `StrategyProfile::for_clan` + passing the profile by the slot's clan when the strategy is not explicit | unit: the 8-clan table; integration: The Chosen → AIRPLT/FIGHTER, not LANDPLT/TANK |
| 3. The landing settlement | `game_manager.cpp:3076-3104` (humans first), `continent.cpp:32-47/49-75/135-144` (Chebyshev +4), `ai.cpp:80-103` (the fallback Euclidean 20), `settings.cpp:42-43` (3/14) | the double AI point choice (`lib.rs:6066-6088` the fallback rule → the landing by it; `lib.rs:6200-6206` the primary roll → unused and blind to the humans: `strategy.rs:2760-2766`) | one choice by the primary rule after filling the humans' `mission_supplies`; the roll's point — into `TeamDeployment`; the fallback rule — only as a fallback | unit: Chebyshev +4; integration: the AI base ≥ 18 cells on both axes and matches `target_location` |

## 5. The measurement methodology (reproducibility)

- The `FRAMEPIC` palette: the first 768 bytes of the `MAX.RES` resource (an 8-byte
  BigImage header offset); the effective screen color = (channel/4)·4 (a 6-bit DAC).
- The sprite frame indices: an ImageMultiHeader parser (`u16 image_count` +
  `u32` frame offsets + run lines {skip, count, indices}, the 0xFF terminator; the
  format — `origins/max-original-dasm/formats/spw.md`); used
  `origins/max-original-dasm/tools/spw_parser.py` and one-off measurement scripts.
- The bank: PNG `max-brh-assets/hd/sources_x2/unit_sprite_<TAG>_<FRAME>_x2.png`,
  the R channel = the palette index, A = the coverage.
- The cycle ranges and frequencies — `world.cpp:542-557`; the source frame and bank
  distributions are summarized in the §1.1/§1.2 tables.
- The oracles were not modified; the measurement scripts are temporary, outside the
  documentation repository.
