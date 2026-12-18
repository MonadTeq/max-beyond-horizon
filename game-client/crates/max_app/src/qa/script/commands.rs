//! The script command vocabulary and its argument enums.
//!
//! Split from `qa::script` under HR-2.2; behaviour-neutral.

use super::*;

/// `BuildMenu` screen action (P2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildCommand {
    /// `open` — open the menu for the selected builder (the `B` key).
    Open,
    /// `select N` — select a list row.
    Select(u32),
    /// `add` — factory `Build`: add the selected type to the queue.
    Add,
    /// `delete` — `Delete`: remove the selected queue element.
    Delete,
    /// `rate N` — speed 1/2/4.
    Rate(u16),
    /// `repeat` — the `Repeat` button (factory only).
    Repeat,
    /// `step N` — list arrows (N > 0 — down).
    Step(i32),
    /// `queue step N` — queue arrows.
    QueueStep(i32),
    /// `done` — `Done`/Enter: the order (`Build()`).
    Done,
    /// `path` — the engineer's `Path` button (`BLDPTH_U`, `buildmenu.cpp:343-346`):
    /// `Build()` with a forced 1×1 site selection (`event_click_path_build`).
    Path,
    /// `cancel` — `Cancel`/Esc: close without an order.
    Cancel,
    /// `place X Y` — confirm the build site in cell `X,Y` with a left click on
    /// the map (`GameManager_PathBuild`); `X Y` — the cell the player points to.
    Place(i16, i16),
    /// `place near` — confirm the site in the selected builder's cell.
    PlaceNear,
    /// `cursor X Y` — hover the mouse over a cell without a click: the ghost moves,
    /// no order is issued (`GameManager_GetBuilderUnitCursor`).
    Cursor(i16, i16),
}

/// Upgrades screen action (P6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpgradeCommand {
    /// `open` — open for the selected unit (the `U` key).
    Open,
    /// `select N` — select a row of the type list.
    Select(u32),
    /// `row N up|down` — press the upgrade arrow of row N.
    Adjust { row: u32, increase: bool },
    /// `done` — `CommitUpgradeChanges`.
    Done,
    /// `cancel` — close without changes.
    Cancel,
}

/// Research screen action (P7, `ResearchMenu`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResearchCommand {
    /// `open` — open for the selected powered-on `RESEARCH` center.
    Open,
    /// `select N` — select a topic (keyboard).
    Select(u32),
    /// `row N up|down` — the `UPGRGT`/`UPGLFT` arrow of row N.
    Row { row: u32, increase: bool },
    /// `done` — `ResearchMenu_OnClick_Done` (the allocation is applied).
    Done,
    /// `cancel` — close without changes.
    Cancel,
}

/// `Preferences`/`Setup` dialog action (`OptionsMenu`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrefsCommand {
    /// `open` — open the dialog like a player: in game by clicking the panel
    /// `Preferences` button, in the main menu — by the `Setup` item.
    Open,
    /// `toggle NAME` — a click on a checkbox (`effects`, `disable_fx`, …).
    Toggle(String),
    /// `set NAME VALUE` — a slider (click at the position) or an input field
    /// (`timer`/`endturn`/`player_name`): click on the field, clear, type, Enter.
    Set {
        /// Option name (`music_level`, `quick_scroll`, `timer`, `player_name`, …).
        name: String,
        /// Value as text.
        value: String,
    },
    /// `done` — the `Done` button (saves).
    Done,
    /// `cancel` — the `Cancel` button (restores the snapshot).
    Cancel,
    /// `help` — the `Help` button (`?`).
    Help,
}

/// Help window action (`HelpMenu`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelpCommand {
    /// `open SECTION` — open with the `?`/`Help` button of the current screen: it enters
    /// the help mode (`HelpMenu_Menu`), there is no window yet.
    Open(crate::helpmenu::HelpSection),
    /// `entry NAME` — a click on the center of the `NAME` entry from `help.json` (the real
    /// path of choosing an entry by coordinates).
    Entry(String),
    /// `click X Y` — a click on a frame point in help mode.
    Click(i32, i32),
    /// `page up|down` — `PageUp`/`PageDown`.
    PageUp,
    /// `page down`.
    PageDown,
    /// `up`/`down` — one line.
    Up,
    /// `down` — one line.
    Down,
    /// `keys` — the `Keys` button (`GAME_SCREEN_SETUP`).
    Keys,
    /// `done`/`ok` — `Done`/`Enter`: close the window, return to the mode.
    Done,
    /// `close`/`cancel` — exit the help mode (`Esc` in the mode/`Ctrl-Esc`).
    Close,
}

