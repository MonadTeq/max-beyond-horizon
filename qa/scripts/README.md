# The M.A.X. client QA scripts (layers 2–4)

This directory is layer 2 (**the scripted UI driver**), layer 3 (**golden frames**) and
their CI harness from `docs/qa-plan.md`. Everything runs **in-process, without SDL, a window
or the network**: the `max_app` screens and the game loop are pure functions of `InputEvent`,
so the script presses the same buttons a player would with the mouse and gets the same frames.

```
qa/
├── scripts/sp-full.qa          # a single-player game: New Game → Options → Planet → Players → 3 turns with the AI
├── scripts/landing-anim.qa     # the landing-site proximity ring expansion: a real click and eight frames of the radii
├── scripts/hs-2.qa             # two-player hot-seat: the "Begin turn" windows, 2+ rounds, team alternation
├── scripts/visual-screens.qa   # a walk over all screens; the frames = the golden/ benchmarks
├── scripts/screens-inventory.qa # the UI-inventory capture: Game Setup Options, Hot Seat Scenarios, the repair shop, the OK/Cancel and exit dialogs, Quick build, the chat window, the desync popup and Load Hot Seat Game
├── scripts/screens-subviews.qa # the UI-inventory sub-views: the four MissionSelect category titles and the Reports Units/Casualties/Score tabs
├── scripts/screens-repair-shops.qa # the repair-shop sub-views: the Hangar/Depot/Barracks/transport holds with a unit inside (the four SCR.0000.102.006.001..004 frames)
├── scripts/screens-repair-shops-dock.qa # the DOCK variant of the slot list (empty and with a Corvette) — the two SCR.0000.102.006.005..006 frames, E_DOCK behind every slot
├── scripts/victory.qa          # a game to the "victory" outcome + the victory screen
├── scripts/production.qa       # P2: a constructor → BuildMenu → TRAINHAL in 10 turns → ADUMP + POWGEN/FDUMP/HABITAT into the complex → a factory → INFANTRY
├── scripts/save-load.qa        # P3: 2 turns → save_v70 → load in a fresh App → the same turn/units
├── scripts/upgrade.qa          # P6: the upgrades screen (U) → a purchase → Done/Cancel, gold
├── scripts/research.qa         # P6: a Research Center → O (power) → 16 turns → level 1
├── scripts/research-help.qa    # P7: ResearchMenu (center allocation) + 4 Help screens
├── scripts/cargo-full.qa       # P7: the full mobilization (15 types, cargo, modernization, upgrade)
├── scripts/soak-100.qa         # P4: a 100-turn soak game (human + computer), mem/frames/asserts
├── scripts/edge-cases.qa       # P4: TC-1106/1111/1112 — click spam, unicode, a repeated start
├── scripts/move-input.qa       # TC-0601/0603/0604: click selection → an LMB order → End Turn → the unit moved
├── scripts/unit-menu.qa        # TC-0622–0626: the unit command menu (a repeated click), Sentry, Esc, modality, Build
├── scripts/allocate.qa         # TC-0627–0629: the allocate item → the ALLOCFRM dialog → set/row → Done (08/P5) → the complex income
├── scripts/xfer.qa             # TC-0632–0635: X-FER (TransferMenu) → Done (08/P3) → ProcessTransfer ↔ the complex
├── scripts/preferences.qa      # TC-0935: the Preferences/Setup dialog (PREFSPIC/SETUPPIC), 4 golden
├── scripts/ai-turn.qa          # A2/A3: my turn → the AI turn on the endturn timer (45 s, the button pressed, 00:45→00:30) → the turn back
├── scripts/sp-tb.qa            # Turn Based SP: RED→GREEN→BLUE→RED, 2 computers, endturn-frames
├── scripts/four-ai.qa          # four-slot AI observation: 24 turns on The Cooler, per-turn V70 + red/green/blue/gray base frames + combat area + animation bursts
├── scripts/ai-vs-ai-gui.qa     # two AI slots, 100 turns, Visibility::Full: GUI frames, base crops, per-turn log and final summary
├── scripts/combat-tb.qa        # Turn Based combat: a ROCKET shot → the RKTSMOKE trail → the explosion → the tank flash → End Turn
├── scripts/missile-line.qa     # the projectile flies ALONG A STRAIGHT LINE (the −3/+3 diagonal after AI A.4): `assert missile-line`, the trail along the line
├── scripts/build-cancel.qa     # a builder cannot be led away (UNIT_NO_GO); the cancellation — only an explicit `stop` (CancelBuilding)
├── scripts/build-site-anchor.qa # the 2×2 ghost and the placed site from one viewport: the frames before/after the confirmation
├── scripts/panels.qa           # the 3×3 left-panel buttons: the toggles and their overlays (overlay/panel)
├── scripts/network-menu.qa     # the Multiplayer Setup Menu (MULTGAME): the host lobby, the clan screen and the join lobby
├── scripts/pipeline.qa         # the CNCT_4W pipeline at zoom 16: adjacent pipe segments join without a seam
├── scripts/load-scenarios.qa   # the three load/scenario buttons: main-menu Load Game (Custom) and the lobby Load (Multi) / Scenarios (MPS)
├── scripts/reports.qa          # the REPORTS button → ReportMenu: Units/Casualties/Score + filters
├── scripts/story-screens.qa    # stage 3b: Campaign 1 → the intro-story (text/background/MVE video) → a game
├── scripts/campaign-goal.qa    # the campaign GOAL button (GOAL_OFF/"Goal") and the goal modal (title + description)
├── golden/*.png                # the visual-screens.qa benchmarks (20 frames, ~2.2 MiB)
├── golden/production/*.png     # the BuildMenu benchmarks, the site, its growth and the builder frames (production.qa)
├── golden/upgrade/*.png        # the UpgradeMenu benchmarks (upgrade.qa)
├── golden/research/*.png       # the post-research game benchmark (research.qa)
├── golden/research-help/*.png  # the ResearchMenu + Help-screen benchmarks (research-help.qa)
├── golden/cargo/*.png          # the CargoMenu benchmarks: purchase/modernization/after the upgrade
├── golden/move-input/*.png     # the start/mine-selection/Surveyor-selection/preview/turn-2 benchmarks (6)
├── golden/unit-menu/*.png      # the unit-command-menu benchmarks: tank/pressed sentry/builder/selection (4)
├── golden/allocate/*.png       # the mining-allocation dialog benchmarks: mine selection/dialog/values (3)
├── golden/xfer/*.png           # the X-FER window benchmarks: menu/value/the TRANSFER_SETUP help (4)
├── golden/preferences/*.png    # the Preferences/Setup dialog benchmarks (4)
├── golden/ai-turn/*.png        # the End Turn phase benchmarks: my turn / the AI turn / the AI timer 00:30 / the return (4)
├── golden/sp-tb/*.png          # the Turn Based SP benchmarks with two computers (3)
├── golden/combat-tb/*.png      # the combat benchmarks: the shot/projectile/trail/explosion/tank flash (10)
├── golden/missile-line/*.png   # the pixel-straight-line benchmarks (3: two in-flight frames + the hit)
├── golden/build-cancel/*.png   # the NO_GO and the explicit build-cancellation benchmarks (4)
├── golden/panels/*.png         # the 3×3 panel-button and overlay benchmarks (12)
├── golden/reports/*.png        # the ReportMenu benchmarks: Units/Casualties/Score/filters (4)
├── golden/repair-shops/*.png   # the repair-shop hold benchmarks: Hangar/Depot/Barracks/transport (4)
├── golden/repair-shops-dock/*.png # the DOCK slot-list benchmarks: empty/loaded Corvette hold (2)
├── golden/network-menu/*.png   # the Multiplayer Setup Menu benchmarks: the host lobby, the clan screen, the join list, the joined party (6)
├── golden/pipeline/*.png       # the CNCT_4W pipeline at zoom 16 (pipeline.qa)
├── golden/load-scenarios/*.png # the three load/scenario buttons: the Custom load window, the Multi load window and its party, the MPS list and its party (5)
├── golden/story-screens/*.png  # the campaign story-screen benchmarks: the list/intro/video (3)
├── golden/campaign-goal/*.png  # the campaign GOAL button and goal-modal benchmarks (3)
└── scripts/README.md
```

The driver lives in the library (`game-client/crates/max_app/src/qa/`), and the examples —
are thin CLI wrappers (the commands — from `game-client/`, the paths to the scenarios/benchmarks — through
`../qa/`):

```sh
cd game-client

# layer 2: run a scenario (log.txt + PNGs into the output directory)
cargo run -p max_app --no-default-features --example qa_run -- ../qa/scripts/sp-full.qa ../qa/out/sp-full

# layer 3: compare the frames with the benchmarks
cargo run -p max_app --no-default-features --example qa_golden_check -- ../qa/out/visual-screens ../qa/golden
```

The `qa_run` exit code: **0** — all steps ran, **1** — an `assert` or
command failed (the text in stderr and `log.txt`), **2** — bad CLI arguments.

## The `.qa` script format

One line — one command. `#` starts a comment (inside `"…"` it does not),
empty lines are ignored, the command-name case does not matter.
**The coordinates are 640×480 frame pixels** (the original window), the same window the
`shot` frames draw, so the script works the same on Windows and in Docker.

### Low-level commands (exactly like the player's input)

| Command | What it does |
|---|---|
| `click X Y` | the left button in frame pixels → `InputEvent::MouseClick` |
| `click unit NAME` | a left click on the player's unit with this name **without** the selection check — for the cursor modes (`x-fer`/`repair`/`reload`): the camera centers, the click goes to the unit's cell |
| `rclick X Y` | the right button (selection/context; mode cancellation — a movement order is given by `click`) |
| `key ENTER\|ESC\|TAB\|BACKSPACE\|UP\|DOWN\|LEFT\|RIGHT\|<char>` | a key |
| `type "text"` | printable characters one by one (the name field, chat, the victory limit) |
| `wait N` | up to N frames until the game is ready for input (the player turn, the transition window or the game end) |
| `tick N` | exactly N game-loop frames (`App::local_update`) |
| `anim N` | spin **only the visual clock** for N ms of real time (`dt > 0`): the builder frame animation and the building "growth", without simulation ticks — deterministic animation frames |
| `mem` | the process's current RSS (and the peak) into the step log — P4 soak/TC-1108; `# mem start/end` are written automatically |
| `shot NAME` | a 640×480 frame PNG into `<out_dir>/NAME.png` |
| `assert …` | a state check (the table below); a failure → exit 1 |
| `save NAME` | the local-game `MXLS` container (`App::write_local_save`) |
| `save_v70 NAME` | a **real V70 save** of the current game (`GameState::to_save_bytes`, P3): it is read by `SaveFile::parse`, by the C++ port and by the `load` command |
| `save_v70 --recipe NAME` | a **QA fixture**: writes `qa/saves/NAME` by its manifest name (not into `<out_dir>`), recomputes `snapshot_digest` and pins it in `qa/saves/manifest.json` (schema v1); the header category must match the entry (`qa/saves/README.md`) |
| `load NAME` | a new local game from a **V70** save (`*.CAM`/`*.dta` — incl. one written by `save_v70`); the file is looked up in `<out_dir>`, then in the game data directory, then in `qa/saves/` |
| `exit` | stop the script (success) |

