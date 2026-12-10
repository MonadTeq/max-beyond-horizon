# max_app — module map

> Convention: [`conventions.md` §2.7](../../../docs/conventions.md). Every
> non-test module under `src/` is listed below with its path, module path and
> one line of purpose; the test modules are listed separately. A new module or
> a change of a module's responsibility updates this file in the same commit.

A module that was split under HR-2.2 keeps its public path: the parent module
declares the child modules and re-exports the moved public items, so
`crate::<module>::<item>` did not change. The source of truth for the split
policy is [`hard-requirements.md` §2 and §8](../../../docs/development/hard-requirements.md).

`src/lib.rs` is the library root (`crate` for the `max_app` library) and
`src/main.rs` is the root of the `maxgame` binary (`crate` for the binary); both
are listed as `crate`.

## Modules

| File | Module | Purpose |
|---|---|---|
| `src/allocmenu/assets.rs` | `crate::allocmenu::assets` | Allocation window asset loading (`ALLOCPIC`, bars, buttons). |
| `src/allocmenu/cargo.rs` | `crate::allocmenu::cargo` | Cargo totals of a complex and the mining-station checks. |
| `src/allocmenu/draw.rs` | `crate::allocmenu::draw` | Allocation window drawing: the sections, bars and their captions. |
| `src/allocmenu.rs` | `crate::allocmenu` | Mine extraction allocation dialog — C++ `allocmenu.cpp` (`AllocMenu`), window |
| `src/anim.rs` | `crate::anim` | Presentation animation: hover, sea bob, palettes, growth and explosions. |
| `src/assets/load.rs` | `crate::assets::load` | Archive loading: sprites, palettes and the asset report. |
| `src/assets/paths.rs` | `crate::assets::paths` | Data directory discovery and the resource path fallbacks. |
| `src/assets.rs` | `crate::assets` | Application assets: `MAX.RES`, `PATCHES.RES`, `COLOR.PAL` and unit sprites. |
| `src/audio/music.rs` | `crate::audio::music` | Music playback: track resolution, the looped stream and its volume. |
| `src/audio/rodio_backend.rs` | `crate::audio::rodio_backend` | `rodio_backend` module. |
| `src/audio.rs` | `crate::audio` | Application sound (M6.2): WAV → PCM buffer → playback. |
| `src/boot.rs` | `crate::boot` | World construction and the human-team predicate. |
| `src/buildmenu/assets.rs` | `crate::buildmenu::assets` | Build menu asset loading (`BLDPIC`, icons and buttons). |
| `src/buildmenu/draw.rs` | `crate::buildmenu::draw` | Build menu drawing: the unit list, queue, rates and description panel. |
| `src/buildmenu/queue.rs` | `crate::buildmenu::queue` | Build queue and production rates: add, remove, repeat and page. |
| `src/buildmenu/session.rs` | `crate::buildmenu::session` | The build menu bridge into the application session (`App<D>`). |
| `src/buildmenu.rs` | `crate::buildmenu` | `BuildMenu` — the unit/building order screen (P2). |
| `src/buildsite.rs` | `crate::buildsite` | Build site selection mode — a port of `ORDER_STATE_SELECT_SITE` |
| `src/campaign.rs` | `crate::campaign` | Campaign progression — `last_campaign` / `game_file_number` (plan M5, |
| `src/cargo_unit_data.rs` | `crate::cargo_unit_data` | Unit record data for the mobilization screen (`CargoMenu`). |
| `src/chrome.rs` | `crate::chrome` | 1:1 game window chrome: `FRAMEPIC` (640×480 background with its own palette) and the halves |
| `src/cli.rs` | `crate::cli` | Command-line modes and the argument parser. |
| `src/credits.rs` | `crate::credits` | `Credits` main menu screen — a line-by-line port of `menu_credits_menu_loop` |
| `src/cursor/attack.rs` | `crate::cursor::attack` | Attack-power bar: segment evaluation and the cursor overlay. |
| `src/cursor/context.rs` | `crate::cursor::context` | Cursor image lookup from the context and the simple cursor images. |
| `src/cursor/mode.rs` | `crate::cursor::mode` | Cursor modes: unit actions, transfers, builder and air cursors. |
| `src/cursor/window.rs` | `crate::cursor::window` | Window cursors: the chrome hit map, grid cursor and session cursor. |
| `src/cursor.rs` | `crate::cursor` | Mouse cursors: context (`Cursor_SetCursor`) and drawing/preparation for SDL. |
| `src/debug_text.rs` | `crate::debug_text` | Explicit switch for the port's own on-screen diagnostics. |
| `src/dialog.rs` | `crate::dialog` | `DialogMenu` dialog — a port of `dialogmenu.cpp` (the `HELPFRAM` window + `OK`). |
| `src/dialogs.rs` | `crate::dialogs` | Dialogs and panels: help, self-destruct, pause/exit and panel animation. |
| `src/drivers.rs` | `crate::drivers` | The local host of player drivers — the modular-AI injection layer in a match. |
| `src/exit_dialog.rs` | `crate::exit_dialog` | Match-exit confirmation — the `OKCancelMenu` of the `Esc` key. |
| `src/gamesetupmenu.rs` | `crate::gamesetupmenu` | `GameSetupMenu` — the mission list of one category (`gamesetupmenu.cpp`). |
| `src/hd.rs` | `crate::hd` | HD presentation pipeline (`docs/development/remaster-hd.md` §R7). |
| `src/hd_setup.rs` | `crate::hd_setup` | HD presentation setup: GPU adapters, scaling and frame logging. |
| `src/helpmenu/assets.rs` | `crate::helpmenu::assets` | Help window asset loading (`HELPFRAM`, buttons). |
| `src/helpmenu/content.rs` | `crate::helpmenu::content` | Help text content: topic lookup, line counts and cursor scaling. |
| `src/helpmenu.rs` | `crate::helpmenu` | Help screen `HelpMenu` — C++ `helpmenu.cpp` + `help.json`/`language.json`. |
| `src/host/handlers.rs` | `crate::host::handlers` | Lobby packet and peer handling: verification, join, leave and team notes. |
| `src/host/run.rs` | `crate::host::run` | Host entry points: lobby run, game run and event dispatch. |
| `src/host/session.rs` | `crate::host::session` | Lobby start: slot readiness, setup, start and node assignment. |
| `src/host.rs` | `crate::host` | Server-side lobby authority and host player of the P2P host mode |
| `src/hotseat.rs` | `crate::hotseat` | M-HS: hot-seat (2–4 humans on one PC) — the turn-transition screen and texts. |
| `src/hud/air.rs` | `crate::hud::air` | Air-unit hover and attack helpers of the HUD cursor. |
| `src/hud/app.rs` | `crate::hud::app` | The HUD bridges into the application session (`App<D>`). |
| `src/hud/draw.rs` | `crate::hud::draw` | HUD drawing: minimap, resource line, unit panel, lines and the log. |
| `src/hud/orders.rs` | `crate::hud::orders` | Order construction from HUD clicks: move, attack, build and power. |
| `src/hud/state.rs` | `crate::hud::state` | HUD state and its transitions. |
| `src/hud/units.rs` | `crate::hud::units` | Unit hit testing under the HUD cursor and stacked-unit cycling. |
| `src/hud.rs` | `crate::hud` | HUD (M4.2): minimap, selected unit panel, message log, resource bar |
| `src/input.rs` | `crate::input` | Pointer and button input state of the UI loop. |
| `src/intro.rs` | `crate::intro` | `Introduction` main menu screen — a real MVE video (`INTROFLC`). |
| `src/landing.rs` | `crate::landing` | Landing point selection phase — a port of `GameManager_SelectSite` |
| `src/layout.rs` | `crate::layout` | Portable game catalog layout (`docs/development/distro-installers.md` §B). |
| `src/lib.rs` | `crate` | `max_app` — the M.A.X. application as a library: `max_core` + `max_net` + |
| `src/llm.rs` | `crate::llm` | LLM slot options — the bridge between `settings.jsonc` and the setup screen. |
| `src/local/clock.rs` | `crate::local::clock` | The local clock: turn timers, AI ticks and the frame update loop. |
| `src/local/game.rs` | `crate::local::game` | Local game state: the phase, the running game and its updates. |
| `src/local/save.rs` | `crate::local::save` | The local save format and its reader. |
| `src/local/setup.rs` | `crate::local::setup` | Local game setup: player slots, teams and the starting world. |
| `src/local/turn/driver.rs` | `crate::local::turn::driver` | AI and driver turns of the local game: turns, clock and round finish. |
| `src/local/turn.rs` | `crate::local::turn` | The local turn loop: start, human/AI/driver turns and round close. |
| `src/local.rs` | `crate::local` | M-SP: local match (1 human + 1–3 computers) without the network. |
| `src/main.rs` | `crate` | `game-client` — M.A.X. client CLI (the crate/library is `max_app`). |
| `src/mem.rs` | `crate::mem` | Process memory for soak runs (P4). |
| `src/menu/assets.rs` | `crate::menu::assets` | Main menu asset loading (`MAINPIC`, buttons, portraits). |
| `src/menu/draw.rs` | `crate::menu::draw` | Drawing primitives of the menus: blits, text wrapping and buttons. |
| `src/menu/hit.rs` | `crate::menu::hit` | Hit testing of the menu buttons, fields and the planet grid. |
| `src/menu/screens.rs` | `crate::menu::screens` | Full-screen menu drawing: main, multiplayer, create form and join list. |
| `src/menu.rs` | `crate::menu` | Menu on the original `MAX.RES` resources (item E of `docs/visual-1to1-status.md`). |
| `src/menus_build.rs` | `crate::menus_build` | The build menu and the camera shortcut. |
| `src/menus_research.rs` | `crate::menus_research` | The research screen, its allocation commit and input. |
| `src/menus_unit/unit_actions.rs` | `crate::menus_unit::unit_actions` | Rename, build cancel and load-mode actions of the unit menu. |
| `src/menus_unit.rs` | `crate::menus_unit` | The unit menu and stats screens, and the unit command dispatch. |
| `src/menus_upgrade.rs` | `crate::menus_upgrade` | The upgrade screen, its commit and input. |
| `src/menus_windows.rs` | `crate::menus_windows` | Reports, repair shop, allocation and transfer windows. |
| `src/mission.rs` | `crate::mission` | Headless mission start: mission registry → descriptor → V70 mission file → |
| `src/mobilize/assets.rs` | `crate::mobilize::assets` | Mobilization window assets and the unit icon. |
| `src/mobilize/draw.rs` | `crate::mobilize::draw` | Mobilization drawing: the type list, loadout, gold and cargo bars. |
| `src/mobilize/input.rs` | `crate::mobilize::input` | Mobilization input: mode/filter toggles, selection, buying and keys. |
| `src/mobilize/model.rs` | `crate::mobilize::model` | Mobilization state: the loadout, cargo values and the type filter. |
| `src/mobilize/statcols.rs` | `crate::mobilize::statcols` | Stat columns and drawing primitives of the mobilization window. |
| `src/mobilize/upgrade.rs` | `crate::mobilize::upgrade` | Mobilization controls: upgrades, quotes and the stat rows. |
| `src/mobilize.rs` | `crate::mobilize` | Pre-landing mobilization screen — a full port of `CargoMenu`. |
| `src/music.rs` | `crate::music` | Background music (D2) — `SoundManager::PlayMusic` / `UpdateMusic`. |
| `src/net/audit.rs` | `crate::net::audit` | Desync audit 23/24/49 (`remote.cpp:880-1428`, `PLAN-host-mode.md` §5 H5). |
| `src/net/barrier.rs` | `crate::net::barrier` | Frame barriers and the lockstep position of the network game loop. |
| `src/net/desync.rs` | `crate::net::desync` | The host-side desync audit and its reply handling. |
| `src/net/digest.rs` | `crate::net::digest` | Packet histogram and the shared digest of the network report. |
| `src/net/dispatcher.rs` | `crate::net::dispatcher` | Network transport policy + the barrier FSM (stage B, step 1). |
| `src/net/game.rs` | `crate::net::game` | Network game initialization and outgoing traffic. |
| `src/net/game_loop.rs` | `crate::net::game_loop` | The network game loop: frame pumping, session events and packets. |
| `src/net/io.rs` | `crate::net::io` | Host I/O events, the session I/O bridge and the game-loop stats. |
| `src/net/join.rs` | `crate::net::join` | Joining a Horizon session: retries, hash fallback and progress. |
| `src/net/lobby.rs` | `crate::net::lobby` | The network lobby: info, commands, team slots and the lobby loop. |
| `src/net/p2p/clock.rs` | `crate::net::p2p::clock` | P2P session clock, guest view and deterministic elimination timing. |
| `src/net/p2p/link.rs` | `crate::net::p2p::link` | The peer link: construction, blackout, send/flush and link drops. |
| `src/net/p2p/lockstep.rs` | `crate::net::p2p::lockstep` | Lockstep progression: heartbeats, host/guest steps and packets. |
| `src/net/p2p/migration.rs` | `crate::net::p2p::migration` | Host migration: proposals, takeover frames, failure and reconnects. |
| `src/net/p2p/wire.rs` | `crate::net::p2p::wire` | Wire tags and policy conversions of the P2P roster. |
| `src/net/p2p.rs` | `crate::net::p2p` | Host migration, quorum gate and `SessionPolicy` enforcement |
| `src/net/reconnect.rs` | `crate::net::reconnect` | Reconnection tracking and its timeout/backoff outcomes. |
| `src/net/run.rs` | `crate::net::run` | Running a network session: the entry point and settings helpers. |
| `src/net.rs` | `crate::net` | Network mode: Horizon (gRPC) → ENet session → in-game lobby → game. |
| `src/newgame.rs` | `crate::newgame` | `New Game` submenu — `menu_new_game_menu_loop` (`menu.cpp:2171-2320`) — and its |
| `src/overlays/bars.rs` | `crate::overlays::bars` | Status bars: the hit/ammo bars and their fill helpers. |
| `src/overlays/frames.rs` | `crate::overlays::frames` | Selection and team frames, the circle primitive and the color indices. |
| `src/overlays/grid.rs` | `crate::overlays::grid` | Grid and range overlays: the cell grid, scan ranges and radii. |
| `src/overlays/labels.rs` | `crate::overlays::labels` | Unit labels: readiness captions, research completion and clipped rows. |
| `src/overlays.rs` | `crate::overlays` | 3×3 button overlays in the left panel — 1:1 per the C++ oracle. |
| `src/panel_anim.rs` | `crate::panel_anim` | Opening and closing of the left panel — `MenuLandingSequence` |
| `src/panels/buttons.rs` | `crate::panels::buttons` | Panel buttons, their states and the small status/stat icons. |
| `src/panels/caption.rs` | `crate::panels::caption` | Panel captions and their pixel counts. |
| `src/panels/minimap.rs` | `crate::panels::minimap` | The panel minimap: view, colors, units and indexed drawing. |
| `src/panels/palette.rs` | `crate::panels::palette` | The UI palette and its nearest-color lookup. |
| `src/panels/panel.rs` | `crate::panels::panel` | The bottom panel: loading and drawing its buttons and portrait. |
| `src/panels/rows.rs` | `crate::panels::rows` | Stat rows: power, life, greenhouse, factory and unit values. |
| `src/panels/statdraw.rs` | `crate::panels::statdraw` | Stat row drawing: rows, icons, cover and the panel stats block. |
| `src/panels/status.rs` | `crate::panels::status` | Status messages: text, styles and the 1:1/HD message boxes. |
| `src/panels/zoom.rs` | `crate::panels::zoom` | Zoom controls and panel hit testing in screen coordinates. |
| `src/panels.rs` | `crate::panels` | Filling the 1:1 game window panels (item A of `docs/visual-1to1-status.md`). |
| `src/parse_util.rs` | `crate::parse_util` | Small parsers, logging and the help text of the launcher. |
| `src/portrait.rs` | `crate::portrait` | Unit portrait in `WINDOW_CORNER_FLIC` — an FLC animation (`GameManager_Flic`). |
| `src/preferences/app.rs` | `crate::preferences::app` | The preferences dialog bridge into the application session (`App<D>`). |
| `src/preferences/assets.rs` | `crate::preferences::assets` | Preferences dialog asset loading (`OPTIONPIC`, buttons, sliders). |
| `src/preferences/dialog_input.rs` | `crate::preferences::dialog_input` | Preferences input: controls, dragging, clicking and keys. |
| `src/preferences/dialog_model.rs` | `crate::preferences::dialog_model` | Preferences dialog state: rows, values, edit buffer and sliders. |
| `src/preferences/dialog_video.rs` | `crate::preferences::dialog_video` | Preferences video rows: adapters, resolution, AA and bloom choices. |
| `src/preferences/draw.rs` | `crate::preferences::draw` | Preferences drawing: the dialog frame, rows and video rows. |
| `src/preferences/ini.rs` | `crate::preferences::ini` | Preferences INI values: booleans, team kinds and numbers. |
| `src/preferences/keys.rs` | `crate::preferences::keys` | Preference keys, control kinds and their definitions. |
| `src/preferences/model.rs` | `crate::preferences::model` | The preferences model: the value table and its INI file. |
| `src/preferences/video.rs` | `crate::preferences::video` | Video option rows and their screen rectangles. |
| `src/preferences.rs` | `crate::preferences` | `Preferences`/`Setup` dialog — a port of C++ `OptionsMenu` (P8). |
| `src/pregame.rs` | `crate::pregame` | Two match-start phases between the Players screen and the match itself. |
| `src/presentation.rs` | `crate::presentation` | Presentation clock and focus policy of the SDL client (task 1.4.2). |
| `src/press.rs` | `crate::press` | GNW button press/release state machine — the `*D` picture and activation. |
| `src/prints.rs` | `crate::prints` | Console reports of the launcher. |
| `src/profile.rs` | `crate::profile` | Tick profiling (P4, `docs/development/PLAN-production.md`). |
| `src/qa/mod.rs` | `crate::qa::mod` | Layers 2–4 of the QA strategy (`qa/plans/qa-plan.md`): the scripted |
| `src/qa/png/compress.rs` | `crate::qa::png::compress` | CRC/Adler checksums and the fixed-Huffman deflate/inflate implementation. |
| `src/qa/png/decode.rs` | `crate::qa::png::decode` | PNG decoding, the Paeth filter and frame comparison. |
| `src/qa/png/encode.rs` | `crate::qa::png::encode` | PNG encoding: chunks, color types and palette indices. |
| `src/qa/png.rs` | `crate::qa::png` | PNG codec of QA layer 3: no external dependencies (std only). |
| `src/qa/recorder.rs` | `crate::qa::recorder` | Recording a `.qa` scenario manually (QA layer 2.5): player input in the window → driver |
| `src/qa/runner/check_a.rs` | `crate::qa::runner::check_a` | Assertion group of the QA script runner. |
| `src/qa/runner/check_b.rs` | `crate::qa::runner::check_b` | Assertion group of the QA script runner. |
| `src/qa/runner/check_c.rs` | `crate::qa::runner::check_c` | Assertion group of the QA script runner. |
| `src/qa/runner/check_d.rs` | `crate::qa::runner::check_d` | Assertion group of the QA script runner. |
| `src/qa/runner/expect.rs` | `crate::qa::runner::expect` | Assertion helpers: expectations, screen labels and team names. |
| `src/qa/runner/menus.rs` | `crate::qa::runner::menus` | Scripted menu navigation: preferences, main menu, setup and help. |
| `src/qa/runner/model.rs` | `crate::qa::runner::model` | The runner session model: frames, ticks, saves and the event pump. |
| `src/qa/runner/run.rs` | `crate::qa::runner::run` | Script execution: the file runner and the step driver. |
| `src/qa/runner/spawn.rs` | `crate::qa::runner::spawn` | Unit command execution: spawn, transfer, credits and allocation. |
| `src/qa/runner/unitops/menu.rs` | `crate::qa::runner::unitops::menu` | The unit-menu command of the QA script. |
| `src/qa/runner/unitops/movement.rs` | `crate::qa::runner::unitops::movement` | Scripted movement: move commands, paths, landing and launch. |
| `src/qa/runner/unitops/selection.rs` | `crate::qa::runner::unitops::selection` | Scripted selection and ordering: points, units, types and paths. |
| `src/qa/runner/unitops.rs` | `crate::qa::runner::unitops` | Scripted unit operations: menus, build, move, launch and end turn. |
| `src/qa/runner.rs` | `crate::qa::runner` | `.qa` script executor (QA layer 2): an in-process UI driver without SDL. |
| `src/qa/script/assertions.rs` | `crate::qa::script::assertions` | The assertion grammar: parsing the checks of a script step. |
| `src/qa/script/commands.rs` | `crate::qa::script::commands` | The script command vocabulary and its argument enums. |
| `src/qa/script/parse.rs` | `crate::qa::script::parse` | The script entry point and the generic command parser. |
| `src/qa/script/parse_units.rs` | `crate::qa::script::parse_units` | Parsers of unit, building and research commands. |
| `src/qa/script/parse_util.rs` | `crate::qa::script::parse_util` | Lexical helpers of the script parser (numbers, names, keys, teams). |
| `src/qa/script/parse_windows.rs` | `crate::qa::script::parse_windows` | Parsers of the window, menu and unit-order commands. |
| `src/qa/script/types.rs` | `crate::qa::script::types` | Script value types: comparisons, screens, phases and menu targets. |
| `src/qa/script.rs` | `crate::qa::script` | `.qa` script parser (QA layer 2): lines → [`Command`]. |
| `src/rename.rs` | `crate::rename` | In-place unit rename in the corner portrait — C++ |
| `src/render/firing.rs` | `crate::render::firing` | Firing frames: the shot flash of `PrepareFire`/`ProgressFire`. |
| `src/render/frames.rs` | `crate::render::frames` | Sprite frame selection: animations, hull frames, death and connectors. |
| `src/render/markers.rs` | `crate::render::markers` | Render markers, resource icons and the PPM output. |
| `src/render/path.rs` | `crate::render::path` | Unit path markers in the world and on the HUD. |
| `src/render/screen.rs` | `crate::render::screen` | Frame composition: HD and 1:1 frames, chrome and modal covers. |
| `src/render/screens.rs` | `crate::render::screens` | Drawing of the window screens and status messages. |
| `src/render/selector.rs` | `crate::render::selector` | The unit selector: palette, lines and the foreground blit. |
| `src/render/sprites.rs` | `crate::render::sprites` | Unit sprite drawing: layers, shake/bob offsets and the HD path. |
| `src/render/units.rs` | `crate::render::units` | World layer drawing: units, corpses, overlays and build markers. |
| `src/render.rs` | `crate::render` | Frame without SDL: map + units in [`RgbaBuffer`]. |
| `src/repairshopmenu.rs` | `crate::repairshopmenu` | Repair shop screen — C++ `RepairShopMenu` (`origins/max-cpp-port/src/repairshopmenu.cpp`). |
| `src/reports/assets.rs` | `crate::reports::assets` | Reports window asset loading (`REPORTS`, buttons, checkboxes). |
| `src/reports/data.rs` | `crate::reports::data` | Report values: ecosphere counts, score, team names and status lines. |
| `src/reports/draw.rs` | `crate::reports::draw` | Reports drawing: tabs, tables, filters and the score graphs. |
| `src/reports/input.rs` | `crate::reports::input` | Reports input: controls, row hit testing, clicking and keys. |
| `src/reports.rs` | `crate::reports` | Reports screen — C++ `ReportMenu` (`origins/max-cpp-port/src/reportmenu.cpp`). |
| `src/researchmenu/assets.rs` | `crate::researchmenu::assets` | Research window asset loading (`RSRCHPIC`, topic icons, buttons). |
| `src/researchmenu/draw.rs` | `crate::researchmenu::draw` | Free drawing helpers of the research window (arrow frames). |
| `src/researchmenu.rs` | `crate::researchmenu` | Research screen `ResearchMenu` — C++ `researchmenu.cpp` (window `RSRCHPIC`). |
| `src/run.rs` | `crate::run` | Mode dispatch: demo, new game, connect and host runs. |
| `src/saveload/assets.rs` | `crate::saveload::assets` | Save/load window asset loading (`SAVEPIC`, slot plates, buttons). |
| `src/saveload/confirm.rs` | `crate::saveload::confirm` | The confirmation dialog of save and load, and its choices. |
| `src/saveload/draw.rs` | `crate::saveload::draw` | Save/load drawing: slot plates, buttons and the page layout. |
| `src/saveload/meta.rs` | `crate::saveload::meta` | Save metadata: seed, slot names and the local-game save info. |
| `src/saveload/session.rs` | `crate::saveload::session` | The save/load bridge into the application session (`App<D>`). |
| `src/saveload.rs` | `crate::saveload` | Saving and loading V70 in game — C++ `saveloadmenu.cpp` (P3). |
| `src/scroll.rs` | `crate::scroll` | Map scrolling at the screen edges — a port of C++ `GameManager_ProcessInput` |
| `src/selection.rs` | `crate::selection` | Unit selection: follow, auto-select and the valid-next-unit search. |
| `src/selfdestruct.rs` | `crate::selfdestruct` | Building self-destruct — a port of `UnitsManager_SelfDestructMenu` |
| `src/session.rs` | `crate::session` | SDL/UI Stage C1 — the single session step: `poll input → order → tick → render`. |
| `src/session_ops.rs` | `crate::session_ops` | Story, session and cursor operations of the UI loop. |
| `src/settings/error.rs` | `crate::settings::error` | Settings errors and their user-facing messages. |
| `src/settings/file.rs` | `crate::settings::file` | The settings file schema and its JSON presentation conversions. |
| `src/settings/jsonc.rs` | `crate::settings::jsonc` | JSONC parsing and the minimal in-place settings edits. |
| `src/settings/presentation.rs` | `crate::settings::presentation` | Presentation settings resolution: CLI overrides and the settings file. |
| `src/settings.rs` | `crate::settings` | `settings.jsonc` — the window/display settings file of the client. |
| `src/setup/clan.rs` | `crate::setup::clan` | Clan data: names, descriptions, bonuses and the hot-seat default teams. |
| `src/setup/clicks.rs` | `crate::setup::clicks` | Setup clicks: options, planet, players and clan selection. |
| `src/setup/draw.rs` | `crate::setup::draw` | Setup drawing primitives: backgrounds, captions, text and minimaps. |
| `src/setup/drivers.rs` | `crate::setup::drivers` | Team driver selection: LLM and behavior-tree badges and status lines. |
| `src/setup/input.rs` | `crate::setup::input` | Setup input: the screen switch, keys, clicks and clamping. |
| `src/setup/layout.rs` | `crate::setup::layout` | Player row rectangles of the setup screen. |
| `src/setup/rows.rs` | `crate::setup::rows` | Setup screen sections: options, planet, players and clan. |
| `src/setup.rs` | `crate::setup` | Local match setup screen (M-SP) — 1:1 with the C++ port screens. |
| `src/sfx.rs` | `crate::sfx` | UI sounds — a port of the `SoundManager::PlaySfx` calls of the C++ port. |
| `src/sinks.rs` | `crate::sinks` | Network frame sinks of the window and the UI session. |
| `src/soak.rs` | `crate::soak` | Headless soak run (P4, `docs/development/PLAN-production.md`). |
| `src/sounds.rs` | `crate::sounds` | Presentation audio: effects, music events and unit loops. |
| `src/state.rs` | `crate::state` | Application state: configuration, the universe, ticks and digests. |
| `src/story/draw.rs` | `crate::story::draw` | Story screen drawing: the text page, the OK button and the footer. |
| `src/story/media.rs` | `crate::story::media` | Story media resolution: briefing backgrounds, videos and music. |
| `src/story/text.rs` | `crate::story::text` | Story text layout: wrapping, truncation and the OK rect. |
| `src/story.rs` | `crate::story` | Campaign story screens — `menu_draw_mission_story_screen` (`menu.cpp:766-864`). |
| `src/subtitles.rs` | `crate::subtitles` | `INTROSUB` subtitles of the `Introduction` movie (`moviesubtitle.cpp`). |
| `src/transfermenu/assets.rs` | `crate::transfermenu::assets` | Transfer window asset loading (`TRANPIC`, buttons, slider). |
| `src/transfermenu/draw.rs` | `crate::transfermenu::draw` | Free drawing helpers of the transfer window. |
| `src/transfermenu/orders.rs` | `crate::transfermenu::orders` | Transfer target resolution and the cargo order construction. |
| `src/transfermenu.rs` | `crate::transfermenu` | X-FER screen — C++ `TransferMenu` (`origins/max-cpp-port/src/transfermenu.cpp`). |
| `src/types.rs` | `crate::types` | Application configuration, reports and the digest. |
| `src/ui/context.rs` | `crate::ui::context` | The UI context: input events, screens, forms and the menu client. |
| `src/ui/input_chat.rs` | `crate::ui::input_chat` | Chat input: the chat key and sending a line. |
| `src/ui/input_menus/input_build.rs` | `crate::ui::input_menus::input_build` | Input of the build menu and the build site. |
| `src/ui/input_menus.rs` | `crate::ui::input_menus` | Input of the session windows: menus, help, preferences and dialogs. |
| `src/ui/input_mouse/input_panel.rs` | `crate::ui::input_mouse::input_panel` | Panel button handling of the session input. |
| `src/ui/input_mouse.rs` | `crate::ui::input_mouse` | Mouse input of the session: clicks, panel buttons, zoom and selection. |
| `src/ui/input_session/input_modal.rs` | `crate::ui::input_session::input_modal` | Modal dialog events: pause, save confirm and exit controls. |
| `src/ui/input_session.rs` | `crate::ui::input_session` | Session input: the main dispatcher, modal events and exit dialogs. |
| `src/ui/map_actions.rs` | `crate::ui::map_actions` | Map actions: enemy selection, stealth, status and right clicks. |
| `src/ui/map_click.rs` | `crate::ui::map_click` | The map left click: press handling and the click interpretation. |
| `src/ui/menu_build.rs` | `crate::ui::menu_build` | Menu construction: the main menu, join list and create form. |
| `src/ui/menu_ids.rs` | `crate::ui::menu_ids` | Widget identifiers of the main, join and create menus. |
| `src/ui/pre_game.rs` | `crate::ui::pre_game` | Pre-game screens: splash, credits, local setup and the join list. |
| `src/ui/screen_input.rs` | `crate::ui::screen_input` | The screen input dispatcher: main menu, join list and create form. |
| `src/ui/screen_render.rs` | `crate::ui::screen_render` | Screen rendering and the menu control hit testing. |
| `src/ui/session_rename.rs` | `crate::ui::session_rename` | The rename dialog and the session frame rendering. |
| `src/ui/session_world.rs` | `crate::ui::session_world` | Session map input: orders, minimap right click and shortcuts. |
| `src/ui.rs` | `crate::ui` | Client UI framework: menu screens, transitions and drawing. |
| `src/ui_loop.rs` | `crate::ui_loop` | The SDL UI loop: window events, presentation and frame pacing. |
| `src/ui_loop_events.rs` | `crate::ui_loop_events` | Window event handling of the SDL UI loop. |
| `src/ui_loop_step.rs` | `crate::ui_loop_step` | The fixed-step local session update of the SDL UI loop. |
| `src/unit_names.rs` | `crate::unit_names` | User-Friendly Names and the infiltrator rank text — the presentation layer. |
| `src/unitmenu/assets.rs` | `crate::unitmenu::assets` | Unit menu asset loading (`MENUPIC`, cursor icons). |
| `src/unitmenu/init.rs` | `crate::unitmenu::init` | Menu item construction: which commands a unit type offers. |
| `src/unitmenu/modes.rs` | `crate::unitmenu::modes` | Click modes: cursor placement, stealth target and load/enter modes. |
| `src/unitmenu/orders.rs` | `crate::unitmenu::orders` | Unit orders issued from the menu: upgrade-all, clear and explode. |
| `src/unitmenu.rs` | `crate::unitmenu` | Command menu of the selected unit (popup `UNTBTN_U/D`) — 1:1 with the C++ port. |
| `src/unitsfx.rs` | `crate::unitsfx` | Sounds of the **selected** unit — `SoundManager::PlaySfx(unit, Unit::SfxType)`. |
| `src/unitstats.rs` | `crate::unitstats` | Unit statistics window — a port of `UnitStats_Menu` (`unitstats.cpp`). |
| `src/upgrademenu/assets.rs` | `crate::upgrademenu::assets` | Upgrade window asset loading (`UGPIC`, arrows, buttons). |
| `src/upgrademenu/draw.rs` | `crate::upgrademenu::draw` | Upgrade window drawing: the unit list, stats, arrows and labels. |
| `src/upgrademenu.rs` | `crate::upgrademenu` | Purchasable upgrades screen — C++ `AbstractUpgradeMenu` / `UpgradeMenu` |
| `src/version.rs` | `crate::version` | Product version of the client. |
| `src/vision.rs` | `crate::vision` | Frame-side vision (scan) that follows the **visible** sprite. |
| `src/visual_path.rs` | `crate::visual_path` | The visual route of a unit between simulation ticks. |
| `src/visual_types.rs` | `crate::visual_types` | Presentation state types and timing constants of the visual layer. |
| `src/visuals.rs` | `crate::visuals` | Visual units: interpolation and per-frame animation update. |
| `src/window.rs` | `crate::window` | The window presentation: buffers, video settings and GPU adapters. |
| `src/winloss.rs` | `crate::winloss` | Victory/defeat screen — a port of `menu_draw_game_over_screen` (`menu.cpp:165`). |
| `src/world.rs` | `crate::world` | The world camera viewport and map hit testing. |

## Tests

Unit tests live in `src/` next to the code and are included with
`#[cfg(test)] #[path = "<name>_tests.rs"] mod tests;` — the `*_tests.rs` files
do not count toward HR-2.2 and get no row above:

`src/allocmenu_tests.rs`, `src/assets_tests.rs`, `src/audio_tests.rs`, `src/buildmenu_tests.rs`, `src/buildsite_tests.rs`, `src/campaign_tests.rs`, `src/cargo_unit_data_tests.rs`, `src/chrome_tests.rs`, `src/credits_tests.rs`, `src/cursor_tests.rs`, `src/debug_text_tests.rs`, `src/dialog_tests.rs`, `src/drivers_tests.rs`, `src/exit_dialog_tests.rs`, `src/hd_tests.rs`, `src/helpmenu_tests.rs`, `src/host_tests.rs`, `src/hotseat_tests.rs`, `src/hud_tests.rs`, `src/landing_tests.rs`, `src/layout_tests.rs`, `src/lib_tests.rs`, `src/llm_tests.rs`, `src/main_tests.rs`, `src/mem_tests.rs`, `src/menu_tests.rs`, `src/mobilize_tests.rs`, `src/music_tests.rs`, `src/net/audit_tests.rs`, `src/net/dispatcher_tests.rs`, `src/net/p2p_tests.rs`, `src/net_tests.rs`, `src/overlays_tests.rs`, `src/panel_anim_tests.rs`, `src/panels_tests.rs`, `src/portrait_tests.rs`, `src/preferences_tests.rs`, `src/presentation_tests.rs`, `src/press_tests.rs`, `src/profile_tests.rs`, `src/qa/png_tests.rs`, `src/qa/recorder_tests.rs`, `src/qa/runner_tests.rs`, `src/qa/script_tests.rs`, `src/rename_tests.rs`, `src/render_tests.rs`, `src/repairshopmenu_tests.rs`, `src/reports_tests.rs`, `src/researchmenu_tests.rs`, `src/saveload_tests.rs`, `src/scroll_tests.rs`, `src/selfdestruct_tests.rs`, `src/settings_tests.rs`, `src/setup_tests.rs`, `src/sfx_tests.rs`, `src/story_tests.rs`, `src/subtitles_tests.rs`, `src/transfermenu_tests.rs`, `src/ui_tests.rs`, `src/unit_names_tests.rs`, `src/unitmenu_tests.rs`, `src/unitsfx_tests.rs`, `src/unitstats_tests.rs`, `src/vision_tests.rs`, `src/winloss_tests.rs`.
