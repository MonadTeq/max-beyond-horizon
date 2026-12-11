# Port 4 screens — oracle cross-check (Load Hot Seat Game, Quick build, Chat window, Desync popup)

Owner task: four screens that the `game-assets/ui/screens` inventory still marks
`NOT PORTED`, cross-checked screen by screen. Each section records (1) the oracle
with `file:line` references, (2) what the Rust port already has, and (3) what to
port.

> Status (2026-12-11): all four screens are ported. The implementation notes and
> the captured frames live in `game-assets/ui/screens/README.md`; the
> `qa/scripts/screens-inventory.qa` scenario captures the four frames.

Sources:

* the Klei oracle (`origins/max-cpp-port/src/`);
* the Rust port (`game-client/crates/max_app/src/`, `max_net/`, `max_core/`,
  `max_types/`);
* the screen inventory `game-assets/ui/screens/README.md` (the `SCR.*` ids) and
  the earlier cross-check `docs/analysis/network-screens-oracle.md`.

| SCR | Screen | Oracle | Port status | What to port |
|---|---|---|---|---|
| `SCR.0000.003.005` | Load Hot Seat Game (SaveLoadMenu) | `menu.cpp:2407`, `saveloadmenu.cpp`, `saveload.cpp:1695-1739` | window fully ported (`saveload.rs`); the `Load Hot Seat Game` button prints a status line | wire the button → `SaveLoadMenu` in hot-seat load mode → start the loaded match |
| `SCR.0000.102.004` | Quick build | `quickbuild.cpp`, `game_manager.cpp:5459-5464,5552-5564`, `units_manager.cpp:2382` | nothing ported (`render/units.rs:105-106`) | the whole debug-only `QuickBuild` panel + preview + deploy |
| `SCR.0000.102.013` | Chat window | `chatmenu.cpp`, `game_manager.cpp:3898-3916`, `remote.cpp:2656-2708` | HUD `ChatInput` line only, broadcast packet 18 | the `CHATWNDO` window + team-target buttons + unicast targets |
| `SCR.0000.102.015` | Desync popup | `desyncmenu.cpp`, `menu.cpp:2505-2511`, `game_manager.cpp:2384-2393` | headless CRC-45 audit only (`net/desync.rs`) | the Restart/Quit popup + packet-51 restart flow |

---

## 1. LOAD HOT SEAT GAME (SCR.0000.003.005)

The main-menu entry that opens the save/load menu over the hot-seat save slots
(`save*.hot`) and starts the loaded match. It is a `Screen`, not a popup.

### 1.1 Oracle

**Entry.** The `Multiplayer Menu` (`menu_multiplayer_menu_loop`, `menu.cpp:2361`)
lists `Load Hot Seat Game` (`_(847e)`) as the fifth button, hotkey `Shift+L`
(`menu.cpp:2377`). The handler (`menu.cpp:2404-2419`) is:

```cpp
case GNW_KB_KEY_SHIFT_L: {
    menu_delete_menu_buttons();
    auto save_slot = SaveLoadMenu_MenuLoop(MISSION_CATEGORY_HOT_SEAT, false); // menu.cpp:2407
    if (save_slot) {
        ResourceManager_GetSettings()->SetNumericValue("game_file_number", save_slot); // :2410
        GameManager_GameLoop(GAME_STATE_10_LOAD_GAME);                                  // :2411
        key = 9000;
    }
    ...
}
```

