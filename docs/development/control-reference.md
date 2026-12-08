# Control reference — the canon catalogue of keyboard and mouse input

**Status:** canon (project-wide) · **Snapshot:** 2026-12-06 · **Workspace version:**
0.1.28-alpha · **Owner:** D2 · **Closes:** CG-1.

This file is the single source of truth for the controls of *M.A.X.: Beyond Rust
Horizon*. Wiki pages, QA scenarios and user-facing help link here instead of restating
keys; when a control changes, this file changes in the same commit. If this document and
a wiki page disagree, this document wins and the page is corrected.

The catalogue records the **port as implemented** and, next to it, the oracle behavior.
Nothing here is invented: every row carries at least one `file:line` reference, and a
control that is not implemented is marked `planned` or `oracle` (see the statuses below).

---

## The statuses

| Status | The meaning |
|---|---|
| **implemented** | The port handles the key/click in the cited code. |
| **planned** | The oracle has the control, the port does not (yet); it is accepted as remaining work. No date is promised. |
| **oracle** | The oracle has the control, but the port deliberately does not: debug (`NDEBUG`-only) input, the demo mode, the PCX screen dump. Listed for completeness, out of the port's scope. |

A dagger (**†**) marks a handler that is implemented and covered by tests/QA, but that
the live SDL layer cannot currently deliver (Shift modifiers and shifted characters —
see §4.2). The handler is real; the key is not reachable in a normal window yet.

## Sources and abbreviations

| Abbreviation | Source |
|---|---|
| `WIKI` | [wiki/Hotkeys.md](../../wiki/Hotkeys.md) — the authoritative key table at this snapshot, already cross-checked with the oracle. |
| `ANALYSIS` | [docs/analysis/visual-1to1-status.md](../analysis/visual-1to1-status.md) — implemented/waiting keys and the manual-run evidence. |
| `APP` | `game-client/crates/max_app/src/` — the input handlers of the client. |
| `WIN` | `game-client/crates/max_render/src/sdl_window/` — the window input translation (the last stage before `APP`); cited only for what the live window can deliver. |
| `ORACLE` | `origins/max-cpp-port/src/` — the Klei oracle (read only, never modified). |

In the tables, `file:line` is a repository-relative reference; a comma-separated list
(`:543,626`) means several distinct sites in that file.

---

## 1. Keyboard

### 1.1 The session and the window

The oracle: `GameManager_ProcessKey` (`ORACLE game_manager.cpp:5364-5827`). Every key the
`switch` does not take falls through to the unit-command matcher (§1.2), which works even
with the popup closed.

