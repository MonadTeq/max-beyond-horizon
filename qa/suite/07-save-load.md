# 07 — Save/load (TC-07xx)

The original V70 format, writing from a live game and the MXLS container.

| ID | Title | Steps | Expected | Automation |
|---|---|---|---|---|
| TC-0701 | V70 reading | load SAVE1.CAM/SAVE2.CAM | a full parse of all sections, the header values match | ✅ UNIT v70_save |
| TC-0702 | The V70 file round-trip | parse → write | byte-for-byte | ✅ UNIT v70_save |
| TC-0703 | V70 writing (GameState→SaveFile) | play a local game → `save_v70` → `SaveFile::parse` | the file is a real V70 with all sections (units, hashes, heat maps, journals, AI) | ✅ UNIT `max_core/tests/save_write.rs`, QA `save-load.qa` |
| TC-0704 | The "load → to_save" byte comparison | SAVE1.CAM/SAVE2.CAM → `GameState` → `to_save` → write | the bytes are identical to the source files | ✅ UNIT `save1/save2_load_to_save_is_byte_identical` |
| TC-0705 | MXLS saving | save in a game | the settings+snapshot container is written | ✅ UNIT local_sp |
| TC-0706 | MXLS loading | load an MXLS | the game is restored (phase/turn/state) | ⏭ not planned: MXLS is the legacy settings+snapshot container; the full local-loop restore goes through V70 (TC-0707/0712), the MXLS parser stays limited |
| TC-0707 | Loading a V70 into a local game | load V70 → play | ticks run, determinism is kept | ✅ UNIT local_sp, QA `save-load.qa` |
| TC-0708 | Corrupt saves | a truncated/garbage file | a clear error, no panic | ✅ UNIT v70_save |
| TC-0709 | Autosave | the end of a round | `save10.<ext>` is created (slot 10, the "(Turn N)" name), it loads | ✅ UNIT `max_app/tests/save_load.rs`, QA `save-load.qa` |
| TC-0710 | The Save/Load window | `S`/`L` in a local game | the window per `saveloadmenu.cpp`: 10 slots with previews, pages, the name, Save/Load/Cancel | ✅ UNIT `max_app/tests/save_load.rs` |
| TC-0711 | Save/Load in the network | `S`/`L` in a network session | the window does not open, the journal explains (packet 16 is not ported) | ✅ UNIT `save_hotkey_opens_and_closes_the_menu_in_a_local_game` |
| TC-0712 | Save→Load→Save | save, load in a fresh App, save again | the key fields (turn/units/gold/teams) are stable | ✅ UNIT `played_game_saves_as_v70_and_loads_in_a_fresh_app` |

Total: 12 TC, ✅ 11, 🟡 0, ⏭ 1 (TC-0706), ❌ 0.

The "our game's save loads in the C++ port" check (a cross-check from the P3 criterion)
requires a built `max-port` (`docker ... max-port-build:latest`) and is not run in
CI; the format is guaranteed by the `max_core::save` parser, which verifies
every written file.