**The list window.** `SaveLoadMenu_MenuLoop(mission_category, is_saving_allowed)`
(`saveloadmenu.cpp:310-591`) opens the `LOADPIC` window. In load-only mode
(`is_saving_allowed = false`) the title is `_(63e7)` = "Load Menu"
(`saveloadmenu.cpp:174`). `SaveLoadMenu_Init` (`saveloadmenu.cpp:154-277`) fills the
10 slots of the current page (`SaveLoadMenu_SaveSlotsPerPage`), each a 200×70
`FILE*_UP` plate at `x = 402*(i/5)+16`, `y = 76*(i%5)+44` (`:228-229`) with the
slot number centered in a 40×70 box, the file-name plate `FNAME_*` and the save-type
plate `FTYPE_*` (`SaveSlot::DrawSaveSlot`, `:714-732`). Slot buttons are registered
with `r_value` 1001..1010 (up) / 1011..1020 (down) (`:235-237`); page up/down are
the `MNUUAROU`/`MNUDAROU` arrows at (33,438)/(63,438) and shift the first slot by 10
(`:371-406`). The bottom row (`:248-267`) is, in load mode: page up (329), page
down (337), `Return`/`Cancel` (`MNUBTN4U`, 354, `1000`), `?` (`MNUBTN5U`, 465,
`1021` → `LOAD_SETUP` help) and `Load` (`MNUBTN6U`, 514, `1023`).

**The `.hot` file mapping.** `SaveLoad_GetSaveFileCategory(MISSION_CATEGORY_HOT_SEAT)`
returns `MISSION_CATEGORY_HOT_SEAT` (identity, `saveload.cpp:1757-1759`).
`SaveLoad_GetSaveFileName` maps the category to the `hot` extension
(`saveload.cpp:1711-1713`, the file name is `save<slot>.hot`, formatted at
`saveload.cpp:1738`). `SaveLoad_GetFilePath` (`saveload.cpp:69-92`) puts the file in
the **preferences** directory (`ResourceManager_FilePathGamePref`) for hot-seat,
trying the lowercase name first, then the uppercase fallback.

**Loading a slot.** `Load` (`1023`, `saveloadmenu.cpp:459-523`) reads the file info
(`SaveLoad_GetSaveFileInfo`) and, for a V70 file (`:475-497`), calls
`ResourceManager_GetMissionManager()->LoadMission(MISSION_CATEGORY_HOT_SEAT,
"MISSION_CATEGORY_HOT_SEAT")` (`:481-492`, the hash is the literal
`"MISSION_CATEGORY_HOT_SEAT"`), then `mission->SetMission(save_file_info.file_path)`
(`:493-494`) and returns the 1-based `save_slot`. Back in `menu.cpp`, a non-zero
slot is stored in `game_file_number` and `GameManager_GameLoop(GAME_STATE_10_LOAD_GAME)`
runs (`menu.cpp:2409-2411`).

**The actual load.** `GameManager_GameLoop` (`game_manager.cpp:612`) calls
`GameManager_GameSetup(GAME_STATE_10_LOAD_GAME)` (`:647`, `:1854`); its non-setup
branch reads `mission->GetMission()` (the path set above) and runs
`SaveLoad_Load(filepath, HOT_SEAT, …)` (`game_manager.cpp:1929-1936`), which
dispatches to `SaveLoad_LoadFormatV70`.

### 1.2 What the port has

* **The window is fully ported 1:1.** `crate::saveload::SaveLoadMenu`
  (`saveload.rs`, `saveload/draw.rs`, `saveload/confirm.rs`, …) implements the
  `LOADPIC` background, the ten-slot grid, the name/type plates, pages,
  `Save`/`Load`/`Return`/`Quit`/`?`, and the editable description, with the geometry
  constants transcribed from `saveloadmenu.cpp` (`saveload.rs:95-137`). It already
  knows the hot-seat extension: `SaveLoadMenu::extension(MissionCategory::HotSeat)`
  returns `"hot"` (`saveload.rs:275-282`, used by `qa/saves/manifest.rs` too).
* **The button and hotkey exist.** `MultiplayerAction::LoadHotSeat`
  (`menu.rs:244-245`, `menu.rs:292-297`) is drawn 1:1 on the `Multiplayer Menu`,
  and `l/L` maps to it (`ui/pre_game.rs:245-247`). The handler, however, only
  writes a status line: `ctx.status = "Load Hot Seat Game: screen is not ported
  yet"` (`ui/pre_game.rs:302-304`).