### High-level commands (readable scenarios)

| Command | What it does |
|---|---|
| `menu new_game` | the main menu's `New Game` → the New Game submenu → `Custom Game` → the Options screen |
| `menu multiplayer` | `Multiplayer Game` → `Multiplayer Menu` |
| `menu hot_seat` | `Multiplayer Menu` → `Hot Seat Game` → the hot-seat setup |
| `menu join` | `Multiplayer Menu` → `Join Network Game` → the game list (the lobby client — a QA stub, 2 deterministic games) |
| `menu intro` | the main menu's `Introduction` → the MVE stub screen (TC-0108) |
| `menu credits` | the main menu's `Credits` → the `CREDITS` credit scroll (TC-0108) |
| `menu setup` | the main menu's `Setup` → the `OptionsMenu(SETUPPIC)` dialog (`screen=Preferences`, TC-0935) |
| `setup done` | the current setup screen's `Done` button (Options → Planet → Players → open the start phases) |
| `setup cancel` | the `Cancel` button |
| `setup random` | the `Random` button on the planet screen |
| `players SLOT human\|computer\|none` | a click on the team-type button in the slot `0..3` (RED/GREEN/BLUE/GRAY) |
| `builtin_ai SLOT` | QA-only: put the built-in AI on a `Computer` slot (the engine fallback; the UI always assigns `bt-tree`) |
| `ai_only on\|off` | QA-only: allow a match with no human slots (all-AI; every playing slot is a computer with an external `bt-tree` driver); set it on the Players screen before `setup done` |
| `ai_rounds N` | run N full rounds of an all-AI match; the driver commands are recorded per round, and a build/attack/building-loss round gets a key-event frame |
| `snapshot NAME` | PNG frame `frames/NAME.png` plus a base crop per playing team in `bases/NAME-<team>.png` |
| `ai_report` | write `log.md` (per-turn actions, state changes, snapshot links, final analysis) and `summary.txt` into the output directory |
| `mobilize buy` | the mobilization screen's `Buy` button (buys the selected row) |
| `mobilize buy N` | select the row `N` of the `CargoMenu::unit_types1` list (0..14) and buy it |
| `mobilize delete` | the `Delete` button (sell the selected purchased unit) |
| `mobilize step N` | move the list selection (N > 0 — down, N < 0 — up) |
| `mobilize done` | the mobilization's `Done` button → the landing-point selection |
| `mobilize cancel` | the mobilization's `Cancel` button → back to `Players` |
| `landing click X Y` | a click on the 640×480 frame: moves the landing cursor |
| `landing grid X Y` | a click on a 112×112 map cell (4 px/cell) |
| `landing done` | `Enter` — confirm the point (`GameManager_IsValidStartingPosition`) |
| `landing cancel` | `Esc` — cancel the selection → back to `Players` |
| `select X Y` | a left click + a check that an **own**-team unit is selected |
| `select unit N` | a left click on the player's N-th **mobile** unit (the camera centers on it) |
| `select last` | a left click on the player's newest unit (incl. a stationary factory) |
| `select type NAME` | a click on the player's unit with a `BuildMenu` name ("Training Hall", "Tank", …) |
| `build open` | open `BuildMenu` for the selected builder/factory (the `B` key) |
| `build select N` | select the row N of the available list |
| `build add` / `build delete` | `Build` (into the queue) / the factory's `Delete` |
| `build rate 1\|2\|4` | the 1×/2×/4× speed buttons |
| `build repeat` | the factory's `Repeat` button |
| `build step N` / `build queue step N` | the list / queue arrows (N > 0 — down) |
| `build done` | `Done`/Enter — the order (`PayloadP4`, packet 08). For a **building** of a mobile builder, `Done` immediately sets `ORDER_BUILD`/`ORDER_STATE_SELECT_SITE` and resets the route (`buildmenu.cpp:915-921`) — the builder **freezes** in place, — and then the site selection opens (the `LRGTAPE` ghost), like the C++ `MobileBuildMenu::Build` |
| `build cancel` | `Cancel`/Esc — close without an order (in the site-selection mode — cancel it) |
| `build place X Y` | an LMB on a map cell: confirm the build site (`GameManager_PathBuild`); the 2×2 site goes into this cell (a 2×2 anchor covering it) |
| `build place near` | the same on the selected builder's cell (the anchor always covers the builder) |
| `build cursor X Y` | point the mouse at a cell without a click: the ghost moves, the validity (`build-site=valid\|invalid`) is checked before the confirmation |
| `hover grid X Y` | point the mouse at the center of a map cell without a click: the hover pick and the bottom description strip follow the pointer (`GameManager_GetWindowCursor`, `game_manager.cpp:4215-4235`); used for the rubble/description frames |
| `hover center` | point the mouse at the center of the map viewport (the cell centered by `select`/`click enemy`) without a click |
| `center team NAME` | camera only: center the viewport on the centroid of the team's stationary structures (2×2 buildings and 1×1 structures; all its units when it owns none); no click, selection or order. `center grid X Y` centers on an explicit map cell (`center on team/cell …` is accepted too) |
| `burst NAME N` / `burst N` | N consecutive frames of the **visual clock** inside the current simulation tick (`1/60 s` steps, no `GameState::tick`): `NAME-00.png` … `NAME-(N-1).png`; N is 1…240. An unnamed burst is prefixed `burst-NN`. The command is how builder/factory animation frames are captured deterministically |
| `nofow on\|off` | the debug `GameManager_AllVisible` observation mode (`--no-fow`): every unit is drawn regardless of the fog of war; presentation only |
| `build path` | the **engineer's** menu `Path` button (`BLDPTH_U`) (`buildmenu.cpp:836`): `Build()` with a forced 1×1 site selection (`event_click_path_build`), the site — in the cursor's cell, only in the engineer's row/column (`GetBuilderUnitCursor`, `game_manager.cpp:5854`) |
| `upgrade open` | open the upgrades screen (P6, the `U` key) for the selected unit |
| `upgrade select N` | select a row of the type list and scroll it into view |
| `upgrade row N up\|down` | press the row N's `UPGRGT`/`UPGLFT` arrow (the price/step — C++) |
| `upgrade done` | `Done`/Enter — `CommitUpgradeChanges` (the gold is deducted) |
| `upgrade cancel` | `Cancel`/Esc — close without changes |
| `research open` | open `ResearchMenu` (P7, the `R` key) for the selected **powered** `RESEARCH` center |
| `research select N` | select a topic (0 Attack … 7 Cost) |
| `research row N up\|down` | the topic N's `UPGRGT`/`UPGLFT` arrow: `+1`/`−1` center (the free centers — `free_capacity`) |
| `research done` | `Done`/Enter — `ResearchMenu_OnClick_Done`: the allocation is written into `GameState` |
| `research cancel` | `Cancel`/Esc — close without changes |
| `help cargo\|planet\|newgame\|options\|research\|upgrades\|game\|hotseat\|clan\|preferences\|setup_menu` | turn on the C++ **help mode** (`HelpMenu_Menu`, `helpmenu.cpp:315`) with the current screen's `?`/`Help` button: no window yet, the `CURSOR_HELP` cursor |
| `help entry NAME` | a click at the center of the `help.json` entry `NAME` (the same path as the player's: `HelpMenu_ScaleCursor` + `Help::GetEntry`); opens the window with one entry |
| `help click X Y` | a click on a frame point in the help mode: opens the entry under the point; an empty spot does not turn the mode off |
| `help page up\|down` | `PageUp`/`PageDown` — a page of the window text (16 lines; the entries are usually shorter — `Keys` scrolls) |
| `help up\|down` | one line up/down |
| `help keys` | the `Keys` button (`GAME_SCREEN_SETUP`): the `_(ceb6)` hint |
| `help done` | `Done`/Enter — close the **window**, return to the help mode (the C++ `HelpMenu::Run`) |
| `help close` | leave the mode (`Esc` in the mode/`Ctrl-Esc`) |
| `unit-menu open` | a repeated click on the selected own unit — the command menu (`GameManager_ClickUnit` → `InitPopupButtons`); checks that the menu opened |
| `unit-menu item NAME` | a click on an item button (the `sentry`, `Build`, `x-fer`, … label or the position character); a disabled item — an error with the reason |
| `unit-menu key C` | an item hotkey (`GameManager_ProcessPopupMenuInput`) |
| `unit-menu close` | `Esc` — close the menu |
| `spawn NAME` / `spawn enemy NAME` | QA-only: place a unit on a free cell next to the selected one (or at the map center) — for the items unavailable in the mobilization (a saboteur, a transport, a bulldozer, a building under `remove`). An enemy is placed in `AWAIT`: a deployed unit is otherwise `ORDER_IDLE`, and `UnitsManager_PursueEnemy` (`units_manager.cpp:3516-3603`) discards such a target |
| `spawn at X Y NAME` | QA-only: place a unit **exactly into the cell** (the cells must be free) — e.g. an `ADUMP` right next to a mine to check the complex merge. `spawn at X Y enemy NAME` places an enemy with `AWAIT` (see `spawn`) |
| `selfdestruct arm\|ok\|cancel\|advance N` | the `UnitsManager_SelfDestructMenu` dialog: `Arm`, `OK` after the animation (`SLFDOPN1..6`, `advance` — the visual clock), `Cancel`/`Esc` |
| `complex raw N` | QA-only: the selected unit's complex raw stock (the `Upg. All` check) |
| `complex fuel N` / `complex gold N` | QA-only: the complex's fuel/gold stock (`Complex::Transfer`) — needed to power on a `POWGEN`/`POWERSTN` and check the power economy |
| `teamvalues NAME ATTR VALUE` | QA-only: the team's current attribute value (`hits`, `attack`, …) — an upgrade is available when `current` is above `base` |
| `credits N` | QA-only: the local team's treasury (`TeamUnits::gold`) — a replacement for the game income (a gold factory), when a scenario needs a gold-spending screen right after the landing: the starting deposit burns on landing, the treasury starts from zero |
| `multiplayer setup` | QA-only: stamp the running two-human match as a `MISSION_CATEGORY_MULTI` (`.mlt`) host+guest session for the `qa/saves/` bank. The offline driver cannot open the network host (`StartSession` is rejected), so the `.mlt` fixture is produced from the same two-human, turn-based setup the host advertises; only the mission category and the save header type change |
| `key ALT_P` | `Alt+P` — `PauseMenu_Menu` (the "Game Paused" dialog, `dialogmenu.cpp`) |
| `allocate open` | open the mining-allocation dialog (`AllocMenu`, `ALLOCFRM`) for the selected powered mine (a `MININGST` with a complex) |
| `allocate select raw\|fuel\|gold` | select a section (the Rust client keyboard, like `↑/↓`) |
| `allocate set N` / `allocate set raw\|fuel\|gold N` | the absolute mining level (a bar click, `OnClick*Bar`; `N` is clipped by the mine capacity — 16 units) |
| `allocate row [raw\|fuel\|gold] up\|down` | the `RTARO_OF`/`LFARO_OF` arrow: `+1`/`−1` unit |
| `allocate done` / `allocate cancel` | `Done`/`Enter` or `Esc`: close and broadcast `ORDER_NEW_ALLOCATE` (packet **08/P5**) to the complex's mines (in C++ `Esc` and `KP_Enter` — the same exit) |
| `transfer amount N` / `transfer set N` | the X-FER bar value (like a `LimitedScrollbar` bar click): `N` is clipped by `[take_max, give_max]`; a negative one — from the complex into the unit |
| `transfer right` / `transfer left` | the `XFRRGT`/`XFRLFT` buttons: `+1`/`−1` (within `give_max`/`take_max`) |
| `transfer done` / `transfer cancel` | `Done`/`Enter` (packet **08/P3** `ORDER_TRANSFER`) or `Esc` without an order |
| `transfer help` | `?`/`Shift+/`: the `TRANSFER_SETUP` help window (`HelpMenu_Menu`) |
| `prefs open` | open the `Preferences` dialog: in-game — by clicking the panel's `PREF_OFF` button (`GameManager_MenuClickPreferencesButton`), in the main menu — by the `Setup` item (`menu_setup_window`) |
| `prefs toggle NAME` | a click on a dialog checkbox: `effects`, `click_scroll`, `fast_movement`, `follow_unit`, `enemy_halt`, `auto_select`, `disable_music`, `disable_fx` (the `sound` alias), `disable_voice`, `disable_movie`, `auto_save`, `enhanced_graphics` |
| `prefs set NAME N` | a click on a slider at the value position (the 57 px quantization like `UpdateSlider`): `music_level`, `fx_sound_level`, `voice_level`, `movie_level`, `quick_scroll` |
| `prefs done` / `prefs cancel` | `Done` (saves into `preferences.ini`/`IniPreferences`) or `Cancel` (restores the open snapshot) |
| `prefs help` | the dialog's `Help`/`?` button: `PREFS_MENU_SETUP`/`SETUP_MENU_SETUP` |
| `mobilize mode buy\|upgrade` | the `CRGTOG` toggle (542,446) — the purchase/modernization list |
| `mobilize filter ground\|air\|sea\|building\|combat` | the `SELGRD/SELAIR/SELSEA/SELBLD/SELCBT` domain filter |
| `mobilize select N` | the row N of the Available list (scrolls the list with the arrows, like a player) |
| `mobilize loadout N` | the row N of the Purchased list (the free cargo + the purchases) |
| `mobilize row N up\|down` | the upgrade row N's `UPGRGT`/`UPGLFT` arrow |
| `mobilize cargo N` | the cargo slider: N blocks of 5 units (1 credit per block) |
| `move X Y` | a right click + a check that the movement order was accepted |
| `move grid X Y` | the same by a map cell (0..111), if it is visible in the map area |
| `move near` | an order to a neighboring free cell of the selected unit (the 8-direction sweep) |
| `move near refused` | an LMB on a neighboring cell **must** give no order (`UNIT_NO_GO`): checks the refusal, not the order |
| `launch near` / `launch grid X Y` | launching a finished unit from a factory: an LMB on a nearby cell gives the **factory** `ORDER_ACTIVATE` (`CURSOR_ACTIVATE`, `game_manager.cpp:6918-6926`), `UnitsManager_ActivateUnit` releases the unit (`production.qa`) |
| `wait firing` | spin the frames until the selected unit shows the shot frame (`firing_recoil_frames > 0`): removes the scenario's dependence on the exact aiming tick count (`combat-tb.qa`, `missile-line.qa`) |
| `end_turn` | a click on the `End Turn` button + spinning frames until the game returns to input (the AI turn/transition window) |
| `click enemy NAME [team TEAM] [near viewport]` | a click on a foreign unit with this name; with an own unit selected — an attack order (`GameManager_ClickUnit` → `build_attack_order`). Of several same-type targets the **closest** to the selected unit is chosen (the scenario attacks its QA target, not a foreign army). `team TEAM` restricts the candidates to one team; `near viewport` picks only a unit drawn in the current viewport and clicks its pixel **without moving the camera** (after `center team BLUE` the click is bound to that base) |

The high-level commands do not "bypass" the UI: each reduces to the same
`InputEvent` that `main.rs` sends, and then checks the result
(selection, order, screen switch) — a typo in the coordinates fails instead of
staying silent.

### The checks (`assert`)

| Check | Meaning |
|---|---|
| `assert turn=3`, `turn>=3`, `turn<=3`, `turn>3`, `turn<3` | `GameState::turn_counter` |
| `assert endturn-frames<2000` | the frames the last `end_turn` took (the transition + the AI turns); a hung AI turn hits 12 000 (`LOCAL_AI_TICK_LIMIT`) |
| `assert team=1` / `team=GREEN` | `state.active_turn_team` (0..3 or RED/GREEN/BLUE/GRAY) |
| `assert units>=4` | the unit count in the state |
| `assert unit-count NAME>=N` | the units of the type `NAME` on the map (the name as in `spawn`: `RocketSmoke`, `Rocket`, `TorpedoBubble`, `Training Hall`, …) |
| `assert screen=InGame` | the current screen: `MainMenu`, `MultiplayerMenu`, `NetworkMenu`, `Introduction`, `Credits`, `Options`, `Planet`, `Players`, `Clan`, `LocalSetup`, `Preferences`, `Mobilize`, `Landing`, `GameOver`, `MissionStory`, `InGame` |
| `assert phase=PlayerTurn` | the local-game phase: `PlayerTurn`, `AiTurn`, `Advancing`, `Finished` |
| `assert notice=RED` / `notice=none` | the "Begin turn" window (M-HS) is open for the team |
| `assert victory` / `assert defeat` | the game outcome (`LocalOutcome`) |
| `assert selected` | the player's mobile unit is selected |
| `assert preview` | the selected unit has a non-empty path preview (the green route after an LMB) |
| `assert unit-pos=X,Y` | the selected unit stands in the cell `(X, Y)` |
| `assert angle=N` | the selected unit's hull angle `0..7` (`0` = north, clockwise): the simulated `UnitInfo::angle`, changes along the movement (`Paths_GetAngle`) |
| `assert log=TEXT` | the HUD journal has a line with `TEXT` ("Move: N steps to (X, Y)") |
| `assert digest=0xBEEF` | the state snapshot's CRC16 (`App::digest`) |
| `assert build=open` / `build=closed` | whether `BuildMenu` is open (P2) |
| `assert upgrade=open` / `upgrade=closed` | whether the upgrades screen is open (P6) |
| `assert research-menu=open` / `research-menu=closed` | whether `ResearchMenu` is open (P7) |
| `assert research-alloc attack=N` (and `>=`, `<=`, `>`, `<`) | how many centers are assigned to the topic (`attack\|shots\|range\|armor\|hits\|speed\|scan\|cost`) |
| `assert help=open` / `help=closed` | whether the help **window** is open (the help mode — `help-section`, but no window) |
| `assert help-section=CARGO_SETUP` (the short `cargo\|planet\|newgame\|options\|research\|upgrades\|game\|preferences\|setup_menu`) | the help mode/window section |
| `assert help-entry=NAME` | which `help.json` entry is shown in the window |
| `assert help-row>=N` | the help window's first visible line (the scroll check) |
| `assert unit-menu-item=NAME` / `unit-menu-enabled=NAME` / `unit-menu-disabled=NAME` | a unit-menu item exists / is enabled / is disabled (with the reason) |
| `assert cursor=load\|steal\|disable\|repair\|reload\|transfer\|none` | the selected unit's cursor mode (`UnitInfo::cursor`) |
| `assert targeting=on\|off` | the targeting mode (`targeting_mode`, the `attack` item) |
| `assert self-destruct=open\|closed` | the `UnitsManager_SelfDestructMenu` dialog |
| `assert pause=open\|closed` | the `Alt+P` pause dialog (`PauseMenu_Menu`) |
| `assert gold>=N` (and `=`, `<=`, `>`, `<`) | the local team's gold |
| `assert research attack>=1` | the research-topic level (`attack|shots|range|armor|hits|speed|scan|cost`) |
| `assert cargo-mode=buy\|upgrade` | the `CargoMenu` list mode (P7) |
| `assert cargo-types>=N` | the type-list length (15 in the purchase, 62 in the default modernization) |
| `assert cargo-credits>=N` | the credit remainder in `CargoMenu` |
| `assert unit=NAME` | the player has a unit with a `BuildMenu` name ("Training Hall", "Infantry", …) |
| `assert site=large\|small\|none` | a construction site in the world: `LRG/SML-TAPE`+`CONES` (+`SLAB`) in one cell; `none` — neither tape nor cones of the player's team (the slab under a finished building stays and does not interfere) |
| `assert site=drawn` | the site decals are **drawn** in the current frame: each (the tape, the cones, the slab) yields its own pixels — the `IsRelevant` check (`ORDER_IDLE` is not drawn) |
| `assert site-pos=X,Y` | the site tape's cell (`LRG/SML-TAPE` of the player's team) |
| `assert build-site=open` / `build-site=closed` | whether the build-site selection is running (`ORDER_STATE_SELECT_SITE`, the `GameManager_TempTape` ghost) |
| `assert build-site=valid` / `build-site=invalid` | whether the cell under the cursor is valid in the selection mode (`CURSOR_MAP2` / `CURSOR_UNIT_NO_GO`: the 2×2 covers the cursor and is passable) |
| `assert build-center=yes` / `build-center=no` | the builder sprite stands exactly at the 2×2 tape center (`UnitInfo::PositionInTape` + `OffsetDrawZones`: the `Paths_UpdateAngle` turn, then 8 px × 4 ticks = 32 px along `DIRECTION_OFFSETS[angle]`) |
| `assert builder=inside` / `builder=outside` | whether the builder (`CONSTRCT`) stands inside the bounds of its nearest 2×2 building: `inside` — the site is still occupied by it, `outside` — it left the site (`ORDER_ACTIVATE` → `PositionInTape` LEAVE → `ActivateEngineer` → `ORDER_MOVE`) |
| `assert build-ready=yes` / `build-ready=no` | whether the player has a finished building waiting for the builder to leave (`ORDER_IDLE`/`ORDER_STATE_BUILDING_READY`: `SpawnNewUnit` has already placed it on the site, but `UnitInfoGroup::IsRelevant` does not draw it) |
| `assert factory-ready=yes` / `factory-ready=no` | the selected **factory** waits to release a finished unit (`ORDER_BUILD`/`ORDER_STATE_UNIT_READY`, `UnitInfo::SpawnNewUnit`, `unitinfo.cpp:3489-3520`) |
| `assert unit-stored=NAME` / `unit-stored=none` | inside the selected factory stands a unit of this type (`ORDER_IDLE`/`ORDER_STATE_STORE`, the `parent` — the factory); `none` — no finished unit |
| `assert missile-line` | the flying projectile stands on the **pixel straight line** "the launch cell center → the target cell center" (the deviation ≤ 1.5 px): `AirPath::Execute` (`airpath.cpp:219-242`), catches the "the projectile walks by cells" bug |
| `assert resource-icons>=N` (and `=`, `<=`, `>`, `<`) | how many **cells** with a survey marker are drawn in the current frame (`Survey_RenderMarkers`): every surveyed cell (`CargoMap & hash_team_id`) gets a marker — `*MK1..16` for a known deposit and `*MK0` (a circle) for a surveyed cell **without** a resource (`Survey_RenderMarker`, `survey.cpp:52-73`); `0` — the overlay is off |
| `assert survey-overlay=yes` / `survey-overlay=no` | whether the resource-icon display is on (`GameManager_RenderSurveyIndicator`: the SURVEY button `GameManager_DisplayButtonSurvey` **or** a selected scout `GameManager_IsSurveyorSelected`) |
| `assert panel=NAME:on` / `panel=NAME:off` | the left panel's 3×3 toggle (`CTInfo::display_button_*`, `GameManager_MenuClick*Button`, `game_manager.cpp:3800-3990`): `survey`, `status`, `colors`, `hits`, `ammo`, `range`, `scan`, `grid`, `names` |
| `assert caption=NAME:up` / `caption=NAME:down` | a **point** check of the button-label pixels (`Button::SetCaption`, `button.cpp:412-449`): the up picture has `FontColor(0xA2, 0xA7, 0xE6)` (the `0xE6` shadow), the down one — `FontColor(0xA2, 0xA3, 0x24)` (the green `0x24` shadow, `game_manager.cpp:7841-7844`). The glyph mask is rebuilt by the same `draw_text_gnw_shadowed` (`Text_TextLine`), so only the label pixels are sampled, not the button background; the expected colors are pinned from the oracle, not from `caption_colors`. Catches the regression the 1 % threshold misses (the label — 0.01…0.04 % of the frame) |
| `assert overlay>=N` (and `=`, `<=`, `>`, `<`) | how many 3×3-button overlay pixels are drawn in the current frame (`RenderStats::overlay_pixels`, `max_app::overlays`): `0` — no layer is on |
| `assert unit-selector=yes` / `unit-selector=no` | whether the selected-unit indicator is drawn — the three nested corner frames of `GameManager_DrawUnitSelector` (`double_marker`, `GameManager_MarkerColor` with the 210 ms blinking) |
| `assert hint=TEXT` / `hint=none` | the hint above the map (`MessageManager_DrawMessage`, `MESSAGE_BOX_INFO`): for a building one — "Currently building: X. / Turns to completion: N." (`_(ee24)`), for a finished one — "Finished building X. …" (`_(276c)`); `TEXT` — a case-insensitive substring |
| `assert alloc=open` / `alloc=closed` | whether the mining-allocation dialog (the C++ `AllocMenu`) is open |
| `assert alloc-raw=N` (and `>=`, `<=`, `>`, `<`) | the mine complex's raw mining (`production.raw`, the `raw_mining` sum); likewise `alloc-fuel`, `alloc-gold` |
| `assert alloc-free=N` | the complex's free mining units (`Σ(16 − total_mining)`) |
| `assert complex-raw=N` | the complex's raw stock (`Complex::raw`, after `manage_economy`); likewise `complex-fuel`, `complex-gold` — the selected unit's complex, otherwise the team's first complex |
| `assert unit-storage=N` | the selected unit's `storage` (the cargo by its type; `ATTRIB_STORAGE` — the limit) |
| `assert transfer=open` / `transfer=closed` | whether the X-FER window (`TransferMenu`, `XFERPIC`) is open |
| `assert transfer-amount=N` | the X-FER bar's current value (signed) |
| `assert unit-menu=open` / `unit-menu=closed` | whether the unit command menu is open |
| `assert unit-menu-item=NAME` | the item is in the menu and **enabled** |
| `assert unit-menu-disabled=NAME` | the item is there but disabled (the mechanic is not ported — see `unitmenu::UnitMenuItem::note`) |
| `assert unit-order=sentry` (and any `ORDER_*`) | the selected unit's current order (`await`, `move`, `sentry`, `poweron`, …) |
| `assert firing=on\|off` | the selected unit shows the shot frame: `firing_recoil_frames > 0` (`UnitInfo::PrepareFire`/`ProgressFire`) **and** the render picked `firing_image_base` from `D_*` |
| `assert building=on\|off` | the selected mobile builder is building (`ORDER_BUILD`/`AWAIT_TAPE_POSITIONING`, the site stands) |
| `assert trail=on\|off` | the map has the projectile-trail particles (`RKTSMOKE`/`TRPBUBLE`, `Paths_DrawMissile`) |
| `assert prefs=open` / `prefs=closed` | whether the `Preferences`/`Setup` dialog is open (in the menu — `Screen::Preferences`, in-game — the `App::preferences_dialog` modal) |
| `assert prefs-value NAME=N` | an option's value in the open dialog (a checkbox — `0/1`; `effects`, `disable_fx`, `quick_scroll`, `timer`, …) |
| `assert prefs-effects=on\|off` | `settings["effects"]` (while the dialog is open — its draft) |
| `assert prefs-sound=on\|off` | the `!disable_fx` sound flag |
| `assert prefs-audio=on\|off` | the audio layer's actual state (`AudioPlayer::enabled`) — the flag reached the audio |

