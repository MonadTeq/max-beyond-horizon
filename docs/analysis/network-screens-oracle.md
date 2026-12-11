# Network screens oracle — the original flow and the port status

Goal (owner): «return the network-game screens per the original». This document is
the analyst's cross-check of three sources: the Klei oracle
(`origins/max-cpp-port/src/`), the Rust port (`game-client/crates/max_app/src/`) and
the plan documents (`docs/architecture/client/plan-modes.md`,
`docs/architecture/server/lobby-ui.md`, `docs/development/PLAN-host-mode.md`).

It records, screen by screen, (1) what the original draws and does with
`file:line` references, (2) what the port already has, and (3) the gap. The
restoration priorities close the document.

Terminology: the original calls the pre-match network screen **Multiplayer Menu**
(`menu_multiplayer_menu_loop`, `menu.cpp:2361`) and the lobby screen drawn by
`NetworkMenu` **Multiplayer Setup Menu** (help section `MULTI_PLAYER_SETUP` /
`MULTI_PLAYER_SETUP_CLIENT`, `networkmenu.cpp:579`). The port keeps the same DSL
names (`Screen::MultiplayerMenu`, `menu.rs:230`).

---

## 1. Oracle — the original screen flow

### 1.1 The chain

```
main_menu()                              menu.cpp:2513
 └─ "Network Game" (Shift+M)             menu.cpp:2644-2654
     └─ menu_multiplayer_menu_loop()     menu.cpp:2361  ("Multiplayer Menu")
         ├─ "Host Network Game"  Shift+H  menu.cpp:2450 → menu_network_game_menu(true)
         ├─ "Join Network Game"  Shift+J  menu.cpp:2461 → menu_network_game_menu(false)
         ├─ "Hot Seat Game"      Shift+O  menu.cpp:2439 → menu_custom_game_menu(false)
         ├─ "Hot Seat Scenarios" Shift+T  menu.cpp:2424 → GameSetupMenu(MULTI_PLAYER_SCENARIO)
         ├─ "Load Hot Seat Game" Shift+L  menu.cpp:2407 → SaveLoadMenu(HOT_SEAT)
         └─ "Cancel"             Shift+C  menu.cpp:2469 → back to main menu

menu_network_game_menu(is_host)          menu.cpp:2337
 └─ Remote_Lobby(is_host)                remote.cpp:928
     └─ NetworkMenu_MenuLoop(is_host)    remote.cpp:964, networkmenu.cpp:65
         (host)  Start → Remote_SetupConnection  remote.cpp:996
         (join)  click host → join jar → Start
     └─ GameManager_GameLoop(state)      menu.cpp:2346  (the lockstep match)
```

`menu_network_game_menu` is the whole network entry: it calls `Remote_Lobby` and,
when the lobby returned a started game, runs `GameManager_GameLoop`
(`menu.cpp:2337-2359`).

### 1.2 Multiplayer Menu (`menu_multiplayer_menu_loop`, `menu.cpp:2361-2495`)

Background `MAINPIC`, title `Multiplayer Menu` at (236,145), a portrait, six
`BLANK_UP` 200×29 buttons at x=385, y=175/210/280/315/350 plus a small `SBLNK_UP`
`Cancel` at (435,420). Buttons (`menu.cpp:2372-2380`):

| Button | Hotkey | Opens |
|---|---|---|
| Host Network Game | Shift+H | `menu_network_game_menu(true)` → host `NetworkMenu` |
| Join Network Game | Shift+J | `menu_network_game_menu(false)` → join `NetworkMenu` |
| Hot Seat Game | Shift+O | `menu_custom_game_menu(false)` (M-HS setup) |
| Hot Seat Scenarios | Shift+T | `GameSetupMenu(MISSION_CATEGORY_MULTI_PLAYER_SCENARIO, true, false)` |
| Load Hot Seat Game | Shift+L | `SaveLoadMenu_MenuLoop(MISSION_CATEGORY_HOT_SEAT, false)` |
| Cancel | Shift+C / Esc | back to the main menu |

### 1.3 NetworkMenu — the "Multiplayer Setup Menu" lobby (`networkmenu.cpp`)

One `NetworkMenu` class serves both host and client (`is_host_mode`). The screen is
`MULTGAME` 640×480 with 24 controls declared in `networkmenu.hpp:73-98`; the
control indices are named in `networkmenu.cpp:39-63`.

| # | Control | Bounds | Handler |
|---|---|---|---|
| 0 | Player name field | (42,71)-(185,84) | `EventEditPlayerName` `:379` |
| 1 | Clan button (`M_CLAN_U`) | (211,25) | `EventSelectClan` `:388` |
| 2–9 | Text window rows (8) | (359,28)-(568,188) | `EventTextWindow` `:395` (client: host rows) |
| 10 | Map button | (516,232) | `EventMapButton` `:423` → planet select |
| 11 | Load button | (516,268) | `EventLoadButton` `:440` → SaveLoadMenu |
| 12 | Scenario button | (516,304) | `EventScenarioButton` `:474` → GameSetupMenu |
| 13–16 | Team jars (4) | (75/208,160/278) | `EventSetJar` `:511` |
| 17–18 | Chat bars | (33,369), (150,377)-(617,392) | `EventChat` `:546` |
| 19 | Options | (243,438) | `EventOptions` `:561` → OptionsMenu |
| 20 | Cancel | (354,438) Esc | `EventCancel` `:569` |
| 21 | Help | (465,438) Shift+/ | `EventHelp` `:578` |
| 22 | Ready (client) | (514,438) Enter | `EventReady` `:582` |
| 23 | Start (host) | (514,438) Enter | `EventStart` `:986` |

**Host mode.** `Init` reads the game setup INI and assigns
`player_node = Randomizer(31991)+10`, `host_node = player_node`
(`networkmenu.cpp:331-343`), then `NetSync(0)` (`:358`). The text window
(`DrawTextWindow` `:1026`) lists the party settings — world, play mode, timers,
starting gold, resource levels, victory — sourced from `ReadIniSettings` (`:662`).
The four jars (`DrawJars` `:1108`) are the team slots; `EventSetJar` (`:511`)
places the local `player_node`/name into a jar and broadcasts packet 35. `Map`,
`Load`, `Scenario` and `Options` re-open the corresponding sub-screens and re-sync
the settings through packet 37 (`UpdateSaveSettings` `:712`). Start is enabled only
when `IsAllowedToStartGame` (`:875`) — at least two players and every occupied jar
in use. `EventStart` (`:986`) → `Remote_SetupConnection` (`remote.cpp:996`):
`Remote_SetupPlayers`, broadcast 32, wait until `remote_player_count` matches, then
broadcast 34 and set `connection_state = 1`.

**Client (join) mode.** The client broadcasts a discovery packet 28 every 3 s while
the menu is open (`networkmenu.cpp:79-84`). Hosts answer and fill `Remote_Hosts`;
`DrawJoinScreen` (`:1179`) draws up to 8 host rows (20 px each, `COLOR_GREEN`
separators). A click on a row (`EventTextWindow` `:395`) sends packet 29 to that
host and waits for the host's `host_node`; then `SetupScenario` + `NetSync`
(`:909`) auto-place the player into a free jar. `EventReady` (`:582`) marks
`client_state = 2` and sends packet 35; the host starts when all are ready.

**Fatal transport** (e.g. bind port taken) leaves the lobby via the Esc path and is
reported after the loop (`networkmenu.cpp:93-101`, `remote.cpp:967-971`).

### 1.4 GameSetupMenu — scenario/mission list (`gamesetupmenu.cpp/.hpp`)

`MAINPIC` background, 12 selectable mission rows, scroll and briefing arrows,
`Cancel`/`Help`/`Start` (controls `gamesetupmenu.hpp:59-79`). Used by
`Hot Seat Scenarios` (`menu.cpp:2424`) and by the lobby's `Scenario` button
(`networkmenu.cpp:474-509`). The port already has this screen for other categories
(`Screen::MissionSelect`, `ui/pre_game.rs:489`).