* **The `.hot` load path already exists for local games.** `start_local_game_from_save`
  (`local/save.rs`, `local/game.rs`) loads a V70 file, applies the hot-seat team-type
  normalization (the `saveload.cpp:977-984` branch: team types from the setup, `NONE`
  teams cleared, `Ai_Init`), and starts a hot-seat turn machine
  (`local/turn.rs:74-92`). `MissionCategory::from_file_type` maps the V70 header
  `GAME_TYPE_HOT_SEAT = 0x3` back to `MissionCategory::HotSeat`
  (`local/save.rs:323-337`, mirroring `saveload.cpp:1609-1664`).

### 1.3 What to port

Only the **entry wiring** is missing — the screen and the loader are already done:

1. `MultiplayerAction::LoadHotSeat` → open `Screen::SaveLoad` in `SaveLoadMode::Load`
   with `MissionCategory::HotSeat` (the same `open_save_menu`/`SaveLoadMenu` the
   other categories use), instead of the status line.
2. On a successful slot selection (`SaveLoadAction::Load { slot }`), run the existing
   `start_local_game_from_save` path for the chosen `.hot` slot (equivalently:
   `game_file_number = slot` + `GameManager_GameLoop(GAME_STATE_10_LOAD_GAME)`), so
   the loaded hot-seat match starts with the header team types.

---

## 2. QUICK BUILD (SCR.0000.102.004)

The in-session quick-build panel: a `QWKBUILD` window listing buildable unit
portraits, from which a unit is picked and placed on the map directly, with a
preview that follows the cursor. It is a `POPUP` over the running session.

### 2.1 Oracle

**The panel** is `QuickBuild_Menu()` (`quickbuild.cpp:151-337`). It opens a 416×345
window at `main_map + (20,20)` over `WINDOW_POPUP_BUTTONS` (`:152-176`) with the
`QWKBUILD` background. Six 128×128 portrait slots sit at (8,7), (145,7), (280,7),
(8,167), (145,167), (280,167) (`quickbuild.cpp:63-69`); below them are the page
down/up arrows `QWKDN`/`QWKUP` and two cancel buttons `QWKCN` at y=316
(`:70-73`). `QuickBuild_DrawTeamIndicator` prints the selected team digit `0..5` at
(260,330) (`:80-118`); the team cycles with a click on the team control
(`:317-321`), where `0` = the active player team and `1..5` = a specific team
(RED/GREEN/BLUE/GRAY/ALIEN, `:300-302`).

**Unit list.** `QuickBuild_IsUnitValid` (`:339-351`) filters every resource id in
`UNIT_START..UNIT_END`, excluding `MISSILE_UNIT | EXPLODING` flags and the
slabs/cones/tape (`LRGSLAB`/`SMLSLAB`/`LRGCONES`/`SMLCONES`/`LRGTAPE`/`SMLTAPE`).
`QuickBuild_MenuDrawPortraits` (`:120-149`) draws up to 6 portraits per page (FLIC +
singular name) and disables the empty slots; pages shift by 6.

**Selection → preview.** Picking a slot (`1003..1008`, `:280-315`) stores
`QuickBuild_UnitId`, sets `QuickBuild_MenuActive = true`, spawns the preview
`QuickBuild_PreviewUnit = UnitsManager_SpawnUnit(unit_type, spawn_team, 0, 0, …)`
(`:304`), sets `ORDER_IDLE` so the AI ignores it (`:309`), and positions it under
the mouse (`:311`). While active, the mouse-move handler
(`game_manager.cpp:6578-6582`) keeps the preview on the cursor via
`UnitsManager_MoveUnit` and fixes the amphibious image base.

**Placement / target.** The click dispatch (`game_manager.cpp:6738-6739`) calls
`QuickBuild_ProcessClick` (`quickbuild.cpp:565-595`): a **right-click** issues a
build order to an existing target unit (`QuickBuild_GetTargetUnit`, `:514-563`,
`UnitsManager_SetNewOrder(…, ORDER_BUILD, …)`); a **left-click** validates the cell
(`QuickBuild_IsPlacementValid`, `:353-481` — accessibility, enemy mines, landed-air
landing-pad rule) and deploys via `GameManager_DeployUnit(deploy_team, unit_id,
x, y)`, preceded in a network game by `Remote_SendNetPacket_14(…)` (`:586-590`).

