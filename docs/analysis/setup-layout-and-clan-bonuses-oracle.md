# Setup layout coordinates and clan bonuses — oracle vs the BRH port

Date: 2026-12-15. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust
port, `game-client/crates/`), QA (frames/repro), Coordinator (escalations).

Sources of truth (project priority order): **Interplay Oracle** (original data,
`origins/max-original/*` + `origins/max-original-dasm/*`), then **Klei Oracle**
(`origins/max-cpp-port/src/*` — cited as `file:line`). The oracles were read only and
not modified. "Port" = the BRH Rust client under `game-client/crates/`, cited with the
full path.

Scope (owner, four items):

1. `Setup` (SETUPPIC) — the exact coordinates of the **Host Address / Host Port /
   Player Name** fields, the **Music / FX / Voice / Video** sliders, and the
   **Volume / Enhanced graphics** labels, in the oracle and in the port.
2. Where the port currently draws them (the `preferences`/`OptionsMenu` draw) and
   what must be shifted per the owner's requirements.
3. (Folded into 1–2.)
4. **Clan bonuses** — how `team_clans` bonuses (attack / defense / production) are
   applied, and why a **Random** clan choice applies no bonuses; where the clan is
   assigned and where its bonuses are applied, and the port location where a
   `Random` clan does not pull the bonuses.

---

## Summary

