# M.A.X. UI screens — inventory

The complete inventory of the game screens and dialogs for the
`game-assets/ui/screens` package. Cross-checked against the **current Rust
client** (the `Screen` enum and the in-session windows), not the oracle:

* the Rust port `Screen` enum (`game-client/crates/max_app/src/ui/context.rs`)
  — the authoritative source for the menu band;
* the in-session window state of `App`
  (`game-client/crates/max_app/src/lib.rs`) and its draw paths
  (`src/render/screens.rs`) — the authoritative source for the match band;
* the `Screen`/`SetupScreen`/`PreGameStage` stage enums
  (`src/setup.rs`, `src/pregame.rs`) for the flattened sub-screens.

The oracle (`origins/max-cpp-port/src/*.cpp`) is cited only as the name/layout
reference, exactly like the Rust code does in its own comments.

## ID scheme

* `SCR.0000` — the **Main Menu**, the root of the flow.
* `SCR.0000.N` — a direct child of the Main Menu (a submenu or a modal dialog).
* `SCR.0000.N.M` — one level deeper (a submenu of a submenu), and so on.
* `SCR.0000.1xx` — the **match band**: the pre-game start phases
  (`SCR.0000.100` mobilization, `SCR.0000.101` landing) and the running session
  (`SCR.0000.102`). The in-session dialogs and menus nest under
  `SCR.0000.102.*`.

**Type** is `Screen` (a full-frame surface: the screen owns the whole 640×480
frame) or `POPUP` (a smaller modal window/dialog drawn over another surface).
A map-interaction state (build-site preview, move preview, landing cursor) is
not a screen by itself — it belongs to the `In-session` screen
(`SCR.0000.102`). The in-place unit rename field over the corner portrait is
the same class of HUD-only state, so it is not a screen either.

A screen reachable in several modes is listed **once** with a canonical ID; the
transitions diagram records every way in. The mode variants of the current
client are therefore folded into one entry:

* `Screen::NetworkMenu` is **one** screen; `NetworkMenuMode::Host`/`Join`
  select the host party view or the join host-list view of it.
* `Screen::ClanSelect` is **one** screen opened from either mode of the
  `NetworkMenu`.
* the M-SP/M-HS setup is **one** `Screen::LocalSetup` with four sequential
  stages (`SetupScreen::{Options, Planet, Players, Clan}`), listed as four
  IDs below; the hot-seat mode only changes the `Players` title.
* `Screen::MissionSelect` is **one** screen, five entry points: the `New Game`
  buttons `Training Missions`, `Stand Alone Missions`, `Custom Scenarios`,
  `Campaign Game` (categories `Training`, `Scenario`, `MultiPlayerScenario`
  single-player, `Campaign` — the screen titles `Training Missions`,
  `Stand Alone Missions`, `Custom Scenarios`, `Campaign Game` from
  `MissionSelectForm::title`, `gamesetupmenu.rs:260`) and the `Multiplayer
  Menu` `Hot Seat Scenarios` item (`MultiPlayerScenario`,
  `single_player = false`, title `Multiplayer Scenarios`). The `Custom Game`
  button is **not** a mission category — it opens the `LocalSetup` chain
  (`SCR.0000.001.002`), which is why the `New Game` button labels read
  `Training Missions` / `Stand Alone Missions` / `Custom Game` / `Custom
  Scenarios` / `Campaign Game` (`newgame.rs::NEW_GAME_BUTTONS`).

## Screen map

