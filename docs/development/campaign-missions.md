# Plan: Campaign + stand-alone missions (scenarios)

Version 0.1 (Analyst draft) · 2026-11-24.

## TL;DR

The simulation part of missions is **already done** (V70 reader, `mission_category`/
`mission_index`, `mission_win_loss`, `start_local_game_from_save`). **Only the
presentation layer** is missing: the mission descriptor registry (JSON from
`PATCHES.RES`), the selection menu, the New Game submenu, campaign progression,
the briefing/story screens. **~4 stages, ~70% — UI port + 1 registry.**

## What already exists vs. what is missing

**Exists:** `MissionCategory` (8), V70 parser + `GameUniverse::from_save`,
`mission_category`/`mission_index` in `GameState`, win/loss of unique missions
(`victory.rs::mission_win_loss`), the victory/defeat screen, `start_local_game_from_save`,
save extensions cam/sce/tra/mps, `Packet12MissionSupply`+landing.

**Missing:**

| # | What | Oracle |
|---|---|---|
| M1 | Mission registry (JSON `SC_*` → XOR → parse by category) | `mission.cpp:425-455`, `missionregistry.cpp:28-82` |
| M2 | New Game submenu (7 buttons) | `menu.cpp:2171` |
| M3 | Mission selection screen (`GameSetupMenu`) | `gamesetupmenu.cpp` |
| M4 | Mission start flow (descriptor → SAVE*.cam → `start_local_game_from_save`) | `menu.cpp:2052-2098` |
| M5 | Campaign progression (victory → next mission) | `menu.cpp:518-545` |
| M6 | Story screens (intro/victory/defeat) | `menu.cpp:766` |
| M7 | (conditional) game-rules buildability | `gameruleshandler.cpp:126-175` |

## Mission format

Mission worlds = **ordinary V70 saves** (`SAVE1.CAM` → header 0x46=70). Descriptor =
JSON (XOR-obfuscated) in `PATCHES.RES` (`SC_C0001…SC_D0003`): title/description/
hash/mission-file/winloss_conditions(LUA)/game_rules(LUA)/story. Rust does not embed
LUA — win/loss is already hardcoded; game-rules — by category/index when needed.

| Category | Resources | Saves | Count |
|---|---|---|---|
| Campaign | SC_C0001–9 | SAVE1..9.CAM | 9 |
| Scenario | SC_S0001–24 | SAVE1..24.SCE | 24 |
| Training | SC_T0001–15 | SAVE1..15.TRA | 15 |
| MultiPlayerScenario | SC_M0001–12 | SAVE1..12.MPS | 12 |
| Demo | SC_D0001–3 | SAVE1.DMO | 1–3 |

## Plan (4 stages with gates)

- **Stage 0 — mission registry** (no UI): `MissionDescriptor`+`MissionRegistry`,
  XOR decode of `SC_*`, JSON parsing, breakdown by category. Gate: `len(Campaign)==9`,
  `[0].title=="Islands in the Sun"`.
- **Stage 1 — mission start flow** (headless): registry → `SAVE*.cam` → `start_local_game_from_save`.
  Gate: SAVE1.CAM 5-tick determinism; Campaign 1 victory by conditions.
- **Stage 2 — menu**: New Game submenu (7 buttons) + `GameSetupMenu` (list+description+Start).
  Gate: selection frames (golden).
- **Stage 3 — progression + story screens**: victory → next mission (`last_campaign`),
  intro/victory/defeat screens. Gate: end-to-end Campaign 1→2.
- **Stage 4 (conditional) — game-rules buildability** by category/index.

## Risks

1. The order of win/loss checks for all missions — re-verify with a table.
2. Story screens reference a background (MAX.RES) and video (.MVE) — hook them up.
3. `hash` verification — a warning, not a blocker.
4. Progression — a persistent settings store is needed (`last_campaign`/`game_file_number`).
5. Hot Seat Scenarios / MultiPlayerScenario — out of this scope.

## Stage 1 implementation (2026-11-25, Developer)

Mission start flow without UI (M4): registry → descriptor → mission file → local game.

- **API** (`max_app::mission`):
  `App::start_mission_from_registry(registry, category, index, setup)` — the
  "category + index" entry from `GameSetupMenu` (`index` 0-based, like C++
  `game_file_number - 1`, `menu.cpp:2052-2056`), and
  `App::start_mission_from_descriptor(descriptor, setup)` — the same flow for an
  already resolved descriptor. Both read the mission file and call
  `App::start_local_game_from_save`, so the registry path cannot diverge from a
  direct save load. The `MissionStart` report (tag/title/category/mission_index/path)
  will be needed by the selection screen (stage 2).