### 1.5 ChatMenu — in-game chat window (`chatmenu.cpp`)

A `CHATWNDO` window over the map (`chatmenu.cpp:39-61`): `Send`/`Cancel`/`Help`
buttons (139/229/202, 125) and four team-target buttons Red/Green/Blue/Gray
(25/222, 14/49) enabled only for `TEAM_TYPE_REMOTE` teams (`:97-112`). A text
field; Enter sends packet 18 to every toggled team (`:156`) and logs the message.
`ChatMenu_Menu(team)` (`:265`) is opened from the in-game chat button.

### 1.6 DesyncMenu — the desync popup (`desyncmenu.cpp`)

A `PopupMenu` titled "Desync" (`_(00d3)`) over the map with two buttons
(`desyncmenu.cpp:28-36`): **Restart** (Enter → packet 51, `event_click_restart`) and
**Quit** (Esc). `DesyncMenu_Menu()` (`menu.cpp:2505-2511`) first calls
`Remote_WaitBeginTurnAcknowledge`. It is opened from `GameManager_CheckDesync`
(`game_manager.cpp:2384`) when `Remote_CheckDesync` reports a CRC mismatch; Restart
reloads game slot 10 (`game_manager.cpp:2385`), Quit returns to the main menu
(`:2392`).

### 1.7 Turn passing and the lockstep loop

`GameManager_TeamTurnConcurrent` (`game_manager.cpp:500`) is the network round: a
remote round starts with `Remote_WaitBeginTurnAcknowledge` (`remote.cpp:1558`, the
packet-00 frame-sync barrier with the "no-go" cursor). End Turn sends packet 06
(`game_manager.cpp:878-879`, `GameManager_MenuClickEndTurnButton` `:3977`). The
barrier sequence is 00 → 53 → 06 → 52 → 54 → 45 (CRC); a CRC divergence triggers
the desync audit (23/24/49) and, on a real mismatch, `DesyncMenu`.

---

## 2. Port status (`game-client/crates/max_app/src/`)

### 2.1 What is implemented

**Main menu** — 7 buttons, "Multiplayer Game" is wired to `Screen::MultiplayerMenu`
(`menu.rs:170-214`, `ui/screen_input.rs:276-282`).

**Multiplayer Menu** — 1:1 layout and hotkeys (`menu.rs:230-304`,
`ui/pre_game.rs:262-338`). Working: `Host Network Game` and `Join Network Game`
(→ `Screen::NetworkMenu`, `networkmenu.rs`), `Hot Seat Game` (M-HS setup),
`Hot Seat Scenarios` (the scenario list in the hot-seat mode, §13.1) and `Cancel`.
`Load Hot Seat Game` does **not** open the original screen.

**NetworkMenu (`MULTGAME`) — the Multiplayer Setup Menu** — `networkmenu.rs` with
`networkmenu/form.rs` and `networkmenu/draw.rs`: the 24 controls, the party settings
window, the four jars, the chat bars and the join host list, driven by
`LobbyInfo`/`HostLobby` (§5 below).

**In-game lobby (headless)** — `net/lobby.rs:94-257` runs the
28 → 44 → 29 → 30 → 36 → 35 → 32 → 05 → 34 sequence against the Horizon/ENet
session and returns `LobbyInfo` (`net/lobby.rs:14-28`). This is the transport
lobby, not a UI screen.

**Horizon create/join UI** — `Screen::CreateForm` (`ui/context.rs:338`,
`ui/screen_input.rs:496`) and `Screen::JoinList` (`ui/context.rs:331`,
`ui/screen_input.rs:350-495`, drawn in `menu/screens.rs`). They were the
Horizon-oriented replacement of the original host/join screens; since the
`NetworkMenu` port they are no longer menu destinations (the screens themselves stay,
their bindings are their own — `docs/development/control-reference.md` §3.6).

**P2P host mode (headless)** — `host.rs` (`HostLobby` state machine, H2) plus
`host/run.rs`, `host/handlers.rs`, `host/session.rs` and the `max_net::host` ENet
server (`PLAN-host-mode.md` §5 H1–H4). `--host`/`--connect` reach packet 34 and
play a lockstep match; the lobby state of that session is what
`NetworkMenuForm::from_host_lobby` projects onto the screen, while `--host` itself
stays a headless run.

**The lockstep game** — barrier FSM `net/dispatcher.rs:80` (`TurnBarrierFsm`,
00→53→06→52→54→45), game loop `net/game_loop.rs`, host I/O `net/io.rs`, and the
in-game HUD (`InSession`, `ui/context.rs:388`).

**Chat** — reduced to a HUD input line `ChatInput` (`hud.rs:282`,
`hud/draw.rs:99-132`, packet 18). The original `ChatMenu` window with team-target
buttons is not ported.

**End Turn** — `HudButton::EndTurn` → `request_end_turn` (`hud/state.rs:352`,
`hud/app.rs:101`), packet 06.

**Desync** — detection (packet-45 CRC) and the audit 23/24/49 are headless
(`net/desync.rs`, `net/audit.rs`, report `desync-turn<turn>.txt`). The `DesyncMenu`
popup (Restart/Quit) is **not** ported as a screen.

**Hot Seat** — the transition window `hotseat.rs` and the M-HS setup are 1:1
(`plan-modes.md` §M-HS).

### 2.2 Gaps / stubs

| Item | Where the stub is |
|---|---|
| `NetworkMenu` (MULTGAME) sub-screens (`Map`/`Load`/`Scenarios`/`Options`) | the buttons are ported; `Map` cycles the 24 worlds, `Options` opens the party `GameConfigMenu` and applies it to the lobby (packet 37); `Load`/`Scenarios` still report a status line (P4 of §4) |
| In-game `ChatMenu` window | only the HUD `ChatInput` line |
| `DesyncMenu` popup (Restart/Quit) | only the headless audit; no UI |
| `Hot Seat Scenarios` | **ported (2026-12-10, §13.1)** — `MissionSelect` in the hot-seat mode (`ui/pre_game.rs`, `MenuAction::HotSeatScenarios`) |
| `Load Hot Seat Game` | `ui/pre_game.rs` — status "screen is not ported yet" |
| Host-mode settings UI (map/load/scenario/options) | `Options` — the lobby `GameConfigMenu` (§7); the `--host` CLI still owns the headless run (`host.rs:180-263`), and `Map`/`Load`/`Scenarios` are the P4 sub-screens |

---

## 3. Table — screen vs oracle vs port

| Screen | Oracle | Port status | What to do |
|---|---|---|---|
| Main menu "Network Game" | `menu.cpp:2513,2644` | **yes** — `menu.rs:170-214` → `MultiplayerMenu` | none |
| Multiplayer Menu | `menu.cpp:2361-2495` | **yes** — `menu.rs:230-304`, `ui/pre_game.rs:262` | none |
| NetworkMenu host lobby (party settings + jars + chat + Start) | `networkmenu.cpp:331-343,1026,1108,986` | **yes** — `networkmenu.rs` over `HostLobby`/`LobbyInfo`; `Options` — `Screen::NetworkOptions` | the `Map`/`Load`/`Scenarios` sub-screens (P4; `Options` done, §7) |
| NetworkMenu join lobby (host list + jars + Ready) | `networkmenu.cpp:1179,1215,511,582` | **yes** — `networkmenu.rs`: the live packet-28/44 discovery list, a click runs 28/29/30 and shows the host's packet-30 party | none (live P2P host/join done, §5.1) |
| GameSetupMenu (scenario list) | `gamesetupmenu.cpp/.hpp` | **yes** — `Screen::MissionSelect`; `Hot Seat Scenarios` wired (§13.1); the lobby `Scenario` button is still P4 | the lobby `Scenario` button |
| SaveLoadMenu (load hot-seat / load network) | `saveloadmenu.cpp` | **yes** — `Screen::SaveLoad` | wire `Load Hot Seat Game` |
| In-game ChatMenu (team chat window) | `chatmenu.cpp` | **partial** — HUD `ChatInput` line only | port `ChatMenu` window + team buttons |
| End Turn / turn passing | `game_manager.cpp:500,878,3977` | **yes** — `hud/state.rs:352`, packet 06, barrier FSM | none |
| DesyncMenu (Restart/Quit popup) | `desyncmenu.cpp` | **no** — headless audit only | port the popup on a CRC-45 mismatch |
| Victory/defeat | `menu.cpp:165` | **yes** — `winloss.rs` | none |

