# 02 — Game setup (TC-02xx)

The Options / Planet / Players screens (single-player and hot-seat).

| ID | Title | Steps | Expected | Automation |
|---|---|---|---|---|
| TC-0201 | Options — 1:1 layout | open New Game | OPTNFRM, 6 panels 200×190 (6,38/216,38/426,38/6,233/216,233/426,233), 71 options + 51 elements | ✅ golden `options.png` |
| TC-0202 | Options — changing options | change difficulty/timer/credits/resources/the victory condition | the values are stored in the game settings | ✅ UNIT (setup tests); QA sp-full (defaults) |
| TC-0203 | Options — value boundaries | the timer/credits/victory limit at the extreme values | clamping as in C++, no panic | ✅ UNIT |
| TC-0204 | Options — Cancel | Cancel from Options | back to the menu, the settings not applied | ✅ UNIT |
| TC-0205 | Planet — 1:1 layout | go to Planet | PLANETSE, the big picture (26,98), the 3×2 mini-map grid (192,51…), name/description, group arrows | ✅ golden `planet.png` |
| TC-0206 | Planet — click selection | click a mini-map | the chosen planet is highlighted, the world changes | ✅ QA; UNIT |
| TC-0207 | Planet — group arrows | the group arrows 0↔18 | the planet group changes | ✅ UNIT |
| TC-0208 | Planet — Random | Random | a random planet, immediately Done | ✅ UNIT |
| TC-0209 | Players — 1:1 layout | go to Players | CHOSPLYR, 4 slots × Human/Computer/None (x=175/285/394, y=67+92r), the CH_TM* flags; under the Computer button — the `builtin`/`plugin` driver badge (a port addition, `ai-plugin-design.md` §6.3: a right click cycles the driver, the state is visible without `--debug-text`) | ✅ golden `players.png` (re-pinned 2026-12-01, +205 px, triage) |
| TC-0210 | Players — 1 human + AI | RED=Human, GREEN=Computer | Done is allowed, the game starts | ✅ QA sp-full.qa |
| TC-0211 | Players — only 1 player | only RED=Human, the rest None | Done is rejected with a "two participants needed" message (as in C++) | ✅ UNIT |
| TC-0212 | Players — switching Human | Human on another slot | the flag moves from the previous human (single-player) | ✅ UNIT |
| TC-0213 | Players — hot-seat flags | hot-seat: two Humans | the flag does NOT move; Done requires 2 humans | ✅ UNIT; QA hs-2.qa |
| TC-0214 | Players — Cancel/Done | Cancel and Done | as in C++ | ✅ UNIT |
| TC-0215 | Preferences: Name | open `Preferences` and enter a name | the player name is stored (`OptionsMenu`, `PREFSPIC`, `player_name`; the setup `OPTNFRM` screen has no name field), `player_name` goes into `LocalSetup`/the V70 `SaveMeta`; the tests `preferences_tests::player_name_edit_accepts_typing_and_enter`, `preferences_tests::player_name_edit_rejects_non_ascii_without_panicking`, `app.rs::non_ascii_player_name_renders_with_the_fallback_glyph` |
| TC-0216 | The bottom-row `?` button | compare the Players/Options frame with C++ | the `?` sign centered in the 48×40 button: `x = ulx + (48 − (Text_GetWidth+1))/2`, `y = uly + (40 − 16)/2` (`Text_TextLine`/`Button::SetCaption`) | ✅ golden players.png / options.png; UNIT `menu::draw_image_button` |
| TC-0217 | The clan emblems on the flags | Players with a chosen clan | `CLNnLOGO` is drawn with the (41,40) anchor inside the 93×89 flag: the resource's `ulx/uly` are subtracted (`WindowManager_DecodeSimpleImage`) | ✅ golden players.png; UNIT setup |
| TC-0218 | The clan selection screen | click a team flag | CLANSEL, 8 cards 91×86, the logos centered (anchor 41,40), the chosen card — the down state, the name in green | ✅ QA sp-full (the `clan.png` frame); UNIT setup (clan screen) |
| TC-0219 | Options → Credits controls mobilization | Options: "Credits" ≠ 0 → Players Done | after Players the `CargoMenu` opens (`start_gold + Clans::GetCredits`); at 0 — no phase, straight to the landing point (`GameManager_PlayerMissionSetup`) | ✅ QA cargo-full (`assert screen=Mobilize`); UNIT `start_phases::zero_start_gold_skips_mobilization` |
| TC-0220 | The setup Help screens | the `?` button (465,438 48×40) on Options/Planet/Players | the `HELPFRAM` window 301×231 at the window center `(169,124)`, the `OPTIONS_SETUP`/`PLANET_SETUP`/`NEW_GAME_SETUP` section texts (in hot-seat — `HOT_SEAT_SETUP`), `PageUp`/`PageDown`/arrow scrolling, `Done`/`Enter`/`Esc` closes it and restores the screen | ✅ QA `research-help.qa` (`help options/planet/newgame`, `assert help-section`, `help-row`); golden `golden/research-help/help-{options,planet,newgame}.png` |
| TC-0221 | The New Game submenu and mission selection (campaign stage 2) | `New Game` in the main menu | the "New Game Menu" submenu (`menu_new_game_menu_loop`): the 7 buttons Training Missions / Stand Alone Missions / Custom Game / Custom Scenarios / Campaign Game / Tips / Cancel per `menu.cpp:2181-2189` (200×29, x=385, step 35; Cancel 100×30), the `Shift+T/S/U/M/A/I/C` hotkeys; Training/Scenario/Custom Scenarios/Campaign open `GameSetupMenu` — 12 mission rows (18,184+20·i, 294×19), the description panel (`SUBTITLE`/`BIGSCRNL`/`BIGSCRNR`), pages/briefing (`MNUUAROU`/`MNUDAROU`), `Cancel`/`?`/`Start`; `Start` starts the mission through `App::start_mission_from_registry` (the same `snapshot_bytes` as a direct load); `Custom` — the previous game setup; a missing mission file is marked `[missing]`, the description names the file, the start is rejected; `Tips` opens the `_(e81f)` window (23 lines/page) | ✅ QA `visual-screens.qa` (the `new-game`, `new-game-tips`, `mission-select` frames); UNIT `max_app/tests/game_setup_menu.rs` (12) |

Total: 21 TC, ✅ 21, 🟡 0.