| Key | The action | Status | Source |
|---|---|---|---|
| `Enter`, `KP Enter` | End Turn on the player's turn (same path as the `ENDTRN` button); in the landing phase — confirm the landing point | implemented | `APP ui/input_session.rs:569-579`, `APP ui/pre_game.rs:149`; `ORACLE game_manager.cpp:5420-5453` |
| `Esc` | Clear the selection/order mode; with nothing to clear — offer the exit to the main menu; `Esc` in that dialog cancels | implemented | `APP ui/input_session.rs:584-597`; `ORACLE game_manager.cpp:5455-5481`; `WIKI:35,212-214` |
| `+`, `=`, `KP +` | Zoom the map in (one level) | implemented | `APP ui/input_mouse.rs:279-285`, `APP ui/input_mouse.rs:304-327`; `ORACLE game_manager.cpp:5489-5494` |
| `-`, `KP -` | Zoom the map out (one level) | implemented | `APP ui/input_mouse.rs:279-285`, `APP ui/input_mouse.rs:304-327`; `ORACLE game_manager.cpp:5496-5500` |
| `?` (`Shift+/`) † | The game-screen help mode (`GAME_SCREEN_SETUP`) | implemented | `APP ui/input_session.rs:553-559`, `APP ui/input_mouse/input_panel.rs:71-77`; `ORACLE game_manager.cpp:5502-5505` |
| `F`, `Shift+F` | Find: centre the selected unit, otherwise select the next own unit | implemented | `APP ui/input_session.rs:529-532`, `APP ui/session_world.rs:681-706`; `ORACLE game_manager.cpp:5507-5511` |
| `G`, `Shift+G` | Toggle the grid (`IGRID0`) | implemented | `APP ui/input_session.rs:525-528`, `APP ui/session_world.rs:664-679`; `ORACLE game_manager.cpp:5513-5518` |
| `Alt+F` | The file menu (Save/Load, `FILES_OF`) | implemented | `APP ui/input_session.rs:598-605`; `ORACLE game_manager.cpp:5524-5529` |
| `Alt+L` | Quick load of the last slot (with a confirmation) | implemented | `APP ui/input_session.rs:612-615`, `APP saveload/confirm.rs:87-88`; `ORACLE game_manager.cpp:5531-5540` |
| `Alt+P` | Pause (`PauseMenu`); a local match's ticks and timer stop | implemented | `APP ui/input_session.rs:80-98`, `APP dialog.rs:139-149`; `ORACLE game_manager.cpp:5542-5544`; `ANALYSIS:3682-3696` |
| `Alt+S` | Quick save into the last slot (with a confirmation) | implemented | `APP ui/input_session.rs:606-611`, `APP saveload/confirm.rs:87-88`; `ORACLE game_manager.cpp:5546-5550` |
| `Alt+X` | Exit to the main menu after the `OKCancelMenu` confirmation | implemented | `APP ui/input_session.rs:616-623`, `APP exit_dialog.rs:116-129`; `ORACLE game_manager.cpp:5567-5572` |
| `F1` | Centre on the last spotted enemy; select it while visible, otherwise `Tagged unit out of range.` | implemented | `APP ui/input_session.rs:580-583`, `APP ui/session_world.rs:720-757`; `ORACLE game_manager.cpp:5574-5590`; `WIKI:49` |
| `Space` | Leave the demo mode | oracle | `ORACLE game_manager.cpp:5483-5487`; `WIKI:36` |
| `[` | Enter `[` into the text field (a debug input) | oracle | `ORACLE game_manager.cpp:5520-5522`; `WIKI:42` |
| `Alt+Z` | Quick build (`!NDEBUG`) | oracle | `ORACLE game_manager.cpp:5552-5565`; `WIKI:47` |
| `Alt+F3` | The Task Debugger (`!NDEBUG`) | oracle | `ORACLE game_manager.cpp:5592-5596`; `WIKI:50` |
| `Alt+T` | The timer mode (`!NDEBUG`) | oracle | `ORACLE game_manager.cpp:5598-5602`; `WIKI:51` |
| `Alt+D` | Blow up the selected unit (`!NDEBUG`) | oracle | `ORACLE game_manager.cpp:5604-5611`; `WIKI:52` |
| `Alt+F2` | End-of-turn delay diagnostics (`!NDEBUG`) | oracle | `ORACLE game_manager.cpp:5613-5626`; `WIKI:53` |
| `Ctrl+F2` | Tactical overlay toggle (`!NDEBUG`) | oracle | `ORACLE game_manager.cpp:5628-5632`; `WIKI:54` |
| `Ctrl+F3` | Tactical overlay: cycle the team (`!NDEBUG`) | oracle | `ORACLE game_manager.cpp:5634-5637`; `WIKI:54` |
| `Ctrl+1` … `Ctrl+7` | Tactical overlay mode 1…7 (`!NDEBUG`) | oracle | `ORACLE game_manager.cpp:5640-5651`; `WIKI:54` |
| `F5` … `F8` | Jump to a saved screen position | planned | `ORACLE game_manager.cpp:5653-5663`; `APP ui/context.rs:9-39`; `WIKI:55,199-203` |
| `Alt+F5` … `Alt+F8` | Save a screen position | planned | `ORACLE game_manager.cpp:5681-5689`; `WIKI:57` |
| `←`, `→`, `↑`, `↓` | Step-by-step map scroll | planned | `ORACLE game_manager.cpp:5665-5679`; `APP ui/input_session.rs:645`; `WIKI:56,203-204` |
| `T` | Open the chat input line (a port extension; in the oracle the Chat panel button opens it) | implemented | `APP ui/input_session.rs:560-568`, `APP ui/input_chat.rs:18-44`; `ORACLE game_manager.cpp:3898`; `WIKI:215-217` |
| `O` | Toggle the selected unit's power (a port extension; the oracle uses `start`/`stop`/`2`/`7`) | implemented | `APP ui/input_session.rs:533-552`; `WIKI:215-217` |
| `P` | Pause, only when the unit-command matcher does not take `P` (no selected unit, or no `place` item) — a port extension of the former pause key | implemented | `APP ui/session_world.rs:641-643`; `WIKI:104,196-197` |
| `B` | `BuildMenu`, only when the unit-command matcher does not take `B` (no selected unit, or no `B…` item) — a port extension | implemented | `APP ui/session_world.rs:612-621`; `WIKI:193-195` |
| `U` | `UpgradeMenu`, only when the unit-command matcher does not take `U` (no selected unit, or no `U…` item) — a port extension | implemented | `APP ui/session_world.rs:622-630`; `WIKI:193-195` |
| `R` | `ResearchMenu`, only when the unit-command matcher does not take `R` (no selected unit, or no `R…` item) — a port extension | implemented | `APP ui/session_world.rs:631-640`; `WIKI:193-195` |
| `Alt+C` | A PCX screen dump | oracle | `ORACLE resource_manager.cpp:543`, `ORACLE input.cpp:226`, `ORACLE screendump.cpp:131`; `WIKI:208` |
| `Alt+Enter`, `Alt+KP Enter` | Toggle fullscreen (window-layer shortcut; not delivered to the UI) | implemented | `WIN input.rs:146-155`, `WIN input.rs:193-198`; `ORACLE input.cpp:306-310` |

### 1.2 The unit commands

`GameManager_ProcessPopupMenuInput` (`ORACLE game_manager.cpp:2607-2700`) is reached from
the `default:` arm of `GameManager_ProcessKey` (`:5808-5809`). It works **with the popup
closed**: the handler builds the item list on the fly (`:2661-2665`), compares the key with
the **position character** or the **first letter of the label** (`:2670-2680`), and calls
the item (`:2688-2692`). These are therefore global order keys, not only keys of an open
menu.

The port: `App::unit_command` (`APP menus_unit.rs:180-203`) + the matcher
`unitmenu::item_index_by_key` (`APP unitmenu/init.rs:419-429`). The gates are the oracle's
`switch` at `:2608-2653` (`APP unitmenu/init.rs:396-411`): an own unit, the active player
turn, not `ORDER_DISABLE`, a ground unit not in `ORDER_STATE_UNIT_READY`; `MOVE`/
`MOVE_TO_UNIT`/`MOVE_TO_ATTACK` only in `EXECUTING_ORDER`, `BUILD` only in
`BUILD_IN_PROGRESS`, `POWER_ON`/`POWER_OFF` only in `EXECUTING_ORDER`, `CLEAR` only in
`IN_PROGRESS`.

The items are sorted by the position character (`'0'` last, `APP unitmenu/init.rs:371-372`),
and the same letter can belong to several items — the first item in display order wins
(`:419-429`). The per-type composition is `APP unitmenu/init.rs:49-360`; the oracle's
composition is `ORACLE units_manager.cpp:543-1352` and `ORACLE unitinfo.cpp:454-582`
(`WIKI:110-111`).

#### 1.2.1 The position keys (digits)