/// Mine extraction allocation dialog action (C++ `AllocMenu`, `ALLOCFRM`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllocateCommand {
    /// `open` — open the dialog for the selected mine (the `allocate` menu item).
    Open,
    /// `select raw|fuel|gold` — select a section (Rust client keyboard).
    Select(max_core::alloc::MiningKind),
    /// `set N` / `set raw|fuel|gold N` — the absolute extraction level (a click on
    /// the bar, `OnClick*Bar`).
    Set {
        /// Resource; `None` — the one selected in the dialog.
        kind: Option<max_core::alloc::MiningKind>,
        /// Target number of extraction units in the complex.
        level: i32,
    },
    /// `row raw|fuel|gold up|down` (or `up`/`down` for the selected section) —
    /// the `LFARO_OF`/`RTARO_OF` arrows.
    Adjust {
        /// Resource; `None` — the one selected in the dialog.
        kind: Option<max_core::alloc::MiningKind>,
        /// `+1` (right arrow) or `−1` (left).
        increase: bool,
    },
    /// `done` — `Done`/`Enter`: close (the values are already applied) and broadcast
    /// `ORDER_NEW_ALLOCATE` (08/P5).
    Done,
    /// `cancel`/`close` — `Esc`: the same as `done` (in C++ there is no separate `Cancel`,
    /// `Esc` and `KP_Enter` are the same exit of `AllocMenu::Run`).
    Cancel,
}

/// X-FER window action (C++ `TransferMenu`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferCommand {
    /// `amount N` — set the bar value (like a click on the bar).
    Amount(i32),
    /// `right`/`inc` — `+1` (the `XFRRGT` button).
    Right,
    /// `left`/`dec` — `−1` (the `XFRLFT` button).
    Left,
    /// `done` — `Done`/`Enter` (order 08/P3 `ORDER_TRANSFER`).
    Done,
    /// `cancel` — `Esc` (without an order).
    Cancel,
    /// `help` — `?`/`Shift+/` (`TRANSFER_SETUP`).
    Help,
}

/// Action of the selected unit command menu (C++ `GameManager_PopupButtons`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitMenuCommand {
    /// `open` — a repeated click on the selected unit (the real trigger).
    Open,
    /// `item NAME` — a click on the item button (label or position character).
    Item(String),
    /// `key CHAR` — the item hotkey (`GameManager_ProcessPopupMenuInput`).
    Key(char),
    /// `close` — `Esc`.
    Close,
}

/// Action of bringing a ready unit out of a factory/transport (`launch`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchCommand {
    /// `near` — a cell next to the container (`TaskActivate` iteration order).
    Near,
    /// `grid X Y` — exactly the specified map cell.
    Grid(i16, i16),
}

/// Building self-destruct dialog action (`UnitsManager_SelfDestructMenu`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelfDestructCommand {
    /// `arm` — press `Arm` (start `SLFDOPN1..6`).
    Arm,
    /// `ok` — press `OK` after the animation (`ORDER_EXPLODE`).
    Ok,
    /// `cancel` — `Cancel`/`Esc` (no order).
    Cancel,
    /// `advance N` — advance the visual clock by N ms.
    Advance(u32),
}

/// Landing point selection screen action (`GameManager_SelectSite`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LandingCommand {
    /// `click X Y` — a click on the frame (moves the cursor).
    Click(i32, i32),
    /// `grid X Y` — a click on a cell of the 112×112 map.
    Grid(i16, i16),
    /// `done` — confirm the point (Enter/`Done`).
    Done,
    /// `cancel` — cancel the selection (Esc).
    Cancel,
}

/// Desync popup action (`DesyncMenu`, `desyncmenu.cpp`) — QA-only entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesyncCommand {
    /// `open` — open the popup like a confirmed CRC-45 mismatch.
    Open,
    /// `restart` — the `Restart` choice (Enter / packet 51).
    Restart,
    /// `quit` — the `Quit` choice (Esc).
    Quit,
}