- **Mission identity comes from the V70 header**: `mission_category` and 1-based
  `mission_index` enter `GameState` through `GameState::load_state`
  (`game.rs:562-564`, `saveload.cpp:772`, `SaveLoad_TranslateSaveFileCategory`
  `saveload.cpp:1609-1664`) — the way C++ restores the descriptor from the header
  on load (`saveload.cpp:196`). The registry only selects the file; `mission_index`
  is not overwritten with zero (`0` would silently enable the generic rules,
  `victory.rs:26`). A mismatch between the header and the descriptor is a warning
  (hash-warning level, `mission.cpp:263`), not a start error.
- **`start_local_game_from_save` does not force `Custom`/`HotSeat`**: the category
  of the loaded save is preserved — `SaveLoad_Load(filepath, mission->GetCategory(), …)`
  (`game_manager.cpp:1930-1936`); the ported M-HS behavior (several humans in a
  *custom* save → hot-seat) remains only for `Custom`. `SaveMeta::save_game_type`
  is written by the reverse category table (`local.rs::file_type_for_mission`), so
  a repeated save of a loaded mission stays a mission save.
- **Headless:** loading goes through `App::load_save_bytes` → `App::adopt_universe`
  (install API C3), `CargoMenu`/`SelectSite` do not open; after the start the game
  is immediately turn-active (`GAME_STATE_11_TURN_ACTIVE` → `GAME_STATE_8_IN_GAME`),
  `build_menu`/`build_site` — `None`.
- **Interaction with save/load (S1):** `App::load_v70_path` and quick load go through
  the same `start_local_game_from_save`, so a loaded campaign now preserves the
  category — autosave and quick save write `save10.cam` into the data directory
  rather than `save10.dta` into the pref directory (`SaveLoad_GetFilePath`,
  `saveload.cpp:72-78`).
- **Gate:** `max_app/tests/mission_start.rs` — for all four file categories
  (Campaign/Scenario/Training/MultiPlayerScenario) a start from the registry gives
  byte-for-byte the same `snapshot_bytes` as a direct `start_local_game_from_save`
  (at start and after 5 ticks; the digest matches), the game is turn-active,
  `mission_win_loss` for Campaign 1 returns `Pending` rather than the generic
  `Generic`. Campaign 1 victory by conditions
  (greenhouses/research centers) is covered by `max_core/tests/p7.rs`.
- **Validation:** `cargo check --workspace` — green; `cargo test -p max_core
  -p max_app --no-default-features` — 1689 tests, 0 failed.

## Stage 2 implementation (2026-11-25, Developer)

The mission presentation layer (M2/M3): the New Game submenu and `GameSetupMenu`. The
UI remains **presentation**: it assembles the selection and hands over a DTO, the start
goes through the stage 1 flow (`App::start_mission_from_registry`), `App.universe` is
not mutated from the UI.

- **New Game submenu** (`menu_new_game_menu_loop`, `menu.cpp:2171-2320`;
  module `max_app::newgame`): seven oracle buttons — Training Missions / Stand
  Alone Missions / Custom Game / Custom Scenarios / Campaign Game / Tips / Cancel
  (`_(182b)`/`_(02c9)`/`_(3d29)`/`_(884f)`/`_(878a)`/`_(3838)`/`_(7eec)`),
  geometry `MENU_BUTTON_DEF`: 200×29 at x=385, step 35, Cancel 100×30 (435,420);
  caption `_(04b5)` "New Game Menu" (236,145); portrait `BGRSCRN*` + `P_*`.
  Oracle hotkeys `Shift+T/S/U/M/A/I/C`. `Custom` opens the previous game setup
  (`menu_custom_game_menu`), `Cancel`/Esc returns to the main menu, and cancelling
  the setup itself returns to the submenu (like the oracle loop).
- **Tips** (`menu_draw_tips`, `menu.cpp:1114-1204`): text `_(e81f)` from
  `max_app/data/tips.txt`, 296 px wrap within the area (19,185) 296×236,
  `GNW_TEXT_FONT_5` (23 lines per page), paging `MNUUAROU`/`MNUDAROU`
  (16,438)/(48,438). Presentation difference: a black panel is filled under the
  text (in C++ the text is blitted over a random `P_*` portrait and is unreadable).
