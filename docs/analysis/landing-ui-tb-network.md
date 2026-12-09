# Landing UI and Turn-Based network — two oracle gaps

Two defects where the Rust port diverges from the Klei oracle
(`origins/max-cpp-port/src/`), cross-checked against the port
(`game-client/crates/max_app/src/` and `game-client/crates/max_core/src/`).

1. **Landing UI** — during the landing/site-select phase the port shows the open
   interface, has no site marker and plays no landing animation; the original
   keeps the left panel covered, drives the choice with a cursor **and** a
   `MASTER` marker, and runs the deploy + panel-open sequence only when the match
   starts.
2. **Turn Based in a network match** — a party that chose Turn Based is forced to
   simultaneous moves and the AI acts in every team's turn; the original selects
   the mode from the settings and, in Turn Based, runs `Ai_BeginTurn` only for
   the active team.

Terminology per `docs/glossary.md`: the left panel is the interface column the
original covers with the two plates `PANELTOP`/`PANELBTM`; "site select" is
`GAME_STATE_7_SITE_SELECT`; "deploy" is `GAME_STATE_12_DEPLOYING_UNITS`.

---

## 1. Landing UI

### 1.1 Oracle (what the original does, `file:line`)

The start chain is `GameManager_GameSetup` → `GameManager_InitGame` →
`GameManager_PlayerMissionSetup(team)` for every human team (descending slot
order), then `GameManager_ProcessTeamMissionSupplyUnits` for every playing team.

**Phase and cursor.**

| Fact | Source |
|---|---|
| The phase enters `GAME_STATE_7_SITE_SELECT` and shows the mouse | `game_manager.cpp:1241` `GAME_STATE_7_SITE_SELECT`, `:1243` `mouse_show()` |
| `GameManager_SelectSite` sets the window cursor to `CURSOR_HAND` and spawns a temporary `MASTER` unit as `GameManager_SelectedUnit` | `game_manager.cpp:1366` `Cursor_SetCursor(CURSOR_HAND)`, `:1371-1382` `UnitsManager_SpawnUnit(MASTER, …)` |
| The `MASTER` is moved onto the chosen cell and the proximity zones are drawn | `game_manager.cpp:1397` `UnitsManager_MoveUnit`, `:1398` `GameManager_DrawProximityZones` |
| Per-cell cursor in site select: valid → `CURSOR_UNIT_GO`, invalid → `CURSOR_UNIT_NO_GO`, outside the map → `CURSOR_HAND` | `game_manager.cpp:4263-4277` `GameManager_GetWindowCursor` |
| The "Select starting location." message box | `game_manager.cpp:1313-1322` `GameManager_DrawSelectSiteMessage` |
| The minimap is hidden while site select/deploy is active | `game_manager.cpp:1116-1127` |

The indicator is therefore **two-fold**: the mouse cursor
(`CURSOR_UNIT_GO`/`NO_GO`/`HAND`) **and** the `MASTER` unit selected as
`GameManager_SelectedUnit` (with `GameManager_DisplayButtonScan`/
`GameManager_DisplayButtonRange` enabled at `:1380-1381`) — the unit the selector
and the scan/range rings are drawn around.

**Panel — closed during site select, opened at match start.**

The left panel is covered during site select and only uncovered when the match
really starts:

| Fact | Source |
|---|---|
| `MenuLandingSequence::Init(enable_controls)` loads the two blank plates `PANELTOP`/`PANELBTM` over the panel windows | `menulandingsequence.cpp:60-97` |
| It is armed while the game data are prepared, `enable_controls = (GameState == GAME_STATE_7_SITE_SELECT)` | `resource_manager.cpp:1179` |
| `OpenPanel()` plays `IOPEN0` and slides the plates apart in 12 steps (top up, bottom down) | `menulandingsequence.cpp:112-139` (`AnimateStep` `:99-110`) |
| `OpenPanel()` runs at `GAME_STATE_11_TURN_ACTIVE`, i.e. **after** the site is chosen (new game / load) | `game_manager.cpp:1907`, `:1953` |
| `ClosePanel()` reverses it when the match ends | `game_manager.cpp:2013` → `menulandingsequence.cpp:141-156` |

So during site select the map fills the window over the covered panel; the
interface is revealed only after the landing, with the opening animation.

**Landing animation.**

| Fact | Source |
|---|---|
| The armies are deployed in `GAME_STATE_12_DEPLOYING_UNITS` — mining station, slabs, power generator, then each loadout unit | `game_manager.cpp:4967-5031` `GameManager_ProcessTeamMissionSupplyUnits` (`:4981` state, `UnitsManager_DeployUnit` calls `:4989/4996/5003/5009/5025`) |
| `UnitsManager_DeployUnit` is the actual unit-creation entry | `units_manager.cpp:2354` |
| After the site is chosen the view zooms 4 → 8 → … → 64 (the arrival zoom) | `game_manager.cpp:1909-1927` |