| # | Item | Oracle rule (Klei, file:line) | Port root (file:line) | What to change |
|---|---|---|---|---|
| 1–3 | Setup layout (fields / sliders / labels) | `optionsmenu.hpp:70-107` (the `ulx` table) + `OptionsMenu::Init` `optionsmenu.cpp:402-484` (the `uly` roll); field/track offsets `optionsmenu.cpp:113-212` | `preferences.rs:362-518` (`DEFS`, the `ulx` table) + `preferences/draw.rs:309-367` (`layout`, the `uly` roll) + `preferences/draw.rs:369-420` (`build_row`, the field/track offsets) | The port is currently **1:1** with the oracle. Shifting a row = its position in `DEFS` (y) and its `ulx` (x); the concrete target deltas are the owner's requirement — **open question, see §1.5** |
| 4 | `Random` clan applies no bonuses | `ResourceManager_InitClanUnitValues` resolves `Random → Randomizer_Generate(8)+1` then applies trade-offs (`resource_manager.cpp:1285-1302`); bonuses applied per (clan, unit, attribute) via `ResourceManager_SetClanUpgradesFromClans` (`resource_manager.cpp:1214-1247`) over `Clans::GetUnitTradeoff` (`clans.cpp:360-433`) | `team_base_values(TeamClan::Random)` returns the plain base table (`max_core/src/unit_values.rs:324-333`); `boot.rs:159-167` applies `config.clans` **without resolving `Random`** | Resolve `Random` to a concrete `1..=8` clan (the oracle's `Randomizer_Generate(8)+1`) before `init_clan_unit_values`, and write it back to `team_clan` — §2.3 |

---

## 1. Setup (SETUPPIC) layout — coordinates

The `Setup` item of the main menu opens `OptionsMenu(PLAYER_TEAM_RED, SETUPPIC)`
(`menu.cpp:2331`); the game panel button opens `OptionsMenu(team, PREFSPIC)`
(`menu.cpp:2325`). Both render on one `PREFSPIC` panel 400×422, centered in the
640×480 frame: `ulx = (640−400)/2 = 120`, `uly = (480−422)/2 = 29`
(`preferences.rs:268-274`). All coordinates below are **local** to that panel; the
screen position is `local + (120, 29)`.

### 1.1 Oracle — the `ulx` table and the `uly` roll

The X column (`ulx`) is a literal in the `options_menu_buttons` table
(`optionsmenu.hpp:70-107`). The Y row (`uly`) is computed by `OptionsMenu::Init`
(`optionsmenu.cpp:402-484`): `window_uly` starts at 20 (`:408`); a section adds `+20`
(`:480`); every option whose `ulx == 25` adds `+20` (`:434-436`); a `LABEL` control
subtracts `20 − (Text_GetHeight() + 3) = 7` after drawing (`:456-459`). `SETUPPIC`
stops at the `preferences` section (`:463-466`), so the main menu shows only the
`setup` block.

`Volume:` is the only label and thus the only row that "collapses" by 7 px; the
`Enhanced graphics` checkbox shares the collapsed row.

| Control | `ulx` | `uly` (row top) | Oracle line |
|---|---|---|---|
| `Volume:` (label, `music_level`) | 25 | 60 → collapses to 53 | `optionsmenu.hpp:72`, `optionsmenu.cpp:458` |
| `Enhanced graphics (requires 16MB)` (checkbox) | 210 | 53 | `optionsmenu.hpp:73` |
| `Music` (slider) / `Disable Music` (checkbox) | 25 / 210 | 73 | `optionsmenu.hpp:74-75` |
| `FX` (slider) / `FX Disabled` (checkbox) | 25 / 210 | 93 | `optionsmenu.hpp:76-77` |
| `Voice` (slider) / `Voice Disabled` (checkbox) | 25 / 210 | 113 | `optionsmenu.hpp:78-79` |
| `Video` (slider) / `Disable Video` (checkbox) | 25 / 210 | 133 | `optionsmenu.hpp:80-81` |
| `Auto-Save Enabled` (checkbox) | 25 | 153 | `optionsmenu.hpp:82` |
| `Host Address:` (edit string, `PREFEDIT` 60×19) | 25 | 173 | `optionsmenu.hpp:83`, `optionsmenu.cpp:183` |
| `Host Port:` (edit int, `PREFEDIT` 60×19) | 25 | 193 | `optionsmenu.hpp:84`, `optionsmenu.cpp:168` |
| `Player Name:` (edit string, `PREFNAME` 187×17) | 25 | 213 | `optionsmenu.hpp:85`, `optionsmenu.cpp:183` |

Field / slider offsets (all relative to `ulx`, `uly`):

- **Slider** — caption `Text_TextBox(ulx, uly, 185, 20)`; the `PRFSLIT` groove 57×3
  at `x = ulx + Text_GetWidth(caption) + 10`, `y = uly + 8` (`optionsmenu.cpp:125-128`);
  the clickable area is `(ulx + Text_GetWidth(caption), uly, 77, 20)`
  (`optionsmenu.cpp:133`); the `PRFSLIDE` thumb 14×17 at
  `x = track + value·57/max − 7`, `y = uly + 1` (`optionsmenu.cpp:277-289`).
- **Edit field** — caption `Text_TextBox(ulx, uly, 185, 20)`; the box at
  `x = ulx + Text_GetWidth(caption) + 10`, `y = uly + (20 − h)/2`
  (`optionsmenu.cpp:197-198`); `PREFEDIT` 60×19, `PREFNAME` 187×17
  (`optionsmenu.cpp:168,183`). So `Host Port`/`Host Address` boxes sit at
  `y = uly + 0` and `Player Name` at `y = uly + 1`.
- **Checkbox** — `UNCHKED`/`CHECKED` 18×17 at `(ulx, uly)`, caption at
  `(ulx + 25, uly − 2) 155×24` (`optionsmenu.cpp:218,238`).

### 1.2 Port — where the same controls are drawn

The table and the roll are ported verbatim:

- `DEFS` (`preferences.rs:362-518`) carries the same `ulx` per key: `Volume:` at
  25 (`:364`), `Enhanced graphics` at 210 (`:365-370`), `Music`/`FX`/`Voice`/`Video`
  at 25 (`:371/:378/:385/:392`), `Host Address:` 25 (`:405-410`), `Host Port:` 25
  (`:411`), `Player Name:` 25 (`:412-417`).
- `layout()` (`preferences/draw.rs:309-367`) reproduces the `uly` roll: `y = 20`
  (`:311-315`), section `+20` (`:336`), `ulx == 25` `+20` (`:352-354`), label
  `−7` (`:358-361`), stop at the `preferences` section for `Setup` (`:326-330`).
- `build_row()` (`preferences/draw.rs:369-420`) reproduces the offsets: slider track
  `x = def.ulx + caption_width + 10`, `y = y + 8`, 57×3 (`:385-386`); edit field
  `x = def.ulx + caption_width + 10` (`:391/:401`); `EDIT_W/EDIT_H = 60/19`,
  `NAME_W/NAME_H = 187/17` (`preferences.rs:304-310`); checkbox label
  `(x + 25, y − 2)` (`:375`).
- The window, title and bottom buttons match the oracle: title 184×17 at (108,12)
  (`preferences.rs:277`, `optionsmenu.cpp:80`), `Done` (215,383), `Cancel` (125,383),
  `Help` (188,383) 62/62/25 × 23 (`preferences.rs:279-283`, `optionsmenu.cpp:60-78`).

**Conclusion: the port is currently 1:1 with the oracle** — there is no existing
coordinate discrepancy to repair. Any "shift" is a deliberate layout change, not a
parity fix.

### 1.3 What moves each control

Because the port computes Y from the row sequence and X from `ulx`, shifting a control
means editing the following spots:

| To move | Code point | Effect |
|---|---|---|
| a row **vertically** | its position in `DEFS` (`preferences.rs:362-518`) — every `ulx == 25` control advances the roll by 20 | changes `y` (and everything below it) |
| a control **horizontally** | its `ulx` argument in `def(…)` (`preferences.rs`) | changes `x` of the caption and of the field/track |
| a **field/track** independently of its caption | `build_row` (`preferences/draw.rs:385-401`): the `+10` gap and the `EDIT_W`/`NAME_W`/`SLIDER_SLIT_WIDTH` constants | moves the box/track relative to the caption |
| the two columns (left `ulx=25` / right `ulx=210`) | the `ulx` literals `25` and `210` in `DEFS` | moves the whole left or right column |

The bottom `Done`/`Cancel`/`Help` row is fixed at `y = 383` and is independent; the
video block (`Resolution`/`Filter`/`GPU adapter`) starts at `VIDEO_TOP = 250`
(`preferences.rs:335`), in the free area between `Player Name` (y 213..233) and the
buttons (y 383).

### 1.4 Owner requirements for the shift — current status

The only owner decision recorded so far for this dialog (2026-12-15) touches the
**video block**, not the base controls: the three glow rows were removed and the
anti-aliasing row replaced by a cyclic `Filter` button (`bloom-design.md` §4.2,
`preferences/video.rs:24-28`). No owner instruction that moves
`Host Address` / `Host Port` / `Player Name`, the four volume sliders, or the
`Volume` / `Enhanced graphics` labels exists in the workspace yet.

### 1.5 Open question (escalated to the Coordinator)

The task asks for "what to shift per the owner's requirements" for these controls.
The target positions are not derivable from the code (the port is already 1:1) and no
owner spec was found in the repo. Before the Developer moves anything, one of the
following must be confirmed:

1. the exact new positions (deltas or absolute local `x/y`) for each of the nine
   controls, or
2. whether the intent is to **drop** the `Host Address`/`Host Port` network fields
   (networking is reached through the `NetworkMenu`; the two fields are only stored),
   shifting the rows below them up, or
3. whether "shift" refers to something else entirely (e.g. re-spacing to give the
   video block more room).

The coordinates in §1.1/§1.2 are sufficient to encode any of these once the target is
given.

---

## 2. Clan bonuses — application and the `Random` gap

### 2.1 Oracle — the data and the application

**The data** — `Clans::LoadResource` reads `SC_CLANS` (`clans.cpp:283-301`), a JSON
resource whose `advantages.attributes` block holds, per clan, per unit type, a set of
signed deltas (`clans.cpp:172-187`, `UnitTradedoffs` `clans.cpp:86-140`). The
attributes are: `Turns to build`, `Hit points`, `Armor rating`, `Attack rating`,
`Move and fire`, `Movement points`, `Attack range`, `Shots per turn`, `Scan range`,
`Storage capacity`, `Ammunition`, `Blast radius`, `Experience`. `Clans::GetUnitTradeoff`
(`clans.cpp:360-433`) returns the delta for a `(clan, unit_type, attribute)` triple.

**The mapping** — `ResourceManager_SetClanUpgradesFromClans`
(`resource_manager.cpp:1214-1247`) maps the clan attribute ids to the
`UnitValues`/`RESEARCH_TOPIC` indices via `attrib_map[]` (`:1218-1233`), skips `FUEL`
(`:1236-1238`) and calls `unit_values->AddAttribute(i, value)` for every non-zero delta
(`:1240-1244`).

**The application** — `ResourceManager_InitClanUnitValues(team)`
(`resource_manager.cpp:1249-1304`):

1. reads the team's clan from the settings (`red/green/blue/gray_team_clan`; the
   derelict slot is fixed to `THE_CHOSEN`) (`:1254-1283`);