```
SCR.0000   Main Menu                                            Screen
├─ SCR.0000.001   New Game Menu                                 Screen
│  ├─ SCR.0000.001.001   Mission Select (GameSetupMenu)         Screen
│  ├─ SCR.0000.001.002   Game Setup: Options (GameConfigMenu)   Screen
│  │  └─ SCR.0000.001.002.001   Game Setup: Planet Select       Screen
│  │     └─ SCR.0000.001.002.001.001   Game Setup: Players      Screen
│  │        └─ SCR.0000.001.002.001.001.001   Game Setup: Clan Select  Screen
│  └─ SCR.0000.001.003   Tips window                            POPUP
├─ SCR.0000.003   Multiplayer Menu                              Screen
│  ├─ SCR.0000.003.001   Network Menu (host/join)               Screen
│  │  ├─ SCR.0000.003.001.001   Party Options (GameConfigMenu)  Screen
│  │  └─ SCR.0000.003.001.002   Clan Select                     Screen
│  └─ SCR.0000.003.005   Load Hot Seat Game (SaveLoadMenu)      Screen
├─ SCR.0000.004   Setup dialog (Preferences/OptionsMenu)        POPUP
├─ SCR.0000.005   Introduction (MVE video)                      Screen
└─ SCR.0000.006   Credits                                       Screen

SCR.0000.100   Pre-game: Mobilization (CargoMenu)               Screen
SCR.0000.101   Pre-game: Landing Site Select                    Screen
SCR.0000.102   In-session game (map + HUD + panels)             Screen
├─ SCR.0000.102.001   Unit command menu                         POPUP
├─ SCR.0000.102.002   Unit stats dialog                         Screen
├─ SCR.0000.102.003   Build menu (factory)                      Screen
├─ SCR.0000.102.004   Quick build                               POPUP
├─ SCR.0000.102.005   Allocate menu (mine)                      Screen
├─ SCR.0000.102.006   Repair shop menu                          Screen
├─ SCR.0000.102.007   Reports menu                              Screen
├─ SCR.0000.102.008   Research menu                             Screen
├─ SCR.0000.102.009   Upgrade menu                              Screen
├─ SCR.0000.102.010   Transfer menu                             POPUP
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
* `Screen::JoinList` (`SCR.0000.007`) and `Screen::CreateForm` (`SCR.0000.008`)
  are the Horizon-transport lobby; the Horizon server is on hold (owner
  decision 2026-12-05), so both are **suspended** and out of the active map —
  see [Suspended](#suspended-out-of-the-active-map).
  The P2P path reaches the same join/create role through the `NetworkMenu`
  (`SCR.0000.003.001`).
* The main-menu `Load Game` button is **not ported**: `MAIN_ACTIONS`
  (`ui/menu_ids.rs`) skips it and the click prints a status line. The only
  `SaveLoadMenu` screen is `Screen::SaveLoad` — `Load Hot Seat Game`
  (SCR.0000.003.005). There is no main-menu load screen.
* `SCR.0000.102.009` (Upgrade menu) is the team-wide `UpgradeMenu`
  (`UPGRADE`, 640×480). Its in-game entry is the `buy upg` item of the Gold
  Refinery's unit command menu (`unitmenu::ItemId::BuyUpgrade`, hotkey `1`);
  the `U` key opens it for a selected own unit (`App::open_upgrade_menu`,
  `menus_upgrade.rs:21`). The production plants do not register the item —
  their Build button opens `CargoMenu` — so the Tank, Fighter, Cargo Ship and
  Light Vehicle Plant rows are shown by selecting them in the team-wide list,
  not by opening the screen from those buildings. The five list variants are
  the sub-view frames `i/SCR.0000.102.009.001..005.png` — see
  [Upgrade menu sub-views](#upgrade-menu-sub-views). The hot-seat "Begin turn"
  modal is the separate `SCR.0000.102.019` (`TurnNotice`, `hotseat.rs`), which
  the owner's note sometimes confuses with 009.
* The help window (`HelpMenu`, `HELPFRAM`) is modal over **both** the menu
  screens (`Screen::Help`) and the game (`App::help`); it is listed once as
  SCR.0000.102.022.

## Counts

| Metric | Value |
|---|---|
| Active screens/dialogs | **41** |
| `Screen` | **27** |
| `POPUP` | **14** |
| With a frame | **41** |
| Sub-view frames (deeper IDs) | **18** |
| Out of the active map (suspended) | **2** |

Every active **screen/dialog** entry has a frame. Sub-views that are not
separate entries — the `MissionSelect` category titles, the `Reports`
`Units`/`Casualties`/`Score` tabs, the repair-shop holds, the DOCK pair and the
Upgrade menu list rows — carry deeper frame IDs under the parent's canonical
ID, see [Sub-view frames](#sub-view-frames). The two entries out of the active
map — the suspended Horizon lobby screens (`SCR.0000.007` Join List,
`SCR.0000.008` Create Form) — are documented separately and are not counted in
the active map; with them the full inventory holds 43 typed entries.

## Frames

A real frame lives in `i/<ID>.png` and is a 640×480 `qa_run` capture. Every
active entry has one.

The frames ported for this inventory (2026-12-11):

| ID | Screen | Frame |
|---|---|---|
| `SCR.0000.003.005` | Load Hot Seat Game (SaveLoadMenu) | `i/SCR.0000.003.005.png` |
| `SCR.0000.102.004` | Quick build | `i/SCR.0000.102.004.png` |
| `SCR.0000.102.013` | Chat window | `i/SCR.0000.102.013.png` |
| `SCR.0000.102.015` | Desync popup | `i/SCR.0000.102.015.png` |

The earlier frames (same scenario) are the Hot Seat Scenarios list, the
repair shop, the OK/Cancel confirmation and the exit dialog:

| ID | Screen | Frame |
|---|---|---|
| `SCR.0000.003.004` | Hot Seat Scenarios (Mission Select) | `i/SCR.0000.003.004.png` |
| `SCR.0000.102.006` | Repair shop menu | `i/SCR.0000.102.006.png` |
| `SCR.0000.102.016` | OK/Cancel confirmation | `i/SCR.0000.102.016.png` |
| `SCR.0000.102.017` | Exit dialog | `i/SCR.0000.102.017.png` |

The Upgrade menu frames come from the `qa/scripts/upgrade.qa` golden set and
were re-shot on the standard `AbstractUpgradeMenu` layout (2026-12-14):
`i/SCR.0000.102.009.png` shows the Scout row (the default list selection) and
the five list variants are `i/SCR.0000.102.009.001..005.png` — see
[Upgrade menu sub-views](#upgrade-menu-sub-views).

The canonical `i/SCR.0000.102.006.png` repair-shop frame shows the empty slot
list of a freshly deployed Depot. The same screen with a hold that actually
contains a unit — a Hangar, a Depot, a Barracks and a transport — is captured
as the four sub-view frames `i/SCR.0000.102.006.001..004.png`, see
[Repair shop with stored units](#repair-shop-with-stored-units). The DOCK pair
— an empty DOCK and one holding a Corvette — is
`i/SCR.0000.102.006.005..006.png`, see [DOCK variant](#dock-variant).

`i/SCR.0000.003.004.png` is a capture of the `MissionSelect` screen in hot-seat
mode; the canonical Mission Select frame is `i/SCR.0000.001.001.png`. It, and
the other pre-collapse mode captures (`i/SCR.0000.002.png`,
`i/SCR.0000.003.002.png`, `i/SCR.0000.003.002.001.png`,
`i/SCR.0000.003.003.png`), are kept on disk for reference but are not inventory
entries.

Eighteen sub-view frames use deeper IDs under their parent's canonical ID —
the four `MissionSelect` category titles, the three `Reports` tabs, the four
repair-shop holds, the two DOCK frames and the five Upgrade menu list rows, see
[Sub-view frames](#sub-view-frames).

The canonical `i/SCR.0000.001.002.png` (Game Setup: Options) is a
`screens-inventory.qa` capture of the screen as it opens: `Turn Based` play
mode and no name field. The setup name field is gone — the name is edited in
the Preferences dialog — and the frame was re-shot after its removal
(2026-12-14).

The frames are deterministic: two runs of `screens-inventory.qa` give
byte-identical PNGs. The commands that reach them:

```qa
# Hot Seat Scenarios (Multiplayer Menu → button 4).
shot main-menu
menu multiplayer
click 485 329                 # Hot Seat Scenarios
assert screen=MissionSelect
shot hot-seat-scenarios

