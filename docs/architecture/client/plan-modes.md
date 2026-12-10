# Plan: three game modes with 1:1 visual parity (v1)

Version: 1.3 · 2026-11-15 · Goal: `goal-094b619d`.

> Project status — **pre-alpha**: the modes are implemented in code and covered
> by tests, but per the results of manual testing the game is still raw and far
> from alpha. The "implemented" notes below mean that the functionality exists,
> not that the goal is complete.

## Principle

The client is visually **indistinguishable from the original** (every screen — by
the resources and layout of the C++ port); at the base is the project's Rust
architecture (max_core — the full deterministic simulation with AI, max_net —
the network, max_app — UI/loop).
Oracle: `origins/max-cpp-port/` (not modified). Visual status: `docs/visual-1to1-status.md`.

## Modes

### M-SP — Single-player game (against the AI) — **implemented (v1.1)**

A local match: 1 human team + 1–3 computer teams, no network.

**1:1 setup** — three screens in the order of the C++ `menu_custom_game_menu`
(`menu.cpp:2115`), module `max_app/src/setup.rs`:

| Screen | Oracle | Contents |
|---|---|---|
| Options (`OPTNFRM`) | `gameconfigmenu.cpp/.hpp` | all 6 panels: AI difficulty (6), turn/turn-end timers (7+7), game mode (2), starting credits (6), resource levels (4×3), victory condition (2×3 + a numeric limit) |
| Planet (`PLANETSE`) | `planetselectmenu.cpp/.hpp` | 3×2 planet mini-maps (`.WRL` + palette/4 + `Color_MapColor(...,true)`), group arrows `MNULAROU/MNURAROU`, the large picture `SNOW_PIC+world/6`, the name and description of 24 planets, Random/Cancel/?/Done |
| Players (`CHOSPLYR`) | `chooseplayermenu.cpp/.hpp` | 4 slots × Human/Computer/None (`CH_HUM/CH_CMP/CH_NON`), team flags `CH_TM1..4` + the emblem of the selected clan `CLN0..8LOGO` at (41,40), Cancel/?/Done |
| Clan (`CLANSEL`) | `clanselectmenu.cpp/.hpp` | 8 cards `CH_CN1..8_U/D` 91×86, logos `CLN1..8LOGO`, names, Random/Cancel/?/Done; the choice is written to `team_clans` |

The only addition to the layout: the **Name** field on the free strip of
`OPTNFRM` to the left of the buttons (in C++ the name is set in Preferences, the
screen is not ported yet).

**The local loop** — `max_app/src/local.rs`, a port of
`GameManager_GameLoop` + `GameManager_TeamTurnTurnBased`:

* a round goes through the teams RED → GREEN → BLUE → GRAY, `None`/`Eliminated`
  are skipped;
* the start of a team's turn — `GameState::manage_economy` (`ManageEconomy`) and
  `ProgressBuildState` as far as max_core covers it;
* computer: `Ai_BeginTurn(team)`, the turn runs in ticks until
  `AiPlayer::CheckEndTurn` reaches `end_turn_retry_counter > 120`
  (in C++ at this threshold `GameManager_RefreshOrders` closes the turn) — then
  packet `06` and the next team; the safety net is a tick limit;
* human: input (mouse/HUD as in the network), **End Turn** → packet `06`, the
  timer `settings["timer"]` (0 — no limit) closes the turn by itself;