---

## 4. Restoration priorities

Ordered by (a) how much of the original *screen* is missing and (b) how central it
is to the network flow.

1. **P0 — `NetworkMenu` (MULTGAME) lobby screen, host + join.** ~~The single largest
   gap~~ **done (2026-12-08, §5):** the 1:1 screen is `Screen::NetworkMenu`
   (`networkmenu.rs`), driven by `LobbyInfo`/`HostLobby` for both transports; the
   `Start` gate is the oracle's `IsAllowedToStartGame` (`networkmenu.cpp:875`).

2. **P1 — in-game `ChatMenu` window.** Restore the `CHATWNDO` window with the four
   team-target buttons and Send/Cancel/Help over the current `ChatInput` (packet 18
   is already implemented end-to-end).

3. **P2 — `DesyncMenu` popup (Restart/Quit).** CRC-45 detection and the 23/24/49
   audit are done; add the popup on a confirmed mismatch with Restart (packet 51 /
   reload slot 10) and Quit (to the main menu).

4. **P3 — `Hot Seat Scenarios` and `Load Hot Seat Game`.** `Hot Seat Scenarios`
   is wired (§13.1, 2026-12-10). `Load Hot Seat Game` is only missing its
   `MultiplayerAction` wiring (`SaveLoadMenu` already exists for the other
   categories).

5. **P4 — host-mode settings UI.** The `Map`/`Load`/`Scenarios`/`Options` sub-screens
   (planet select, save load, scenario select, options). The buttons are ported with
   P0; `Map` cycles the 24 worlds in place, `Options` is ported (§7),
   `Load`/`Scenarios` report a status line.

> Cross-cutting note: the port's primary network path is the Horizon dedicated
> server (`lobby-ui.md`), while the original is P2P host/client. The screens
> themselves are transport-agnostic; the restoration above targets the original
> visuals wired to the existing `run_lobby`/`HostLobby` state, so it does not force
> a transport change. `PLAN-host-mode.md` §5 H5 already defers the host/join UI "to
> the very last moment" — this document is that deferred task's scope.

---

## 5. Port status update (2026-12-08) — P0 landed

**`NetworkMenu` (MULTGAME) host + join is ported.**
`game-client/crates/max_app/src/networkmenu.rs` (with `networkmenu/form.rs` and
`networkmenu/draw.rs`) is `Screen::NetworkMenu`: the 24 controls of
`networkmenu.hpp:73-98` at their C++ rectangles, the party settings window
(`DrawTextWindow`), the four jars (`DrawJars`), the two chat bars and the host rows of
the join mode (`DrawJoinScreen`), with `Start`/`Ready` gated by
`IsAllowedToStartGame` (`networkmenu.cpp:875-887`) and `client_state == 1`.

* **One screen, both transports.** `NetworkMenuForm::from_host_lobby` projects
  `HostLobby::status`/`roster` (P2P host) and `NetworkMenuForm::from_lobby_info` the
  guest's `LobbyInfo`/packet-30 `LobbyGameSettings`; the party values the screen prints
  are the very `ini_*` fields the original reads from the INI.
* **Menu wiring.** `Host Network Game` and `Join Network Game` open it
  (`ui/pre_game.rs`); the Horizon `CreateForm`/`JoinList` pair is no longer a menu
  destination (the screens stay in the code, `golden/join-list.png` is retired —
  `qa/plans/golden-triage.md`, "2026-12-08").
* **Remaining (P4 of §4)** — the `Map`/`Load`/`Scenarios`/`Options` sub-screens
  (`PlanetSelectMenu`, `SaveLoadMenu(MULTI)`, `GameSetupMenu(MULTI_PLAYER_SCENARIO)`,
  `OptionsMenu`): the buttons are present and 1:1, `Map` cycles the 24 worlds in place,
  the other three report a status line.
* **QA.** `qa/scripts/network-menu.qa` + `qa/golden/network-menu/` (6 frames);
  `assert lobby=…`, `lobby-players=N`, `lobby-jar=N:kind`, `lobby-control=start|ready:on|off|absent`.

### 5.1 Live P2P host/join from the screen (2026-12-08)

`PLAN-host-mode.md` §5 H5 deferred the host/join UI "to the very last moment";
this section records that landing.

* **Host.** Entering the host screen creates a real host lobby (since 2026-12-09,
  §7; before that `Start` created it): `max_app::host::LiveHostLobby` binds
  `max_net::host::HostHandle`, starts the
  server lobby (`HostLobby`, manual start), and answers the packet-28 discovery
  beacon (`max_net::discovery`). The UI loop pumps the lobby between frames and
  projects `HostLobby::roster`/settings onto the screen
  (`NetworkMenuForm::from_host_lobby`). `Start` on the live lobby is
  `Remote_SetupConnection`: `32`, the guests' `05`, `34`; the host then plays its
  team through the ordinary lockstep loop (`run_host_game_with_sink`) with the
  same `UiSessionSink` a guest uses.
* **Join.** `Join Network Game` runs the oracle's packet-28 round
  (`UiContext::discover_hosts`: broadcast 28, hosts answer 44; the oracle's
  `Remote_Hosts` is filled from the 44s) and lists the hosts. A click performs
  28/29/30 on a throw-away ENet session (`crate::net::probe_p2p_host`), so the
  host's packet-30 party — settings, jars, names — replaces the list before
  `Ready`. `Ready` runs the full `28 → 34` lobby and enters the match.
  The Horizon `ListGames` table stays as the discovery fallback, and the
  `qa/scripts/network-menu.qa` join frames keep the deterministic
  `QaMenuClient` rows (the QA driver disables the live beacon).
* **Gate.** `IsAllowedToStartGame` now checks the oracle's
  `team_nodes[i] && !team_jar_in_use[i]` as well: a live guest jar is in use only
  after its packet-35 READY. Tests: `ui_tests::start_on_the_host_screen_binds_a_live_p2p_lobby`,
  `ui_tests::the_join_list_lists_the_live_host_from_packet_28`,
  `ui_tests::both_ready_and_start_enter_the_ordinary_network_loop_from_the_screen`
  (one turn, 0 desyncs, equal shared digest),
  `networkmenu_tests::a_seated_guest_that_is_not_ready_keeps_start_off`,
  `networkmenu_tests::the_live_lobby_is_ready_only_after_the_guest_packet_35`,
  and the `max_net::discovery` codec/loopback tests.
* **Remaining (P4 of §4).** The host's `Map`/`Load`/`Scenarios` sub-screens are
  still the deferred wiring (`Options` is ported, §7). A map change is accepted
  while the party is still being defined and is reported as fixed once the live
  lobby listens.

---

## 6. Two visual defects of the NetworkMenu lobby (2026-12-08)

Both items are currently listed under "Divergences (documented, deliberate)"
(`networkmenu.rs:51-70`); the owner re-checked them against the oracle and they read
as visual bugs. Each entry: the oracle (`file:line`), the port root, and the fix.

### 6.1 Map preview (minimap) renders darker than the original