| Key | The items that register the position | Status | Source |
|---|---|---|---|
| `1` | `activate`, `allocate`, `Auto`, `Build`, `buy upg`, `disable`, `place`, `reload`, `repair`, `resrch` | implemented | `APP unitmenu/init.rs:221,232,237,243,254,268,278,301,308,336,351`; `ORACLE game_manager.cpp:2607-2700`; `WIKI:83` |
| `2` | `load`, `start`, `steal`, `Power On` | implemented | `APP unitmenu/init.rs:200,233,284,294,299,311,355`; `ORACLE game_manager.cpp:2607-2700`; `WIKI:84` |
| `3` | `attack`, `x-fer` | implemented | `APP unitmenu/init.rs:146,227,234`; `ORACLE game_manager.cpp:2607-2700`; `WIKI:85` |
| `4` | `Manual` (simultaneous moves only) | implemented | `APP unitmenu/init.rs:131-136`; `ORACLE game_manager.cpp:2607-2700`; `WIKI:86` |
| `5` | `enter`, `upgrade` | implemented | `APP unitmenu/init.rs:151,161`; `ORACLE game_manager.cpp:2607-2700`; `WIKI:87` |
| `6` | `Upg. All` | implemented | `APP unitmenu/init.rs:162-167`; `ORACLE game_manager.cpp:2607-2700`; `WIKI:88` |
| `7` | `stop`, the build `stop`, `Power Off` | implemented | `APP unitmenu/init.rs:156,202,266,289,302,309,319`; `ORACLE game_manager.cpp:2607-2700`; `WIKI:89` |
| `8` | `sentry` (sets `ORDER_SENTRY`, or removes it) | implemented | `APP unitmenu/init.rs:175,178`; `ORACLE game_manager.cpp:2607-2700`; `WIKI:90` |
| `9` | `Done` | implemented | `APP unitmenu/init.rs:184`; `ORACLE game_manager.cpp:2607-2700`; `WIKI:91` |
| `0` | `remove` (a building's self-destruction, a mine, rubble) | implemented | `APP unitmenu/init.rs:187-195,239-252,315-327`; `ORACLE game_manager.cpp:2607-2700`; `WIKI:92` |

#### 1.2.2 The letter keys (the first label letter)

| Key | The items that can match | Status | Source |
|---|---|---|---|
| `A` | `attack`, `activate`, `allocate`, `Auto` | implemented | `APP unitmenu/init.rs:221,227,234,301,351`; `ORACLE game_manager.cpp:2670-2680`; `WIKI:98` |
| `B` | `Build`, `buy upg` | implemented | `APP unitmenu/init.rs:268,278,336`; `ORACLE game_manager.cpp:2670-2680`; `WIKI:99` |
| `D` | `disable`, `Done` | implemented | `APP unitmenu/init.rs:184,232`; `ORACLE game_manager.cpp:2670-2680`; `WIKI:100` |
| `E` | `enter` | implemented | `APP unitmenu/init.rs:151`; `ORACLE game_manager.cpp:2670-2680`; `WIKI:101` |
| `L` | `load` | implemented | `APP unitmenu/init.rs:355`; `ORACLE game_manager.cpp:2670-2680`; `WIKI:102` |
| `M` | `Manual` | implemented | `APP unitmenu/init.rs:131-136`; `ORACLE game_manager.cpp:2670-2680`; `WIKI:103` |
| `P` | `place` | implemented | `APP unitmenu/init.rs:243`; `ORACLE game_manager.cpp:2670-2680`; `WIKI:104` |
| `R` | `remove`, `repair`, `reload`, `resrch` | implemented | `APP unitmenu/init.rs:189-194,237,254,308,321`; `ORACLE game_manager.cpp:2670-2680`; `WIKI:105` |
| `S` | `sentry`, `start`, `steal`, `stop` | implemented | `APP unitmenu/init.rs:156,175,178,202,233,266,284,289,294,299,302,309,311,319`; `ORACLE game_manager.cpp:2670-2680`; `WIKI:106` |
| `U` | `upgrade`, `Upg. All` | implemented | `APP unitmenu/init.rs:161-167`; `ORACLE game_manager.cpp:2670-2680`; `WIKI:107` |
| `X` | `x-fer` | implemented | `APP unitmenu/init.rs:146`; `ORACLE game_manager.cpp:2670-2680`; `WIKI:108` |

The per-type resolution of the collisions (`S` = `stop` with a route before `sentry`;
`R` = `repair`/`reload`/`resrch`/`remove`; `D` = `disable`/`Done`; `A` = the first of
`allocate`/`activate`/`Auto`/`attack`) is recorded in `WIKI:126-136` and follows from the
item order in `APP unitmenu/init.rs:122-360`.

### 1.3 The modal windows and panels

The in-game windows are modal: while one is open, the map and the other panels receive no
orders (`APP ui/input_session.rs:144-300`). The keys below are handled by the window
itself; a key not listed there does nothing or falls through as the row says.

| Window | The keys | Status | Source |
|---|---|---|---|
| `BuildMenu` | `Enter` build/commit, `Esc` cancel, `↑`/`↓` page the list/queue, `Tab` switch to the queue, `1`/`2`/`4` the build rate, `B`/`D` add/remove a queued item (factory), `R` repeat | implemented | `APP buildmenu.rs:543-598`; `ORACLE buildmenu.cpp:286-411`; `WIKI:144` |
| `BuildMenu` — the Help key | `?` (`Shift+/`) opens `CONSTRUCTOR_BUILD_SETUP`; the port has the Help button only | planned | `ORACLE buildmenu.cpp:300-303`; `APP buildmenu.rs:590-598`; `WIKI:144` |
| `ResearchMenu` | `Esc` cancel, `Enter` done, `↑`/`↓`/`Tab` the topic, `←`/`→` and `-`/`_`/`+`/`=` the slider, `PageUp`/`PageDown`, `H`/`?` help | implemented | `APP researchmenu.rs:431-461`; `ORACLE researchmenu.cpp:658-665`; `WIKI:145` |
| `UpgradeMenu` | `Esc` cancel, `Enter` commit, `↑`/`↓`, `PageUp`/`PageDown`, `?` help | implemented | `APP upgrademenu.rs:592-612`; `ORACLE abstractupgrademenu.cpp:529-560`, `ORACLE upgrademenu.cpp:104-128`; `WIKI:146` |
| `AllocMenu` | `Esc`/`Enter` close, `H`/`?` help, `↑`/`↓`/`Tab` the row, `←`/`→` and `-`/`_`/`+`/`=` the bar, `PageUp`/`PageDown` | implemented | `APP allocmenu.rs:524-554`; `ORACLE allocmenu.cpp:708-721`; `WIKI:147` |
| `TransferMenu` | `Enter` confirm, `Esc` cancel, `?`/`/`/`H` help, `←`/`PageUp`/`-`/`_` and `→`/`PageDown`/`+`/`=` the amount | implemented | `APP transfermenu.rs:369-385`; `ORACLE transfermenu.cpp:101-146`; `WIKI:148` |
| `ChatMenu` (the input line) | printable characters, `Backspace`, `Enter` send, `Esc` cancel | implemented | `APP ui/input_chat.rs:22-44`; `ORACLE chatmenu.cpp:145-166`; `WIKI:149` |
| `HelpMenu` | `PageUp`/`PageDown`, `↑`/`↓`, `Esc`/`Enter` close, `K` (game-screen section), `?` close | implemented | `APP helpmenu.rs:505-526`; `ORACLE helpmenu.cpp:182-269`; `WIKI:150` |
| `ReportMenu` | `↑`/`PageUp`, `↓`/`PageDown`, `Esc`/`Enter` close, `?`/`H` help | implemented | `APP reports/input.rs:137-154`; `ORACLE reportmenu.cpp:446-481`; `WIKI:151` |
| `UnitStats` | `Esc`/`Enter` close, `?` help | implemented | `APP unitstats.rs:190-191`; `ORACLE unitstats.cpp:551-580`; `WIKI:152` |
| `SaveLoadMenu` | `PageUp`/`PageDown` page, `↑`/`↓`/`←`/`→` the slot, `Tab` edit the name, `Backspace`, `Enter` save/load, `Esc` cancel | implemented | `APP saveload.rs:546-570`; `ORACLE saveloadmenu.cpp:343-372,531-543`; `WIKI:153` |
| `OptionsMenu` / `Preferences` | `Esc` cancel, `Enter` done, `/` or `?` help, `Tab`/`↓`/`↑` the row, `Space` toggle, `←`/`→` a slider/video cell | implemented | `APP preferences/dialog_input.rs:184-265`; `ORACLE optionsmenu.cpp:501-520,584-597`; `WIKI:154` |
| `RepairShopMenu` | `Esc`/`Enter` done, `H`/`?` help, `↑`/`PageUp` and `↓`/`PageDown` page, `1`…`6` the slot (a port extension; digits `7`…`9` are accepted but out of range) | implemented | `APP repairshopmenu.rs:388-418`, `APP repairshopmenu.rs:76-83`; `ORACLE repairshopmenu.cpp:573-602`; `WIKI:155` |
| `SelfDestructMenu` | `Enter` arm/OK, `Esc` cancel | implemented | `APP selfdestruct.rs:183-193`; `ORACLE units_manager.cpp:253-345`; `WIKI:156` |
| The pause dialog | `Enter`/`Esc` close, `PageUp`/`PageDown` scroll the text | implemented | `APP dialog.rs:139-149`, `APP ui/input_session.rs:92-98`; `WIKI:45` |
| The exit confirmation | `Enter`/`Esc` cancel; `Ok` leaves only by a click | implemented | `APP exit_dialog.rs:116-129`, `APP ui/input_session.rs:100-109`; `ORACLE game_manager.cpp:5478-5481`; `WIKI:35` |
| The quick save/load confirmation | `Enter` confirm, `Esc` cancel | implemented | `APP saveload/confirm.rs:87-88`, `APP ui/input_session.rs:111-119`; `WIKI:44,46` |
| `QuickBuild` (debug) | `Esc` exits; the unit selection is the mouse | oracle | `ORACLE quickbuild.cpp:240-294`; `WIKI:157` |

---

## 2. Mouse

The oracle: `GameManager_ProcessInput` (`ORACLE game_manager.cpp:6404-6964`). The GNW
buttons act on the **release over the pressed** button (`ORACLE button.c:670-760`), and the
zoom slider is the press-time exception (`game_manager.cpp:6651-6672`). The port follows
both (`APP ui/input_session.rs:414-513`).

### 2.1 The map, the selection and the orders

| Input | The action | Status | Source |
|---|---|---|---|
| LMB on an own unit | Select it (no command menu yet) | implemented | `APP ui/map_click.rs:425-469` |
| LMB on the already selected unit | Open its command menu | implemented | `APP ui/map_click.rs:425-432`, `APP ui/input_mouse.rs:403-427` |
| LMB again with the menu open | Close the menu and move the focus one unit down the cell stack (cyclically) | implemented | `APP ui/input_mouse.rs:429-447`; `ANALYSIS:1922-1940` |
| LMB on an enemy | Attack it (packet 08/P3); a visible enemy the attacker cannot hit is inspected instead | implemented | `APP ui/map_click.rs:471-593` |
| LMB on an empty/enterable cell | Move there (ground/sea/air), activate a ready unit, or enter a construction site's exit cell | implemented | `APP ui/map_click.rs:100-148`, `APP ui/session_world.rs:253-265` |
| LMB with the targeting mode on | Fire at the cell / a friendly target in range (`ORDER_FIRE`) | implemented | `APP ui/map_click.rs:107-135,225-271` |
| LMB drag (more than 16 px) | Box selection: the release becomes a `Packet57GroupSelect` and selects the group leader | implemented | `APP hud.rs:385-422`, `APP ui/input_mouse.rs:595-693`; `ORACLE game_manager.cpp:6513-6525` |
| `Shift`+LMB on an own unit | Add/remove the unit from the selected leader's group (limit 10) † | implemented | `APP ui/map_click.rs:158-192`; `ORACLE game_manager.cpp:6303-6334` |
| RMB on the selected unit | Open `UnitStats_Menu` | implemented | `APP ui/session_world.rs:167-180`; `ORACLE game_manager.cpp:6747-6776` |
| RMB on another own unit | Select it (without the command menu) | implemented | `APP ui/session_world.rs:184-193` |
| RMB on a visible enemy | Inspect it (select and show its statistics) | implemented | `APP ui/session_world.rs:195-212` |
| RMB on an empty cell | Clear the selection and the order modes (`CURSOR_HIDDEN`) | implemented | `APP ui/session_world.rs:218-243` |
| LMB on the minimap | Centre the camera on the cell (in `1x` and `2x`) | implemented | `APP ui/input_mouse.rs:86-103`; `ORACLE game_manager.cpp:6681-6703` |
| RMB on the minimap | Give the selected unit a move order to the cell | implemented | `APP ui/session_world.rs:7-110` |
| The wheel | Zoom the map by 3 per notch (and close the command popup) | implemented | `APP ui/input_mouse.rs:243-265`, `APP panels.rs:213`; `ORACLE game_manager.cpp:6404-6414` |
| LMB on a panel button | Run the button on the release (End Turn, Files, Preferences, Help, Reports, Lock, toggles, `2x`, `TNT`, zoom `+`/`−`) | implemented | `APP ui/input_mouse/input_panel.rs:13-152`, `APP ui/input_session.rs:418-436` |
| LMB on the portrait's top strip | Rename the selected own unit (14 px strip) | implemented | `APP ui/input_mouse.rs:70-81`; `ANALYSIS:527-529` |
| LMB on the portrait below the strip | Start/stop the portrait FLC animation | implemented | `APP ui/input_session.rs:438-452`; `ORACLE game_manager.cpp:6637-6642` |
| LMB during the build-site selection | Place the site on a valid cell; an invalid cell cancels | implemented | `APP ui/input_menus/input_build.rs:98-130`; `ORACLE game_manager.cpp:4569` |
| RMB or `Esc` during the build-site selection | Cancel the site and restore the prior orders | implemented | `APP ui/input_menus/input_build.rs:131-147`; `ANALYSIS:2474` |
| The pointer at the screen edge | Scroll the map (with the `Click to Scroll` preference, the LMB pulse starts the scroll) | implemented | `APP scroll.rs:206-230`, `APP input.rs:70-79`; `ANALYSIS:621-627` |

### 2.2 The click and frame mechanics

* **The press only arms.** A map press starts the rectangle (`RenderState = 1`); the action
  runs on the release in the **press cell**, and a drag past 16 px turns it into a box
  selection (`APP ui/map_click.rs:7-31`, `APP ui/input_mouse.rs:580-693`;
  `ORACLE game_manager.cpp:6473-6525`).
* **The frame** (box selection) is a `Packet57GroupSelect` with the `Box` mode; the
  leader becomes the selection (`APP ui/input_mouse.rs:648-693`). It never runs on a
  foreign turn (`:648-651`).
* **Shift is a held modifier, not a click variant**: the `CURSOR_WAY` route plotting and
  the group toggle read `HudState::shift_pressed` (`APP ui/session_world.rs:342-364`,
  `APP hud/state.rs:58-63`). The flag is not fed by the live window yet (§4.2).
* **Panel/modality:** a click on a panel, a popup or a modal window never becomes a box
  selection; a press there drops a stale drag (`APP ui/input_session.rs:64-75`).

---

## 3. Menu hotkeys

The out-of-game menus are `Screen::handle_input` (`APP ui/screen_input.rs:13-185`). The
oracle menus use `Shift`+letter keys; the port's window layer does not deliver the Shift
modifier or shifted characters (§4.2), so the port matches the **plain letter** and is
therefore more permissive than the oracle. The tables list the port's actual key, the
oracle's key, and the action.

### 3.1 The main menu

| Port key | Oracle key | The action | Status | Source |
|---|---|---|---|---|
| `C` | `Shift+N` | `New Game` → the New Game submenu | implemented | `APP ui/screen_input.rs:249-250`; `ORACLE menu.cpp:2535,2621-2631` |
| `J` | `Shift+M` | `Multiplayer Game` → the Multiplayer menu | implemented | `APP ui/screen_input.rs:251`; `ORACLE menu.cpp:2537,2644-2654` |
| `S` | `Shift+S` | `Setup` → `OptionsMenu(SETUPPIC)` | implemented | `APP ui/screen_input.rs:252`; `ORACLE menu.cpp:2538,2633-2638` |
| `I` | `Shift+I` | `Introduction` (the `maxint.mve` movie) | implemented | `APP ui/screen_input.rs:253`; `ORACLE menu.cpp:2539,2662-2671` |
| `R` | `Shift+C` | `Credits` | implemented | `APP ui/screen_input.rs:254`; `ORACLE menu.cpp:2540,2673-2681` |
| `Q` | `Shift+E` | `Exit` | implemented | `APP ui/screen_input.rs:255`; `ORACLE menu.cpp:2541,2656-2660` |
| `↑`/`↓`/`Tab` | — | Move the focus over the six port actions | implemented (extension) | `APP ui/screen_input.rs:240-244` |
| `Enter` | — | Activate the focused action | implemented (extension) | `APP ui/screen_input.rs:245-247` |
| `Esc` | — | Quit the client | implemented (extension) | `APP ui/screen_input.rs:248` |
| — | `Shift+L` | `Load Game` (the save/load window) | planned | `ORACLE menu.cpp:2536,2603-2618`; `APP ui/screen_input.rs:239-258` |

### 3.2 The New Game submenu

| Port key | Oracle key | The action | Status | Source |
|---|---|---|---|---|
| `T` | `Shift+T` | Training missions | implemented | `APP ui/pre_game.rs:370-371`; `ORACLE menu.cpp:2182,2213-2222` |
| `S` | `Shift+S` | Stand-alone scenarios | implemented | `APP ui/pre_game.rs:372`; `ORACLE menu.cpp:2183,2224-2233` |
| `U` | `Shift+U` | Custom game | implemented | `APP ui/pre_game.rs:373`; `ORACLE menu.cpp:2184,2235-2243` |
| `M` | `Shift+M` | Multiplayer scenario | implemented | `APP ui/pre_game.rs:374`; `ORACLE menu.cpp:2185,2245-2253` |
| `A` | `Shift+A` | Campaign | implemented | `APP ui/pre_game.rs:375`; `ORACLE menu.cpp:2186,2255-2263` |
| `I` | `Shift+I` | Toggle the Tips window | implemented | `APP ui/pre_game.rs:376`; `ORACLE menu.cpp:2187,2265-2279` |
| `C`, `Esc` | `Shift+C`, `Esc` | Cancel, back to the main menu | implemented | `APP ui/pre_game.rs:368,377`; `ORACLE menu.cpp:2188,2281-2286` |
| — | `↑` | Redraw the random portrait | planned | `ORACLE menu.cpp:2288-2292`; `APP ui/pre_game.rs:368-381` |

### 3.3 The Multiplayer menu

| Port key | Oracle key | The action | Status | Source |
|---|---|---|---|---|
| `H` | `Shift+H` | Host a network game → the Multiplayer Setup Menu, host mode (`§3.7`) | implemented | `APP ui/pre_game.rs:302-309`; `ORACLE menu.cpp:2373,2447-2457` |
| `J` | `Shift+J` | Join a network game → the Multiplayer Setup Menu, join mode (`§3.7`) | implemented | `APP ui/pre_game.rs:310-337`; `ORACLE menu.cpp:2374,2458-2468` |
| `O` | `Shift+O` | Hot-seat game | implemented | `APP ui/pre_game.rs:280`; `ORACLE menu.cpp:2375,2436-2446` |
| `T` | `Shift+T` | Hot-seat scenarios — the screen is not ported, the key writes a status line | planned | `APP ui/pre_game.rs:283-284`; `ORACLE menu.cpp:2376,2421-2431` |
| `L` | `Shift+L` | Load a hot-seat game — the screen is not ported, the key writes a status line | planned | `APP ui/pre_game.rs:286-288`; `ORACLE menu.cpp:2377,2404-2420` |
| `C`, `Esc` | `Shift+C`, `Esc` | Cancel, back to the main menu | implemented | `APP ui/pre_game.rs:275,289`; `ORACLE menu.cpp:2378,2469-2470` |

### 3.4 The mission list

| Key | The action | Status | Source |
|---|---|---|---|
| `↑`/`↓` | Step the mission selection | implemented | `APP ui/pre_game.rs:519-520`; `ORACLE menu.cpp:2011-2014` |
| `PageUp`/`PageDown` | Page the mission list | implemented | `APP ui/pre_game.rs:521-522`; `ORACLE menu.cpp:2001-2009` |
| `Enter` | Start the selected mission | implemented | `APP ui/pre_game.rs:523`; `ORACLE gamesetupmenu.hpp:76-78` |
| `Esc` | Cancel, back to the New Game submenu | implemented | `APP ui/pre_game.rs:524,542-547`; `ORACLE gamesetupmenu.hpp:76` |
| `?` | `HelpMenu` for the current mission category | implemented | `APP ui/pre_game.rs:525,548-560`; `ORACLE gamesetupmenu.hpp:77` |

### 3.5 The setup screens and the start phases

The setup form (`Options` → `Planet` → `Players`) is button-driven; its keys are the port's
`Esc`/`Enter` and text entry. `↑`/`↓`/`←`/`→`/`PageUp`/`PageDown` are deliberately ignored
there (`APP setup/input.rs:119-128`); the planet is chosen by a click.

| Key | The action | Status | Source |
|---|---|---|---|
| `Esc` | Back one step; while editing a name/value — close the editor | implemented | `APP setup/input.rs:76-85`; `APP ui/pre_game.rs:148,168` |
| `Enter` | Next setup screen / finish the match setup; while editing — close the editor | implemented | `APP setup/input.rs:87-96`; `APP ui/pre_game.rs:149,195-206` |
| printable characters, `Backspace` | Edit the player name or the victory limit | implemented | `APP setup/input.rs:98-117` |
| `↑`/`↓` | Cargo screen: step the row | implemented | `APP mobilize/input.rs:330-337` |
| `PageUp`/`PageDown` | Cargo screen: page the list | implemented | `APP mobilize/input.rs:338-345` |
| `B`, `D`, `U`, `?` | Cargo screen: buy, delete, toggle the mode, help | implemented | `APP mobilize/input.rs:346-359` |
| `Esc` | Cargo screen: cancel; landing screen: cancel the point | implemented | `APP mobilize/input.rs:328`; `APP ui/pre_game.rs:148` |
| `Enter` | Cargo screen: done; landing screen: confirm the point | implemented | `APP mobilize/input.rs:329`; `APP ui/pre_game.rs:149` |
| `←`/`→`/`↑`/`↓` | Landing screen: move the landing cursor | implemented | `APP ui/pre_game.rs:150-153` |

### 3.6 The game list, the create form and the title screens

The Horizon game table (`Screen::JoinList`) is no longer a menu destination:
`Join Network Game` opens the Multiplayer Setup Menu (`§3.7`), whose join mode lists
the hosts. The bindings below are the screen's own (unit/integration tests drive
them); the create form is in the same position.

