# 11 — Edge cases and stability (TC-11xx)

Boundary situations, errors, resources, performance.

| ID | Title | Steps | Expected | Automation |
|---|---|---|---|---|
| TC-1101 | An empty data directory | a start without MAX.RES | the fallback UI, a warning, no panic | ✅ UNIT |
| TC-1102 | Corrupt MAX.RES/PATCHES.RES | damaged files | a clear error/degradation, no panic | ✅ UNIT res/wrl errors |
| TC-1103 | Broken .qa scripts | syntax/an unknown command | exit 2 with the text | ✅ UNIT qa parser |
| TC-1104 | A very small window | 64×48 | the frame scales/letterboxes, the panels do not crash | ✅ UNIT hud |
| TC-1105 | A very large window | 4K | the upscale, clicks are correct | ✅ UNIT frame_scale |
| TC-1106 | Fast input/click spam | a series of rapid clicks | no panics, the state consistent | ✅ QA `edge-cases.qa`: 50 clicks on empty main-menu areas + 50 on the game map, then `assert screen=InGame`, `assert turn=1`, End Turn works; `tests/qa_driver.rs::edge_cases_script_passes_click_spam_and_unicode` |
| TC-1107 | Alt-Tab/minimize | minimize/restore | the window alive, the render continues | ⏭ not planned (WINDOW): the SDL `FocusLost/FocusGained/Minimized/Restored/Shown/Hidden/Exposed/Occluded` events are classified as neutral (`window_event_is_input_neutral`, a test), no input flows through them; a live alt-tab needs a real window |
| TC-1108 | Leaks/memory growth | a long run (100+ turns) | the memory stable | ✅ SOAK: `scripts/soak-100.qa` (100 turns, the `mem` command at the start/every 20/at the end) + `examples/soak_headless.rs` (120 AI×AI turns, RSS at the start/end/every 10 turns, the 64 MiB growth threshold); the numbers — in `qa/out/*/log.txt`, `qa/out/soak-headless/soak.txt` and §2.9 of the release checklist |
| TC-1109 | A start from the exe directory | run the exe from release\ (the CWD is a foreign directory) | the data is found from the exe directory: `MAX.RES`/`PATCHES.RES`/`COLOR.PAL` are searched in the `current_exe` directory and upward to the nearest `origins/max-original` (plus the former CWD/config); if nothing is found — a precise hint about `--data-dir/--max-res` | ✅ UNIT assets (`exe_dir_resolves_game_data_when_cwd_is_elsewhere`, `exe_ancestors_are_searched_up_to_the_data_root`) |
| TC-1110 | A long game | 50+ AI-vs-AI turns | the game reaches the end without panics | ✅ QA `soak-100.qa`: 100 × `end_turn`, `assert turn=21/41/61/81/101`, `assert screen=InGame`, frames every 20 turns, a V70 save at the 100th; headless `soak_headless --turns 120` |
| TC-1111 | Unicode/non-ASCII input | non-ASCII characters in chat/the preferences name field | correct handling (fallback glyphs) | ✅ QA `edge-cases.qa`: `type "Привет, мир! 汉字 🚀"` in the chat — the non-ASCII part is rejected without panic, the `edge-unicode-chat` frame; UNIT `preferences_tests::player_name_edit_rejects_non_ascii_without_panicking` (the `PREFSPIC` name field, where the oracle keeps it) and `max_render::text::glyph('Ж') == '?'` (the fallback glyph) |
| TC-1112 | Repeated start/exit | start-exit-start | a clean state, no port/file locks | ✅ UNIT `tests/app.rs::app_can_be_created_twice_and_start_exit_twice` (`App::new` twice, the same save file, fresh `turn=1`/`ticks=0`, the same digest); QA `edge-cases.qa`: leaving the game → New Game → Cancel → a full second start to turn 2 |
| TC-1113 | Logs | a run with logs | the key events in the log, no spam | ✅ QA+UNIT: `log.txt` — a line per step with the actual value and the outcome (`RESULT: PASS`), the `# mem start/end` lines, `PROFILE` at `MAX_TICK_PROFILE=1`; the HUD journal — an 8-line ring buffer (`hud::MESSAGE_LOG_CAPACITY`, the `message_log_is_a_ring_buffer` test) |
| TC-1114 | CI stability | a repeated ci.sh | green repeatably (no flakes) | ✅ (two runs) |

Total: 14 TC, ✅ 13, 🟡 0, ⏭ 1 (TC-1107), ❌ 0.

The P4 checks:

```sh
cd game-client
# soak (QA layer 2) + memory/profile in log.txt
MAX_TICK_PROFILE=1 cargo run -q -p max_app --no-default-features --example qa_run -- \
    ../qa/scripts/soak-100.qa ../qa/out/soak-100
# headless AI×AI 120 turns (the frame/turn time, RSS)
cargo run -q -p max_app --no-default-features --example soak_headless -- \
    --turns 120 --out ../qa/out/soak-headless
# click spam/unicode/a repeated start
cargo run -q -p max_app --no-default-features --example qa_run -- \
    ../qa/scripts/edge-cases.qa ../qa/out/edge-cases
```