# A local match, then the in-session dialogs.
menu new_game
shot options                  # SCR.0000.001.002 Game Setup: Options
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

## Sub-view frames

Sub-views of an already-listed screen that are **not** separate entries (a
mission category title, a report tab, a shop with a loaded hold, an upgrade
list row) keep the parent's canonical ID and get a deeper frame ID — the "one
screen, one canonical ID" rule is preserved. All eighteen frames are 640×480
`qa_run` captures: the four `MissionSelect` titles and the three `Reports` tabs
come from `qa/scripts/screens-subviews.qa`, the four repair-shop holds from
`qa/scripts/screens-repair-shops.qa`, the two DOCK frames from
`qa/scripts/screens-repair-shops-dock.qa` and the five Upgrade menu list rows
from `qa/scripts/upgrade.qa` (golden `qa/golden/upgrade/`). Two runs of each
script give byte-identical PNGs.

| ID | Parent | Sub-view | Frame |
|---|---|---|---|
| `SCR.0000.001.001.001` | `SCR.0000.001.001` | Mission Select — Training Missions | `i/SCR.0000.001.001.001.png` |
| `SCR.0000.001.001.002` | `SCR.0000.001.001` | Mission Select — Stand Alone Missions | `i/SCR.0000.001.001.002.png` |
| `SCR.0000.001.001.003` | `SCR.0000.001.001` | Mission Select — Campaign Game | `i/SCR.0000.001.001.003.png` |
| `SCR.0000.001.001.004` | `SCR.0000.001.001` | Mission Select — Custom Scenarios | `i/SCR.0000.001.001.004.png` |
| `SCR.0000.102.007.001` | `SCR.0000.102.007` | Reports — Units tab | `i/SCR.0000.102.007.001.png` |
| `SCR.0000.102.007.002` | `SCR.0000.102.007` | Reports — Casualties tab | `i/SCR.0000.102.007.002.png` |
| `SCR.0000.102.007.003` | `SCR.0000.102.007` | Reports — Score tab | `i/SCR.0000.102.007.003.png` |
| `SCR.0000.102.006.001` | `SCR.0000.102.006` | Repair shop — Hangar with a Fighter | `i/SCR.0000.102.006.001.png` |
| `SCR.0000.102.006.002` | `SCR.0000.102.006` | Repair shop — Depot with a Tank | `i/SCR.0000.102.006.002.png` |
| `SCR.0000.102.006.003` | `SCR.0000.102.006` | Repair shop — Barracks with Infantry | `i/SCR.0000.102.006.003.png` |
| `SCR.0000.102.006.004` | `SCR.0000.102.006` | Repair shop — transport with an Infiltrator | `i/SCR.0000.102.006.004.png` |
| `SCR.0000.102.006.005` | `SCR.0000.102.006` | Repair shop — DOCK with an empty hold | `i/SCR.0000.102.006.005.png` |
| `SCR.0000.102.006.006` | `SCR.0000.102.006` | Repair shop — DOCK with a Corvette | `i/SCR.0000.102.006.006.png` |
| `SCR.0000.102.009.001` | `SCR.0000.102.009` | Upgrade menu — Gold Refinery | `i/SCR.0000.102.009.001.png` |
| `SCR.0000.102.009.002` | `SCR.0000.102.009` | Upgrade menu — Heavy Vehicle Plant / Tank | `i/SCR.0000.102.009.002.png` |
| `SCR.0000.102.009.003` | `SCR.0000.102.009` | Upgrade menu — Air Units Plant / Fighter | `i/SCR.0000.102.009.003.png` |
| `SCR.0000.102.009.004` | `SCR.0000.102.009` | Upgrade menu — Shipyard / Cargo Ship | `i/SCR.0000.102.009.004.png` |
| `SCR.0000.102.009.005` | `SCR.0000.102.009` | Upgrade menu — Light Vehicle Plant | `i/SCR.0000.102.009.005.png` |