| Key | The action | Status | Source |
|---|---|---|---|
| `↑`/`↓` | Game list: select a row | implemented | `APP ui/screen_input.rs:431-438` |
| `Enter` | Game list: join the selected game | implemented | `APP ui/screen_input.rs:439` |
| `R` | Game list: refresh | implemented | `APP ui/screen_input.rs:441` |
| `C` | Game list: open the network game creation form | implemented | `APP ui/screen_input.rs:444` |
| `Esc` | Game list: back to the main menu | implemented | `APP ui/screen_input.rs:440` |
| `Enter` | Create form: create the game | implemented | `APP ui/screen_input.rs:595` |
| `Esc` | Create form: back | implemented | `APP ui/screen_input.rs:594` |
| `Tab`/`↓`/`↑` | Create form: next/previous field | implemented | `APP ui/screen_input.rs:596-597` |
| `←`/`→` | Create form: change a numeric field | implemented | `APP ui/screen_input.rs:599-600` |
| printable characters, `Backspace` | Create form: edit the focused field | implemented | `APP ui/screen_input.rs:598,601` |
| `+`/`=` and `-`/`_` | Credits: faster/slower; any other key or a click closes the screen | implemented | `APP ui/pre_game.rs:49-54`; `ORACLE menu.cpp:1641-1651` |
| any key | Introduction: interrupt the movie and return to the main menu | implemented | `APP ui/screen_input.rs:161-176`; `ORACLE movie.cpp:64-72` |

