# 01 — Common and menus (TC-01xx)

The main menu, the Multiplayer screen, start/exit, the window, sound.

| ID | Title | Steps | Expected | Automation |
|---|---|---|---|---|
| TC-0101 | Start with data | run `max-brh.exe` (no flags — GUI) from the repository root | a 640×480 window (or scaled), the main menu with MAINPIC and 6 buttons | ✅ WINDOW ui-test-sp.ps1 (shot 01) |
| TC-0102 | Start without data | run from a foreign directory without `--data-dir` | the window opens, the menu in the fallback mode (procedural), a data warning, no panic | ✅ UNIT (assets fallback tests); the search from the exe directory — TC-1109 |
| TC-0103 | Main menu — 1:1 layout | compare the frame with the C++ benchmark (`build/frame-ef-main.png`) | MAINPIC, the title (236,145), the 6 BLANK_UP buttons 200×29 x=385 y=175…350, Exit (435,420) | ✅ golden `main.png` |
| TC-0104 | Mouse menu navigation | hover over buttons, click | highlight (BLANK_DN) on hover, a transition on click | ✅ QA visual-screens.qa; UNIT (menu tests) |
| TC-0105 | Keyboard navigation | arrows/Tab + Enter; hotkeys (the first letter?) | selection and activation as with the mouse | ✅ UNIT: Up/Down/Tab+Enter in the main menu (`ui.rs::main_menu_opens_the_local_setup_and_escape_goes_back`), the `C`/`J`/`Q` hotkeys; the Join/Create/Setup forms — arrows/Tab |
| TC-0106 | The New Game button | click | the transition to the Options screen (single-player) | ✅ QA sp-full.qa |
| TC-0107 | The Multiplayer Game button | click | the Multiplayer Menu screen (Host/Join/Hot Seat/… 1:1) | ✅ QA hs-2.qa; golden |
| TC-0108 | The Load Game / Setup / Introduction / Credits buttons | click | the corresponding screens; Setup — the settings dialog; Introduction/Credits — screens or a status | 🟡 partial: **Setup** — the real `OptionsMenu(SETUPPIC)` dialog (`PREFSPIC` 400×422, sound/video/autosave/network/name, `Done`/`Cancel`/`Help`, `preferences.ini`), see TC-0935; **Introduction** — the real `INTROFLC` MVE video → `maxint.mve` (`max_assets::mve`: 432×320, 4391 frames, 15 FPS, frame 0 on entry, letterbox 640×474; the `INTROSUB` audio/subtitles — a limitation), Esc/click/end — to the menu; **Credits** — a line-by-line port of `menu_credits_menu_loop` (the `CREDITS` background 640×480, 171 lines from `menu.cpp` + `language.json`, 10 ms/pixel scrolling, a 20-px line step, the `-`/`+` speed, Esc/any key — to the menu, auto-close at the end of the scroll); `Load Game` — still the "screen is not ported yet" status (game loading is available in-game: `L`, V70) | ✅ QA visual-screens.qa (`menu intro`/`menu credits`, golden `intro.png`/`intro-logo.png`/`credits.png`) and `preferences.qa` (`menu setup`, golden `preferences/setup-dialog.png`); UNIT `credits` (7), `intro` (3), `mve` (3), `preferences` (10), `tests/preferences.rs` (6) |
| TC-0109 | Exit | click/hotkey | a clean exit, code 0 | ✅ UNIT; WINDOW |
| TC-0110 | Esc at the top level | Esc in the main menu | exit (like Exit) or no-op — per C++ | ✅ UNIT: `Key::Escape` in the main menu → `Transition::Quit` (`ui.rs:1122`); `ui.rs::main_menu_opens_the_local_setup_and_escape_goes_back` |
| TC-0111 | Menu click sound | enable sound, click buttons | `kbuy0.spw` plays (WASAPI) | ✅ WINDOW (a start with backend=rodio); listening — manual, outside CI |
| TC-0112 | The cursor in the menu | move the mouse over the menu | the HANDPTR cursor (the original one, not the system one) | ✅ UNIT (cursor context); WINDOW visually |
| TC-0113 | Window scaling (F) | `--scale 2`, `--scale 3`, window resize | the 640×480 frame is upscaled nearest-neighbour; clicks are converted back | ✅ UNIT (frame_scale tests) |
| TC-0114 | Auto-scale to the desktop | a start without --scale on a large screen | the window scales to the screen, black margins (letterbox) | ⏭ not planned (WINDOW): `--scale 0`/none passes `None` to `SdlWindow::new_scaled`, the scale is picked by the desktop; the check needs a real display — outside headless CI |

Total: 14 TC, ✅ 12, 🟡 1 (TC-0108 — Introduction/Credits/Setup are ported, Load Game is not), ⏭ 1 (TC-0114).