- **GameSetupMenu** (`gamesetupmenu.cpp`; module `max_app::gamesetupmenu`):
  12 mission rows (18, 184+20·i) 294×19 with green separators
  (`gamesetupmenu.hpp:59-71`), description panel (`SUBTITLE` (400,174),
  `BIGSCRNL`/`BIGSCRNR` (342,202)/(482,202), text 266×201, 20 lines),
  page arrows (16,438)/(48,438), briefing arrows (563,438)/(596,438),
  `Cancel` `MNUBTN4U` (200,438), `?` `MNUBTN5U` (312,438), `Start` `MNUBTN6U`
  (361,438). Category headers and help sections — as in `Init/EventHelp`
  (`TRAINING_MENU_SETUP`, `STAND_ALONE_MENU_SETUP`, `CAMPAIGN_MENU`,
  `MULTI_SCENARIO_MENU`). Selection is a 0-based index (`game_file_number - 1`),
  a repeated click on the selected row or `Start`/Enter returns
  `Transition::StartMission { category, index }`; `main.rs`/the QA driver executes
  it through `App::start_mission_from_registry` with `LocalSetup` (the player name
  from settings). The registry is built once from `PATCHES.RES` (mission files are
  data next to `MAX.RES`).
- **Fallback for missing files (owner condition 5):** `MissionRegistry` keeps the
  descriptor with a warning; the list row is drawn in red with a `[missing]`
  marker, the description panel names the missing file, `Start` stays on the
  screen with a status (`SAVE1.TRA is unavailable…`) and **does not** start an
  empty world. When `PATCHES.RES` is absent the screen shows "registry
  unavailable" and also refuses to start.
- **Gates (`max_app/tests/game_setup_menu.rs` tests, 12):** (1) the sources of the
  new UI modules do not contain `universe_mut`/`_mut(`/`set_`; (2) the DTO carries
  only the category and index; (3) all four categories start from the menu and
  give byte-for-byte the same `snapshot_bytes` as a direct
  `start_local_game_from_save` (including Scenario 18 through page paging, at
  start and after 5 ticks); (4) 0/1/3/7 open-close cycles of the menu do not
  change `snapshot_bytes`; (5) a missing file is visible and the start is
  rejected; Custom leads to the game setup, Tips opens a window, Cancel returns to
  the menu.
- **Validation:** `cargo check --workspace` — green; `cargo test -p max_app
  --no-default-features` — 471 lib + all integration tests, 0 failed; `qa_run
  visual-screens.qa` — PASS (451 frames, 20 snapshots), `qa_golden_check` — 20/20,
  0 drift (new goldens `new-game.png`, `mission-select.png`; re-captured
  `options/planet/players` because of the status text "Custom game…", edge-cases —
  because cancelling the setup returns to the submenu). The `menu new_game` script
  is preserved: the driver goes New Game → Custom, so the other scenarios were not
  changed.

## Stage 3a implementation (2026-11-25, Developer)

Campaign progression (M5): `last_campaign`/`game_file_number` — **persistent**
settings state, not a UI flag; the story screens (M6) are not part of this stage.

- **Oracle.** `settings.cpp:101-105` — `game_file_number` and `last_campaign` —
  `SETUP` settings with default value 1 (the same settings file as the port's
  `preferences.ini`). `menu.cpp:518-545` — after a **victory** in the campaign the
  mission manager loads the next mission of the list, `game_file_number` receives
  its 1-based index, `last_campaign` is raised to it (never lowered), then the
  settings are saved; a victory in the last mission (`next_it == end`) writes
  nothing. `menu.cpp:1968-1983` (`GameSetupMenu_Menu`) — `last_campaign` is
  clamped from above by the mission count, the clamp is written to the settings,
  and the list opens at `game_file_number = last_campaign`. `gamesetupmenu.cpp:257-298,
  402-423` — `DrawMissionList`/`FindNextValidFile`: a mission is locked while its
  0-based index `>= last_campaign`; a locked row stays in the list but is inactive
  and without a caption, paging and selection are limited to the number of open
  missions.
- **Where the state lives** (`max_app::preferences`): new fields `Preferences::
  game_file_number`/`last_campaign` (`i32`, default 1), reading/writing
  `preferences.ini`. Loading does not clamp the values — the clamp is a menu rule
  (`campaign::menu_open`), so the file round-trips **byte for byte**
  (unit test `preferences.rs::campaign_progress_roundtrips_the_settings_file_byte_for_byte`
  + an integration repeat of the write). The settings are not part of the
  snapshot/CRC.
