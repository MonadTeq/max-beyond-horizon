# Save/load in single-player — assessment

Version 0.1 (Analyst) · 2026-11-25.

## Summary

Save/load in single-player is **already almost fully ported** (phase P3). The premise
"V70 writing / UI / autosave are missing" **does not match the code** — everything is
implemented and covered by tests. There is only one real gap: **campaign progression**
(`last_campaign`/`game_file_number`) — that is `campaign-missions.md` M5, not the save/load
core.

## Ported (byte-exact)

| Component | Rust | Oracle |
|---|---|---|
| V70 read | `save.rs:623` `SaveFile::parse` | `saveload.cpp:748` |
| V70 write | `save.rs:628/2096`, `save_write.rs:367/835` | `saveload.cpp:371` |
| `GameState→SaveFile` | `save_write.rs:367` `build_save_file` | `saveload.cpp:371-746` |
| `GameUniverse::from_save` | `universe.rs:2370`, `game.rs:518` | `saveload.cpp:1666` |
| Loading into a game | `local.rs:1840`, `lib.rs:3847` | `game_manager.cpp:3312` |
| Extensions/paths (8 categories) | `saveload.rs:212/226/231` | `saveload.cpp:1695` |
| UI Save/Load | `saveload.rs` (`SaveLoadMenu`, `draw`) | `saveloadmenu.cpp:310` |
| Autosave (slot 10) | `saveload.rs:987`, `local.rs:1217` | `game_manager.cpp:2507` |

**Important:** Klei writes V71, Rust deliberately writes **V70** (Interplay) — the byte-exact
round-trip test `save1_load_to_save_is_byte_identical`.

## Parity delta (S1, minor, ~1 day)

- S1.1 A fresh RNG seed on save (owner decision: a deterministic seed is better for QA).
- S1.2 A backup before overwriting (`.bak`, at minimum for autosave).
- S1.3 Quick save/load to the last slot (`GameManager_SaveLoadGame`).
- S1.4 A split of the save directory (`FilePathGamePref` vs `FilePathGameData`).

## S1 implementation (2026-11-25, Developer)

Every item was verified against the oracle; the deviations accepted by the owner are
marked explicitly.

### S1.1 RNG seed — a fresh seed on write

- **Oracle:** `saveloadmenu.cpp:611-619` — on write C++ takes
  `rng_seed = time(nullptr)` (over the network — `Remote_RngSeed`) and adds the Σ of the
  bytes of the slot **file name**; the value is written into the V70 header
  (`saveload.cpp:495`). On load it seeds `Randomizer` (`saveload.cpp:776`), i.e. the seed is
  simulation state, not cosmetics.
- **Port:** `saveload.rs::save_seed` — the same formula, but instead of `time()` the base is
  the low word of the live `Randomizer` state (`rng().state()[0]`). **Owner decision:** a
  deterministic seed is preferable for QA; the divergence from C++ is recorded here and in
  the doc comment. Consequences: two saves of the same state into the same slot give the
  same seed, another state/slot gives another one (like the "fresh" seed of the original).
- **Byte-for-byte:** the header is read/written losslessly (`SaveFile::parse` /
  `to_bytes`, the round-trip `save1_load_to_save_is_byte_identical`); the test
  `save_seed_is_byte_exact_and_reseeds_the_generator` checks the exact value in the file, a
  repeated write and the reseeding of the generator.
- **Snapshot/CRC:** `SaveMeta::rng_seed` itself is not part of `snapshot_bytes`
  (`state-model.md` §3.12 — as in the original, where the seed lives only in the header),
  but after loading it determines the state of `Randomizer`, and that is part of
  `snapshot_bytes`/`state_digest`. The test checks that changing the seed in the header
  changes the state CRC.

### S1.2 `.bak` on overwrite

- **Oracle:** `SaveLoadMenu_CreateBackup` (`saveloadmenu.cpp:734`) is called only when
  `backup = true`, and only autosave passes this flag (`game_manager.cpp:2507`); the menu
  and quick save write without a backup.
- **Port:** `SaveLoadMenu::create_backup` — a single `.bak` next to the slot
  (`save10.dta` → `save10.bak`), only for autosave. **Owner decision:** without the rotation
  `.bak` → `.ba1` … `.ba5` that exists in the Klei Oracle; the content of `.bak` is the
  previous slot. A backup error is logged and does not fail the write (like `SDL_Log` in
  C++).
- Tests: `overwritten_autosave_keeps_the_previous_slot_as_bak` (overwrite → `.bak` = the
  previous slot, no `.ba1`/`.bak.1`), `regular_save_does_not_create_a_backup`.

### S1.3 Quick save/load to the last slot

- **Oracle:** `GameManager_SaveLoadGame` (`game_manager.cpp:4032`), hotkeys `Alt+S`/`Alt+L`
  (`game_manager.cpp:5546-5550`). The slot is `SaveLoadMenu_SaveSlot`: 10 at the start of a
  game (`game_manager.cpp:3053`), updated by a successful write in the window
  (`saveloadmenu.cpp:440`) and by loading a non-campaign (`game_manager.cpp:3359-3361`).
  When a file exists — an `OKCancelMenu` with the caption
  «OK to save/load file?\n<file>\n"<name>"» (quoted UI caption); `OK` writes
  the slot with the name from the file, `Cancel` does nothing; when there is no file, the
  full window opens.
- **Port:** `App::last_save_slot`/`set_last_save_slot`,
  `App::quick_save`/`quick_load`, `SaveConfirm` (the `OKCancelMenu` layout:
  `HELPFRAM`, the caption (20,14,265,175), `Cancel` (85,193), `OK` (155,193);
  `Enter`/`Esc`/clicks). `Alt+S`/`Alt+L` in `ui::handle_session_input`.