**Spawn context.** `UnitsManager_SpawnUnit` keeps `storage` untouched while
`QuickBuild_MenuActive` so the preview is not zeroed like a normal idle unit
(`units_manager.cpp:2382`). `QuickBuild_MenuActive`/`QuickBuild_PreviewUnit` are
shared globals (`quickbuild.hpp:105-106`).

**Reachability and gating.** The panel is opened from the in-game key handler with
`Alt+Z` (`game_manager.cpp:5552-5564`) and reopened with `Esc` while the preview is
active (`game_manager.cpp:5459-5465`); **both are inside `#if !defined(NDEBUG)`** —
quick build is a debug/cheat feature of the Klei port, absent from release builds.
The `quick_build` setting (`settings.cpp:40`, `"DEBUG"`) additionally makes
`BuildMenu_GetTurnsToBuild` return 1 (`buildmenu.cpp:691-692`).

> Note on the task's `units_manager.cpp` hint: `units_manager.cpp` only *participates*
> (the `QuickBuild_MenuActive` spawn guard at `:2382` and the preview move at
> `game_manager.cpp:6579`); the panel itself lives in `quickbuild.cpp`, triggered from
> `game_manager.cpp`.

### 2.2 What the port has

Nothing. The single reference is a comment in `render/units.rs:105-106` —
«idle units are not drawn (except the QuickBuild preview, which we do not have)».
There is no `quickbuild` module, no `QuickBuild` type, the `quick_build` setting is
not read, and the in-game `Alt+Z`/`Esc`-while-active paths do not exist.

### 2.3 What to port

If the owner wants the debug parity, port the whole feature as a debug-gated module:

1. **Panel** — a `QuickBuild` module mirroring `quickbuild.cpp`: the `QWKBUILD`
   window, the 6-slot portrait grid with paging, the team indicator and the
   `quick_build`-gated 1-turn build cost (`buildmenu.cpp:691-692`).
2. **Preview unit** — the cursor-following preview (`QuickBuild_PreviewUnit` +
   `ORDER_IDLE`), including the `render/units.rs` exception so an idle preview is
   still drawn (`unitinfogroup.cpp:59-64`).
3. **Placement** — `QuickBuild_IsPlacementValid` + `QuickBuild_ProcessClick` and
   `GameManager_DeployUnit` (packet 14 in a network match, like the existing deploy
   command).