### 1.2 Port — where it is now

The network start phase lives in `net/landing.rs` and the drawing in `landing.rs`
/ `sinks.rs`.

| Concern | Port location | What it does |
|---|---|---|
| Start phases | `net/landing.rs:201-406` `run_mission_setup`, `:414-472` `run_client_session` | drives `PreGameFlow` (mobilize → landing), then `initialize_game_with_supplies` → `run_game_loop`; **no `open_panel`** |
| Site-select screen | `landing.rs:287-351` `LandingScreen::draw` | `chrome.draw(frame)` (`:307-309`) → the full `FRAMEPIC`; then map, message, cursor |
| Chrome | `chrome.rs:60-80` `Chrome::draw` | fills the whole window with `FRAMEPIC` — the **open** in-game interface (panels, buttons) |
| Cursor | `landing.rs:491-534` `draw_cursor`, `:565-577` `cursor_for_screen_point` | `UnitGo`/`UnitNoGo`/`Hand` — ported |
| Sink wiring | `sinks.rs:195-254` `draw_mission_setup` (`:208-222` passes `assets.chrome`), `:389-469` `mission_setup_frame` | draws the landing screen through the sink |
| Panel animation | `panel_anim.rs:78-90` `PanelPhase::Rest` default, `:94-217` `PanelAnimation`; `dialogs.rs:150-174` `open_panel`/`close_panel` | animation is implemented, but `Rest` = panel **open**, and the network path never triggers it |

### 1.3 What is wrong and what to change

1. **Panel is open during site select.** `LandingScreen::draw` blits the full
   `FRAMEPIC` (`chrome.rs:60-80`) while the oracle covers the left panel with
   `PANELTOP`/`PANELBTM` and only uncovers it at match start
   (`menulandingsequence.cpp`, `game_manager.cpp:1907/1953`). The port's
   `PanelAnimation` starts in `Rest` = open (`panel_anim.rs:78-90`).
   - *Change:* during `PreGameStage::Landing` the left panel must be drawn
     **covered** (the two plates over the panel area, `PanelPhase::Covered`), and
     `open_panel()` must run at the transition from `run_mission_setup` into
     `run_game_loop` — the network analog of `game_manager.cpp:1907` and of the
     local path's `app.open_panel()` in `ui_loop_events.rs:242/338`.
2. **No site marker.** Only the cursor is drawn (`landing.rs:491-534`); the
   oracle's temporary `MASTER` unit (`game_manager.cpp:1371-1382`) with its
   scan/range indication and proximity zones (`:1380-1381`, `:1397-1398`) is
   absent. `landing.rs:55-64` documents this as a deliberate omission.
   - *Change:* port the `MASTER` site marker (a surveyor selected as the active
     unit at the cursor cell) and, if the proximity check is restored, the
     proximity zones; at minimum the visible selection indicator the original
     draws around the chosen cell.
3. **No landing animation.** Units are deployed by the shared generator
   (`initialize_game_with_supplies` → `TeamDeployment`, `net/game.rs:87-120`)
   with no `GAME_STATE_12_DEPLOYING_UNITS` phase, no arrival zoom
   (`game_manager.cpp:1909-1927`), and no panel-open animation in the network
   match (no `open_panel` in `net/`).
   - *Change:* sequence the deploy as a distinct phase and run the arrival zoom +
     `open_panel()` when the first in-game frame starts; the deploy itself stays
     deterministic (both clients build the same `TeamDeployment` list).

---

## 2. Turn Based vs Simultaneous Moves in a network match

### 2.1 Oracle (what the original does, `file:line`)

**Mode selection.**

| Fact | Source |
|---|---|
| `GameManager_PlayMode` is read from the `play_mode` setting — the network flag does **not** override it | `game_manager.cpp:3026` `GetNumericValue("play_mode")` |
| The game loop branches on it: simultaneous → `TeamTurnConcurrent`, otherwise → `TeamTurnTurnBased` | `game_manager.cpp:651-665` (`:655-660`) |

**Turn Based — AI acts only in its own turn.**

| Fact | Source |
|---|---|
| `TeamTurnTurnBased` walks the teams RED → GRAY, calling `GameManager_UpdateGui(team)` for each active team | `game_manager.cpp:451-498` (`:458-474`) |
| `UpdateGui` sets `GameManager_ActiveTurnTeam = team` and, for `TEAM_TYPE_COMPUTER`, calls `Ai_BeginTurn(team)` — the **only** place the full AI turn starts | `game_manager.cpp:2407-2518` (`:2411`, `:2478`) |
| `Ai_BeginTurn` → `AiPlayer_Teams[team].BeginTurn()` (the strategy/move pass) | `ai.cpp:148-152` |
| In another team's turn there is **no** `BeginTurn`; the AI only reacts — `Ai_CheckReactions` (reminders, spotted targets) runs every tick for all teams | `game_manager.cpp:5189-5200` (`:5193`/`:5199`), `ai.cpp:407-432` |