The canonical `i/SCR.0000.001.001.png` is the Custom Scenarios capture (it is
byte-identical to `i/SCR.0000.001.001.004.png`); `i/SCR.0000.102.007.png` is
the Score tab (byte-identical to `i/SCR.0000.102.007.003.png`).

### Upgrade menu sub-views

`UpgradeMenu` (`SCR.0000.102.009`) is one team-wide screen: the `UPGRADE`
window lists every upgradable unit type, and the selected row drives the
portrait, the statistics table, the upgrade arrows and the price column
(`PopulateTeamUnitsList`, `abstractupgrademenu.cpp:412-435`). The only building
that opens it is the **Gold Refinery**, through the `buy upg` item of its unit
command menu (hotkey `1`, `UnitsManager_Popup_OnClick_BuyUpgrade`,
`units_manager.cpp:956-960`); the `U` key is the shortcut for a selected own
unit. The production plants do not open this screen — their Build button opens
the `CargoMenu` — so the Tank, Fighter, Cargo Ship and Light Vehicle Plant
variants below are rows of the shared list, not separate openings from those
buildings. The canonical `i/SCR.0000.102.009.png` frame shows the Scout row;
the five list variants are:

| Frame | Selected row | Building context | List window and upgrade rows |
|---|---|---|---|
| `i/SCR.0000.102.009.001.png` | Gold Refinery | the Gold Refinery building itself — the screen's entry building (`buy upg`) | stationary list: Depot, Dock, Hangar, Radar, Light Vehicle Plant, Habitat, Eco-Sphere, Training Hall, Gold Refinery; rows: Uses, Armor, Hits, Scan, Cost |
| `i/SCR.0000.102.009.002.png` | Tank | product of the Heavy Vehicle Plant | ground list: Scout, Surveyor, Armoured Personnel, Engineer, Constructor, Infantry, Tank, Mobile Anti-Air, Assault Gun; rows: Attack, Shots, Range, Ammo, Armor, Hits, Scan, Speed, Cost |
| `i/SCR.0000.102.009.003.png` | Fighter | product of the Air Units Plant | list window: Escort, Corvette, Submarine, Gunboat, Missile Cruiser, Sea Transport, Cargo Ship, Sea Mine Layer, Fighter; rows: Attack, Shots, Range, Ammo, Armor, Hits, Scan, Speed, Cost |
| `i/SCR.0000.102.009.004.png` | Cargo Ship | product of the Shipyard | list window: Escort, Corvette, Submarine, Gunboat, Missile Cruiser, Sea Transport, Cargo Ship, Sea Mine Layer, Fighter; rows: Cargo, Armor, Hits, Scan, Speed, Cost |
| `i/SCR.0000.102.009.005.png` | Light Vehicle Plant | the Light Vehicle Plant building | stationary list: Gold Vault, Landing Pad, Power Generator, Barracks, Depot, Dock, Hangar, Radar, Light Vehicle Plant; rows: Uses, Armor, Hits, Scan, Cost |