### 3.7 The Multiplayer Setup Menu (`MULTGAME`)

The lobby of `NetworkMenu` (`ORACLE networkmenu.cpp`): the screen is button-driven, the
keys are the oracle's control event codes (`networkmenu.hpp:94-97`) plus text entry in
the two editors. Every button also acts on a click — the coordinates are
`APP networkmenu.rs` (the `networkmenu.hpp` rectangles).

| Port key | Oracle key | The action | Status | Source |
|---|---|---|---|---|
| `Enter` | `GNW_KB_KEY_RETURN` | Host mode: `Start` (control 23, `EventStart`); join mode: `Ready` (control 22, `EventReady`). With an editor open — accept the text first | implemented | `APP ui/network.rs:56-64`; `ORACLE networkmenu.hpp:96-97` |
| `Esc` | `GNW_KB_KEY_ESCAPE` | `Cancel` (control 20): close the editor, otherwise return to the Multiplayer menu | implemented | `APP ui/network.rs:50-53,183-187`; `ORACLE networkmenu.hpp:94` |
| `?` † | `GNW_KB_KEY_SHIFT_DIVIDE` | `Help` (control 21): `MULTI_PLAYER_SETUP` / `MULTI_PLAYER_SETUP_CLIENT` | implemented | `APP ui/network.rs:65,188-206`; `ORACLE networkmenu.hpp:95`, `networkmenu.cpp:578-580` |
| printable characters, `Backspace` | `TextEdit::ProcessKeyPress` | Edit the player name (control 0) or the chat line (control 18); `Enter` accepts, `Esc` drops the chat line | implemented | `APP ui/network.rs:70-110`; `ORACLE networkmenu.cpp:113-152,1245-1296` |
| — | `↑`/`↓` | no binding in the original: the jars and the host rows are clicked | oracle | `ORACLE networkmenu.cpp:65-203` |