**Simultaneous — AI acts for every computer team at once.**

| Fact | Source |
|---|---|
| `TeamTurnConcurrent` calls `Ai_BeginTurn(team)` for **every** `TEAM_TYPE_COMPUTER` team except the local player's | `game_manager.cpp:500-528` (`:524-528`) |
| It re-asserts `PLAY_MODE_SIMULTANEOUS_MOVES` after the end-turn wait | `game_manager.cpp:570` |

Net effect: in Turn Based the AI's `BeginTurn` is gated on
`GameManager_ActiveTurnTeam == team`; in simultaneous it is ungated.

### 2.2 Port — where it is now

| Concern | Port location | What it does |
|---|---|---|
| Mode forced to simultaneous | `net/game.rs:202-207` | `simulation_play_mode = SimultaneousMoves` whenever the party has a `Computer` seat, discarding the lobby's `ini_play_mode` |
| AI armed for every computer team at install | `net/game.rs:245-249` | `universe.ai_begin_turn(team)` for **all** `TeamKind::Computer` slots |
| AI re-armed every round | `game/turn.rs:451-468` `finish_turn` | the `network_game` branch runs `start_team_turn` + `ai_begin_turn` for **all** computer teams on every round close |
| AI end-turn is concurrent | `ai/turn.rs:210-253` `ai_check_end_turn` | the non-TurnBased branch loops over **all** computer teams (`:230-242`) |
| The desync-fix that made the whole network concurrent | `game/turn_orders.rs:157-167` `order_pass_team` | returns `None` (every team acts) when `network_game` is set, independent of `play_mode`; `order_pass_frozen` (`:190-204`) is thereby disabled for network |
| The loop never advances teams | `net/game_loop.rs:69-363` | the lockstep loop runs barriers 53/52/54/45 and never calls `next_team`/`start_team`; `net/game.rs:217` pins `active_turn_team = local_team` |

The current design is deliberate and documented in `net/game.rs:195-207`: a
lockstep round never enters a team through the turn machine, so the port forces
concurrent mode to keep the AI acting. The `order_pass_team` shortcut
(`turn_orders.rs:147-156`) is the second, lower-level reason the whole match is
concurrent: freezing the peers' units was removed because the owned slot of the
per-team `54` state sync is authoritative and a frozen peer looked stuck.

### 2.3 What is wrong and what to change

1. **`net/game.rs:202-207`** must not force `SimultaneousMoves`. Keep
   `play_mode_from_settings(settings)` for the simulation, as the oracle reads
   `play_mode` directly (`game_manager.cpp:3026`) and branches on it
   (`game_manager.cpp:655`).
2. **The AI must act only in its own turn in Turn Based.** Remove the
   all-computer `ai_begin_turn` fan-out at `net/game.rs:245-249` and in
   `game/turn.rs:451-468`; instead drive the team-turn machine
   (`next_team`/`start_team`, `game/turn.rs:111-201`) so that only
   `active_turn_team`'s computer slot gets `Ai_BeginTurn` — the port of
   `game_manager.cpp:2478`. This requires the lockstep loop to advance the active
   team between rounds (packet 06 per active team, `remote.cpp:1949`), i.e.
   restore the Turn Based barrier cadence instead of the one-shot 52/54/45 round.
3. **`game/turn_orders.rs:157-167`** must drop the unconditional `network_game`
   shortcut: in Turn Based a network match has to freeze foreign teams exactly
   like a local one (`order_pass_frozen`), so the AI does not "drive in the other
   team's turn". The desync that motivated the shortcut (peers' units standing on
   the last `54` cell, `turn_orders.rs:147-156`) must be re-solved through the
   per-team `54` ownership, not by disabling the freeze.
4. **`ai/turn.rs:210-253`** — the TurnBased branch (`:216-228`, only the active
   team) is already correct; once (1) and (2) are fixed the concurrent fallback
   is no longer taken for a Turn Based party.

---

## Priorities

1. `net/game.rs:202-207` + the AI fan-out (`:245-249`, `game/turn.rs:451-468`) —
   the root of "the AI drives in every turn".
2. `game/turn_orders.rs:157-167` — the root of "the whole network is concurrent".
3. Landing panel cover + `open_panel()` in the network path (`landing.rs`,
   `sinks.rs`, `net/landing.rs`).
4. `MASTER` site marker and the landing/deploy animation (`landing.rs`,
   `net/game.rs` deployment).