**Oracle.** `Menu_LoadPlanetMinimap` (`menu.cpp:663-764`) reads the `.WRL` palette,
scales it with `palette[i] /= 4` (`menu.cpp:695-697`) and maps every color through
`Color_MapColor(WindowManager_ColorPalette, r, g, b, true)` (`menu.cpp:701-704`),
then remaps the minimap indices with that table (`menu.cpp:747-753`). The `/4` is a
**6-bit normalisation, not a brightness filter**: the C++ palette is stored 6-bit —
`WindowManager_SwapSystemPalette` divides the `FRAMEPIC` palette by 4 on load
(`window_manager.cpp:590-598`) and `Color_SetSystemPaletteEntry` multiplies by 4 only
when pushing to the video card (`color.cpp:80-84`). Target and palette are both 6-bit,
so the `/4` cancels and the planet is shown at full brightness.

**Port root.** `crate::setup::load_minimap` (`setup/draw.rs:276-317`, called from
`networkmenu/draw.rs:165-172`) divides the 8-bit `.WRL` channel by 4
(`setup/draw.rs:305-309`) and feeds the 6-bit result to `UiPalette::map_color`, whose
palette is already 8-bit (`panels/palette.rs:20-28` — "8-bit channels, without `*4`",
the lookup at `panels/palette.rs:78-99`). A target ≤ 63 matched against a 0…255 palette
snaps to the darkest palette region, so the planet is drawn at roughly ¼ brightness.
`blit_minimap` (`setup/draw.rs:246-263`) copies the RGBA verbatim — the darkening comes
solely from `load_minimap`.

**What to change.** Drop the `/4` and map the raw 8-bit `.WRL` channel:
`map_color([colors[3i], colors[3i+1], colors[3i+2]])`. Target and palette then share
the 8-bit scale (the exact 8-bit analogue of the C++ 6-bit match).

### 6.2 Clan selection: only the emblem cycles, no `ClanSelectMenu`

**Oracle.** The clan button (`M_CLAN_U`, control 1) shows the current emblem —
`ButtonInit` copies `CLN0LOGO + player_clan` into it (`networkmenu.cpp:212-227`).
Clicking it (`EventSelectClan`, `networkmenu.cpp:388-393`) does **not** cycle the
emblem; it deletes the buttons and opens the modal `ClanSelectMenu` via
`menu_clan_select_menu_loop(0)` (`menu.cpp:1669-1726`). That screen
(`clanselectmenu.cpp`) draws the `CLANSEL` background, the eight clan cards `CLN1…CLN8`
with their emblems and the **clan name** under each card, the selected one in green
(`SelectMenuItems`, `clanselectmenu.cpp:141-163`), plus the selected clan's description
and per-unit bonuses (`DrawClanUpgrades`, `clanselectmenu.cpp:165-220`), with
`Random`/`Cancel`/`?`/`Done` as radio buttons; `Done` commits the pick
(`clanselectmenu.cpp:222-224`).

**Port root.** `NetworkMenuForm::cycle_clan` (`networkmenu/form.rs:582-590`), wired to
the `Clan` action in `ui/network.rs:180-184`, does `self.clan = (self.clan + 1) %
CLAN_COUNT`. `draw_player_panel` (`networkmenu/draw.rs:100-126`) draws only the emblem —
no name, no description, no bonus list, no modal. The full `ClanSelectMenu` already
exists in the port but is wired only to the game-setup screen (`setup/rows.rs:483-612`,
`setup/clicks.rs:238-262`).

**What to change.** Open the existing `ClanSelectMenu` from the network-menu clan
button (reuse `setup::draw_clan` and the clan-selection state) instead of `cycle_clan`,
and render the clan name and description/bonuses as the oracle does. The port also
cycles 0…8 (9 values) — `CLN0LOGO` is the "Random" emblem; the oracle offers `1…8` on
the cards and `Random` as its own button, so `Random` must not be a regular cycle step.

### 6.3 Fix status (2026-12-08)

Both defects are fixed in the port:

* **6.1 — minimap brightness.** `load_minimap` maps the raw 8-bit `.WRL` channel into
  the 8-bit `UiPalette`; the `/4` is gone. The `NetworkMenu` preview and the
  `PlanetSelectMenu` share the loader, so `qa/golden/planet.png` is re-shot together
  with the two lobby frames that draw the minimap.
* **6.2 — clan selection.** The clan button opens
  `Screen::ClanSelect` (`ui/network.rs`): the setup `ClanSelectMenu` with the eight
  cards (emblems + names), the description/bonus block and `Random`/`Cancel`/`?`/`Done`.
  `Done`/`Random` apply the pick through `NetworkMenuForm::apply_clan`
  (`NetworkMenu::SetClans`: the player and every occupied jar); `Cancel` keeps the
  previous clan. `cycle_clan` is removed — `Random` is its own control, not a cycle
  step.

Evidence: `qa/scripts/network-menu.qa` (`assert screen=Clan`, `assert lobby-clan=5`),
`qa/golden/network-menu/` (6 frames, 0 px) and the `2026-12-08` section of
`qa/plans/golden-triage.md`.

---

## 7. The party `Options` and the solo-start gate (2026-12-09)

* **`Options`.** `EventOptions` (`networkmenu.cpp:561-567`) opens
  `menu_options_menu_loop(GAME_CONFIG_MENU_GAME_MODE_3)` — the single-player
  `GameConfigMenu` (`OPTNFRM`), not the map/planet or the mission list. The port
  adds `Screen::NetworkOptions` (`networkmenu/options.rs`, `NetworkOptionsForm`)
  and shares the `GameConfigMenu` drawing with the setup form through
  `setup::OptionsView`: the host edits the turn timers, the play mode, the
  starting credit, the resource levels and the victory condition. Mode 3 hides
  the computer-opponent panel (`gameconfigmenu.cpp:84-89`); a scenario party uses
  mode 4 with the turn timers and the play mode only. `Done` writes the
  `LobbyGameSettings` block to the form and, for a live host, broadcasts packet
  37 (`HostLobby::set_settings` / `LiveHostLobby::update_settings`); a guest's
  `run_lobby` applies a packet-37 block before packet 34. `Cancel` keeps the
  previous values (`EventCancel`, `gameconfigmenu.cpp:269-289`).