### 3.8 The Clan selection menu (`CLANSEL`)

`ClanSelectMenu` (`ORACLE clanselectmenu.cpp`), opened by the clan button of the
Multiplayer Setup Menu (`EventSelectClan` → `menu_clan_select_menu_loop(0)`,
`networkmenu.cpp:388-393`). The eight cards show the emblems with the clan names;
`Done`/`Random` commit the pick, `Cancel` keeps the previous clan. The port keys
mirror the oracle's control event codes (`clanselectmenu.hpp:59-79`), the buttons act
on a click — `APP setup.rs` (`CLAN_SLOTS`/`CLAN_BUTTONS`).

| Port key | Oracle key | The action | Status | Source |
|---|---|---|---|---|
| `Enter` | `GNW_KB_KEY_SHIFT_RETURN` | `Done` (control 11): commit the highlighted clan (`NetworkMenu::SetClans`) | implemented | `APP ui/network.rs` (`commit_clan_select`); `ORACLE clanselectmenu.hpp:79` |
| `Esc` | `GNW_KB_KEY_SHIFT_ESCAPE` | `Cancel` (control 9): discard the pick and return to the lobby | implemented | `APP ui/network.rs` (`close_clan_select`); `ORACLE clanselectmenu.hpp:77` |
| `?` † | `GNW_KB_KEY_SHIFT_DIVIDE` | `Help` (control 10): the `CLAN_SETUP` section | implemented | `APP ui/network.rs` (`open_clan_help`); `ORACLE clanselectmenu.hpp:78`, `clanselectmenu.cpp:100` |
| click | — | a clan card `CLN1…CLN8` (controls 0…7) moves the selection; `Random` (control 8) clears it | implemented | `APP setup.rs` (`clan_control_at`); `ORACLE clanselectmenu.cpp:105-109` |
| — | `↑`/`↓` | no binding in the original: the cards are a clicked radio group | oracle | `ORACLE clanselectmenu.cpp:71-73` |