/// In-game chat window action (`ChatMenu`, `chatmenu.cpp`) — QA-only entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatWindowCommand {
    /// `open` — open the `CHATWNDO` window like the Chat panel button does.
    Open,
}

/// Target of the `center` command (camera only, no click, no order).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CenterTarget {
    /// The base of a team: the centroid of its stationary structures (all its
    /// units when it owns none).
    Team(u8),
    /// An explicit map cell.
    Grid(i16, i16),
}

/// One script command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// `click X Y` — the left button in frame pixels.
    Click(i32, i32),
    /// `click unit NAME` — a left click on a player unit with this name **without**
    /// checking the selection (cursor modes x-fer/repair/reload).
    ClickUnit(String),
    /// `click enemy NAME [team TEAM] [near viewport]` — a left click on a foreign
    /// unit with this name: with an own unit selected it is an attack order
    /// (`GameManager_ClickUnit`).
    ///
    /// * `team TEAM` — only a unit of that team;
    /// * `near viewport` — only a unit visible in the current map viewport; the
    ///   camera does not move and the click goes to the cell where the unit is
    ///   drawn, so the frame shows exactly what was clicked.
    ClickEnemy {
        /// UFN (`Mining Station`) or the variant's `Debug` name (`MiningStation`).
        name: String,
        /// Restrict the candidates to one team (`RED`/`GREEN`/`BLUE`/`GRAY` or `0..3`).
        team: Option<u8>,
        /// `near viewport`: pick a unit drawn in the current viewport, no camera move.
        near_viewport: bool,
    },
    /// `rclick X Y` — the right button (select/inspect; cancel of the order modes).
    RightClick(i32, i32),
    /// `key NAME` — a key (`ENTER`, `ESC`, `T`, …).
    Key(Key),
    /// `type "text"` — printable characters into the current screen/line.
    Type(String),
    /// `wait N` — up to N frames until the game is ready for input.
    Wait(u32),
    /// `wait firing` — run frames until the selected unit shows the firing
    /// frame (`firing_recoil_frames > 0`, `UnitInfo::PrepareFire`), otherwise
    /// an error. Removes the scenario's dependence on the exact number of aiming ticks:
    /// the recoil lasts only 3 frames (`firing_recoil_frames`), and a fixed
    /// `tick N` hits it only with an unchanged number of `AimAtTarget` steps.
    WaitFiring,
    /// `tick N` — exactly N game loop frames.
    Tick(u32),
    /// `anim N` — advance only the **visual** clock by N ms of real
    /// time (frame-by-frame builder animation, building "growth") without
    /// simulation ticks. Needed to take deterministic animation frames
    /// (`dt > 0`), while `tick`/`wait` always go with `dt = 0`.
    Anim(u32),
    /// `mem` — write the current process RSS into the log (P4 soak, TC-1108).
    Mem,
    /// `shot NAME` — a PNG of the frame into the output directory.
    Shot(String),
    /// `assert …`.
    Assert(Assertion),
    /// `save FILE` — the `MXLS` container (`App::write_local_save`).
    Save(String),
    /// `save_v70 FILE` — a real V70 save of the current match
    /// (`GameState::to_save_bytes`, P3).
    SaveV70(String),
    /// `save_v70 --recipe FILE` — a QA fixture: the save is written to
    /// `qa/saves/FILE` (the manifest name), its state digest is recomputed and
    /// pinned back into `qa/saves/manifest.json`.
    SaveV70Recipe(String),
    /// `load FILE` — a local match from a V70 save (`App::start_local_game_from_save`).
    Load(String),
    /// `exit` — stop the script (success).
    Exit,
    /// `menu new_game|multiplayer|hot_seat|join`.
    Menu(MenuTarget),
    /// `setup done|cancel|random`.
    Setup(SetupAction),
    /// `players SLOT human|computer|none`.
    Players {
        /// Team slot `0..=3`.
        slot: u8,
        /// Who controls it.
        kind: TeamKind,
    },
    /// `builtin_ai SLOT` — QA-only: put the built-in AI on a `Computer` slot (the
    /// engine fallback; the setup screen itself always assigns `bt-tree`).
    BuiltinAi {
        /// Team slot `0..=3`.
        slot: u8,
    },
    /// `ai_only on|off` — QA-only: allow a match with no human slots (all-AI
    /// observation). Must be set on the `Players` screen before `setup done`.
    AiOnly(bool),
    /// `ai_rounds N` — run N full rounds of an all-AI match (both slots are led by
    /// external drivers) to the next round boundary. Fails on a game end or on a
    /// round that does not close within the frame limit.
    AiRounds(u32),
    /// `snapshot NAME` — a full GUI frame (`frames/NAME.png`) plus the base crops of
    /// every playing team (`bases/NAME-<team>.png`), recorded in the observation log.
    Snapshot(String),
    /// `ai_report` — write `log.md` and `summary.txt` of the recorded all-AI rounds
    /// into the output directory.
    AiReport,
    /// `select X Y` — a left click at a frame point + selection check.
    Select(i32, i32),
    /// `select unit N` — a left click on the N-th mobile player unit.
    SelectUnit(u32),
    /// `select last` — a click on the newest player unit (e.g. a factory just
    /// completed — it is not "mobile", so `select unit` does not
    /// fit).
    SelectLast,
    /// `select type NAME` — a click on a player unit with this name (`BuildMenu`
    /// shows the same names: «Training Hall», «Mining Station», …).
    SelectType(String),
    /// `move X Y` — a right click at a frame point + order check.
    Move(i32, i32),
    /// `move grid X Y` — a right click on a map cell.
    MoveGrid(i16, i16),
    /// `move near` — an order to an adjacent free cell of the selected unit.
    MoveNear,
    /// `move near refused` — a right click on an adjacent cell **without** an order:
    /// a refusal is expected (`CURSOR_UNIT_NO_GO`, a builder in `BUILD_IN_PROGRESS`).
    MoveNearRefused,
    /// `hover grid X Y` — move the pointer to the center of a map cell without a
    /// click: the hover pick and the bottom description strip follow the pointer
    /// exactly as for a live mouse (`game_manager.cpp:4215-4235`).
    HoverGrid(i16, i16),
    /// `hover center` — move the pointer to the center of the map viewport
    /// (after a camera command such as `select`/`click enemy` this hovers the
    /// centered cell) without a click.
    HoverCenter,
    /// `center team BLUE` / `center grid X Y` — place the camera on a team base
    /// (the centroid of its buildings) or on an explicit cell. Presentation only:
    /// no click, no selection, no order.
    Center(CenterTarget),
    /// `burst NAME N` / `burst N` — capture N consecutive animation frames of the
    /// visual clock (steps of 1/60 s) without simulation ticks. `NAME-00.png` …
    /// `NAME-(N-1).png`; without a name the prefix is numbered automatically.
    Burst {
        /// Frame-name prefix (`t05-build`); `None` — an automatic `burst-NN`.
        name: Option<String>,
        /// Number of frames to capture.
        frames: u32,
    },
    /// `nofow on|off` — the debug observation mode `GameManager_AllVisible`
    /// (`--no-fow`): draw every unit and the minimap without the fog of war.
    /// Presentation only; the simulation state is untouched.
    NoFow(bool),
    /// `launch near` / `launch grid X Y` — bringing a ready unit out of a factory:
    /// a right click on the adjacent cell gives `ORDER_ACTIVATE` **to the factory**
    /// (`CURSOR_ACTIVATE`, `game_manager.cpp:6918-6926`), and
    /// `UnitsManager_ActivateUnit` launches the unit.
    Launch(LaunchCommand),
    /// `end_turn` — the End Turn button + AI turns until ready for input.
    EndTurn,
    /// `mobilize buy|buy N|delete|step N|done|cancel`.
    Mobilize(MobilizeAction),
    /// `landing click X Y|grid X Y|done|cancel`.
    Landing(LandingCommand),
    /// `build open|select N|add|delete|rate N|repeat|step N|queue step N|done|cancel`.
    Build(BuildCommand),
    /// `upgrade open|select N|row N up|down|done|cancel`.
    Upgrade(UpgradeCommand),
    /// `research open|select N|row N up|down|done|cancel`.
    Research(ResearchCommand),
    /// `help SECTION|page up|page down|up|down|keys|done|close`.
    Help(HelpCommand),
    /// `unit-menu open|item NAME|key CHAR|close` — the unit command menu.
    UnitMenu(UnitMenuCommand),
    /// `allocate open|select R|set N|row R up|down|done|cancel` — the mine
    /// extraction allocation dialog (C++ `AllocMenu`).
    Allocate(AllocateCommand),
    /// `transfer amount N|right|left|done|cancel|help` — the X-FER window
    /// (C++ `TransferMenu`).
    Transfer(TransferCommand),
    /// `prefs open|toggle NAME|set NAME N|done|cancel|help` — the
    /// `Preferences`/`Setup` (C++ `OptionsMenu`).
    Prefs(PrefsCommand),
    /// `spawn NAME` / `spawn enemy NAME` — place a unit on a free cell
    /// next to the selected one (or in the map center). QA-only: checking menu items
    /// (`load`/`steal`/`disable`/`remove`/bulldozer) that require units
    /// unavailable in mobilization.
    Spawn {
        /// Foreign team (by default — the player team).
        enemy: bool,
        /// Type name — the UFN (`Tank`, `Armoured Personnel Carrier`, …) or the
        /// variant's `Debug` name (`Tank`, `ArmouredPersonnelCarrier`).
        name: String,
    },
    /// `spawn at X Y NAME` — QA-only: place a unit **in the specified cell**
    /// (to check complex merging by connectors: `ADUMP` right next to
    /// a mine).
    SpawnAt {
        /// Map cell.
        x: i16,
        /// Map cell.
        y: i16,
        /// Type name.
        name: String,
    },
    /// `selfdestruct arm|ok|cancel` — the `UnitsManager_SelfDestructMenu` dialog.
    SelfDestruct(SelfDestructCommand),
    /// `complex raw N` — QA-only: raw stock of the selected unit's complex
    /// (needed to check `Upg. All`).
    ComplexRaw(i32),
    /// `complex fuel N` — QA-only: fuel stock of the selected unit's complex
    /// (C++ `Complex::Transfer(0, N, 0)`), e.g. to check the
    /// power supply of `POWGEN`/`POWERSTN`.
    ComplexFuel(i32),
    /// `complex gold N` — QA-only: the complex gold stock
    /// (`Complex::Transfer(0, 0, N)`).
    ComplexGold(i32),
    /// `teamvalues NAME ATTR VALUE` — QA-only: the current value of a team attribute
    /// (the upgrade is available when `current` is above `base`).
    TeamValues {
        /// Type name (`Power Station`, …).
        name: String,
        /// Attribute name (`hits`, `attack`, …).
        attribute: String,
        /// New value.
        value: i32,
    },
    /// `credits N` — QA-only: the local team treasury (`TeamUnits::gold`).
    ///
    /// Stands in for gold earned in the match (a gold refinery, `unitinfo.cpp:2918-2922`)
    /// when a scenario needs a gold-spending menu right after landing: the starting
    /// deposit is burned at landing, so the treasury starts at zero.
    Credits(u32),
    /// `multiplayer setup` — QA-only: stamp the running two-human match as a
    /// `MISSION_CATEGORY_MULTI` (`.mlt`) host+guest session for the fixture bank.
    ///
    /// The offline driver cannot open the network host (`QaRunner` rejects a
    /// `StartSession`), so the `.mlt` fixture is produced from the same
    /// host+guest team setup the host advertises: two human teams, turn based,
    /// both landed. Only the save header type changes; the map, the units and
    /// the turn are exactly the ones the recipe played.
    MultiplayerSetup,
    /// `desync open|restart|quit` — the in-session desync popup (`DesyncMenu`).
    ///
    /// The offline driver has no network match, so the QA command opens the same
    /// popup a confirmed CRC-45 mismatch would (`DesyncMenu_Menu`) and feeds the
    /// choices a player can make. It is presentation only: no simulation state is
    /// touched.
    Desync(DesyncCommand),
    /// `chat open` — the in-game chat window (`CHATWNDO`).
    ///
    /// The oracle opens it from the Chat button in a network match; the offline
    /// driver has no network match, so the command opens the same window for the
    /// inventory frame. Presentation only.
    ChatWindow(ChatWindowCommand),
}