- **Format equivalence:** a quick save goes through the same
  `App::save_game_to_slot` → `save_v70_to`, so the bytes match the window
  (the test `quick_save_writes_the_last_slot_in_the_window_format`).

### S1.4 Split of the `FilePathGamePref` / `FilePathGameData` directory

- **Oracle:** `SaveLoad_GetFilePath` (`saveload.cpp:72-78`) —
  `Custom`/`HotSeat`/`Multi` → `FilePathGamePref`, the remaining categories
  (campaign, training, demo, scenario, multi-scenario) → `FilePathGameData`.
- **Port:** `MissionCategory::uses_pref_dir`, `App::save_root`; writing and loading a slot
  use the same root; the player-data root `AppConfig::user_dir` (`--user-dir`/`--save-dir`)
  holds both — `<user_dir>/saves` is `FilePathGamePref` (where `preferences.ini` lives too),
  `<user_dir>/missions` is `FilePathGameData`. An explicit `AppConfig::save_dir`/
  `save_data_dir` still names a directory directly (the QA/test path).
- **Simplification:** without a user root (a library/test configuration) the port has no
  SDL preference directory, so both roots coincide (the game data directory). The
  observable behavior matches the original with explicitly set paths; the test
  `save_directory_follows_the_mission_category` checks custom→pref, campaign→data for
  writing and loading, and `tests/user_dir.rs` checks that a real save/load round trip
  stays inside the player-data root.
- Note: the Klei Oracle in `SaveLoadMenu_Save` (`saveloadmenu.cpp:599`) always writes to the
  pref directory; the port, at the owner's request (S1.4), applies the split to writing as
  well — otherwise a campaign would not be read from the data directory.

### S1 validation

- `cargo check --workspace`, `cargo test -p max_core -p max_app --no-default-features` —
  green;
- `qa_run save-load.qa` — PASS (quick save/load steps added), `qa_golden_check` on
  `golden/save-load` — 0 drift.

## The Save/Load window — 1:1 (2026-11-30)

**Diagnosis.** The screen diverged from `saveloadmenu.cpp`: the buttons `Quit` (`MNUBTN3U`,
243) and `?` (`MNUBTN5U`, 465) were missing, the title was "Save Game"/"Load Game" instead of
`_(5426)` "Save/Load Menu" / `_(63e7)` "Load Menu", and the slots drew their own
"Turn/planet/units/teams" block and a separate `Name:` field at (16,8), which are not
present in the original.

**What was done (oracle 1:1).**

| Element | Oracle | Port |
|---|---|---|
| title | `Text_TextBox(…, 229, 5, 181, 21, COLOR_GREEN, true)` — `FONT5`, **without** vertical centering (`text.cpp:700-743`) | `TITLE`, `draw_slot_title` |
| slot | `FILE1_UP`…`FILE10UP` 200×70, `402*(i/5)+16`, `76*(i%5)+44` | `slot_rect`, `SaveLoadAssets::slots` |
| slot number | `Text_TextBox(…, 0, 0, 40, 70, true, true, FontColor(165,177,199))`, down `(5,58,199)` | `SLOT_NUMBER_BOX`, `draw_slot_number` |
| file name | `FNAME_UP/DN` (40,16) 100×18, `FONT5`, `COLOR_GREEN` | `SLOT_NAME_PLATE`, `draw_plate_text` |
| save type | `FTYPE_UP/DN` (145,16) 48×18, `FONT2`; `SaveLoadMenu_SaveTypeTitles` | `SLOT_TYPE_PLATE`, `save_type_title` |
| description | `TextEdit(…, 45, 39, 143, 17, 0x01, FONT5)` → a line at (45,42) | `SLOT_NAME_EDIT`, `editing` |
| buttons | y=438: `Save` 132, `Quit` 243 (save), `Return`/`Cancel` 354, `?` 465, `Load` 514 | `SAVE/QUIT/CANCEL/HELP/LOAD_BUTTON` |

`Quit` (`r_value = 1024`, `saveloadmenu.cpp:525-529`) sets `GAME_STATE_3_MAIN_MENU` and leaves
the loop → in the port `SaveLoadAction::QuitToMainMenu` → `Transition::LeaveSession` (the main
menu). `?` opens `SAVELOAD_SETUP` in write mode and `LOAD_SETUP` in load mode
(`saveloadmenu.cpp:450-457`) — `HelpSection::SaveLoad`/`LoadMenu` were added. The edit-field
button enters editing on a click on the slot (`SaveLoadMenu_EventLoadSlotClick`, `:279-299`),
not immediately when the window opens. Only the decorative `FILESFLC` is not ported (window
256,104).

**Validation.** `cargo nextest run -p max_app --no-default-features` — PASS;
`qa_run save-load.qa`/`panels.qa` — PASS; `qa_golden_check` for `panels`, `save-load` and
`visual-screens` — 0 px after repinning the frames affected by the panel captions and the new
window (`save-menu-quit.png` added).

## Campaign progression (S2 = campaign-missions.md M5)

- `last_campaign`/`game_file_number` (settings) + the "victory → next mission" link.
- Deferred to `campaign-missions.md` (M1 registry + M5 progression).

## Recommendation

If the goal is "a working save/load in SP" — it is **already closed** (S0 verification +
optional S1 are needed). If the goal is "a victory opens the next mission" — that is
`campaign-missions.md` (M1+M5).