---

## 4. Notes and divergences

### 4.1 `Esc` and `Enter` — the deliberate order of the port

* `Esc` first clears the selection/order mode, then opens the exit confirmation, and only
  the dialog's `Ok` leaves the match (`APP ui/input_session.rs:584-597`). The oracle opens
  `OKCancelMenu` immediately (`ORACLE game_manager.cpp:5455-5481`). The port keeps the
  old order so the habitual QA scenario does not change (`WIKI:212-214`).
* `Enter` is End Turn again; the chat moved to `T` (the oracle's chat is the Chat panel
  button, `ORACLE game_manager.cpp:3898`). Before the restore, `Enter` opened the chat
  (`WIKI:181-182,215-217`).

### 4.2 `Shift` and shifted characters — the input layer does not deliver them

This structural limitation is behind several daggers:

* `HudState::shift_pressed` is the `CURSOR_WAY`/group-toggle flag, but the code states that
  "the port's input layer does not pass modifiers yet", so the flag is set by QA/tests
  through `App::set_shift_pressed` and defaults to `false` (`APP hud/state.rs:58-63`,
  `APP hud/app.rs:22-31`).
* The window layer maps an SDL keycode to a printable character and an Alt combination to
  `WindowKey::Alt`; it never emits a Shift state and never translates `Shift+/` into `?`
  (`WIN input.rs:90-130`). Consequently `?` and the Shift+click paths are reachable in
  tests/QA, not in a normal live window. The Help **button** opens the same window
  (`APP ui/input_mouse/input_panel.rs:71-77`). Every `?` binding in this catalogue is in
  that position; the `/` alias, where a window accepts it (`APP preferences/dialog_input.rs:187`,
  `APP transfermenu.rs:376`), and the Help buttons remain live.