- **Module `max_app::campaign`** (M5): `menu_open(last_campaign, mission_count)
  -> CampaignMenuOpen` (`menu.cpp:1968-1983`; clamp only from above, a negative
  value opens nothing), `victory_advance(current_index, count, prefs)
  -> Option<CampaignAdvance>` (`menu.cpp:518-545`, `last_campaign` — high-water
  mark), `App::advance_campaign_after_victory` (called from
  `App::leave_local_game`, i.e. at the point where the C++ wrapper returns to the
  main menu after the victory screens), `App::apply_campaign_clamp` (the clamp
  from the menu), `App::set_campaign_mission_count` and `campaign_mission_count`.
- **Mission start** (`max_app::mission`): `start_mission_from_registry` records the
  0-based position of the mission in the registry (like `MissionManager::GetMissionIndex`)
  and the number of campaign missions, as well as `game_file_number = index + 1`
  (`menu.cpp:2058`, for any category — as in the oracle). Loading a V70 save
  restores the position from the header's 1-based `mission_index`
  (`saveload.cpp:772`); installing a new world (`adopt_universe`) resets it. The
  drivers (`main.rs`, `qa/runner.rs`) save `preferences.ini` after a mission start
  (owner condition 1: `game_file_number` survives a restart).
- **`GameSetupMenu` (Campaign)**: `MissionSelectForm` received
  `campaign_unlocked` (this is `last_campaign`; for the other categories — all
  missions), `open_campaign`, `unlocked_count`, `is_locked`; locked rows are
  visible but without a caption, are not selected by click/arrows, `Start` refuses
  ("Mission N is locked…"), pages are limited to the open missions. Without the
  registry (`PATCHES.RES` unavailable) the list is empty and **does not** clamp the
  saved progression. Opening the campaign only *reports* the clamp
  (`UiContext::campaign_clamp`), the write is performed by the driver through
  `App::apply_campaign_clamp` (rule C3: the UI does not mutate the application);
  after returning from the game the driver synchronizes the `ctx.preferences`
  mirror from `App`. `handle_session_input` and the network driver were not
  changed.
- **Gate** (`max_app/tests/campaign_progress.rs`): Campaign 1 victory (through the
  victory screen → `Enter`/`LeaveSession`, like `main.rs`/`QaRunner`) →
  `last_campaign=2`, `game_file_number=2`, the settings file on disk, a fresh `App`
  (`load_preferences_from_disk`) reads 2 (restart), a repeated save gives the same
  bytes; a defeat and the last mission do not advance the progression; the
  campaign list opens exactly `last_campaign` missions (a locked row is visible, is
  not selected, does not start); end-to-end Campaign 1→2 through the menu gives
  byte-for-byte the same `snapshot_bytes`/digest as a direct
  `start_local_game_from_save` of `SAVE2.CAM` (including 5 ticks); `last_campaign`
  above the list is clamped and written; the progression is not part of the
  snapshot.
- **Validation:** `cargo check --workspace` — green; `cargo test -p max_app
  --no-default-features` — green; `qa_run save-load.qa` and
  `qa_golden_check` — PASS without drift.

## Stage 3b implementation (2026-11-25, Developer)

Campaign story screens (M6): intro/victory/defeat via `menu_draw_mission_story_screen`
(`menu.cpp:766-864`). The stage 3a progression did not change: the story screen only
defers the driver action (entering the game / returning to the menu), while
`App::leave_local_game` is called where it was called before.

- **Oracle and ordering.** `menu.cpp:2065-2071` — the intro is shown after the
  mission selection and before the game start; `menu.cpp:495-512` — victory/defeat
  after the victory/defeat screen and **before** the campaign wrap-up `menu.cpp:514-545`.
  The screen: text `GNW_TEXT_FONT_1`, width 600 px, area (20,20) 600×400,
  color `Fonts_BrightSilverColor`; `ENDOK` 72×19 at (293,458), Enter/Esc
  close the text; then `story.video` is played by `Movie_Play` (the `MAX.RES`
  resource — an ASCIIZ name `*.MVE` next to the archive); `story.music` is set
  before the text window; the background — `menu_briefing_backgrounds`
  (`ENDGAME1`…`ENDGAME9`) or the `story.background` list.
