# M.A.X. UI screens — inventory and shooting plan

The complete inventory of the game screens and dialogs for the
`game-assets/ui/screens` package. Cross-checked from three sources:

* the Klei oracle (`origins/max-cpp-port/src/menu.cpp`,
  `origins/max-cpp-port/src/game_manager.cpp`, `networkmenu.cpp`,
  `gamesetupmenu.cpp`, `saveloadmenu.cpp`, `researchmenu.cpp`,
  `upgrademenu.cpp`, `reportmenu.cpp`, `repairshopmenu.cpp`, `chatmenu.cpp`,
  `desyncmenu.cpp`, `clanselectmenu.cpp`, `planetselectmenu.cpp`,
  `chooseplayermenu.cpp`, `gameconfigmenu.cpp`, `optionsmenu.cpp`,
  `helpmenu.cpp`, `transfermenu.cpp`, `cargomenu.cpp`, `winloss`/`menu.cpp`);
* the Rust port `Screen` enum (`game-client/crates/max_app/src/ui/context.rs`)
  and the screen modules (`game-client/crates/max_app/src/*.rs`);
* the analysis/plan documents (`docs/analysis/network-screens-oracle.md`,
  `docs/architecture/client/plan-modes.md`,
  `docs/architecture/server/lobby-ui.md`,
  `docs/analysis/visual-1to1-status.md`).

## ID scheme

* `SCR.0000` — the **Main Menu**, the root of the flow.
* `SCR.0000.N` — a direct child of the Main Menu (a submenu or a modal dialog).
* `SCR.0000.N.M` — one level deeper (a submenu of a submenu), and so on.
* `SCR.0000.1xx` — the **match band**: the pre-game start phases
  (`SCR.0000.100` mobilization, `SCR.0000.101` landing) and the running session
  (`SCR.0000.102`). The in-session dialogs and menus nest under
  `SCR.0000.102.*`.

**Type** is `Screen` (a full-frame surface) or `POPUP` (a modal window/dialog
drawn over another surface). A map-interaction state (build-site preview, move
preview, landing cursor) is not a screen by itself — it belongs to the
`In-session` screen (`SCR.0000.102`) and is noted where relevant.

A screen reachable in several modes (the `GameConfigMenu` options, the planet
select, the players screen, the clan select, the save/load menu, the mission
select) is listed **once** with a canonical ID; the transitions diagram records
every way in.

## Screen map

```
SCR.0000   Main Menu                                            Screen
├─ SCR.0000.001   New Game Menu                                 Screen
│  ├─ SCR.0000.001.001   Mission Select (GameSetupMenu)         Screen
│  ├─ SCR.0000.001.002   Game Setup: Options (GameConfigMenu)   Screen
│  │  └─ SCR.0000.001.002.001   Game Setup: Planet Select       Screen
│  │     └─ SCR.0000.001.002.001.001   Game Setup: Players      Screen
│  │        └─ SCR.0000.001.002.001.001.001   Clan Select       Screen
│  └─ SCR.0000.001.003   Tips window                            POPUP
├─ SCR.0000.002   Load Game (SaveLoadMenu)                      Screen
├─ SCR.0000.003   Multiplayer Menu                              Screen
│  ├─ SCR.0000.003.001   Network Menu — Host                    Screen
│  │  ├─ SCR.0000.003.001.001   Party Options (GameConfigMenu)  POPUP
│  │  └─ SCR.0000.003.001.002   Clan Select                     Screen
│  ├─ SCR.0000.003.002   Network Menu — Join                    Screen
│  │  └─ SCR.0000.003.002.001   Clan Select                     Screen
│  ├─ SCR.0000.003.003   Hot Seat Game: Players                 Screen
│  ├─ SCR.0000.003.004   Hot Seat Scenarios (Mission Select)    Screen
│  └─ SCR.0000.003.005   Load Hot Seat Game (SaveLoadMenu)      Screen
├─ SCR.0000.004   Setup dialog (Preferences/OptionsMenu)        POPUP
├─ SCR.0000.005   Introduction (MVE video)                      Screen
└─ SCR.0000.006   Credits                                       Screen

SCR.0000.100   Pre-game: Mobilization (CargoMenu)               Screen
SCR.0000.101   Pre-game: Landing Site Select                    Screen
SCR.0000.102   In-session game (map + HUD + panels)             Screen
├─ SCR.0000.102.001   Unit command menu                         POPUP
├─ SCR.0000.102.002   Unit stats dialog                         POPUP
├─ SCR.0000.102.003   Build menu (factory)                      Screen
├─ SCR.0000.102.004   Quick build                               POPUP
├─ SCR.0000.102.005   Allocate menu (mine)                      POPUP
├─ SCR.0000.102.006   Repair shop menu                          POPUP
├─ SCR.0000.102.007   Reports menu                              Screen
├─ SCR.0000.102.008   Research menu                             Screen
├─ SCR.0000.102.009   Upgrade menu                              Screen
├─ SCR.0000.102.010   Transfer menu                             Screen
├─ SCR.0000.102.011   Save/Load menu (FILES)                    Screen
├─ SCR.0000.102.012   Preferences dialog (in-game)              POPUP
├─ SCR.0000.102.013   Chat window                               POPUP
├─ SCR.0000.102.014   Pause dialog                              POPUP
├─ SCR.0000.102.015   Desync popup                              POPUP
├─ SCR.0000.102.016   OK/Cancel confirmation                    POPUP
├─ SCR.0000.102.017   Exit dialog                               POPUP
├─ SCR.0000.102.018   Self-destruct dialog                      POPUP
├─ SCR.0000.102.019   Turn notice (hot-seat)                    POPUP
├─ SCR.0000.102.020   Victory/Defeat (Game Over)                Screen
├─ SCR.0000.102.021   Campaign story screen                     Screen
└─ SCR.0000.102.022   Help window                               POPUP
```