The same steps are the `qa/scripts/upgrade.qa` scenario. Run it with the QA
driver from `game-client/`:

```sh
cargo run -p max_app --no-default-features --example qa_run -- \
    ../qa/scripts/upgrade.qa ../qa/out/upgrade
```

### Mission Select category titles

`Screen::MissionSelect` (`SCR.0000.001.001`) draws a different title and list
per category (`MissionSelectForm::title`, `gamesetupmenu.rs:260`); the
canonical frame holds one category and the four titles are captured below. The
`New Game` button rectangles are `newgame.rs::NEW_GAME_BUTTONS` (`Training
Missions` 385,175 / `Stand Alone Missions` 385,210 / `Custom Scenarios`
385,280 / `Campaign Game` 385,315 — click the centre of each):

```qa
# From the main menu: New Game (485,189), then a category button.
click 485 189                 # New Game -> NewGameMenu
click 485 189                 # Training Missions   -> MissionSelect (Training)
assert screen=MissionSelect
shot training-missions
key ESC
click 485 224                 # Stand Alone Missions -> MissionSelect (Scenario)
shot stand-alone-missions
key ESC
click 485 329                 # Campaign Game        -> MissionSelect (Campaign)
shot campaign-game
key ESC
click 485 294                 # Custom Scenarios     -> MissionSelect (MPS single)
shot custom-scenarios
key ESC
```

Frames: `i/SCR.0000.001.001.001.png` (Training Missions),
`i/SCR.0000.001.001.002.png` (Stand Alone Missions),
`i/SCR.0000.001.001.003.png` (Campaign Game),
`i/SCR.0000.001.001.004.png` (Custom Scenarios). The hot-seat title
`Multiplayer Scenarios` is already the pre-collapse capture
`i/SCR.0000.003.004.png` (kept on disk for reference).

### Reports tabs

`ReportsMenu` (`SCR.0000.102.007`) has three tabs (`reports.rs`): `Units`
(509,71), `Casualties` (509,100), `Score` (509,129); the default is `Units`.
The canonical frame shows the Score tab; all three tabs are captured below:

```qa
# In a match: the REPT_OFF panel button (51,252 48×19) opens the Reports.
click 75 261                  # Reports panel button -> ReportMenu (Units tab)
shot reports-units
click 557 112                 # Casualties tab
shot reports-casualties
click 557 141                 # Score tab
shot reports-score
```

Frames: `i/SCR.0000.102.007.001.png` (Units),
`i/SCR.0000.102.007.002.png` (Casualties) and
`i/SCR.0000.102.007.003.png` (Score).

The same steps are the `qa/scripts/screens-subviews.qa` scenario. Run it with
the QA driver from `game-client/`:

```sh
cargo run -p max_app --no-default-features --example qa_run -- \
    ../qa/scripts/screens-subviews.qa ../qa/out/screens-subviews
```

### Repair shop with stored units

`RepairShopMenu` (`SCR.0000.102.006`) lists the units stored in one container,
one numbered slot per unit, with the per-slot `Activate`/`Reload`/`Repair`/
`Upgrade` buttons and the `… All` column of a stationary shop. A freshly
deployed container is empty, so the canonical frame shows the empty slot list;
these four frames capture the screen with a hold that really contains a unit:

| Frame | Shop | Window | Stored unit |
|---|---|---|---|
| `i/SCR.0000.102.006.png` | `DEPOT` (empty) | `DEPOTFRM`, six empty slots | — |
| `i/SCR.0000.102.006.001.png` | `HANGAR` | `HANGRFRM`, four wide slots | `FIGHTER` (Mk I Fighter 1: Hits 12/12, Ammo 4/4) |
| `i/SCR.0000.102.006.002.png` | `DEPOT` | `DEPOTFRM`, six slots | `TANK` (Mk I Tank 1: Hits 24/24, Ammo 13/13) |
| `i/SCR.0000.102.006.003.png` | `BARRACKS` | `DEPOTFRM`, six slots | `INFANTRY` (Mk I Infantry 1: Hits 8/8, Ammo 4/4) |
| `i/SCR.0000.102.006.004.png` | `CLNTRANS` (transport) | `DEPOTFRM`, six slots, only `Activate` | `COMMANDO` (Mk I Infiltrator 1: Hits 8/8, Ammo 12/12) |

The slot statistics are the oracle's `ReportStats_DrawRow` rows
(`reportstats.cpp:213-284`): the `current/base` value coloured by the ratio, the
`Hits`/`Ammo`/`Cargo` label and the `SI_*`/`EI_*` pips — the same primitive the
reports and the corner panel use. The `… All` and `Done` captions are the
oracle's `GNW_TEXT_FONT_5` (`repairshopmenu.cpp:438`), so they fit the 90×23
button. The match runs a 180 s Turn Limit: the repair shop is a full-screen
modal and `GameManager_DrawTimer` (`game_manager.cpp:2141-2191`) repaints the
live `MM:SS` countdown over it at `(524,10)`; with `No Limit` the oracle draws
nothing there. The QA clock steps with `dt = 0`, so the frame shows `03:00`.

The hold is filled through the player's own input path — the `load` item of the
unit command menu arms `CURSOR_LOAD`, a click on the passenger issues
`ORDER_MOVE_TO_UNIT`, the passenger walks/flies to the shop and the shop takes
it into the hold (`ORDER_IDLE` with the shop as parent) — not by writing the
state directly:

```qa
select type Hangar
spawn Fighter                  # QA-only: the passenger next to the shop
select type Hangar
unit-menu open
unit-menu item load
assert cursor=load
click unit Fighter             # CURSOR_LOAD: the fighter flies to the hangar
tick 200                       # the flight and the landing into the hold
select type Hangar
assert unit-storage=1          # the hold really carries one unit
unit-menu open
unit-menu item activate        # RepairShopMenu on HANGRFRM
shot repair-shop-hangar
key ESC
```

The scenario spawns the shops and their passengers into a local match (RED
human, GREEN computer, Turn Based, Turn Limit 180 s, landing site `30 22`).
Every passenger type is unique (Fighter, Tank, Infantry, Infiltrator) because the
`click unit NAME` helper resolves a type name to the newest unit of that type,
and a hold already carrying a unit keeps it in the unit lists — two shops with
the same passenger type would make that click ambiguous. The same steps are the
`qa/scripts/screens-repair-shops.qa` scenario:

```sh
cargo run -p max_app --no-default-features --example qa_run -- \
    ../qa/scripts/screens-repair-shops.qa ../qa/out/screens-repair-shops
```

### DOCK variant

A `DOCK` is a repair shop for the sea domain: its slots carry the `E_DOCK`
128×128 frame behind the armory portrait (`repairshopmenu.cpp:412-415`), so an
empty slot shows the dock frame and a stored ship its portrait over it. Only a
sea unit can be loaded (`Access_GetReceiverUnit`: `unit->IsSea() &&
other->GetUnitType() == DOCK`). The pair is captured as
`i/SCR.0000.102.006.005..006.png`:

| Frame | Shop | Window | Stored unit |
|---|---|---|---|
| `i/SCR.0000.102.006.005.png` | `DOCK` (empty) | `DEPOTFRM`, six slots, `E_DOCK` in every slot | — |
| `i/SCR.0000.102.006.006.png` | `DOCK` | `DEPOTFRM`, six slots | `CORVETTE` (Mk I Corvette 1: Hits 32/32, Ammo 14/14) |

The same steps are the `qa/scripts/screens-repair-shops-dock.qa` scenario:

```sh
cargo run -p max_app --no-default-features --example qa_run -- \
    ../qa/scripts/screens-repair-shops-dock.qa ../qa/out/screens-repair-shops-dock
```

It stands a `DOCK` on the SNOW_1 lake east of the landing site at `(37,22)`
(2×2 footprint, cells `37..38 × 22..23`) and a `CORVETTE` at `(39,22)`, opens
the empty slot list (`repair-shop-dock-empty`), then fills the hold through the
player's own `load` path and opens it again (`repair-shop-dock-loaded`). Two
runs give byte-identical PNGs.

## Suspended (out of the active map)

The Horizon lobby pair is documented but out of the active map: the two screens
are suspended with the Horizon server. Their `Screen` state and draw paths still
exist in the client, so the entries stay here with their code references; they
are not counted in the active map.

### Horizon lobby (server on hold)

The Horizon lobby is out of the active map: the Horizon server is on hold
(owner decision 2026-12-05). The two screens stay documented because their
`Screen` variants, draw paths and transport wiring exist in the client — only
the Horizon game-list and game-creation service is suspended, so a normal build
cannot reach them and they carry no frames.

| ID | Screen | Type | Code | Status |
|---|---|---|---|---|
| `SCR.0000.007` | Join List | `Screen` | `Screen::JoinList`; `list_games` game table on the `MULTGAME` join rows (Refresh/Join/Back), `ui/menu/screens.rs` | suspended |
| `SCR.0000.008` | Create Form | `Screen` | `Screen::CreateForm(CreateForm::default())`; creation fields and the 8×3 planet picker on `PLANETSE`, `draw_create_form` | suspended |

* **Reachability** — `JoinList` joins by game id through `SessionRequest`;
  `CreateForm` posts the `CreateGameParams` and enters the created game. Both
  are full-frame menu screens drawn on the `MULTGAME`/`PLANETSE` backgrounds.
  The P2P path provides the same join/create role through the `NetworkMenu`
  (`SCR.0000.003.001`), which stays active.
* **Capture plan (when the transport resumes)** — the QA driver already knows
  the screen names (`expect screen=JoinList` / `expect screen=CreateForm`) and
  ships a deterministic `QaMenuClient` whose `list_games` returns a fixed
  table, so the frames remain reproducible. What is missing is the navigation
  step: a QA `menu joinlist` (or a `shot join-list` that builds the list via
  `list_games`), then a `shot create-form` that opens the form from the join
  list (`Action::Create`).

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
* **Upgrade menu** — restored to the active map after the standard
  `AbstractUpgradeMenu` layout was ported (2026-12-14): the `UPGRADE` window,
  `DrawUnitInfo`/`DrawUnitStats` and the `I_GOLD` price column
  (`abstractupgrademenu.cpp:437-510`). The only building entry is the Gold
  Refinery's `buy upg` item (`UnitsManager_Popup_OnClick_BuyUpgrade`,
  `units_manager.cpp:956-960`); the `U` key opens the same team-wide list for a
  selected own unit. The five list rows are the sub-view frames
  `i/SCR.0000.102.009.001..005.png`.