- **Module `max_app::story`** — presentation without `GameState`: `StoryScreen`
  (text + decoded background `BigImage` + video paths + music tag + visible
  diagnostics), `StoryKind::{Intro,Victory,Defeat}`, `StoryPhase::{Text,Video}`,
  `StoryContinuation::{EnterSession,LeaveSession}`.
  `StoryScreen::for_mission(descriptor, kind, seed, max_res, data_dir)` takes
  `StoryBlock` from `MissionDescriptor` (ready in `max_assets`) and returns
  `None` if there is no block (`HasIntroInfo`/`HasVictoryInfo`/`HasDefeatInfo`).
  A video ID is resolved through `ResArchive::file_reference` (`DEMO2FLC` →
  `maxmve2.mve`), file `Media` — relative to the data directory; a music ID goes
  to `MusicDirector`, the file form — diagnostics (in the oracle
  `/// \todo`). The background is chosen deterministically from `seed` (1-based
  `mission_index`); the simulation RNG is not touched (like the victory screen
  background).
- **Drivers** (`main.rs`, `qa/runner.rs`): the mission start is performed
  **before** the intro screen (the world is already loaded, `Screen::MissionStory`
  is the presentation layer before `Screen::InSession`), so a missing story file
  physically cannot block the start; after the screen closes the driver enters the
  game (`StoryFinished`). After `GameOver`, `LeaveSession` first shows
  victory/defeat, then returns to the main menu and calls
  `App::leave_local_game` (progression — as in C++, after the story). The
  descriptor is remembered for the duration of the game; for a mission loaded
  from a save it is looked up by the V70 header (`mission_category` + 1-based
  `mission_index`). During the story screen `local_update` is not called:
  `snapshot_bytes`/CRC do not change. `handle_session_input` was not changed; in
  the network UI sink (`UiSessionSink`) only an empty branch of the new
  `Transition::StoryFinished` was added for the exhaustive `match` — the
  network/session logic did not change.
- **Music** (`max_app::music`): `MusicDirector::play_story(tag, audio)` — a
  presentation override: the scene music is paused, on close `end_story` restores
  the scene track; `disable_music` — a no-op. The story track `WINR_MSC`
  (`SC_C0009`) goes through the same `AudioPlayer` as the rest of the music.
- **Visible fallbacks (owner condition 2).** A missing background/video/music
  goes into `StoryScreen::diagnostics` (a panel at the bottom of the screen with a
  black backing), into `ctx.status`/`eprintln!`/`tracing`, the screen keeps
  showing the text, and the mission has already started. Without `MAX.RES` the
  text is drawn on a black background (not an empty frame). The absence of the
  story block itself is not an error: there is no screen, the mission proceeds as
  before.
- **Presentation differences (documented in the module).** (1) The oracle's text
  box is truncated to 23 lines (`Text_SplitText`); the port pages the text with
  Up/Down/PageUp/PageDown and a page counter — scenario `SC_C0001` fits entirely
  on the first page after trailing empty lines are dropped. (2) The diagnostics
  panel at the bottom — added for the visibility of the fallback. (3) The
  typewriter (`Text_TypeWriter`) **is animated** per the oracle:
  `Text_TypeWriter_CharacterTimeMs = 10` (`menu.cpp:795`), each character is
  drawn by `Text_TextLine` with `Fonts_BrightSilverColor` (fill `0xA2`,
  outline `0xAC`, shadow `0xC7`, `text.cpp:840`); a `dt = 0` frame — a
  deterministic full freeze-frame. Releasing the left mouse button (LMB) that
  started the mission is not teletype input: during typing the oracle has no
  registered buttons yet (`button_end_ok` is created after
  `Text_TypeWriter_TextBoxMultiLineWrapText`, `menu.cpp:816-826`), so
  `get_input()` does not return a release. The `InputEvent::MouseRelease`
  regression ("any input finishes the page") is closed by the tests
  `a_left_button_release_does_not_finish_the_typed_page` and
  `every_frame_draws_only_the_typed_prefix`.