4. **Gate** — keep it out of release builds (the oracle's `#if !defined(NDEBUG)`),
   so the CRC/simulation is only touched when the setting is explicitly enabled.

---

## 3. CHAT WINDOW (SCR.0000.102.013)

The in-game team chat window `CHATWNDO`: an input field plus per-team target
toggles and Send/Cancel/Help. It is a `POPUP` over the map, opened from the in-game
Chat button in a network match.

### 3.1 Oracle

**Window.** `ChatMenu` (`chatmenu.cpp:39-123`) is a `Window(CHATWNDO,
WINDOW_MAIN_MAP)`. Buttons: `Send`/`Cancel`/`Help` (`CHTSND`/`CHTCAN`/`CHTHLP`) at
(229,125)/(139,125)/(202,125) (`:71-73`), and four team-target buttons
Red/Green/Blue/Gray (`CHTRED`/`CHTGRN`/`CHTBLU`/`CHTGRY`) at (25,14)/(222,14)/
(25,49)/(222,49) (`:75-78`). The text field is a `TextEdit` at (25,87) 380×25
(`:115`) over a `char text[60]` buffer (`:49`).

**Team targets.** Each team button is enabled only for a `TEAM_TYPE_REMOTE` team
(`:97-112`): its `PValue`/`RValue` are `i + 1001` and its rest state is
`GameManager_MultiChatTargets[i]` (all `1` initially, `game_manager.cpp:2972-2974`).
`DrawMessage` (`chatmenu.cpp:211-246`) prints the four remote team names at
(66/262, 22/57) in `0xFF` when toggled, else `COLOR_RED`.

**Send.** Enter (`chatmenu.cpp:149-164`) accepts the edit, then for every toggled
team sends `Remote_SendNetPacket_18(team, i, text)` (`:156`), and logs
`MessageManager_AddMessage(text, LIPS)` (`:160`). `ChatMenu_Menu(team)`
(`:265`) runs the loop (`:248-263`); `GameManager_RequestMenuExit` closes it.

**Entry.** The in-game Chat button is `MENU_GUI_ITEM_CHAT_BUTTON` (index 10,
`game_manager.cpp:92`; `WINDOW_CHAT_BUTTON`, `CHAT_OFF`, `:259`).
`GameManager_MenuClickChatGoalButton` (`game_manager.cpp:3898-3916`): in a network
game it disables the main menu, opens `ChatMenu_Menu(GameManager_PlayerTeam)` and
re-enables it (`:3901-3904`); in single-player the same button shows the mission
goal box instead (`:3906-3915`).

**Packet 18.** `Remote_SendNetPacket_18(sender_team, addresse_team, message)`
(`remote.cpp:2656-2685`) writes `[18, sender_team u16, SmartString message]` and
addresses it **unicast** to the recipient team's node (`packet.AddAddress(node)`),
so the target selection is transport-level, not in the payload.
`Remote_ReceiveNetPacket_18` (`:2687-2708`) prepends the sender's team name
(`name: message`) and shows it via `MessageManager_DrawMessage(…, MESSAGE_BOX_NOTICE,
MESSAGE_BOX_MODELESS, …)` + `MessageManager_AddMessage(…, LIPS)`.

> The "history" is not stored inside `ChatMenu`: the window only shows the four team
> labels and the input. The message history is the in-game message log
> (`MessageManager_AddMessage(…, LIPS)`), the same `LIPS` entry the send path writes.

### 3.2 What the port has

* **A HUD input line only.** `ChatInput` (`hud.rs:323-…`, `hud/state.rs:31`) holds
  the buffer (max `CHAT_MAX_CHARS = 149`, `hud.rs:294`); `draw_chat_input`
  (`hud/draw.rs:118-139`) draws a `Say: <text>_` bar over the HUD. It opens with
  Enter/T (`ui/input_session.rs`, `ui/input_chat.rs`).
* **Send is packet 18, wire-compatible.** `submit_chat` (`ui/input_chat.rs:53-79`)
  builds `Command::Chat(Packet18Chat { sender, message })`; the codec is 1:1 with
  `remote.cpp:2675-2684` (`max_net::wire::command::control.rs:98-105`,
  `max_types::input.rs:366-373`).
* **No targets.** `Packet18Chat` carries only `sender` and `message` — no
  `addressee`. The message is broadcast to every connected peer, not unicast to
  toggled teams; there are no team-target buttons, no `CHATWNDO` window, no
  Send/Cancel/Help buttons (`ChatMenu` is not ported).

### 3.3 What to port

1. **The window** — a `ChatMenu` overlay mirroring `chatmenu.cpp`: the `CHATWNDO`
   frame, the 380×25 input field, `Send`/`Cancel`/`Help`, and the four team-target
   toggles enabled only for remote teams with rest state = `MultiChatTargets`.
2. **Team targets on the wire** — add the recipient selection to the send path so
   packet 18 is unicast per toggled team (the oracle's per-target
   `Remote_SendNetPacket_18(team, i, text)`), instead of the current broadcast.
3. **Entry** — the in-game Chat button already exists as the HUD Enter/T shortcut;
   wire the button (`WINDOW_CHAT_BUTTON`) to open the window in a network match and
   keep the single-player mission-goal behavior.
4. The **history/log** (`LIPS`) is already the HUD message log — no new storage is
   needed; the window only adds the toggles and the input.

---

## 4. DESYNC POPUP (SCR.0000.102.015)

The `Restart`/`Quit` popup shown when a CRC mismatch confirms a network desync. It
is a `POPUP` over the map (`WINDOW_MAIN_MAP`), driven by `DesyncMenu`.

### 4.1 Oracle

**Popup.** `DesyncMenu` (`desyncmenu.cpp:28-80`) is a `PopupMenu(_(00d3),
WINDOW_MAIN_MAP, false)` — a modal `HELPFRAM` frame whose caption text is the
desync explanation `_(00d3)` = «Unable to continue with next turn — remote players
are no longer synchronized. Press Restart to load from last auto-saved file. Press
Quit to exit this game.» (drawn 265×175 at (20,14), `popupmenu.cpp:32-48`). Two
buttons on the row y=193 (`popupmenu.cpp:36,53-63`): **Restart**
(`HELPOK_U/D`, ulx 155, `_(6b98)`, Enter, `NDONE0`) and **Quit**
(`XFRCAN_U/D`, ulx 85, `_(b3eb)`, Esc, `NCANC0`) (`desyncmenu.cpp:32-33`).

**Run loop** (`desyncmenu.cpp:43-80`): while `Remote_IsNetworkGame`, if
`Remote_CheckRestartAfterDesyncEvent()` returns true (a peer sent packet 51) it
treats it as Enter (`:51-55`); Enter sends
`Remote_SendNetPacket_Signal(REMOTE_PACKET_51, GameManager_PlayerTeam, 0)` and
signals restart (`:61-63`); Esc signals quit (`:64-66`).

**Entry.** `DesyncMenu_Menu` (`menu.cpp:2505-2511`) constructs the menu, calls
`Remote_WaitBeginTurnAcknowledge()` (`remote.cpp:1558`, the packet-00 frame-sync
barrier), then `Run()` → returns whether to restart.

**Trigger.** `GameManager_CheckDesync` (`game_manager.cpp:2356-2404`): in a network
game it computes the CRC over the four unit lists (`:2364-2378`,
`GameManager_GetUnitListChecksum`) and compares via `Remote_CheckDesync` (`:2380`).
On a mismatch (`:2384-2398`): `DesyncMenu_Menu()`; **Restart** →
`GameManager_LoadGame(10, GameManager_MenuFadeOut())` (reload the network autosave
slot 10, `:2385`, falling back to the main menu on failure), **Quit** →
`GAME_STATE_3_MAIN_MENU` (`:2392`). Packet 51 is received at `remote.cpp:1257-1259`
and surfaced by `Remote_CheckRestartAfterDesyncEvent` (`remote.cpp:1051-1055`).

### 4.2 What the port has

* **CRC-45 detection and the audit are headless.** `net/desync.rs`
  (`run_host_desync_audit` 23/24/49, `wait_desync_audit`, `audit_reply`) plus
  `net/audit.rs` write `desync-turn<turn>.txt` on a mismatch. A confirmed mismatch
  is only logged — there is no popup, no Restart/Quit UI and no packet-51 restart
  flow in the client.

### 4.3 What to port

1. **The popup** — a `DesyncMenu`-style modal over the map on a confirmed CRC-45
   mismatch: the `_(00d3)` explanation, `Restart` (Enter) and `Quit` (Esc).
2. **The restart/quit wiring** — Restart sends packet 51 and reloads the network
   autosave slot 10 (`GameManager_LoadGame(10, …)`); Quit returns to the main menu.
3. **The peer side** — packet 51 received must present the same popup as an Enter
   (`Remote_CheckRestartAfterDesyncEvent`), so all peers restart together. The CRC
   detection and audit already exist; only the popup and the packet-51 restart
   handshake are missing.

---

## 5. Priorities

1. **P1 — Desync popup** (`SCR.0000.102.015`): the smallest surface, and it turns
   an existing headless detection into the player-visible recovery the network loop
   already implies (CRC-45 → 23/24/49 → popup).
2. **P2 — Load Hot Seat Game** (`SCR.0000.003.005`): the window and the loader are
   already ported; only the `LoadHotSeat` → `SaveLoadMenu(HotSeat, Load)` → start
   wiring is missing.
3. **P3 — Chat window** (`SCR.0000.102.013`): restore the `CHATWNDO` window with
   team targets over the existing packet-18 send; the unicast target selection is
   the one protocol change.
4. **P4 — Quick build** (`SCR.0000.102.004`): a debug-only cheat panel in the
   oracle (`#if !defined(NDEBUG)`); port it last, and keep it out of release builds.