* The port's menu hotkeys therefore match the plain letter (`APP ui/pre_game.rs:369-379`),
  which is why the oracle's `Shift+T`/`Shift+S`/… are documented next to the port's
  `T`/`S`/… in §3.
* `Shift`+`Done` (the oracle's "resume the deferred attacks", `ORACLE game_manager.cpp:5723-5740`,
  `WIKI:58`) is **planned**: the port's `Done` panel button is not ported either
  (`APP ui/input_mouse/input_panel.rs:135-140`), and the Shift flag is not live. The
  end-of-turn renewal `Access_RenewAttackOrders` exists separately in the simulation
  (`game-client/crates/max_core/src/game/turn_orders.rs:289-334`), but it is not wired to
  `Shift+Done`.

### 4.3 Keys that belong to the unit menu, not to a global shortcut

* `S` is `sentry`/`start`/`steal`/`stop` and `L` is `load`; saving/loading stayed on
  `Alt+S`/`Alt+L` and `Alt+F` (`WIKI:191-192`).
* `P` is the minelayer's `place`; the pause is `Alt+P`, with `P` still pausing only when
  the unit-command matcher does not take it (no selection, or no `place` item)
  (`APP ui/session_world.rs:641-643`; `WIKI:104,196-197`).
* `B`/`U`/`R` first try the oracle popup items and only then the former client screens —
  they cannot shadow an oracle item (`APP ui/session_world.rs:604-646`;
  `WIKI:193-195`).
* `O` and `T` are client conveniences with no oracle key: `O` toggles power (the oracle
  has `start`/`stop` and the positions `2`/`7`), `T` opens the chat (`WIKI:215-217`).
* The letter/position collision resolution is the oracle's: the first item in display order
  whose **position** or **first caption letter** matches wins (`APP unitmenu/init.rs:419-429`;
  `ORACLE game_manager.cpp:2670-2680`), so `S` with a route is `stop` before `sentry`
  (`WIKI:128-133`).

### 4.4 Screen positions and arrow scrolling

`F5`–`F8` and `Alt+F5`–`Alt+F8` are **planned**: the port's `Key` enum knows only `F1`
(`APP ui/context.rs:9-39`), so the saved-screen-position feature cannot be expressed yet
(`WIKI:55,57,199-203`). The arrows are **planned** as a map scroll: in the port they are
list/menu navigation or ignored in the session (`APP ui/input_session.rs:645`); the map
moves by the wheel and the screen edge (`WIKI:56,203-204`).

### 4.5 The debug, demo and screenshot keys

`Space` (demo), `[`, `Alt+Z`, `Alt+F3`, `Alt+T`, `Alt+D`, `Alt+F2`, `Ctrl+F2`,
`Ctrl+F3`, `Ctrl+1..7` and `Alt+C` are `oracle`: the debug mode, the demo mode and the PCX
screen dump are not part of the port (`WIKI:47,50-54,199-208`). `QuickBuild` is listed in
§1.3 for the same reason (`ORACLE quickbuild.cpp:240-294`).

### 4.6 The menu key differences at a glance

* The port's main menu uses `C`/`J`/`S`/`I`/`R`/`Q`; the oracle uses
  `Shift+N`/`Shift+L`/`Shift+M`/`Shift+S`/`Shift+I`/`Shift+C`/`Shift+E` (`APP ui/screen_input.rs:239-258`;
  `ORACLE menu.cpp:2534-2541,2602-2681`). The oracle's `Load Game` (`Shift+L`) has no port
  binding on the main menu; loading is in-session (`Alt+L`/`Alt+F`).
* `Esc` on the port's main menu quits; the oracle's main menu has no `Esc` binding.
* `↑`/`↓`/`Tab`/`Enter` focus navigation is a port extension; the oracle's `↑` redraws the
  portrait instead (`ORACLE menu.cpp:2640-2642`).

### 4.7 Small corrections to the wiki table

These were checked against the code while writing this catalogue; the wiki text is not
wrong about the oracle, but it is incomplete about the live port:

* `WIKI:58` says Shift is tracked for the selection and not checked by `Done`. The first
  half is true only in code (`APP hud/state.rs:58-63`); the live window does not pass the
  modifier (§4.2). The `Done` panel button itself is not ported
  (`APP ui/input_mouse/input_panel.rs:135-140`).
* `WIKI:144` says the `BuildMenu` `?` works "by the button only" — accurate: the key is
  `planned` for the window (`ORACLE buildmenu.cpp:300-303`; `APP buildmenu.rs:590-598`).
* `WIKI:155` lists the repair-shop slots as `1..6`: the port accepts `1`…`9` in the
  handler, but only the six (four in a hangar) visible slots resolve
  (`APP repairshopmenu.rs:76-83,400-410`).

---

## 5. The totals

A **binding** below is one row of the tables above; a row can bind a family of keys
(`Ctrl+1..7`, `F5..F8`, the arrow cluster). The count is therefore "documented bindings",
not distinct physical keys.

| Status | §1.1 session | §1.2 unit commands | §1.3 modals | §3 menus | Total |
|---|---|---|---|---|---|
| implemented | 20 | 21 | 16 | 50 | **107** |
| planned | 3 | 0 | 1 | 4 | **8** |
| oracle | 11 | 0 | 1 | 1 | **13** |
| **Total** | **34** | **21** | **18** | **55** | **128** |

Mouse: **21** controls (§2), all implemented; one of them (`Shift`+LMB, §2.1) is
implemented in code but depends on the non-live Shift flag (§4.2).

The snapshot checks used while writing this file: the full oracle
`GameManager_ProcessKey` switch and `GameManager_ProcessPopupMenuInput`, the port's session
dispatcher (`APP ui/input_session.rs`), the menu screen dispatcher
(`APP ui/screen_input.rs`), each modal window's key handler, and the window input
translation (`WIN input.rs`). The oracle files were read only; none were modified.