- **Gate** (`max_app/tests/mission_story.rs`, 7 tests): a Campaign 1 start with
  the story screen shown/closed and without it gives byte-for-byte the same
  `snapshot_bytes`/digest (at start and after 5 ticks); an end-to-end run of the
  real driver (`QaRunner`: scenario New Game → Campaign → intro-story → InGame)
  gives the same state as a direct `start_local_game_from_save`; the absence of
  `maxmve2.mve` is visible in the diagnostics, the screen is drawn, the mission
  starts; the real blocks `SC_C0001` (text/`ENDGAME2`/`DEMO2FLC`) and `SC_C0009`
  (text/background/`WINR_MSC`) are decoded; a mission without a block does not
  open the screen; a `dt = 0` frame is deterministic, Enter starts the video, Esc
  finishes the story. Plus 7 unit tests of the module (text wrapping, pagination,
  diagnostics, a frame without assets) and a `MusicDirector` test for
  pausing/restoring the scene track.
- **Validation:** `cargo check --workspace` — green; `cargo test -p max_app
  --no-default-features` — green (483 lib tests + integration tests, 0 failed);
  `qa_run visual-screens.qa` — PASS, `qa_golden_check` — 20/20, 0 drift;
  the new `qa_run story-screens.qa` — PASS, 3 new goldens
  (`story-mission-select.png`, `story-intro.png`, `story-intro-video.png` in
  `qa/golden/story-screens/`), verification 3/3 without drift.


## Note on the stage 3 commits

Stages 3a (progression) and 3b (story screens) were performed in parallel on shared
wiring files (ui.rs/main.rs/qa/runner.rs), so a clean split into two commits was
impossible — they were committed as a single commit 863c61f. Attribution is preserved
by separate test files: progression — campaign_progress.rs, story screens — mission_story.rs.
On a future refactoring of the UI wiring — split them.

## Stage 3c implementation (2026-12-16, Developer) — the GOAL button

The `docs/analysis/campaign-oracle.md` §3–§4 audit: the mission chain (§1) and the
nine mission win/loss rules (§2) were already in place; the left-panel **GOAL**
button was not ported. This stage ports it.

- **Oracle.** `GameManager_MenuInitButtons` (`game_manager.cpp:7794-7800`) shows
  `CHAT_OFF`/"Chat" when the mission description is empty or the game is a network
  game, otherwise `GOAL_OFF`/"Goal" (`_(ea1a)`/`_(cdbf)`).
  `GameManager_MenuClickChatGoalButton` (`game_manager.cpp:3898-3916`): a network
  game opens the chat window; a single-player mission with a description opens the
  modal `"{title}\n\n{description}"` (`MessageManager_DrawMessage(..., MESSAGE_BOX_INFO,
  MESSAGE_BOX_MODAL)` → `DialogMenu::Run`). The goal text is the descriptor's
  `title`/`description` (`DESCR*.CAM` in the original).
- **Application state** (`max_app::mission`): `MissionGoal` (title + description +
  `text()`), `App::mission_goal`, `App::shows_goal_button` (description non-empty and
  not a network game). The mission start records the descriptor goal; a V70 load
  resolves the goal by the header category + 1-based index from the mission registry
  (`MissionManager::GetMission`), built lazily from `PATCHES.RES`. Presentation only —
  the goal and the modal never enter `snapshot_bytes`/CRC.
- **Panel** (`panels`): `Panels` keeps both the `CHAT_OFF/CHAT_ON` and
  `GOAL_OFF/GOAL_ON` pairs; `draw` selects one and draws the `"Chat"`/`"Goal"` label
  with the dynamic caption position (`PanelButton::chat_goal_caption`,
  `PanelButton::caption_position_for`).
- **Goal modal** (`dialogs`, `ui/input_session`): `App::goal_dialog` is a
  `DialogMenu` with the oracle text, left-aligned (`center_align_text = false`); it
  is modal for input (the map, panels, shortcuts and pause are blocked) but does not
  pause the match (`DialogMenu::Run` keeps processing the game in C++). `OK`/`Enter`/
  `Esc` close it. Drawn in the full-screen, 1:1 chrome and HD modal paths.
- **Gates.** `max_core/tests/campaign_goals.rs` pins the win/loss rule of all nine
  campaign missions against the decoded `winloss_conditions`; the campaign unit test
  `winning_every_campaign_mission_unlocks_the_chain_until_the_last` covers the
  1→…→9 chain and the campaign completion; `max_app/tests/campaign_goal.rs` covers
  the GOAL button state, the modal text on the click, the GOAL/CHAT picture swap, the
  goal resolved from a V70 header and the CHAT state for a network game and a custom
  save. QA scenario `qa/scripts/campaign-goal.qa` with the golden frames
  `qa/golden/campaign-goal/` (GOAL panel, goal modal, panel after closing).