2. **resolves `Random`**: `if (team_clan == TEAM_CLAN_RANDOM) { team_clan =
   Randomizer_Generate(8) + 1; SetNumericValue(menu_team_clan_setting[team],
   team_clan); }` (`:1285-1288`);
3. writes `UnitsManager_TeamInfo[team].team_clan = team_clan` (`:1290`);
4. clears complexes + re-inits the clean base (`:1291-1292`);
5. for every unit type, copies the base and adds the clan trade-offs, writing the
   result to both base and current values (`:1297-1302`).

It is called for **every** team at `GameManager_InitUnitsAndGameState`
(`game_manager.cpp:2959`, loop `:2968-2970`), and again for the network player
(`game_manager.cpp:1866`) and on a clan packet (`remote.cpp:2918`). Because the
`Random → 1..8` roll happens inside `InitClanUnitValues`, **no team ever keeps
`Random=0`** — a random clan always becomes a concrete clan 1..8 and always receives
that clan's bonuses.

**What "attack / defense / production" means.** A clan bonus is a signed delta on a
unit attribute: offense — `Attack rating`, `Shots per turn`, `Attack range`,
`Ammunition`, `Blast radius`; defense — `Hit points`, `Armor rating`; production —
`Turns to build` (negative = cheaper/faster); plus mobility/recon —
`Movement points`, `Scan range`, `Storage capacity`, `Move and fire`, `Experience`
(agent). There is no separate production-*rate* multiplier — the "production" axis is
the build-cost trade-off.