Remarks:

* `Exit` (main menu) is an application action, not a screen, so it has no ID.
* The attract demo (`play_attract_demo`, `menu.cpp:2571`) replays a recorded
  match on the `In-session` screen; it is not a separate screen.
* `Custom Game` and `Hot Seat Game` share the same setup chain
  (`SCR.0000.001.002` → `… .001` → `… .001.001` → `… .001.001.001`); the
  `Players` screen shows `Custom Game Menu` or `Hot Seat Menu` depending on
  `is_single_player` (`menu_choose_player_menu_loop`, `menu.cpp:1875`).
* `Mission Select` (`GameSetupMenu`, `gamesetupmenu.cpp`) serves five entries:
  Training, Scenario, Multiplayer Scenario, Campaign (from the New Game menu)
  and Hot Seat Scenarios (from the Multiplayer menu).

## Counts

| Metric | Value |
|---|---|
| Total screens/dialogs | **46** |
| `Screen` | **29** |
| `POPUP` | **17** |
| With a frame | **46** |
| Not ported (placeholder frame) | **0** |

## Frames

A real frame lives in `i/<ID>.png` and is a 640×480 `qa_run` capture. Every
screen in the inventory now has one.

The four frames ported for this inventory (2026-12-11):

| ID | Screen | Frame |
|---|---|---|
| `SCR.0000.003.005` | Load Hot Seat Game (SaveLoadMenu) | `i/SCR.0000.003.005.png` |
| `SCR.0000.102.004` | Quick build | `i/SCR.0000.102.004.png` |
| `SCR.0000.102.013` | Chat window | `i/SCR.0000.102.013.png` |
| `SCR.0000.102.015` | Desync popup | `i/SCR.0000.102.015.png` |

The earlier four frames (same scenario) are the Hot Seat Scenarios list, the
repair shop, the OK/Cancel confirmation and the exit dialog:

| ID | Screen | Frame |
|---|---|---|
| `SCR.0000.003.004` | Hot Seat Scenarios (Mission Select) | `i/SCR.0000.003.004.png` |
| `SCR.0000.102.006` | Repair shop menu | `i/SCR.0000.102.006.png` |
| `SCR.0000.102.016` | OK/Cancel confirmation | `i/SCR.0000.102.016.png` |
| `SCR.0000.102.017` | Exit dialog | `i/SCR.0000.102.017.png` |

The frames are deterministic: two runs of the scenario give byte-identical PNGs.
The commands that reach them:

```qa
# Hot Seat Scenarios (Multiplayer Menu → button 4).
shot main-menu
menu multiplayer
click 485 329                 # Hot Seat Scenarios
assert screen=MissionSelect
shot hot-seat-scenarios

# A local match, then the in-session dialogs.
menu new_game
setup done
setup done
players 0 human
players 1 computer
players 2 none
players 3 none
setup done
mobilize done
landing grid 22 22
landing done
tick 10
shot in-session

key ESC                       # exit confirmation; a second Esc cancels it
shot exit-dialog
key ESC

select unit 0
spawn Depot                   # QA-only: a repair shop next to the selected unit
select type Depot
unit-menu open
unit-menu item activate
shot repair-shop
key ESC

save_v70 save10.dta           # slot 10 is the quick-save slot
key alt_s                     # OKCancelMenu of the quick save
shot ok-cancel
key ESC

key alt_z                     # Quick build (debug-only panel, QWKBUILD)
shot quick-build
key ESC

chat open                     # Chat window (CHATWNDO); QA-only entry
shot chat-window
key ESC

save_v70 save1.hot            # the hot-seat slot the load window reads
desync open                   # Desync popup (Restart/Quit); QA-only entry
shot desync-popup
desync quit                   # Esc: back to the main menu

menu multiplayer
click 485 364                 # Load Hot Seat Game (button 5)
assert screen=SaveLoad
shot load-hot-seat
key ESC
```

The same steps are the `qa/scripts/screens-inventory.qa` scenario. Run it with
the QA driver from `game-client/`:

```sh
cargo run -p max_app --no-default-features --example qa_run -- \
    ../qa/scripts/screens-inventory.qa ../qa/out/screens-inventory
```

The in-session frames are shot in a real session (map, HUD, panels and units),
per AGENTS.md rule 8. Menu frames (the Hot Seat Scenarios list, the load window)
are captured on their own screens.

## Porting notes

* **Load Hot Seat Game** — the `Multiplayer Menu` button opens the fully ported
  `SaveLoadMenu` in load-only hot-seat mode; a chosen slot returns
  `Transition::LoadSave`, and the driver loads the file with a hot-seat setup
  (`App::start_local_game_from_save`, the `GAME_STATE_10_LOAD_GAME` path).
* **Quick build** — a debug-only panel (`cfg!(debug_assertions)`, the oracle's
  `#if !defined(NDEBUG)`), opened with `Alt+Z`; `Esc` with a preview active
  reopens it. The preview is a real unit with `ORDER_IDLE`, drawn by the
  renderer's preview exception.
* **Chat window** — the `CHATWNDO` window with the four team targets over the
  existing packet-18 send. The Chat panel button opens it in a network match;
  the single-player mission-goal path stays a logged fallback.
* **Desync popup** — the `HELPFRAM` Restart/Quit window, opened by the lockstep
  loop on a confirmed CRC-45 mismatch (and by a peer's packet 51). Quit returns
  to the main menu; Restart sends packet 51 and reports the restart request.