* **Solo-start gate.** `IsAllowedToStartGame` (`networkmenu.cpp:875-887`) needs a
  seat of the host, at least two players and every occupied jar in use. A
  computer jar has no client to send READY, so it always counts as in use. The
  port's `start_enabled` is now the oracle gate in both lobby phases: a solo host
  has no `Start` control (the oracle's `CopyDisabled`), and `Enter` reports the
  refusal.
* **Lobby lifetime.** The host's live lobby is created when the host screen opens,
  as `Remote_Lobby` creates the transport before `NetworkMenu_MenuLoop`
  (`remote.cpp:928-994`); `Start` is only `Remote_SetupConnection`. The QA driver
  keeps the offline party form (`UiContext::live_transport = false`) so the
  goldens bind no UDP port.
* **QA.** `qa/scripts/network-menu.qa` asserts `lobby-control=start:off` for the
  solo host, opens `Options` (`assert screen=Options`) and returns with `Done`.
  `qa/golden/network-menu/` gains `network-menu-options.png` and re-pins the two
  host frames (the removed `Start` plate: 1457 px, 0.474 % each). Evidence: 7/7
  frames, 0 px after the re-pin; unit tests
  `networkmenu::options::tests::*`,
  `host::tests::the_host_options_broadcast_the_party_block_as_packet_37`,
  `networkmenu::tests::a_computer_seat_counts_as_the_opponent_for_start`,
  `networkmenu::tests::the_host_takes_the_first_jar_and_waits_for_a_second_player`,
  `ui::tests::network_options_apply_the_party_block_to_the_live_host`,
  `ui::tests::opening_the_host_screen_binds_a_live_p2p_lobby`.

---

## 8. End Turn button — turn passing and the team colour (2026-12-09)

The End Turn button is the visual cue that «the turn has been passed»: pressed when
one's own turn is over (waiting for the peers), with the "End Turn" text in the
colour of the team that is now acting. It is a panel control, not a separate screen.

### 8.1 Oracle

* **The button.** `WINDOW_ENDTURN_BUTTON` (`game_manager.cpp:272`, index 23 —
  `game_manager.cpp:105`), rect (390,2)-(461,22) (`window_manager.cpp:54`). Built
  in `GameManager_MenuInitButtons` (`game_manager.cpp:7784`, the loop `:7803-7856`);
  End Turn gets `flags |= 0x4` and font 5 (`:7819-7821`) and is then
  Disable/Enable'd (`:7850-7854`). Its `label` is `nullptr`, so the fixed-colour
  `SetCaption` path is skipped (`:7834`).
* **Pressed state + team colour.** `GameManager_MenuClickEndTurnButton`
  (`game_manager.cpp:3977-3983`): `CopyDown(R_ENDT_D + GameManager_ActiveTurnTeam)`
  then `SetRestState(!rest_state)`; `SetRestState(true)` draws the down (pressed)
  image (`button.c:1022-1077`). The "End Turn" text (`_(aeb0)`, `language.json:1284`)
  is baked once per team into the down images `R_ENDT_D`/`G_ENDT_D`/`B_ENDT_D`/
  `W_ENDT_D` at `:7860-7883`: `Text_TextBox(..., FontColor(color, color, 0x3F))`
  (`:7882`) with `color = team + 1` (GRAY → `0xFF`, `:7876-7880`).
* **Who drives it.** `GameManager_UpdateGui(team, …)` (`:2407`) sets
  `GameManager_ActiveTurnTeam = team` (`:2411`) and, by `team_type` (`:2430-2488`):
  PLAYER → `MenuClickEndTurnButton(true)` (released, `:2438`), COMPUTER → `(0)`
  (pressed, `:2480`), REMOTE → no call (the state persists, `:2483-2487`). The
  end-turn click sends packet 06 (`:878-879`) and presses the button
  (`MenuClickEndTurnButton(false)`, `:887`).

`GameManager_DrawUnitStatusMessage` (`:8038`) is the selected-unit status line —
unrelated to the button.

### 8.2 Port

* The network loop `net/game_loop.rs` (`run_game_loop`) draws nothing itself: it
  pumps frames through `session_step` (`:115-118`), and `wait_barrier` keeps
  painting while waiting for the peers (`net/barrier.rs:194-199`, `sink.wait_frame`).
  The button is rendered by the panel path.
* `Panels::draw` (`panels/panel.rs:128-178`): `active_team = state.active_turn_team()`,
  `active_kind = teams[active_team].team_type`,
  `pressed = end_turn_pressed(active_kind) || press::pressed(END_TURN_BUTTON)`
  (`:138-145`). Pressed → `end_turn_down[slot]` + `draw_panel_caption_colored(...,
  end_turn_caption_color(active_team), ..., TEAM_TEXT_SHADOW)` (`:147-167`);
  released → `end_turn` (`ENDTRN_U`) + `draw_panel_caption` (`:168-178`).
* `end_turn_pressed` (`panels/buttons.rs:445-447`) returns `true` only for
  `TeamKind::Computer` (also `panels_tests.rs:95`).
* `end_turn_caption_color` (`panels/buttons.rs:452-458`) — `team.0 + 1`, GRAY →
  `GRAY_TEAM_TEXT`: 1:1 with the baked `FontColor(color, color, 0x3F)`.
* Images: `ENDTRN_U` + `R/G/B/W_ENDT_D` loaded in `panel.rs:58-64`.

### 8.3 Root / what to change

The team-coloured caption is already 1:1 with the oracle. The gap is the **pressed
state of a passed turn**: `end_turn_pressed` fires only for a computer turn, and the
only other press is the transient mouse-hold (`press::pressed`, `panel.rs:145`). The
oracle presses the button the moment the local player passes the turn (`:887`, after
packet 06) and keeps it pressed while a `TEAM_TYPE_REMOTE` team acts (`:2483-2487`
makes no call) until the next `UpdateGui(PlayerTeam)` releases it. In the port, after
End Turn the button visually snaps back to "released" for the whole peer wait, so the
"turn passed" cue is missing in a network match (the barrier wait keeps painting —
`net/barrier.rs:194-199`, so the pressed look would be visible).

Change (in `panels/buttons.rs`/`panels/panel.rs`, none in `net/game_loop.rs`): make the
pressed predicate also true while the local turn is closed/waiting —
`state.teams()[player_team].finished_turn` (set by packet 06) or
`state.game_state() == GameStateType::EndTurn && !are_teams_finished_turn()` — and for
an active `TeamKind::Remote` team; colour the caption by the team that is now acting
(`active_turn_team`), which the port already reads.

### 8.4 Fix status (2026-12-09)

* **Pressed predicate.** `panels::end_turn_shown_pressed` (`panels/buttons.rs`) is
  now the single predicate of the panel (`panels/panel.rs:140`) and of the QA
  `assert endturn` (`qa/runner/check_a.rs`), so the scenario checks exactly the
  pixel the player sees. `end_turn_pressed(kind, turn_passed)` presses the button for
  `TeamKind::Computer`, `TeamKind::Remote` and a passed local turn; the latch is
  derived from packet 06 by `end_turn_turn_passed` — **the local team's**
  `finished_turn` (`game_manager.cpp:868`, `remote.cpp:1947`). It releases with the
  next local turn start or the round close (`game/turn.rs:149,432-434`), i.e. for the
  whole barrier wait, exactly like the oracle's `SetRestState(true)`. The
  `GAME_STATE_9_END_TURN` phase is not the latch: a peer's 06 enters it in
  `TurnBased` (`remote.cpp:1949`) without touching the button (see §8.5).
* **Team colour (pressed button only).** The pressed caption keeps
  `end_turn_caption_color(active_turn_team)` (`FontColor(team + 1, team + 1,
  0x3F)`, GRAY → `0xFF`); the released `ENDTRN_U` always keeps the yellowish
  raised `FontColor(0xA0, 0xA2, 0xE6)` label, whoever acts — the team colour
  never reaches the released button. The install tail of
  `App::initialize_game` arms `active_turn_team` with the local team —
  `GameManager_TeamTurnConcurrent` enters the round through
  `GameManager_UpdateGui(GameManager_PlayerTeam, ...)` (`game_manager.cpp:530`),
  which sets `GameManager_ActiveTurnTeam` (`:2411`). The network loop advances
  through the barrier FSM and never calls `next_team`, so the local team stays the
  active one; the write must happen **after** `install_world` (§8.5).
* **Released label (owner correction, 2026-12-10).** The former D8 rule coloured
  the caption by the shown team in **both** button states; that painted the
  owner's own open turn in the team colour and diverged from the oracle, which
  bakes the team colour into the down images only
  (`game_manager.cpp:7860-7883`). `end_turn_caption_color_index` is now
  pressed-only: the released button draws the raised yellowish `ENDTRN_U` label
  (`FontColor(0xA0, 0xA2, 0xE6)`), the pressed one the acting team's colour.
* **Evidence — frame.** `max_app/tests/network_end_turn.rs` renders the real 1:1
  frame of a network client whose local team is GREEN, built through the same
  `App::initialize_game` install path the lobby uses: `ENDTRN_U` + the usual
  `0xA0` label on its turn; after the End Turn release sets the lockstep request and
  packet 06 is applied (the `net/game_loop.rs:150-157` path) the frame shows
  `G_ENDT_D` with the GREEN caption (index 2) and no `0xA0`; when the round clears
  `finished_turn` the button is released again. Zero GREEN pixels in the released
  frames, >100 changed pixels inside the button rect on the press.
* **Evidence — unit / QA.** `panels::tests::end_turn_press_follows_the_passed_turn`
  (packet 06 → pressed, cleared → released),
  `panels::tests::a_peers_finished_turn_does_not_press_the_local_button`, the
  extended `end_turn_pressed` truth table; `qa_run ai-turn.qa` (4 frames,
  `assert endturn=pressed|normal`) and `hs-2.qa` (14 frames, `assert
  endturn=normal`) PASS.
* **Golden.** No frame changes attributable to this fix: `qa_golden_check` on
  `ai-turn` — 4/4 at 0 px; `hs-2` — all 14 frames byte-identical to the pre-change
  run (its benchmark drift is the pre-existing one, so nothing was re-pinned).
  `panels`, `sp-tb`, `visual-screens`, `sp-full`, `production`, `move-input` and
  `save-load` are byte-identical to a HEAD build as well (verified by running the
  same scenarios on both trees), so this fix changes none of their frames. Their
  remaining benchmark drift — the map area of the earlier `map_render` change, plus
  the pre-existing End Turn caption pixels on `hs-2`/`sp-full` — is not caused here,
  and no benchmark was touched.

### 8.5 Regression: the turn did not pass to the guest (2026-12-09)

**Repro** — `build/net-ui.ps1` (host + guest in two real windows, plain menu
launch): the host (RED) plays its turn and presses End Turn; the guest (GREEN)
keeps the End Turn button pressed with a **RED** caption for the whole match, its
unit menus refuse its own units and its map cursor is the "no-go" one, so the
turn reads as never passing to GREEN. `qa/out/net-ui/repro-1` holds the frames:
`step-19-join.png` (the guest's own turn, button already pressed + RED) and
`step-20-join.png` (after the host's End Turn, unchanged).

**Root cause 1 — the install order (regression of b88262cb).** The fix armed
`active_turn_team` in `App::new_network`, i.e. on the **empty pre-lobby world**.
The lobby then installs the real world (`initialize_game` → `install_world` →
`adopt_universe`), which replaces the universe with a fresh one whose
`active_turn_team` is the `RED` default (`game/construct.rs:45`). A GREEN guest
therefore saw RED as the active team for the whole match: `active_kind =
Remote` pressed its button, `end_turn_caption_color(RED)` painted it red, the
cursor branch `active_kind != Player` (`cursor/window.rs`) made every own unit a
no-go, and the unit menus (`menus_unit.rs:40`) refused its units. Proof:
`max_app/tests/network_end_turn.rs::the_world_install_arms_the_local_team_as_the_active_one`
fails on the pre-fix code with `left: TeamId(0), right: TeamId(1)`.

**Root cause 2 — a peer's packet 06 latched the local button.** `end_turn_turn_passed`
also treated `GAME_STATE_9_END_TURN` with an open round as "my turn passed". That
phase is entered by **any** team's 06 in `TurnBased` (`remote.cpp:1949`), so the
host's End Turn pressed the guest's button even after root cause 1 was fixed. In
the oracle the button is pressed only by `GameManager_EndTurn` for the local team
(`game_manager.cpp:884-887`); `Remote_ReceiveNetPacket_06` (`remote.cpp:1937-1976`)
never touches it. The latch is now the local team's `finished_turn` only, and the
window cursor uses the same predicate (a peer's 06 no longer hides a local turn
that is still open).

**Fix.** `App::initialize_game` install tail: `universe.set_active_turn_team(local_team)`
(after `install_world`; the world replaced the pre-lobby one), `end_turn_turn_passed`
= the local `finished_turn`, and `cursor::window_cursor` uses that predicate instead
of the global phase. `initialize_game` is `pub`: the host, the guest and the frame
test must run the same install path.

**Evidence.** The two frame/unit tests above plus
`panels::tests::a_peers_finished_turn_does_not_press_the_local_button`; the
re-run of `build/net-ui.ps1` shows the guest's button released with the yellowish
raised `ENDTRN_U` label on its own turn and pressed with the GREEN caption after
its own End Turn, both peers waiting for End Turn, turns closing host→guest→host
with 0 desyncs.

---

## 9. Network match frame pacing (2026-12-09)

**Symptom** — a network match stutters; the frame rate changes at every phase.

**Profile.** The lockstep driver paced a windowed session with two fixed sleeps
and a poll loop:

* the play loop ran `pump_events` (a 2 ms transport wait) + `session_step`
  (which renders) and then `tokio::time::sleep(tick_interval = 20 ms)`
  (`game_loop.rs`), so one frame cost `render + 2 ms + 20 ms` ≈ 23-25 ms (≈ 40 fps),
  and the cadence followed the rendering time;
* `wait_barrier` polled the transport every 2 ms and painted on a separate 20 ms
  timer (`barrier.rs`, `WAIT_FRAME_INTERVAL`), i.e. ~50 fps while the peers played —
  a different cadence from the play loop, so every phase boundary reset the frame
  rhythm; the 2 ms poll also sent packet 01 about 500 times per second.

Both are timer-driven, not readiness-driven: the frame is not drawn when the work
is done, it is drawn after a fixed sleep, and the barrier wait spins.

**Fix.** One `FrameClock` (`net/frame.rs`, 60 Hz) shared by the play loop and every
barrier wait paces the session. The transport wait is a single
`next_io_event(deadline - now)` call (`pump_event`), so the loop sleeps until the
frame is due and applies events as they arrive; a peer's packet is acted on at once
(the barrier is re-checked after every applied event), and the frame is painted on
the deadline. A late frame restarts the cadence (`FrameClock::advance`), so there is
no catch-up burst. Packet 01 now goes out once per frame (60/s). Headless runs keep
`tick_interval`/`event_wait` — no painting, no change to the smoke timings.

**Measurement** — `net::game_loop::pacing_tests::a_windowed_session_draws_on_the_sixty_hertz_deadline`
drives a real two-client match over loopback with a windowed sink and measures the
interval between the drawn frames (6 rounds, both clients pressing/auto-passing End
Turn):

| loop | frames | median | p90 |
|---|---|---|---|
| pre-fix cadence (`render + 2 ms + 20 ms` sleep) | 61 | 24.01 ms | 25.98 ms |
| frame clock (60 Hz deadline) | 61 | 16.81 ms | 17.77 ms |

The gate asserts `median <= 20 ms` and `p90 <= 30 ms`; the pre-fix cadence fails it
(≈ 41.6 fps → ≈ 59.5 fps), 0 desyncs on both peers and the same finished rounds.

---

## 10. The two windows show the units in different places (2026-12-09)

**Symptom** — in a live two-window match the players see the units at different
places: the owner walks a unit, the other client draws it standing still (or one
to eight cells away), and the packet-45 CRC reports **0 desyncs**. The repro is
`build\net-ui.ps1` with real `move` orders from both players.

**Where the state diverges — two independent causes, neither visible to the CRC.**

1. `GameState::order_pass_team` froze every team but the local active one in
   `TurnBased` (`order_pass_frozen`, the law of owner decision 2026-12-04), and
   `App::initialize_game` pins `active_turn_team` to the local team for the whole
   network match (`net/game.rs`: the loop never calls `next_team`). A peer's unit
   therefore never executed its order pass on the other client: the `38` arrived
   (`orders = Move`, the path installed), but the unit stood still. Only the
   per-round packet 54 moved it, and only on the grid.
2. `apply_unit_state` (packet 54) wrote `unit.grid` from the packet and left the
   pixel `x/y` untouched. The frame draws the sprite on `UnitInfo::x/y`
   (`visual_target` = `x/64, y/64`), so even the per-round cell sync left the
   peer's sprite on the pixel of the spawn cell: measured 503 px — almost eight
   cells — between the two windows, while their grids were identical.

The CRC is an honest witness of both gaps: `GameManager_CheckDesync`
(`game_manager.cpp:2356`) hashes `grid_x/grid_y` and never the pixel
(`crc::get_unit_list_checksum`), so a pixel-only divergence is invisible to it —
exactly the difference the players see.

**Root cause of the freeze is a misread oracle branch.** A network round is
`GameManager_TeamTurnConcurrent` (`game_manager.cpp:500`), the barrier sequence
the port implements verbatim (`00 → 53 → 06 → 52 → 54 → 45`). That function sets
`GameManager_PlayMode = PLAY_MODE_SIMULTANEOUS_MOVES` before every round (`:570`),
so `GameManager_IsActiveTurn` answers `true` for **every** team (`:8296-8297`) and
every client processes every unit list. `order_pass_team` already documents that
network case as "all teams act" — the code just did not implement it.

**Fix.**

* `order_pass_team` returns `None` for a network match (`self.network_game`): the
  concurrent round executes every team's orders on every client. A local/hot-seat
  `TurnBased` match keeps the 2026-12-04 law unchanged.
* `apply_unit_state` relocates the sprite with the synced cell
  (`unit_order::update_grid_position`, the port of `UnitInfo::SetPosition`,
  `unitinfo.cpp:1301`) whenever the packet changes the grid.
* The loop logs one `unit-positions turn=<n> units=<id>:<team>:<x>:<y>:<px>:<py>`
  line at every turn close (`net/game_loop.rs::log_round_positions`, DEBUG), so a
  live run can compare the two clients' cells turn by turn.

**Evidence — parity gate.**
`net::game_loop::lockstep_tests::both_clients_draw_the_units_at_the_same_place`
drives a real two-client match over loopback (6 rounds, both clients windowed,
real `38` orders through the HUD channel, both pressing End Turn). It records the
canonical state of every unit on **every drawn frame** of both clients and asserts:
0 CRC-45 desyncs; the same number of ticks per round (±2); every sprite inside the
cell its own grid reports (no stale pixel); and, on the last frame of every closed
round, the same grid, team and a pixel gap `<= 1` cell.

| measurement | pre-fix | after |
|---|---|---|
| CRC-45 desyncs | 0 | 0 |
| frames with a stale sprite | 309 | 0 |
| worst pixel gap of the same unit | 503 px (7.9 cells) | ≤ 1 cell |
| the two clients' cells on a closed round | differ (unit 1: host 28 vs guest 26) | equal |

The walked-cell sequences of the two clients match from the second round on (the
first round starts at different moments — the guest enters after its handshake —
and the first `54` is what synchronizes it), and the remaining pixel difference is
one movement tick (≤ 5 px): both clients walk the same route at their own frame
phase, and the `54` relocates to the synced cell every round.

---

## 11. The observer's End Turn button reports the acting team (2026-12-09)

**Symptom** — while player A plays, the other players' End Turn button did not show
A's turn: it stayed released with the local caption, so the observer could not tell
whether a peer was still playing.

**Oracle.** `GameManager_MenuClickEndTurnButton` copies `R_ENDT_D +
GameManager_ActiveTurnTeam` and the caption is baked per team
(`game_manager.cpp:3977-3983`, `:7860-7883`), so **the press and its colour follow
the active team**, not the local one. With every peer's turn open in the same
round, the acting team of an observer is the team that has not closed its turn yet
(`finished_turn`, `remote.cpp:1947`): the local team while its own turn is open,
the still playing peer after the local packet `06`, and — when every team has
passed — the local team the `06` left behind (`:2483-2487`, the `TEAM_TYPE_REMOTE`
branch does not call the button).

**Port.** `panels::end_turn_shown_team` (new) is the single source of the shown
team: `active_turn_team` while the local turn is open, otherwise the first
`Player`/`Remote` team whose `finished_turn` is not set, otherwise the local team.
`end_turn_shown_pressed` and `Panels::draw` both read it, so the down image and the
caption colour always describe the same team.

**Evidence.**

* `panels::tests::a_foreign_turn_is_reported_after_the_local_turn_is_passed`
  (unit): the local GREEN `06` shows RED, RED's `06` returns the local team.
* `network_end_turn.rs::the_observers_button_shows_the_playing_peers_colour`
  (frame): the real 1:1 frame of a GREEN client whose own turn has passed while
  the RED host still plays draws the RED down image and the RED caption (`255,0,0`)
  with zero pixels of the released light caption and zero of the GREEN colour;
  after the host's `06` the same frame keeps the press and shows the GREEN caption.
  `end-turn_is_pressed_with_the_active_team_colour_after_the_turn_is_passed` covers
  the my-turn → peer-plays → all-passed → next-round sequence.
* `build\net-ui.ps1` gained two gates on the live match: the guest's own turn is
  closed first, then the host plays while the guest observes — the observer frame
  must show the host's caption in the End Turn rect (`red > 20`, released `0`,
  own-team `0`); and the per-turn `unit-positions` lines of the two logs are
  compared, with a non-zero mismatch count failing the run.

## 12. Computer seats and network AI (2026-12-09, port extension)

The owner scenario "network game with AI: one player plus three computers" has no
oracle flow. `EventSetJar` (`networkmenu.cpp:511-544`) only moves the local
`player_node` between jars, and `Remote_SetupPlayers` maps every
`team_nodes[i] <= 4` slot to `TEAM_TYPE_NONE` (`remote.cpp:570-586`). The
`CH_CMP_D` jar art (`networkmenu.cpp:1150-1154`) is reachable only for a node id
`1..=4`, which no lobby path assigns. The original network game therefore cannot
seat a computer.

The port keeps the reserved nodes `1..=4` as an explicit **computer seat** and
adds the missing wiring:

* `HostLobby::toggle_computer` fills/empties a free jar with `slot + 1`
  (`Computer`); the start gate counts a computer jar as in use, and
  `request_start` sends `34` at once when no guest has to acknowledge `32`
  (`host/session.rs`).
* The live host screen maps a click on a non-host jar to that toggle and lets
  `Map` apply a new world to the live lobby (packet 37), so The Cooler is
  reachable before `Start` (`ui/network.rs`, `host/live.rs`).
* `team_kinds_from_nodes` maps `1..=4` to `TeamKind::Computer`; a computer team
  has no packet-12 record, so the start phases only await `Remote` teams and the
  computer lands the AI loadout at its own start (`net/run.rs`, `net/landing.rs`).
* The network round runs the builtin AI: `initialize_game_with_supplies` arms
  `Ai_BeginTurn` for the computer teams and puts the simulation of a party with
  computer seats in `SimultaneousMoves` — the C++ `TeamTurnConcurrent` mode
  (`PLAY_MODE_SIMULTANEOUS_MOVES`, `game_manager.cpp:570`) — so
  `is_active_turn` and the order pass see every team; `GameState::finish_turn`
  re-arms the AI at every round close and `AiPlayer::CheckEndTurn` closes a
  computer turn in a network match (the team has no packet 06)
  (`game_manager.cpp:500-528`).

Evidence: `cicd/scripts/net-ai.ps1` played 12 turns of host + 3 computers on The
Cooler with 36 AI turn closes, 0 timeouts and 0 freezes; the frames show the
computer bases building connector-linked complexes. The full report is
[`docs/qa/network-ai-match-2026-12-09.md`](../qa/network-ai-match-2026-12-09.md).
The original's own network lobby still has no computer control, so this is a
port extension, not a restoration.

---

## 13. Scenario modes and the `FILES` menu in a network match (2026-12-10)

### 13.1 `Custom Scenarios` (single player) versus `Hot Seat Scenarios`

**Oracle.** `MISSION_CATEGORY_MULTI_PLAYER_SCENARIO` is the same mission bucket
for both entries; only `is_single_player` differs:

* `New Game` → `Custom Scenarios` — `GameSetupMenu_Menu(MISSION_CATEGORY_MULTI_PLAYER_SCENARIO)`
  (`menu.cpp:2247`; the defaults are `flag1 = true, is_single_player = true`,
  `menu.hpp:60`). After the list: `menu_options_menu_loop(2)`, then
  `menu_choose_player_menu_loop(true)` — the single-player defaults are RED
  human / GREEN computer (`menu.cpp:1880-1882`).
* `Multiplayer Menu` → `Hot Seat Scenarios` —
  `GameSetupMenu_Menu(MISSION_CATEGORY_MULTI_PLAYER_SCENARIO, true, false)`
  (`menu.cpp:2424`): the same options and player screens with
  `is_single_player = false`, whose defaults are RED and GREEN humans
  (`menu.cpp:1883-1889`); computers may also be seated there.
* The V70 loader does **not** take the team types of such a mission from the
  file: `SaveLoad_LoadFormatV70` overrides them with the menu's
  `menu_team_player_setting` values (`saveload.cpp:977-984`), because the `.mps`
  file lists four human teams (it supports up to four players). Teams the menu
  leaves empty lose their units (`SaveLoad_TeamClearUnitList`,
  `saveload.cpp:1006-1029`), and the load runs `Ai_Init()` instead of
  `Ai_FileLoad` (`saveload.cpp:1042-1043`).

**Port root.** `start_local_game_from_save` used the file's team types for every
category, so the `1,1,1,1` header of a `.mps` file made even the single-player
entry a hot-seat match (four humans). `HotSeatScenarios` was a status-line stub.

**Fix.** `LocalSetup` carries the mode; `App::scenario_setup` gives the oracle's
`menu_choose_player_menu_loop` defaults; `MissionStartRequest` carries the mode
and the setup chosen on the scenario screens. `start_local_game_from_save` now
applies the MPS branch of the oracle (team types from the setup, `NONE` teams
cleared, `Ai_Init`, first human as `player_team`). `Hot Seat Scenarios` opens
`MissionSelectForm` with `single_player = false`; the chosen mission opens the
options and player screens (the `Planet` screen is skipped — the mission file
has its own map) and `Done` starts the mission with that setup.

**Evidence.** Integration tests: `scenario_modes` (`a_custom_scenario_is_one_human_against_the_computer`,
`a_hot_seat_scenario_is_players_against_players`,
`the_hot_seat_scenarios_entry_opens_the_list_in_the_hot_seat_mode`,
`a_hot_seat_scenario_asks_for_the_players_and_starts_the_mission`,
`a_custom_scenario_starts_one_human_against_the_computer`). No golden frame
changes: the scenario list is not in the golden bank and the existing flows draw
the same screens.

### 13.2 `FILES` in a network match

**Oracle.** The panel `FILES` button and `Alt+F` always call
`GameManager_MenuClickFileButton(true)` (`game_manager.cpp:3957-3965`,
`:5524-5529`), i.e. the `Save/Load Menu` opens with saving allowed. In a network
game saving broadcasts packet 16 and writes the file
(`saveloadmenu.cpp:415-435`); loading is rejected with `_(1fc6)` «Unable to load
a saved game while remote play in progress.» (`saveloadmenu.cpp:459-467`), and
`Alt+L` shows the same warning (`game_manager.cpp:5531-5539`). `PREFERENCES` is
also available and re-sends packet 17 after the window
(`game_manager.cpp:3918-3946`).

**Port root.** `App::open_save_menu` refused every lockstep session with
«Save is not available in a network game (packet 16 is not ported)», so `FILES`
did not open at all.

**Fix.** The window opens in a lockstep session too. Saving writes the local
file from the local state (no simulation mutation, so the peers cannot diverge;
the original's packet-16 broadcast has no counterpart in our protocol); the
header carries the match category and the party block
(`SaveLoad_Save`, `saveload.cpp:391-434, 531-574`; `initialize_game` writes the
same `SaveMeta`). The `Load` action and `Alt+L` keep the oracle's refusal and the
window stays open with the message. `Alt+S` (quick save) is allowed.

**Evidence.** Integration tests: `network_files`
(`the_files_button_opens_the_save_menu_in_a_network_match`,
`a_network_save_writes_a_multiplayer_file_and_load_stays_forbidden` — the saved
V70 header is `FileType::Multiplayer`, the Load action leaves the window open
with the oracle message). The local `save_load` suite keeps the local flow
unchanged; no golden frame is taken with the `FILES` window open in a network
match.

---

## 14. Three load/scenario buttons by the oracle (2026-12-11)

The three buttons that open a save or scenario sub-screen, with the exact oracle
call and the port gap. All three pass `is_saving_allowed = false` — they open the
**load** mode of `SaveLoadMenu_MenuLoop` (or the scenario list), never save.

### 14.1 NetworkMenu `Load` (control 11) — `EventLoadButton`

**Oracle** (`networkmenu.cpp:440-472`). `EventLoadButton` calls
`SaveLoadMenu_MenuLoop(MISSION_CATEGORY_MULTI, false)` (`networkmenu.cpp:446`) —
the Save/Load menu for the **MULTI** (network) category in load mode. On a pick it
sets `multi_scenario_id = save_slot`, reads the save
(`SaveLoad_GetSaveFileInfo`), copies `team_clans`,
`ReadIniSettings(GAME_STATE_10_LOAD_GAME)`, `UpdateSaveSettings(&save_file_info)`
(→ `is_multi_scenario = true`, packet 37), `Reinit(true)`, then
`NetSync(save_file_info)`. It loads a network save **into the lobby** (party
settings, team names, clans re-synced); it does not start the match.

**Port.** `NetworkMenuAction::Load` sets a status line (`ui/network.rs:466-476`).
The `SaveLoadMenu`/`Screen::SaveLoad` component already exists (`saveload.rs`,
`ui/context.rs:388`). To port: open `Screen::SaveLoad` for `MissionCategory::Multi`,
then apply the chosen save's party to the form / live lobby (the packet-37 analogue
of `UpdateSaveSettings`).

### 14.2 NetworkMenu `Scenarios` (control 12) — `EventScenarioButton`

**Oracle** (`networkmenu.cpp:474-509`). `EventScenarioButton` calls
`GameSetupMenu_Menu(MISSION_CATEGORY_MULTI_PLAYER_SCENARIO, false, false)`
(`networkmenu.cpp:477`) — the `GameSetupMenu` scenario list for multiplayer
scenarios (`flag1 = false`, `is_single_player = false`). On a pick it sets
`multi_scenario_id`, reads the scenario save, restores `play_mode`/`timer`/
`endturn`, copies `team_clans`, then the same `ReadIniSettings` →
`UpdateSaveSettings` → `Reinit(true)` → `NetSync(team_index)` chain.

**Port.** `NetworkMenuAction::Scenario` sets a status line
(`ui/network.rs:466-476`). `Screen::MissionSelect`/`MissionSelectForm` already
exists and `Hot Seat Scenarios` is wired (§13.1). To port: open `MissionSelectForm`
for `MissionCategory::MultiPlayerScenario` with `single_player = false`
(`gamesetupmenu.rs`, `ui/pre_game.rs:98`), then re-apply the party to the lobby.

### 14.3 Main menu `Load Game` — `menu.cpp:2536,2603`

**Oracle.** The button is the second `main_menu_buttons[]` entry (index 1, hotkey
Shift+L, `menu.cpp:2536`); the handler is `case GNW_KB_KEY_SHIFT_L`
(`menu.cpp:2603-2619`). It calls `SaveLoadMenu_MenuLoop(MISSION_CATEGORY_CUSTOM,
false)` (`menu.cpp:2606`) — the Save/Load menu for the **CUSTOM** (single-player)
category, load mode — and on a pick sets `game_file_number` and starts the match
directly via `GameManager_GameLoop(GAME_STATE_10_LOAD_GAME)` (`menu.cpp:2609-2611`).

**Port.** `MainMenuAction::Unported("Load Game")` (`menu.rs:180-181`) — a status
line, not the screen. To port: wire `Screen::SaveLoad` with
`MissionCategory::Custom` (the exact analogue of the ported `Load Hot Seat Game`
path, `ui/pre_game.rs:303-314`), then start the local game on
`SaveLoadAction::Load`.

> Category split: the main-menu `Load Game` loads **Custom** single-player saves
> and starts the game at once, while the lobby `Load` (control 11) loads **Multi**
> network saves and only re-syncs the lobby.