### 2.2 Port — the same table, but `Random` returns the plain base

- The 95 trade-offs are generated from `SC_CLANS` into `CLAN_TRADEOFFS`
  (`max_core/src/unit_values_tables.in:200`), already in `RESEARCH_TOPIC` index order
  (0..13, `max_core/src/unit_values.rs:37-66`).
- `clan_tradeoff` / `apply_clan_tradeoffs` (`unit_values.rs:293-317`) apply the deltas.
- `team_base_values(clan)` (`unit_values.rs:324-333`) applies the trade-offs **only**
  when `clan != TeamClan::Random`; for `Random` it returns the plain `BASE_UNIT_VALUES`.
  The doc comment states the divergence explicitly: C++ replaces the clan with a
  random one, here a table without modifiers is returned.
- `TeamUnits::init_clan_unit_values(clan)` (`team.rs:262-267`) and the AI's
  `apply_clan` (`ai/strategy/strategy_choice.rs:502-505`) both funnel into
  `team_base_values`.

The clan reaches a team in two places:

1. **At match start (all teams)** — `boot.rs:159-167`:
   `config.clans.get(index).copied().unwrap_or(TeamClan::Random)` →
   `init_clan_unit_values(clan)`. `AppConfig::clans` defaults to
   `[TeamClan::Random; PLAYER_TEAM_COUNT]` (`types.rs:312,374`), and the setup screen
   records `Random` verbatim for the "random" pick (`setup/input.rs:144-151`). There is
   **no** `Random → 1..8` resolution here — a `Random` clan is applied as `Random`.
2. **At landing (computer teams)** — `select_strategy` → `select_team_clan`
   (`ai/strategy/strategy_choice.rs:353-355`, `:385-441`) picks a concrete clan from
   the rolled strategy and re-applies it; the `_ => TeamClan::Random` default
   (`:439`) is reachable only if the strategy is still unresolved.

### 2.3 Root cause and what to change

**Root cause.** The port never performs the oracle's `Random → Randomizer_Generate(8)+1`
resolution (`resource_manager.cpp:1285-1288`). `team_base_values(TeamClan::Random)`
returns the unmodified base table (`unit_values.rs:324-333`), and `boot.rs:159-167`
feeds `Random` straight into `init_clan_unit_values`, so:

- a human team whose clan is `Random` (the setup "random (chosen by the computer)"
  pick, or the default `AppConfig::clans`) gets **no** bonuses, whereas the oracle
  rolls a concrete clan and applies its bonuses;
- a computer slot whose `config.clans` entry is `Random` is only fixed up if/when the
  AI strategy later lands a concrete clan (`select_team_clan`); if the strategy stays
  unresolved it keeps `Random` with no bonuses.

**What to change.** Resolve `Random` to a concrete clan at the application boundary,
mirroring `resource_manager.cpp:1285-1288`:

1. In `boot.rs` (or wherever the clan is applied before `deploy_starting_units`),
   before `init_clan_unit_values(clan)`, map `TeamClan::Random` to a
   `1..=8` roll and write the resolved value back into `state.teams[i].team_clan` and
   into the config/`LocalSetup::team_clans` so the save header records the concrete
   clan (the oracle writes it back to `menu_team_clan_setting`).
2. Make the roll use the **same RNG stream and order** as the oracle's
   `Randomizer_Generate(8)+1` at that point in `GameManager_InitUnitsAndGameState`,
   otherwise `snapshot_bytes`/CRC pins shift (a re-pin must then be verified against
   the oracle, HR-3.2).
3. Keep `team_base_values(Random)` as-is (it must stay a pure function); the
   resolution belongs at the boot/landing layer, not inside the table builder.
4. Optionally guard `select_team_clan`'s `_ => TeamClan::Random` (`:439`) so a
   computer team with an unresolved strategy still resolves a concrete clan instead of
   falling through to no bonuses.

**Verification.** `max_core/tests/phase4_unit_values.rs` already pins
`team_base_values(TeamClan::Random) == BASE_UNIT_VALUES` and
`clan_tradeoff(TeamClan::Random, …) == 0`; the fix must not change those (the table
itself stays Random-less). The new behavior belongs in the boot path and should get an
integration test: a team configured with `Random` lands with a concrete `team_clan`
in `1..=8`, its `team_units` equal `team_base_values(that_clan)`, and the saved
`team_clan` header equal that clan.