* pause (`P`/the panel's Pause button) stops the ticks and the timer;
* the end of a round — `GameState::finish_turn` (`GameManager_TeamTurnFinish`):
  the victory conditions, `turn_counter += 1`, a reset of `finished_turn`.

**The victory/defeat screen** — `max_app/src/winloss.rs`, a port of
`menu_draw_game_over_screen` (`menu.cpp:165`): the background `ENDGAME1..9`, the
title `Game Over`, the team columns (number, name), the places (`1st place`…
`Eliminated`), `Points`, `Factories Built`, `Mines Built`, `Buildings Built`,
`Lost` (buildings), `Units Built`, `Lost` (mobile), `Upgrades` (`N Credits`),
`ENDARM` (273,458) and `ENDOK` + `OK` (293,458); Enter/Esc/a click on OK — to the
menu.

**Saving**: V70 is **read** into a local match
(`App::start_local_game_from_save` → the usual local loop). Writing
`GameState → V70` is not implemented (V70 holds the object tree `SaveUnit` +
`HeatMap` + `AiPlayerState` + hashes, which `GameState` does not have in that
form). The quick save of a local match is the `MXLS` container
(`LocalSave`: the settings + the phase + `GameState::snapshot_bytes()` + CRC),
see `App::local_save_bytes`/`write_local_save`/`read_local_save`.

**Tests**: `max_app/tests/local_sp.rs` (14) — setup from the UI → `team_types`,
5 turns against the AI (alternation, `Ai_BeginTurn`, AI tasks/orders), the timer,
the pause, victory on AI elimination + drawing the victory screen without panics,
the `MXLS` round-trip after a turn, loading V70 into a local match;
`max_app/tests/start_phases.rs` (10) — mobilization, the choice of the landing
site, the order of the hot-seat phases, AI sites, determinism.

**Frames**: `cargo run -p max_app --no-default-features --example sp_frames -- ../origins/max-original ../build`
→ `build/sp-options.png`, `sp-planets.png`, `sp-players.png`, `sp-game.png`,
`sp-victory.png`, `sp-defeat.png`.

**M-SP open questions**

* `GameState → SaveFile` (the full V70 write) — a separate task; until then the
  "save" of a local match is the `MXLS` container (a snapshot without the
  restoration of the simulation) + reading V70.
* `PlayMode::SimultaneousMoves` is supported by the loop (the teams' turns go
  sequentially, not simultaneously); for 1–3 AIs the behavior matches, but the
  concurrent `GameManager_TeamTurnConcurrent` (the shared `GameState_9_END_TURN`
  and the barriers) is not ported 1:1.
* The clans (`ClanSelectMenu`) are not ported; the Help screens (`PLANET_SETUP`,
  `NEW_GAME_SETUP`, `OPTIONS_SETUP`, `CARGO_SETUP`) and `ResearchMenu` are closed
  in P8 (see `docs/analysis/visual-1to1-status.md` §13).
* Production (`ProgressBuildState`: `SpawnNewUnits`, `ResearchMenu_NewTurn`) is
  ported: P2 — the `ProductionManager` queue/spawn, P6 — research
  (`max_core::research`, Research Center power) and purchased upgrades
  (`UpgradeMenu`).

### M-SP+: start phases — mobilization and the choice of the landing site — **implemented (v1.4, 2026-11-15)**

In C++ the match does not start right after `ChoosePlayerMenu`:
`menu_custom_game_menu` (`menu.cpp:2166`) calls
`GameManager_GameLoop(GAME_STATE_6_GAME_SETUP)`, and `GameManager_InitGame`
(`game_manager.cpp:3056`) for every human team **in descending slot order**
(`for (i = PLAYER_TEAM_MAX - 1; i >= PLAYER_TEAM_RED; --i)`) does:

1. `GameManager_CargoSelection(team)` → `CargoMenu` (`cargomenu.cpp`) —
   mobilization: buying the starting units for `start_gold` (only if
   `team_gold != 0`; `team_gold = start_gold + Clans::GetCredits(clan)`, for all
   clans `SC_CLANS` credits = 0);
2. `GameManager_SelectSite(team)` → `GAME_STATE_7_SITE_SELECT` — the map 112×112
   at zoom 4 (a cell of 4 px), a click chooses the site, `Enter`/a valid click —
   confirm, `Esc` — cancel; `GameManager_IsValidStartingPosition` requires
   4×4 of clean land;
3. `GameManager_HandleProximityOverlaps` — a check of the proximity of the
   landings.

Then the computer teams choose their sites themselves (`Ai_SelectStartingPosition`:
5×5 of land, ≥ `AI_SAFE_ENEMY_DISTANCE` from those that have already chosen), and
only after that does `GameManager_PopulateMapWithResources` generate the resources,
and `GameManager_ProcessTeamMissionSupplyUnits` land the armies.

The port: `max_app/src/pregame.rs` (the phase queue), `mobilize.rs` (CargoMenu),
`landing.rs` (SelectSite); the results go to `LocalSetup::start_positions` /
`team_loadouts` / `team_gold` → `NewGameConfig::deployments` →
`deploy_starting_units_with`. The AI sites — `setup::ai_choose_starting_position`.
Details and simplifications: `docs/analysis/visual-1to1-status.md` §11.

### M-HS — Hot-seat (2–4 players on one PC) — **implemented (v1.2)**

A local match: 2–4 human teams, turns in sequence. In C++ this is **not a
separate simulation mode** but a consequence of there being more than one human:

* `GameManager_UpdateHumanPlayerCount` (`game_manager.cpp:3267`) counts the
  `TEAM_TYPE_PLAYER` teams; with `> 1` it forcibly sets
  `GameManager_PlayMode = PLAY_MODE_TURN_BASED` (in a single-player game the
  counter is zeroed);
* `GameManager_TeamTurnTurnBased` (`:451`) goes through the teams RED → GREEN →
  BLUE → GRAY and calls `GameManager_UpdateGui(team, ...)` for each;
* in the `TEAM_TYPE_PLAYER` branch (`:2437`), on a team change
  (`GameManager_PlayerTeam != team`) `GameManager_UpdateGuiControl(team)` is
  called (`:2262`), which shows a **modal message**
  `MessageManager_DrawMessage(sprintf(_(c2eb), menu_team_names[team]), INFO, MODAL, true)`,
  that is, `DialogMenu dialog("Red Team:\nBegin turn.", true); dialog.Run()`.
  `GameManager_UpdateTurnTimer` is switched on **after** the return from the
  dialog (`:2490`), therefore the turn timer starts counting only after the
  confirmation;
* after the confirmation `GameManager_PlayerTeam = team`,
  `Access_UpdateMinimapFogOfWar(team, …)`, `GameManager_UpdatePanelButtons(team)` —
  the input, the fog of war and the panels switch to the new player;
* RED sees the window first as well: `GameManager_InitGame` sets
  `GameManager_PlayerTeam = PLAYER_TEAM_ALIEN` (or the first computer team,
  `:3076`), so on the first turn `PlayerTeam != team` too;
* the team names in hot-seat — `Red Team`/`Green Team`/`Blue Team`/`Gray Team`
  (`menu.cpp:1941`: `player_name` is substituted only in a single-player game).

**The transition screen — 1:1** (`max_app/src/hotseat.rs`):

| Element | Oracle | Implementation |
|---|---|---|
| the window background | `Window(HELPFRM, GameManager_GetDialogWindowCenterMode())`, the resource `HELPFRAM` 301×231, `dialog_center_mode = 0` → the center of `WINDOW_MAIN_MAP` (180,18) 448×448 | `DIALOG_RECT = (253,126,301,231)`, `HELPFRAM` with the window palette (`palette_from_image = false`, as in C++) |
| the text | `DialogMenu::DrawText`: `GNW_TEXT_FONT_5`, `GNW_TEXT_OUTLINE \| 0xFF`, the area `(20,14)` 265×175, the lines centered, the block centered vertically, the step 10 px | `TEXT_RECT`, `hotseat::turn_message()` = `"<Team>:\nBegin turn."` (`_(c2eb)` + `_(f394/a8a6/a3ee/319d)`) |
| the button | `Button(HELPOK_U, HELPOK_D, 120, 193)` 65×24, the label `_(ae0b)` = `OK` (`Fonts_GoldColor`) | `OK_RECT`/`ok_rect_frame()`, `HELPOK_U/D` |
| closing | `ProcessKey`: `GNW_KB_KEY_RETURN`, `GNW_KB_KEY_ESCAPE`, a click on `OK` | Enter/Esc/a click on `OK` (`hotseat::ok_at`) |

A difference: there is no `BLDUP`/`BLDDWN` scrolling (`row_count > 17`) — the message
occupies two lines.

**The entry point** — `Multiplayer Menu` (`menu_multiplayer_menu_loop`, `:2361`):
"Multiplayer Game" of the main menu → `Host Network Game` / `Join Network Game` /
**`Hot Seat Game`** / `Hot Seat Scenarios` / `Load Hot Seat Game` / `Cancel`
(the new screen `Screen::MultiplayerMenu` in `max_app/src/ui.rs`, the layout
1:1: `MAINPIC`, the title `Multiplayer Menu` at (236,145), the buttons `BLANK_*` 200×29
at x=385 y=175/210/280/315/350 and `Cancel` `SBLNK_*` 100×30 at (435,420)).
`Host Network Game` opens the Multiplayer Setup Menu in host mode
(`Screen::NetworkMenu`, `networkmenu.rs`), `Join Network Game` — the same screen in
join mode with the live packet-28/44 discovery list; `Start` on the host screen
binds the live P2P lobby, `Ready` on a joined host enters the match
(`docs/analysis/network-screens-oracle.md` §5/§5.1). The scenarios and loading a
hot-seat are not ported yet (the buttons print the status).

**Setup** (`max_app/src/setup.rs`) — the same three screens, but
`is_single_player = false` (`GameSetupForm::hot_seat()`):

* the title of the team screen — `Hot Seat Menu` (`_(55c8)`), rather than `Custom Game Menu`;
* "Human" on another slot does **not** carry over the human flag
  (`ChoosePlayerMenu::EventSelectHuman`, `:79`) — 2–4 humans can be chosen;
* the starting values of `menu_choose_player_menu_loop` (`:1883`): RED — human,
  GREEN — human, BLUE/GRAY — empty;
* `EventDone` requires two humans: `There must be at least two human players to
  begin a hot seat game.` (`_(06ec)`); computers in the mix are admissible.

**The loop and the input** (`max_app/src/local.rs`):

* `State.player_team` switches to the active human at the start of their turn —
  the selection, the orders, the panels, the fog and the cursor look at them (`GameManager_PlayerTeam`);
  at the start of the turn the selection is reset (`hud.clear_interaction`);
* on a change of the human team `LocalGame::notice` opens
  (`hotseat::TurnNotice`); while it is open, `local_update` **does not update and does
  not count the timer**, and `handle_session_input` accepts only a confirmation
  (a click on `OK`/Enter/Esc) — like a loop standing in `DialogMenu::Run()`;
* the AI turn (if there is one between humans) plays itself, without the window: during it the orders
  and the selection are blocked (`LocalGame::input_blocked`), the panels/minimap
  remain view-only;
* `End Turn` and the timer `settings["timer"]` work **for each human
  team** separately (`timer_left` is re-initialized at the start of the team's turn);
* hot-seat is always turn-based (`LocalSetup::effective_play_mode`), like
  `GameManager_UpdateHumanPlayerCount`;
* `mission_category = MISSION_CATEGORY_HOT_SEAT` (`HotSeat` in max_core),
  the team names — `LocalSetup::display_name` (in hot-seat always `* Team`);
* `player_team` at the start of a match — `PLAYER_TEAM_ALIEN`, so that the first
  team sees the window as well; the outcome of the match (`LocalOutcome::team`) — the team on whose turn
  the round closed, like `GameManager_PlayerTeam` in C++;
* the `MXLS` save — version **2** (the `hot_seat` flag added), version 1 files
  are rejected.

**Tests**: `max_app/tests/hot_seat.rs` (13) — the hot-seat form (the human flag does
not move, the title, `_(06ec)`), the forced turn-based mode, the transition window at
the first and the subsequent players, the RED ↔ GREEN alternation, the turns of all four
humans in order, the AI between humans, "the window freezes the timer", "control of one's own
units only" (another's is not selected, another team's orders do not change, on a
change of the player the selection is reset), the blocking of the input during the AI turn and on the
transition window, the drawing of the window (`HELPFRAM` + the `OK` button + the text), `Hot Seat Menu` in
the 640×480 frame and `Multiplayer Menu`.

**Frames**: `cargo run -p max_app --no-default-features --example sp_frames -- ../origins/max-original ../build`
→ `build/hs-players.png` (Hot Seat Menu, 2 humans + an AI),
`build/hs-turn.png` (the "Red Team: Begin turn." window), `build/hs-turn2.png`
(the GREEN window), `build/hs-game.png` (the second human's turn), `build/hs-ai.png`
(the RED window after the computer's turn).

**M-HS open questions**

* `Hot Seat Scenarios` is ported (2026-12-10): the button opens `GameSetupMenu`
  with `is_single_player = false` (`menu.cpp:2424`), the chosen mission then shows
  the options and choose-player screens and starts with the menu's team types
  (`saveload.cpp:977-984`). The same list opened from `New Game` →
  `Custom Scenarios` is the single-player variant (one human against the
  computers). `Load Hot Seat Game` (`SaveLoadMenu_MenuLoop(MISSION_CATEGORY_HOT_SEAT)`)
  is not ported yet — the button prints the status.
* The clans (`ClanSelectMenu`) are implemented: 8 cards with logos, Random/
  Cancel/?/Done, the selected clan is written to `LocalSetup::team_clans` and
  applied to the starting attributes of the units (`NewGameConfig::clans`).
  Under the cards the description of the archetype is shown (`description.en-US` from
  `SC_CLANS`, the table `CLAN_DESCRIPTIONS`) and the table of the bonuses per unit
  (`CLAN_TRADEOFFS`, the order of `ClanSelectMenu::DrawClanUpgrades`).
* The full V70 write for hot-seat has not appeared (a shared M-SP item).

### M-NET — Network game (Horizon) — works; the refinements **implemented (v1.3)**

Already working: 2 clients × 10 headless turns (`live-smoke.sh`) and a match in a window
(6 turns, orders `38`, chat `18`, barriers `45/52/53/54` without timeouts).
The M-NET refinements (v1.3) removed two UX workarounds without which Create did not reach
the game stage:

**1. A retry of the first connection (`Create game → Join → SessionHandle::start`).**
A headless session takes 10–15 s to start, and the first `ENet connect` ended with
`connect timed out after 10s`. Now `max_app/src/net.rs`:
`JoinRetryPolicy { attempts, timeout, budget }` and `retry_join` — the same
principles as in `ReconnectPolicy` (transport + resume-54, see
`protocol.md` §9), but **for the first** connection:

* the delays `1, 2, 3, 5, 8, 11` s (`JOIN_RETRY_BACKOFF`), a window of 30 s;
* the timeout of one attempt — 4 s (ENet connect + `TP 00`), by default
  6 attempts; `--join-retry-attempts N` / `--join-retry-timeout S`
  (only `--connect`/`--ui`; `0` attempts = one attempt without retries);
* the status in the window: `Session warming up — attempt N/M` via
  `FrameSink::join_status`; in the log — the line `join: сессия разогревается — попытка N` (quoted log, RU);
* `CreateForm`: `create_game` → immediately `InSession` with a retry, it does not
  return to the list of games; `Horizon JoinGame` is repeated too if the server has not
  registered the game yet (`join_horizon_with_retry`).

**2. `data_hash` by default (without `--handshake-patches`).**
A server without `PATCHES.RES` in `game_data` computes the hash as
`SHA256(MAX.RES) + ""` (64 hex). A client without the explicit flag
(`handshake_data_hashes`) tries in order:

1. the full hash `SHA256(MAX.RES) ‖ SHA256(PATCHES.RES)` (128 hex);
2. after `TP 03 reason=GameData` — it reconnects once with the hash of `MAX.RES`
   only (64 hex), **the ticket is the same** (there is no repeated `JoinGame` —
   `start_with_hash_fallback`);
3. a repeated `GameData` refusal or a refusal for another reason (`Version`,
   `SessionTicket`, `Unknown`) — an error; for `GameData` with the hint
   `--handshake-patches <PATCHES.RES of the server>`, without a fallback.

The explicit `--handshake-patches` keeps the previous behavior: exactly one hash
variant, the fallback switched off.

**Tests** (`max_app/src/net.rs`, 7 unit tests + a UI test):

* `join_backoff_is_one_two_three_five_eight_eleven` — the schedule and `0`;
* `join_retry_succeeds_on_the_second_attempt_after_backoff` — a mock connector:
  the 1st attempt ends with an error, the 2nd passes; `start_paused` records exactly 1 s of
  backoff;
* `join_retry_attempt_timeout_is_bounded_by_the_policy` — a time control:
  2 attempts of 2 s + 1 s of backoff = 5 s, without hanging;
* `game_data_reject_falls_back_to_the_max_only_hash` — the mock rejects the full
  hash, accepts MAX-only; the session starts, the MAX part is the same;
* `version_reject_is_neither_retried_nor_fallen_back` — another `TP 03` does not
  trigger the fallback;
* `handshake_hashes_try_full_then_max_only_by_default` — the hash variants,
  the explicit flag and a missing local `PATCHES.RES`;
* `join_progress_status_names_the_attempt_and_the_fallback` — the status line;
* UI: `ui::tests::create_form_creates_a_game_and_enters_the_session_with_mock_client`
  — Create immediately `InSession`, `CreateGame` once, `ListGames` not
  repeated.

**A live smoke** — `bash cicd/scripts/live-smoke.sh 10` **without**
`--handshake-patches`: both clients get `TP 03 GameData`, reconnect
with the 64-character hash and pass 10 turns; the script checks
`data_hash=<hex>(64)` and the absence of `Session failed` in `a.log`/`b.log`.

Open questions: the spectator (there is no `TEAM_TYPE_SPECTATOR`/snapshot) and a full
SNAP for a reconnect — see `protocol.md` §9.2/§12. A reconnect into an ongoing match
is implemented via ENet+`TP 00`, the continuation of lockstep and resume-54 (without SNAP:
54 covers the units/economy of one's own team). `--handshake-patches` remains
an emergency override. Three clients have been checked by `live-smoke-3.sh`.

## Order

M-SP — implemented → M-HS — implemented → the M-NET refinements — implemented. Each stage: a commit + tests +
a screenshot as evidence.

## Common to all modes

- The visuals: all screens follow the C++ resources; the regression comparison of the frames against the goldens of the C++ port
  (`build/run/dbg.png`, `build/smoke-window.png`).
- The tests: all the tests of the game-client workspace pass; the smoke scripts are repeatable.
- The artifact: the Windows UI + Linux are rebuilt after each stage.