On a failure `log.txt` gets the step line and the **actual** value
(`assert turn=3: фактически turn=1` — quoted log, RU: "actually turn=1"), the run stops, `qa_run` → exit 1.

## The scenarios and what they check

| Script | Coverage | Result |
|---|---|---|
| `sp-full.qa` | the main menu → Options (No Limit, Turn Based) → Planet → Players (a `RED` human, a `GREEN` computer) → the clan screen (`clan`, then `clan-selected` after clicking the Musashi card) → mobilization (`mobilize buy` ×2 + Done) → the landing-point selection (`landing grid 30 22`, not the starting quarter, + Done) → a game: `select unit`, `move near`, 3 × `end_turn` with AI turns, `assert turn>=3`, an `MXLS` save | **PASS** (58 steps, 15 frames, 1001 loop frames) |
| `landing-anim.qa` | the landing-site proximity ring expansion (`GameManager_DrawProximityZones`): a real click on the valid cell 30,22 starts the frame clock and confirms the point when the expansion ends; eight frames capture the radii from the settled picture to the last step, then `assert screen=InGame` | **PASS** (37 frames, 10 PNG) |
| `hs-2.qa` | `Hot Seat Game` → 2 humans → the start phases for GREEN and RED in turn (mobilization + landing) → the "Begin turn" window for RED and GREEN, `assert team` alternates, 3 rounds, confirming the window with `key ENTER` | **PASS** (64 steps, 14 frames) |
| `visual-screens.qa` | 20 shot-only frames (main menu, the New Game submenu, the Tips window, the GameSetupMenu mission list, introduction, credits, options, planet, players, mobilize, landing, game, mine-selected, portrait, winloss, multiplayer, the join list); New Game/GameSetupMenu — the campaign stage 2 (the 7 submenu buttons, the 12 mission rows, the description panel); Introduction — the MVE stub, Credits — the scroll after `tick 100`, `mine-selected` — the mine's stats panel (Hits/Cargo/Total, no Speed), portrait — the selected Surveyor's FLC (TC-0919); the game honestly ends by the Duration=1 turn limit | **PASS** (451 frames, 20 frames = the benchmarks) |
| `screens-inventory.qa` | The frames of the UI inventory (`game-assets/ui/screens`): the Game Setup `Options` screen (no name field, `Turn Based` default), the Hot Seat Scenarios list (Multiplayer Menu → button 4), the repair shop slot list of a QA-spawned Depot, the quick-save `OKCancelMenu`, the Esc exit confirmation, the debug Quick build panel (`Alt+Z`, `QWKBUILD`), the chat window (`CHATWNDO`), the desync Restart/Quit popup and the Load Hot Seat Game `SaveLoadMenu` (`LOADPIC`, slot `save1.hot`); a local match (RED human, GREEN computer) provides the in-session context. The frames are copied into `game-assets/ui/screens/i/<ID>.png`; the run is deterministic | **PASS** (10 frames, 11 PNG) |
| `screens-subviews.qa` | The seven sub-view frames of the UI inventory (`game-assets/ui/screens`): the four `MissionSelect` category titles (`Training Missions`, `Stand Alone Missions`, `Campaign Game`, `Custom Scenarios` from the `New Game` submenu) and the `Reports` `Units`/`Casualties`/`Score` tabs in a local match (RED human, GREEN computer); each frame gets a deeper ID under its parent's canonical ID. The frames are copied into `game-assets/ui/screens/i/<ID>.png`; two runs give byte-identical PNGs | **PASS** (7 frames, 7 PNG) |
| `screens-repair-shops.qa` | The four repair-shop sub-view frames of the UI inventory (`game-assets/ui/screens`), each hold really carrying a unit: a `HANGAR` with a `FIGHTER`, a `DEPOT` with a `TANK`, a `BARRACKS` with `INFANTRY` and a transport (`CLNTRANS`) with an `INFILTRATOR`. The hold is filled through the player's input path (`load` item of the unit menu → `CURSOR_LOAD` → `ORDER_MOVE_TO_UNIT` → the unit walks/flies in), and `assert unit-storage=1` gates every frame before `unit-menu item activate` opens `RepairShopMenu`; a local match (RED human, GREEN computer, Turn Based, Turn Limit 180 s, landing `30 22`) provides the in-session context and makes the modal `GameManager_DrawTimer` countdown visible (`03:00`); each frame gets a deeper ID under `SCR.0000.102.006`. The four passenger types are unique because `click unit NAME` resolves a type name to the newest unit and a stored unit stays in the unit lists. The frames are copied into `game-assets/ui/screens/i/<ID>.png`; two runs give byte-identical PNGs | **PASS** (805 loop frames, 4 PNG) |
| `screens-repair-shops-dock.qa` | The DOCK variant of the same slot list: a `DOCK` spawned on the SNOW_1 lake at `(37,22)` (2×2 water footprint) and a `CORVETTE` at `(39,22)`; `shot repair-shop-dock-empty` (every empty slot carries the `E_DOCK` 128×128 frame), then the ship is loaded through the player's `load` path (`assert unit-storage=1`) and `shot repair-shop-dock-loaded` (the armory portrait over `E_DOCK`); Turn Based, Turn Limit 180 s, landing `30 22`. The frames are copied into `game-assets/ui/screens/i/SCR.0000.102.006.005..006.png`; two runs give byte-identical PNGs | **PASS** (205 loop frames, 2 PNG) |
| `victory.qa` | a game to the outcome: the 1-turn limit → the start phases → RED is given ten Missile Crawlers so its worth outranks the AI's starting supplies at the limit → `assert victory`, `assert phase=Finished`, the victory screen | **PASS** (42 steps, 3 frames) |
| `production.qa` | P2: the main menu → Options → Planet → Players (a `RED` human, a `GREEN` computer) → mobilization without purchases → landing → `select type Constructor` → `B`/`build open` → TRAINHAL → **the site selection (the C++ `MobileBuildMenu::Build` → `SELECT_SITE`):** `build done` → `assert build-site=open` (the `LRGTAPE` ghost; `ORDER_BUILD`/`SELECT_SITE` is already set — the builder froze, no site in the world yet) → `shot build-site-select` → `build cursor 30 21` → `assert build-site=invalid` → `shot build-site-invalid` → `key ESC` (cancel) → `build open`/`build select 13`/`build done` → `build place 28 20` (an LMB; the site **in the given cell**) → `assert site=large` + `assert site-pos=28,20` + `assert site=drawn` + `shot build-placed` (**the slab and the tape appear instantly**, without a tick: `PrepareConstructionSite` at the moment of the order) → `select type Constructor` → `assert hint=Currently building: Training Hall` + `shot build-hint` (the hint above the map) → `tick 1` → **the diagonal slide (`PositionInTape`):** `tick 1` → `assert angle=7` + `assert build-center=no` → `shot build-slide-turn` → `tick 1`/`shot build-slide-1` (`−8,−8`) → `tick 1`/`shot build-slide-2` → `tick 1`/`shot build-slide-3` → `tick 1`/`shot build-slide-4` + `assert build-center=yes` (`−32,−32`) → **the cancellation cycle (TC-0630):** `tick 1` → `assert unit-order=build` + `assert angle=0` (the C++ turn `(angle+1)&7`) → `unit-menu open` (during a build the popup has only `stop`) → `unit-menu item stop` → `tick 1` → `assert unit-order=await` → `assert unit-menu-item=Build` (enabled again) → a new TRAINHAL order through `build place near` → `tick 1` → `assert site=large`/`site-pos=28,20` → `assert site=drawn` (every decal yields pixels) → `shot build-site` → `anim 60`/`shot build-site-grow` → `anim 1000`/`shot build-site-grown` (the slab growth) → `tick 10` (the drive-back adds up to three turn ticks) → `assert unit-order=build` + `assert build-center=yes` (the builder at the tape center) → `shot build-work-a` → `anim 150`/`shot build-work-b` (the constructor frame cycle `+16`/`+24`) → `end_turn` → `assert hint=Currently building` (the hint on turn 2) → 9 more turns → **the 1:1 completion:** `assert hint=Begin turn 11` + `assert hint=A new Training Hall is available this turn` (the `GameManager_ReportNewUnitsMessage` INFO window, kept even when the previous turn closes inside a tick) + `assert build-ready=yes` + `assert site=large` + `assert builder=inside` + `shot build-done-waiting` (the building waits for the builder to leave and is not drawn) → `tick 1` → `assert unit-order=activate` + `shot build-done-leaving` → `tick 16` → `assert builder=outside` + `assert site=none` + `assert build-ready=no` + `shot build-done` (the building revealed, the slab stayed) → `select type Constructor` → `spawn MaterialStorage` (the cell (30,21) adjoins the hall and the mine) → `select type Training Hall` → `complex raw 60` (`Complex::Transfer` into the common pool; the QA command now distributes the raw over the members' warehouses) → `assert complex-raw>=50` → `select type MaterialStorage` + `assert unit-storage>=1` (the connectors merged the complex) → the factory's `build open` → INFANTRY (2 turns) → `assert unit=Infantry` + `assert hint=A new Infantry is available this turn` (the turn-13 announcement; the factory pays from the common pool); the frames `buildmenu` (the `I_*` icons 1:4 + the `P_*` portrait + the `UnitStats_DrawStats` characteristics + `Turns`/`Cost` per `GetTurnsToBuild`: 12/24 and 8/40)/`build-site-select`/`build-site-invalid`/`build-ordered`/`build-slide-turn`/`build-slide-1..4`/`build-site`/`build-site-grow`/`build-site-grown`/`build-work-a`/`build-work-b`/`buildmenu-factory` (the Infiltrator characteristics 6/1/4/12/2/8/4/5/9, the price 9/9) | **PASS** (golden `production/` — 22 frames, 0 drift) |
| `save-load.qa` | P3: a local game → two `end_turn`s (an AI turn and a new round) → `save_v70 turn2.dta` (a real V70) → `load turn2.dta` in a fresh state → `assert turn=3`, `assert units=32` (the built-in AI turn-3 roster since the 2026-12-19 defense-site re-baseline; the same 32 in the save — the load loses nothing) → `end_turn` after the load; the 1:1 Save/Load window (`Save/Load Menu`, the `FILE*_UP` slots + `FNAME_*`/`FTYPE_*`, the `Save`/`Quit`/`Return`/`?`/`Load` buttons — `saveloadmenu.cpp:248-267`), `Quit` exits to the main menu; the `save-menu`/`save-menu-quit`/`after-load` frames | **PASS** (880 frames) |
| `upgrade.qa` | P6: a local game → `assert gold=0` (the deposit burned on landing) → `credits 150` (the QA income replacement: a gold factory) → `select type Constructor` → `upgrade open` (the `U` key) → `upgrade row 0 up` → `Done`: the gold 150 → 142, the type's `current_values` changed; a repeat with `Cancel` does not change the gold; the `upgrade-menu`/`upgrade-done` frames, then the rows of units from different production plants (Tank, Fighter, Cargo Ship, Light Vehicle Plant) and the Gold Refinery (`upgrade-tank`/`upgrade-fighter`/`upgrade-cargo-ship`/`upgrade-light-vehicle-plant`/`upgrade-gold-refinery`) plus the screen opened from the Gold Refinery building itself (`upgrade-gold-refinery-entry`) | **PASS** (golden `upgrade/`) |
| `research.qa` | P6: a constructor builds a Research Center (12 turns) — the building order goes through the site selection (`build done` → `assert build-site=open` → `build place near` → `assert build-site=closed`) → `select type` + `key o` (power, packet 08/P1) → a six-Crawler garrison at the landing plus six before the 16 research turns against the AI reserve (re-baselines 2026-12-08 and 2026-12-16) → 16 × `end_turn` → `assert research attack>=1`; the `research-done` frame | **PASS** (10 699 frames; golden `research/`) |
| `research-help.qa` | P8: `?` on Options/Planet/Players + the mobilization's `Help` → the `OPTIONS_SETUP`/`PLANET_SETUP`/`NEW_GAME_SETUP`/`CARGO_SETUP` windows (PageDown/PageUp/Done) in Turn Based + No Limit (the same setup as `research.qa`); `R` → `ResearchMenu` (`RSRCHPIC`, 8 topics, centers, `+N%`, turns), the screen's `Help` → `RESEARCH_SETUP`, the `HELP_OF` panel → `GAME_SCREEN_SETUP` + `Keys`; the `UPGLFT` Attack → `free_capacity` → the `UPGRGT` Shots → `Done`; in 16 turns Shots=1, Attack=0 (the Research Center is also placed through the site selection, `build place near`; the same six-Crawler garrison against the AI reserve, re-baseline 2026-12-08) | **PASS** (2 632 frames, 10 PNG; golden `research-help/`) |
| `soak-100.qa` | P4 soak: Options (default opponent, **60 s turn timer** — the minimal finite limit of the original `GameConfigMenu`; there is no 20 s row, Turn Based, Duration 200) → `shot soak-setup` (the `60 seconds` row selected) → mobilization without purchases → landing → `select unit 0`/`move near` at the start and on turn 41 → 100 × `end_turn` (AI turns) → `assert turn=21/41/61/81/101`, `assert screen=InGame`, `shot` and `mem` every 20 turns, `save_v70 soak-turn100.dta`; in `log.txt` — `# mem start/end` and (at `MAX_TICK_PROFILE=1`) a `PROFILE` line | **PASS** (100 turns, 17 968 frames, 8 PNG; the V70 save records `turn_timer_time=60` and `IniOptions.turn_timer=60`; the default opponent keeps the AI turns out of the `LOCAL_AI_TICK_LIMIT`) |
| `edge-cases.qa` | P4 TC-1106/1111/1112: 50 clicks on empty main-menu areas + 50 on the map (no panics), non-ASCII `type` in the chat and the name field, leaving the game → New Game → Cancel → a full second start to `turn=2`; the `edge-menu-spam`/`edge-game-spam`/`edge-unicode-*`/`edge-repeat-start`/`edge-second-game` frames | **PASS** |
| `cargo-full.qa` | P7: the whole mobilization — `assert cargo-types=15`, buying a Gold Truck (the 14th row, the list scroll), a Mine Layer and a Constructor, the cargo slider (+20 units), `CRGTOG` → the modernization list (62 types), the domain filters, the Constructor's armor upgrade, `Done` → `assert gold=0` (the deposit remainder burned on landing); the `cargo-buy`/`cargo-upgrade`/`cargo-upgraded` frames | **PASS** (golden `cargo/`) |
| `move-input.qa` | TC-0601/0603/0604 through the whole path **by mouse clicks**: the menu → Options → Planet → Players → mobilization (`mobilize done`) → landing (`key ENTER`, `assert screen=InGame`) → `assert units>=7` (the starting units in the game) → a click on the mine (`assert unit-pos=22,22`, the Hits/Cargo/Total panel) → a click on your own Surveyor (`assert selected`, `assert unit-pos=23,21`) → an LMB on a neighboring cell (`assert preview`, `assert log=Move:`) → `end_turn` → a repeated click on the new cell (`assert unit-pos=24,21`, `assert angle=2` — the angle along the movement, TC-0933); the `game-start`/`mine-selected`/`game-selected`/`move-preview`/`game-turn2`/`game-after` frames | **PASS** (134 frames, 6 PNG = the `move-input/` benchmarks; the "the unit does not move" regression — the camera on the mine, not on the slab) |
| `unit-menu.qa` | TC-0622–0626: the unit command menu — buying a tank and a builder → landing → `select type Tank` → `unit-menu open` (a repeated click, `assert unit-menu=open`) → the tank's items (`sentry`/`enter`/`Done` enabled, `attack` disabled) → `unit-menu item sentry` (`assert unit-order=sentry`) → a reopening (the item pressed) → `key 8` (deselect) → `Esc` (`assert unit-menu=closed`, `assert screen=InGame`) → modality (a map click closes the menu, the selection does not change) → the builder's menu → `Build` opens `BuildMenu`; the `unit-menu-tank-selected`/`unit-menu-tank`/`unit-menu-sentry-on`/`unit-menu-builder` frames | **PASS** (golden `unit-menu/`) |
| `allocate.qa` | TC-0627–0629: the mine-output allocation — `select type MiningStation` → `unit-menu open` → `unit-menu item allocate` (`assert alloc=open`, the item **enabled**) → the complex values (`alloc-raw=12`, `alloc-fuel=4`, `alloc-gold=0`, `alloc-free=0`) → `allocate select raw` → `allocate set 4` (`assert alloc-raw=4`) → `row raw up`/`down` (`5`/`4`) → `set fuel 2`, `set gold 1` (`assert alloc-free=9`) → `set raw 20` hits 16 → `set raw 4` → modality (a map click) → `allocate done` (`assert unit-order=newallocate`, `tick 1` → `poweron`) → `end_turn` → `assert complex-raw>=4` (the mining became the complex stock) → a reopening remembers `raw=4` → `cancel`; the `allocate-selected`/`allocate-menu`/`allocate-set` frames | **PASS** (128 frames; golden `allocate/`) |
| `xfer.qa` | TC-0632–0635: X-FER — a constructor `storage=40` + 3 economy turns (the mine accumulated ≥5) → **the common pool:** `spawn at 29 22 MaterialStorage` right next to the mine (30,22) + `complex raw 100` (`Complex::Transfer`; the QA command now distributes the raw over the members' warehouses) → `key ESC` → `select type MaterialStorage` + `assert unit-storage>=30` (the warehouse in the mine's complex got cargo) → `select type MiningStation` → `unit-menu open` → `unit-menu-item=x-fer` (the item **enabled**) → `unit-menu item x-fer` (cursor 3) → `click unit Constructor` (`assert transfer=open`) → `assert transfer-amount>=1` (by default the target is filled) → `transfer amount`/`right`/`left`/`999` (the `give_max` limit) → modality (a map click) → `transfer help` (`assert help=open`, `help-section=transfer`) → `help done` → `transfer done` → `tick 1` (`assert unit-order=poweron`) → `select type Constructor`/`assert unit-storage=45` → a reverse transfer `transfer amount -3` → `assert unit-storage=42` → `transfer cancel` → the stocks unchanged; the `xfer-selected`/`xfer-menu`/`xfer-set`/`xfer-help` frames | **PASS** (1332 frames; golden `xfer/`, 4 benchmarks) |
| `preferences.qa` | TC-0935: `menu setup` → `SETUPPIC` (`setup-dialog`, `prefs-value disable_fx=0`, a toggle → `prefs-sound=off`, Cancel does not apply, Done does); a game → the panel's `Preferences` button → `PREFSPIC` (`prefs-dialog`, all sections, `quick_scroll=16`, `timer=180`), `prefs set quick_scroll 36` → 35, `prefs toggle effects` → `effects=off`, `anim 200` → `prefs-effects-off`, Done, the value is remembered, `save_v70 prefs-ini`; the `prefs-audio=off/on` sound; Cancel restores the snapshot; `Help` → `help-section=preferences`; 4 golden frames | **PASS** (1 loop frame, 0 drift) |
| `ai-turn.qa` | A2/A3: the end of the human turn and the computer turn — Options (No Limit + **Simultaneous Moves**) → mobilization → landing → `assert endturn=normal` (my turn: the button unpressed, the timer 00:00 in red) → `click 426 12` (End Turn) → `tick 1` (`assert team=GREEN`, `assert endturn=pressed`: the pressed `G_ENDT_D` with the team-colored label, the timer 00:45) → `tick 200` (`assert phase=ai`: the `end_turn_retry_counter > 120` counter would already close the turn, the `endturn` timer — not) → `tick 700` (the `ai-turn-ai-timer` frame: 00:30, 15 s of 45 s) → `wait 4000` (the 45 s window = 2700 ticks; `assert phase=player`, `assert endturn=normal`, `assert team=RED`, `turn>=2`); the `ai-turn-human-normal`/`ai-turn-ai-pressed`/`ai-turn-ai-timer`/`ai-turn-human-again` frames | **PASS** (2705 frames; golden `ai-turn/`, 4 benchmarks) |
| `sp-tb.qa` | Turn Based SP: Options (No Limit + Turn Based) → Planet → Players (a RED human, GREEN+BLUE computers, GRAY empty) → mobilization → landing → `assert turn=1`/`team=RED` → `select unit 0`/`move near` → `end_turn` → `assert turn=2`/`team=RED`/`endturn-frames<3000` (two AI turns: 697 frames) → 2 more rounds (822/477) → `save sp-tb.mxs`; the `sp-tb-turn1/turn2/turn4` frames | **PASS** (1 534 frames; golden `sp-tb/`) |
| `story-screens.qa` | Stage 3b (M6): New Game → Campaign Game → mission 1 → **the intro-story** (`menu.cpp:766-864`): the `SC_C0001` text on the `ENDGAME2` background from `MAX.RES`, `ENDOK` (293,458) → Enter starts the `DEMO2FLC` video → `maxmve2.mve` (frame 0, `dt = 0`) → Esc ends the story and enters the game (`assert screen=InGame`); the `story-mission-select`/`story-intro`/`story-intro-video` frames | **PASS** (0 loop frames; golden `story-screens/`, 3 benchmarks) |
| `campaign-goal.qa` | Stage 3c: the left-panel CHAT/GOAL slot in a single-player campaign mission (`GameManager_MenuInitButtons`, `game_manager.cpp:7794-7800`) — `load SAVE1.CAM` (`SC_C0001`) shows `GOAL_OFF`/"Goal" — a click on the slot opens the modal `"{title}\n\n{description}"` (`GameManager_MenuClickChatGoalButton`, `:3898-3916`) and Esc closes it; the `goal-button`/`goal-dialog`/`goal-button-after` frames | **PASS** (0 loop frames; golden `campaign-goal/`, 3 benchmarks) |
| `visual-fix-debris-hover.qa` | Owner item 4: the bottom description strip over wreckage — the starting Mining Station under the pointer (`debris-control-hover-mine`: "Mk I Mining Station 1") vs a QA-placed `LargeRubble` (`spawn at 19 21 LargeRubble`, `assert unit-count LargeRubble>=1`) under the pointer (`debris-hover-rubble`: empty strip, cursor cell 19,21); `select type Mining Station` also checks the off-map selected-unit fallback | **PASS** (3 PNG into `qa/out/visual-fixes/`) |
| `visual-fix-mission1-storage.qa` | Owner item 5: `load SAVE1.CAM` (turn 1, RED human) → the real player view (`mission1-start-player-base`) → `nofow on` (debug `GameManager_AllVisible`) → `hover grid` on the mission-1 GREEN storage cluster: `mission1-dock-working` (29,37), `mission1-hangar-working` (26,28), `mission1-depot-working` (28,28) — the stored `image_index = image_base + 1` working frames (`unitinfo.cpp:3138-3141`, `render/frames.rs` `stored_on_frame`) | **PASS** (4 PNG into `qa/out/visual-fixes/`) |
| `visual-fix-ai-landing.qa` | Owner item 1: a new match (RED human, GREEN computer) at turn 1 → `ai-landing-player-start` → `assert unit-count Mining Station/Power Generator/Constructor>=2` (both teams own a starting roster) → `nofow on` → `click enemy Mining Station` + `hover center` → `ai-landing-ai-base` (the computer mine/generator on dry land, the strip names "Mk I Mining Station 1") | **PASS** (2 PNG into `qa/out/visual-fixes/`) |

> **The power in the scenarios.** `production.qa`, `research.qa` and `research-help.qa`
> build a factory/center as a separate complex and therefore place a
> `Power Generator` + `Fuel Tank` (+ a `Habitat` for `TRAINHAL`/`RESEARCH`) nearby,
> and put the fuel with the `complex fuel N` QA command. That is not a mechanic bypass:
> exactly so the C++ `ValidateIndustry` (`production_manager.cpp:677-711`) requires
> the `power`/`life` to be covered from the complex pool — without a generator the order now
> correctly does not start (`BuildError::NotEnoughPower`). The golden of these three
> sets is regenerated (new buildings appeared in the frame, the research
> center is drawn powered).
| `combat-tb.qa` | Turn Based combat: `tick 5` → `select unit 0` → `spawn Missile Crawler` + `spawn enemy Tank` → `select type Missile Crawler` → `click enemy Tank` (a click on a foreign unit = an attack) → `assert log=Attack:` → `tick 2` (`assert unit-order=fire`) → `tick 4` (`assert firing=on`: the rocketeer's `firing_image_base` frame; `assert unit-order=fire`) → the `fired`/`rocket` frames → `tick 2` (`assert trail=on`, `assert unit-count RocketSmoke>=3`, the `trail` frame) → `impact`/`explosion`/`explosion-mid`/`explosion-end` (the `HitExplosion` `image_index` frames 0→4) → `assert unit-order=movetoattack` (at `shots=0` of a living target the order is kept, the oracle `:3516-3603`) → the tank: `spawn Tank`/`spawn enemy Tank`/`click enemy Tank` → `tick 15` (`assert unit-order=fire`) → `tick 5` (`assert firing=on`, the `tank-fired`/`tank-restored` frames, `assert firing=off`) → `end_turn` → `assert endturn-frames<2000` (the AI turn closes and does not hang), `assert screen=InGame`, `assert turn=2`, `assert team=RED` (the AI lands on its real site, away from the scenario's units) | **PASS** (523 frames; golden `combat-tb/`, 10 PNG; the `after-ai` frame is removed from the set — see `golden-triage.md`, "2026-12-04 (evening, 4)") |
| `panels.qa` | The 3×3 left-panel buttons (`CTInfo::display_button_*`, `game_manager.cpp:3800-3990`): Options (No Limit + Turn Based) → Planet → Players → the Tank mobilization (there is RANGE/SCAN/HITS/AMMO) → landing → `select type Tank` → all the toggles `off` (`assert overlay=0`, `assert caption=grid:up`/`survey:up`) → turning them on one by one by panel clicks: GRID (141,322), COLORS (31,339), HITS (86,306), AMMO (86,322), RANGE (86,339), SCAN (141,306), NAMES (141,339), STATUS (31,322), SURVEY (31,306) with `assert panel=NAME:on`, `assert caption=NAME:down` (the green `0x24` shadow of a checked button), `assert overlay>0`, `shot panel-*` and a repeated click (`assert overlay=0`) → SURVEY additionally `assert survey-overlay=yes|no` → the GRID+HITS+COLORS combination (the `panels-combined` frame, three `caption=…:down`): **PASS** (5 frames; golden `panels/`, 12 PNG) |
| `reports.qa` | The `REPORTS` button (51,252) → `ReportMenu` (`REP_FRME`): the `Units` tab (units, Hits/Ammo/Cargo, the cell, the status, and the white icon-cell corner brackets of the selected row — `GameManager_DrawUnitSelector`, `reportmenu.cpp:719-723`), `Casualties` (the team header), `Score` (points/eco-spheres, the axes, the 50-turn graph, the limit), the `Air Units` filter off and `Done`; the clicks are full GNW clicks (the action on the release over the pressed button). The close path is pinned by `max_app/tests/reports.rs`: a changed selection re-centres the map (`reportmenu.cpp:499-506`), an unchanged one keeps the camera: **PASS** (5 frames; golden `reports/`, 4 PNG) |
| `build-cancel.qa` | A builder **cannot be led away** from an unfinished site (Turn Based, No Limit): `select type Constructor` → `build open` → `build select 13` → `build done` → `build place 28 20` → `assert unit-order=build`, `assert site=large`, `assert building=on`, `assert unit-count Training Hall=0` (the `build-cancel-placed` frame) → `move near refused` (an RMB on a neighboring cell must give `UNIT_NO_GO`: no order is created, the `CURSOR_UNIT_NO_GO` cursor) → `assert unit-order=build`, `assert site=large`, `assert building=on`, the queue/slab intact (the `build-cancel-no-go` frame) → an explicit cancellation `unit-menu open`/`assert unit-menu-item=stop`/`unit-menu item stop` (`ORDER_BUILD`+`BUILD_CANCEL` → `CancelBuilding`) → `tick 1` → `assert unit-order=await`, `assert site=none`, `assert building=off` (the `build-cancel-stopped` frame) → `end_turn` → `assert turn>=2`, `assert unit-count Training Hall=0` (the `build-cancel-after-turn` frame): the production turn does not finish the cancelled build | **PASS** (299 frames; golden `build-cancel/`, 4 PNG) |
| `network-menu.qa` | The Multiplayer Setup Menu (`MULTGAME`, `networkmenu.cpp`), host and join: `menu host` → `assert screen=NetworkMenu`, `lobby=host`, the host in the first jar (`lobby-players=1`, `lobby-jar=0:player`, the other three `closed`), `Start` on and `Ready` absent → the `network-menu-host` frame → the clan button opens `ClanSelectMenu` (`assert screen=Clan`, the `network-menu-clan` frame) → the Musashi card (`network-menu-clan-selected`) → `Done` → `lobby-clan=5`, the `network-menu-host-clan` frame → `Cancel` (control 20) → `menu join` → the packet-28 discovery list of the QA stub (no jars, `Ready` off, `Start` absent) → the `network-menu-join-search` frame → a click on the first host row (`EventTextWindow`) → the party settings and the jars replace the list, `lobby-jar=0:player`, `Ready` on → the `network-menu-join` frame → `Cancel`/Esc back to `Multiplayer Menu` and the main menu: **PASS** (0 simulation frames; golden `network-menu/`, 6 PNG) |
| `pipeline.qa` | Owner bug 2026-12-14: a single-player start, three QA-spawned `CNCT_4W` connectors in a row (`spawn at 30 30`/`31 30`/`32 30`, the `AWAIT` order a completed connector keeps), the camera on the middle cell and the **zoom slider** at `x = 114` (`zoom_from_slider_x` → 16) → the `pipeline` frame: the `D_SMLBLD` pipe segments of the neighbours meet at the cell boundaries (no transparent column). The mask of every connector comes from its neighbours (`connector_mask_for`); the 1:1 path also checks the render of a connector chain (`tests/pipeline_render.rs`, every zoom 8…=64): **PASS** (3 loop frames; golden `pipeline/`, 1 PNG) |
| `load-scenarios.qa` | The three load/scenario buttons by the oracle (`docs/analysis/network-screens-oracle.md` §14): the main menu `Load Game` (`SaveLoadMenu_MISSION_CATEGORY_CUSTOM, false`) opens the `save1.dta` window and a pick starts the local match (`assert screen=InGame`, `assert turn=1`), the `NetworkMenu` `Load` (`MISSION_CATEGORY_MULTI, false`) applies the `save1.mlt` party to the lobby (`File: save1`, team names, clans, RNG seed) without starting a match, the `NetworkMenu` `Scenarios` (`MULTI_PLAYER_SCENARIO, false, false`) lists `Scenario #1…12`, and a pick applies `File: Scenario #1` while keeping the lobby's play mode/timers: **PASS** (0 simulation frames; golden `load-scenarios/`, 5 PNG) |
| `four-ai.qa` | Four-slot AI observation on The Cooler (world 3, `SNOW_4`): Options (No Limit + Turn Based) → Planet slot 3 → Players (RED human **passive** — the four-computer setup is rejected by `LocalSetup::validate`, "There must be at least one human player"; GREEN/BLUE/GRAY builtin computers) → mobilization/landing → `nofow on` → 24 rounds, each: `save_v70 tNN.dta`, `select type Surveyor` + `Esc` → `shot tNN-red` (RED's own base; presentation only — the same run without it produces byte-identical saves), `center team GREEN`/`shot tNN-green-base`, `center team BLUE`/`shot tNN-blue-base`, `center team GRAY`/`shot tNN-gray-base`; on t02..t08 `center grid 70 60`/`shot tNN-battle-70-60` and `center grid 78 64`/`shot tNN-battle-78-64`; `burst tNN-build 10` on the AI construction site and `burst tNN-plant 10` on GRAY's factory (10 animation frames inside one simulation tick); `end_turn`; the telemetry lane `--debug-trace --metrics-endpoint 7070` | **PASS** (14,217 frames, 24 V70 saves, 210 PNG; observation, no golden; `center`/`burst` are presentation only) |
| `ai-vs-ai-gui.qa` | Two-slot all-AI observation with full visibility: Options (No Limit + Turn Based, Duration 200) → Planet The Cooler → Players (RED/GREEN Computer, `ai_only on`) → `setup done` directly to InGame (no human start phases) → `nofow on`; two QA `Light Vehicle Plant`s (`spawn at 36 38` / `spawn at 73 68 enemy`) keep the default survival rule from ending the match before the requested horizon; 100 × `ai_rounds` with `snapshot` at turns 1, 5, …, 100 and a final `t101-end`; every build/attack round gets a `tNNN-event` frame and base crops of both sides; `ai_report` writes `log.md` and `summary.txt` | **PASS** (100 turns, 4 978 frames, 43 GUI frames, 86 base crops, 21 key-event frames; two runs give byte-identical frames; artifacts in `qa/out/ai-vs-ai-gui-2026-12-18/`) |

About `victory.qa` — a **deliberate pending** on elimination: the `.qa` language has no
"destroy a unit" command, and an honest fight with the AI takes many turns, so
the victory here is by the game condition (`Duration`), not by elimination. The
"eliminate the AI → victory" path is covered by the test
`crates/max_app/tests/local_sp.rs::eliminating_the_ai_wins_and_the_game_over_screen_renders`
(layer 1). Layer 2 will close it when the language gets a damage/destruction command.

## P4: soak and performance (`soak-100.qa`, `soak_headless`)

Two independent P4 runs (`docs/development/PLAN-production.md`):

1. **The QA scenario** `soak-100.qa` — the same UI player path (100 × `end_turn` with
   AI turns), so it catches the screen panics/desyncs and also writes
   `# mem start`/`# mem end` into `log.txt` (the process RSS before/after), and the
   `mem` command — the intermediate measurements every 20 turns.
   The scenario now selects the **60 s finite turn timer** instead of `No Limit`.
   In the headless driver one frame is `local_update(0.0)`, so the wall-clock timer
   never ticks (a frame is not a second) and cannot end a stuck turn by itself; the
   finite timer is verified in the V70 save (`turn_timer_time=60`). The actual hang
   protection is the runner frame budget: `--max-frames` for the whole scenario
   (default 250 000) and `--frame-limit` per `wait`/`end_turn` (default 40 000). A
   runaway scenario ends with `frame budget exceeded: N > M frames (--max-frames)`
   and exit code 1.
2. **The headless example** `soak_headless` — 120 AI×AI turns without the UI:

   ```sh
   cd game-client
   cargo run -q -p max_app --no-default-features --example soak_headless -- \
       --turns 120 --out ../qa/out/soak-headless
   # ../qa/out/soak-headless/soak.txt: a line per turn (wall/frames/units/rss),
   # SOAK RESULT, PROFILE, MEMORY
   ```

   The options: `--turns`, `--out`, `--ai 1..3`, `--world`, `--seed`, `--opponent`,
   `--dt-ms`, `--data-dir/--assets-dir`, `--quiet`. The default difficulty 0
   (Clueless), the Duration 200 victory condition — otherwise the game would close
   on the limit before the soak window.

**The tick profile.** The `MAX_TICK_PROFILE=1` variable turns on the measurements in
`max_app::profile`: the time of every `App::local_update` (a frame) and every
`GameState::finish_turn` (a round close). The summary line is written into the QA
`log.txt` and into `soak.txt`:

```
PROFILE: local_update n=… avg=…us max=…us over_16.67ms=… (…%);
         finish_turn n=… avg=…us max=… last=…@turn100 max_at=turn…
```

The 60 Hz frame budget is 16 666 667 ns (`profile::FRAME_BUDGET_NS`); the
`over_16.67ms` counter shows how many frames did not fit it. The measurement does not change
the simulation order/arithmetic: `Instant::now()` wraps the same calls,
the CRC/snapshots are untouched.

**The memory.** `max_app::mem` reads the RSS and the peak: Linux — `/proc/self/status`
(`VmRSS`/`VmHWM`), Windows — `GetProcessMemoryInfo`; on other OSes
`rss=unavailable`. `soak_headless` prints the RSS growth and deems it stable
at `growth ≤ 64 MiB` (the threshold for gross leaks; the real growth over 120 turns —
single MiBs). The P4 run numbers (2026-11-16, `rust:1.94.0-bookworm`, debug):

| Run | Turns | Frames | Time | RSS start → end | The frame profile |
|---|---|---|---|---|---|
| `soak-100.qa` | 100/100 | 12 208 | ≈3.5 s (12208 × avg 289 µs) | 54 696 → 60 944 KiB (+6.1 MiB, a plateau after turn 20) | avg 289 µs, max 15.69 ms, over 16.67 ms = 0 |
| `soak_headless` (debug) | 120/120 | 362 502 | 21.8 s | 53 548 → 53 708 KiB (+160 KiB, the peak 53 884) | avg 59.9 µs; 1 outlier of 121.9 ms (the scheduler, 1 frame of 362 502) |
| `soak_headless` (`--release`) | 120/120 | 362 502 | 2.47 s | 51 544 → 51 824 KiB (+280 KiB) | avg **6.76 µs**, max 5.21 ms, over 16.67 ms = **0** |

`finish_turn` on the QA game's turn 100 — 23.7 µs (avg 23.6 µs, max 56.6 µs
on turn 48); in the release headless build — avg 58 µs, max 5.19 ms (turn 24),
9.4 µs on turn 120. The QA game's memory grows only on the allocator warm-up in
the first 20 turns, then — a plateau, i.e. no linear growth. The 60 Hz frame
budget (16.67 ms) is exceeded on no frame of the 362 502 in the release build.

**The optimization without a determinism change.** `App::update_visual_units`
(the frame interpolation) no longer rebuilds a `HashMap` every frame, but
updates it in place (`retain` + `insert`); the visual positions are not part of the
CRC/snapshot, the simulation order does not change. The simulation and `finish_turn` are
untouched (only the measurements).

## Golden frames (layer 3)

The benchmarks — `../qa/golden/*.png`, exactly the frames that
`visual-screens.qa` shoots (the comparison by the file name: `golden/NAME.png` ↔
`<out>/NAME.png`). The drift threshold (as in `docs/qa-plan.md`):

* a pixel "changed" if `max(|ΔR|, |ΔG|, |ΔB|) > 30`;
* a frame "drifted" if more than **1 %** of the pixels changed (3072 of 307 200);
* for every drifted frame `qa_golden_check` writes `diff-NAME.png`
  (a white background, the red — diverged pixels) and exits with code 1 and
  a file list.

The storage format: the PNG that `qa::png` writes (an in-house codec without external
crates). The M.A.X. frames are 8-bit paletted graphics, so at ≤256 colors
an indexed PNG is written (1 byte/pixel + `PLTE`), otherwise truecolor.
The result: **8 benchmarks ≈ 865 KiB** (the raw frames would be ~7 MB), the largest —
`game.png` (~183 KiB, 257 colors: the chrome palette + the status text color).

### Benchmark regeneration (after a deliberate visual change)

```sh
cd game-client

# 1. shoot the frames with the script
cargo run -p max_app --no-default-features --example qa_run -- ../qa/scripts/visual-screens.qa ../qa/out/visual-screens

# 2. see what changed (without --update the benchmarks are untouched)
cargo run -p max_app --no-default-features --example qa_golden_check -- ../qa/out/visual-screens ../qa/golden
#    → ДРЕЙФ name.png: N пикселей (M %), diff ../qa/out/visual-screens/diff-name.png   (quoted output, RU: "DRIFT name.png: N pixels (M %), diff ...")

# 3. inspect the diff-*.png with your eyes: is the change expected?

# 4. fix the new benchmarks and commit them together with the change
cargo run -p max_app --no-default-features --example qa_golden_check -- ../qa/out/visual-screens ../qa/golden --update
git add ../qa/golden && git commit -m "..."
```

The rule: the benchmarks are **not** updated "to make CI green". First
the drift is explained (a bug or a deliberate change), then the benchmarks
are updated — in the same commit as the render change.

The `qa_golden_check` options: `--threshold N` (the per-channel threshold, default 30),
`--ratio R` (the pixel fraction, default 0.01), `--diff-dir DIR`, `--update`.

## CI (layer 4)

`ci.sh` (Docker `rust:1.95.0-bookworm`) has the `1/5` (cargo
check/test), `3/5` — the QA scenarios and golden, `4/5` — soak stages:

```sh
# 3/4: the scenarios + golden
cargo run -p max_app --no-default-features --example qa_run -- ../qa/scripts/sp-full.qa ../qa/out/sp-full
cargo run -p max_app --no-default-features --example qa_run -- ../qa/scripts/hs-2.qa ../qa/out/hs-2
cargo run -p max_app --no-default-features --example qa_run -- ../qa/scripts/visual-screens.qa ../qa/out/visual-screens
cargo run -p max_app --no-default-features --example qa_run -- ../qa/scripts/victory.qa ../qa/out/victory
cargo run -p max_app --no-default-features --example qa_run -- ../qa/scripts/production.qa ../qa/out/production
cargo run -p max_app --no-default-features --example qa_run -- ../qa/scripts/save-load.qa ../qa/out/save-load
cargo run -p max_app --no-default-features --example qa_run -- ../qa/scripts/edge-cases.qa ../qa/out/edge-cases
cargo run -p max_app --no-default-features --example qa_run -- ../qa/scripts/move-input.qa ../qa/out/move-input
cargo run -p max_app --no-default-features --example qa_run -- ../qa/scripts/unit-menu.qa ../qa/out/unit-menu
cargo run -p max_app --no-default-features --example qa_run -- ../qa/scripts/allocate.qa ../qa/out/allocate
cargo run -p max_app --no-default-features --example qa_run -- ../qa/scripts/xfer.qa ../qa/out/xfer
cargo run -p max_app --no-default-features --example qa_run -- ../qa/scripts/preferences.qa ../qa/out/preferences
cargo run -p max_app --no-default-features --example qa_run -- ../qa/scripts/combat-tb.qa ../qa/out/combat-tb
cargo run -p max_app --no-default-features --example qa_run -- ../qa/scripts/missile-line.qa ../qa/out/missile-line
cargo run -p max_app --no-default-features --example qa_run -- ../qa/scripts/build-cancel.qa ../qa/out/build-cancel
cargo run -p max_app --no-default-features --example qa_run -- ../qa/scripts/pipeline.qa ../qa/out/pipeline
cargo run -p max_app --no-default-features --example qa_golden_check -- ../qa/out/visual-screens ../qa/golden
cargo run -p max_app --no-default-features --example qa_golden_check -- ../qa/out/production ../qa/golden/production
cargo run -p max_app --no-default-features --example qa_golden_check -- ../qa/out/move-input ../qa/golden/move-input
cargo run -p max_app --no-default-features --example qa_golden_check -- ../qa/out/unit-menu ../qa/golden/unit-menu
cargo run -p max_app --no-default-features --example qa_golden_check -- ../qa/out/allocate ../qa/golden/allocate
cargo run -p max_app --no-default-features --example qa_golden_check -- ../qa/out/xfer ../qa/golden/xfer
cargo run -p max_app --no-default-features --example qa_golden_check -- ../qa/out/preferences ../qa/golden/preferences
cargo run -p max_app --no-default-features --example qa_golden_check -- ../qa/out/combat-tb ../qa/golden/combat-tb
cargo run -p max_app --no-default-features --example qa_golden_check -- ../qa/out/missile-line ../qa/golden/missile-line
cargo run -p max_app --no-default-features --example qa_golden_check -- ../qa/out/build-cancel ../qa/golden/build-cancel
cargo run -p max_app --no-default-features --example qa_golden_check -- ../qa/out/pipeline ../qa/golden/pipeline
cargo run -p max_app --no-default-features --example qa_golden_check -- ../qa/out/reports ../qa/golden/reports
cargo run -p max_app --no-default-features --example qa_golden_check -- ../qa/out/screens-repair-shops ../qa/golden/repair-shops
cargo run -p max_app --no-default-features --example qa_golden_check -- ../qa/out/screens-repair-shops-dock ../qa/golden/repair-shops-dock

# 4/4: soak (100 QA turns + 120 headless turns; the profile and memory into the log)
MAX_TICK_PROFILE=1 cargo run -q -p max_app --no-default-features --example qa_run -- ../qa/scripts/soak-100.qa ../qa/out/soak-100
cargo run -q -p max_app --no-default-features --example soak_headless -- --turns 120 --out ../qa/out/soak-headless
```

`set -e` + exit 1 of `qa_run`/`soak_headless`/`qa_golden_check` = red CI.
The `qa/out/` directory (logs, frames, diffs, `*.mxs`, `soak.txt`) does not go into git.
In GitHub Actions `soak` is a separate job (`timeout-minutes: 45`, not on PRs); on
a stage failure the logs and frames go as the `qa-artifacts` artifact.

## The driver tests (layer 1 for layer 2)

* `src/qa/script.rs` (unit) — the parser: all commands, operators, coordinates,
  errors with the line number;
* `src/qa/png.rs` (unit) — the PNG round-trip, the paletted and truecolor modes,
  CRC/Adler, the comparator;
* `src/qa/runner.rs` (unit) — the config, the lobby client, the screen/phase names;
* `tests/qa_driver.rs` (integration) — all parser commands, a full run of
  `../qa/scripts/sp-full.qa`, an `assert` failure → `passed=false` (in the CLI → exit 1),
  a V70-save `load`, the PNG/golden round-trip.

```sh
cd game-client && cargo test -p max_app --lib qa:: && cargo test -p max_app --test qa_driver
```

## Limitations

* **`load` understands only V70** (`*.CAM`): the `MXLS` container (the `save`
  command) has no state deserializer — see `docs/plan-modes.md`; `save`
  is checked by the round-trip in `tests/local_sp.rs` and here is written as an artifact.
* **The network is not started**: `menu join` uses the deterministic fixture
  hosts of the QA driver (two rows, no discovery) — the native host smoke
  (`cicd/scripts/host-smoke.sh`) stays a separate release gate.
* **The PNG decoder** understands the `stored` and `fixed Huffman` deflate blocks — what
  `qa::png` writes. Dynamic Huffman (the `libpng`/`optipng` output) is rejected:
  the benchmarks are regenerated only through `qa_run`, not by third-party utilities.
* **Eliminating the AI** by a script is unreachable (no damage command) — `victory.qa`
  wins by the game condition, see above.
* The AI turns are spun through frame loops (`App::local_update(0.0)`), so
  the run is deterministic: two `visual-screens.qa` runs give 0 differing
  pixels (verified).

## How to add a scenario

1. Create `../qa/scripts/NAME.qa` (the format above), take the coordinates from the frames
   (`shot` + viewing the PNG).
2. Run locally: `cargo run -p max_app --no-default-features --example qa_run -- ../qa/scripts/NAME.qa ../qa/out/NAME`.
3. If the scenario checks a screen that must be in golden — add
   the `shot` to `visual-screens.qa` (not to a new file), regenerate the benchmarks.
4. Add the run to `ci.sh` (the 3/4 stage — the ordinary scenarios, 4/4 — soak) and
   `.github/workflows/ci.yml` (the `qa` / `soak` jobs).
