//! Script value types: comparisons, screens, phases and menu targets.
//!
//! Split from `qa::script` under HR-2.2; behaviour-neutral.

/// Comparison operator in `assert`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmp {
    /// `=`
    Eq,
    /// `>=`
    Ge,
    /// `<=`
    Le,
    /// `>`
    Gt,
    /// `<`
    Lt,
}

impl Cmp {
    /// Check `left <op> right`.
    pub fn test(self, left: i64, right: i64) -> bool {
        match self {
            Self::Eq => left == right,
            Self::Ge => left >= right,
            Self::Le => left <= right,
            Self::Gt => left > right,
            Self::Lt => left < right,
        }
    }

    /// Operator character (for the log/error messages).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Eq => "=",
            Self::Ge => ">=",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Lt => "<",
        }
    }
}

/// Screen name in `assert screen=…`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenName {
    /// `Screen::MainMenu`.
    MainMenu,
    /// `Screen::JoinList`.
    JoinList,
    /// `Screen::CreateForm`.
    CreateForm,
    /// `Screen::MultiplayerMenu`.
    MultiplayerMenu,
    /// `Screen::NetworkMenu` — the Multiplayer Setup Menu (`MULTGAME`).
    NetworkMenu,
    /// `Screen::NewGameMenu` — the `New Game` submenu (`menu_new_game_menu_loop`).
    NewGameMenu,
    /// `Screen::MissionSelect` — the `GameSetupMenu` mission list.
    MissionSelect,
    /// `Screen::Introduction` (MVE video placeholder).
    Introduction,
    /// `Screen::Credits` (credits scrolling).
    Credits,
    /// `Screen::LocalSetup` on the Options screen.
    Options,
    /// `Screen::LocalSetup` on the Planet screen.
    Planet,
    /// `Screen::LocalSetup` on the Players screen.
    Players,
    /// `Screen::LocalSetup` on the Clan screen.
    Clan,
    /// Any `Screen::LocalSetup` screen (whichever of the three).
    LocalSetup,
    /// `Screen::PreGame` — mobilization (`CargoMenu`).
    Mobilize,
    /// `Screen::PreGame` — landing point selection (`GameManager_SelectSite`).
    Landing,
    /// `Screen::GameOver`.
    GameOver,
    /// `Screen::MissionStory` — the campaign intro/victory/defeat story screen
    /// (`menu_draw_mission_story_screen`).
    Story,
    /// `Screen::Preferences` — the `OptionsMenu` dialog in the menu (`Setup`).
    Preferences,
    /// `Screen::SaveLoad` — the `SaveLoadMenu` (`LOADPIC`) as a screen, e.g. the
    /// main-menu `Load Hot Seat Game`.
    SaveLoad,
    /// `Screen::InSession` (a match is in progress).
    InGame,
    /// `Screen::Help` — the modal help window.
    Help,
}

impl ScreenName {
    /// Name parsing (case does not matter).
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "mainmenu" | "main_menu" | "main" => Some(Self::MainMenu),
            "joinlist" | "join_list" | "join" => Some(Self::JoinList),
            "createform" | "create_form" | "create" => Some(Self::CreateForm),
            "multiplayermenu" | "multiplayer_menu" | "multiplayer" => Some(Self::MultiplayerMenu),
            "networkmenu" | "network_menu" | "lobby" | "network" => Some(Self::NetworkMenu),
            "newgamemenu" | "new_game_menu" | "newgame" | "new_game" => Some(Self::NewGameMenu),
            "missionselect" | "mission_select" | "missions" | "gamesetup" | "game_setup" => {
                Some(Self::MissionSelect)
            }
            "introduction" | "intro" => Some(Self::Introduction),
            "credits" | "titres" => Some(Self::Credits),
            "options" => Some(Self::Options),
            "planet" | "planets" => Some(Self::Planet),
            "players" => Some(Self::Players),
            "clan" | "clans" => Some(Self::Clan),
            "localsetup" | "local_setup" | "setup" => Some(Self::LocalSetup),
            "mobilize" | "mobilization" | "cargo" => Some(Self::Mobilize),
            "landing" | "siteselect" | "site_select" => Some(Self::Landing),
            "gameover" | "game_over" | "winloss" => Some(Self::GameOver),
            "story" | "missionstory" | "mission_story" | "storyscreen" => Some(Self::Story),
            "preferences" | "prefs" => Some(Self::Preferences),
            "saveload" | "save_load" | "loadmenu" | "load_menu" | "save_menu" => {
                Some(Self::SaveLoad)
            }
            "ingame" | "in_game" | "session" => Some(Self::InGame),
            "help" | "helpmode" | "help_mode" => Some(Self::Help),
            _ => None,
        }
    }

    /// Canonical name (as in the log).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MainMenu => "MainMenu",
            Self::JoinList => "JoinList",
            Self::CreateForm => "CreateForm",
            Self::MultiplayerMenu => "MultiplayerMenu",
            Self::NetworkMenu => "NetworkMenu",
            Self::NewGameMenu => "NewGameMenu",
            Self::MissionSelect => "MissionSelect",
            Self::Introduction => "Introduction",
            Self::Credits => "Credits",
            Self::Options => "Options",
            Self::Planet => "Planet",
            Self::Players => "Players",
            Self::Clan => "Clan",
            Self::LocalSetup => "LocalSetup",
            Self::Mobilize => "Mobilize",
            Self::Landing => "Landing",
            Self::GameOver => "GameOver",
            Self::Story => "MissionStory",
            Self::Preferences => "Preferences",
            Self::SaveLoad => "SaveLoad",
            Self::InGame => "InGame",
            Self::Help => "Help",
        }
    }
}

/// Local match phase in `assert phase=…`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhaseName {
    /// Human turn.
    PlayerTurn,
    /// Computer turn (whichever team).
    AiTurn,
    /// Transition to the next team.
    Advancing,
    /// The match is over.
    Finished,
}

impl PhaseName {
    /// Name parsing (case does not matter).
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "playerturn" | "player_turn" | "player" => Some(Self::PlayerTurn),
            "aiturn" | "ai_turn" | "ai" => Some(Self::AiTurn),
            "advancing" | "next" => Some(Self::Advancing),
            "finished" | "over" => Some(Self::Finished),
            _ => None,
        }
    }

    /// Canonical name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PlayerTurn => "PlayerTurn",
            Self::AiTurn => "AiTurn",
            Self::Advancing => "Advancing",
            Self::Finished => "Finished",
        }
    }
}

/// State check in `assert`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Assertion {
    /// `assert turn=N` / `turn>=N`: the turn counter.
    Turn(Cmp, i32),
    /// `assert team=N|RED|GREEN|BLUE|GRAY`: whose turn it is (`active_turn_team`).
    Team(u8),
    /// `assert units>=N`: the number of units in the state.
    Units(Cmp, u32),
    /// `assert screen=NAME`: the current screen.
    Screen(ScreenName),
    /// `assert phase=NAME`: the local match phase.
    Phase(PhaseName),
    /// `assert notice=TEAM|none`: the «Begin turn» window (M-HS) is open for the team.
    Notice(Option<u8>),
    /// `assert victory`: the match ended with a human victory.
    Victory,
    /// `assert defeat`: the match ended with a defeat.
    Defeat,
    /// `assert selected`: a mobile player unit is selected.
    Selected,
    /// `assert preview`: the selected unit has a non-empty path preview
    /// (the green HUD route after RMB).
    Preview,
    /// `assert missile-line`: a flying projectile (`MISSILE_UNIT` with `AirPath`) stands
    /// on the **pixel line** from the launch point to the target
    /// (`AirPath::Execute`, `airpath.cpp:219-242`; deviation ≤ 1.5 px).
    /// Catches the "projectile goes by cells in an 8-direction route" regression.
    MissileLine,
    /// `assert log=TEXT`: the HUD log has a line with `TEXT` (e.g.
    /// `assert log=Move:` after an RMB order).
    Log(String),
    /// `assert unit-pos=X,Y`: the selected unit stands in cell `(X, Y)`.
    UnitPos(i16, i16),
    /// `assert angle=N`: the hull angle of the selected unit (0..7, 0 = north).
    ///
    /// This is a simulation field (`UnitInfo::angle`): when moving it changes
    /// at route steps via `Paths_GetAngle` (see `GroundPath::Execute` /
    /// `GroundPath::UpdateUnitAngle`).
    Angle(u8),
    /// `assert build=open|closed`: whether `BuildMenu` is open (P2).
    BuildOpen(bool),
    /// `assert build-site=open|closed`: whether build site selection is in progress
    /// (`ORDER_STATE_SELECT_SITE`).
    BuildSiteOpen(bool),
    /// `assert build-site=valid|invalid`: whether the cell under the cursor is valid in
    /// the site selection mode (`CURSOR_MAP2`/`CURSOR_UNIT_NO_GO`).
    BuildSiteValid(bool),
    /// `assert build-center=yes|no`: whether the builder sprite stands exactly in the center
    /// of the 2×2 tape (`PositionInTape` + `OffsetDrawZones`, 32 px).
    BuildCenter(bool),
    /// `assert site-pos=X,Y`: the cell of the construction site tape (`LRG/SMLTAPE`).
    SitePos(i16, i16),
    /// `assert builder=inside|outside`: whether the builder (its cell) stands inside
    /// the bounds of its parent building. `inside` — the site is still occupied
    /// by the builder, `outside` — it has left it (`PositionInTape` LEAVE +
    /// `ActivateEngineer` → `ORDER_MOVE`).
    BuilderInside(bool),
    /// `assert build-ready=yes|no`: whether the player has a completed building
    /// waiting for the builder to leave (`ORDER_IDLE`/`ORDER_STATE_BUILDING_READY`).
    BuildReady(bool),
    /// `assert factory-ready=yes|no`: the selected factory waits for a ready
    /// unit to be brought out (`ORDER_BUILD`/`ORDER_STATE_UNIT_READY`, `SpawnNewUnit`,
    /// `unitinfo.cpp:3489-3520`).
    FactoryReady(bool),
    /// `assert unit-stored=NAME|none`: the selected factory has a unit of this
    /// type **inside** (`ORDER_IDLE`/`ORDER_STATE_STORE`, `parent` — the factory);
    /// `none` — there is no ready unit in the factory.
    UnitStored(Option<String>),
    /// `assert endturn=pressed|normal`: the look of the End Turn button.
    ///
    /// C++ `GameManager_UpdateGui` (`game_manager.cpp:2437-2481`) calls
    /// `GameManager_MenuClickEndTurnButton(rest_state)` by the active team type:
    /// `TEAM_TYPE_PLAYER` → released, `TEAM_TYPE_COMPUTER` → pressed
    /// (`SetRestState(true)`) until the end of the opponents' turns.
    EndTurnPressed(bool),
    /// `assert endturn-frames<N`: how many frames the last `end_turn` took
    /// (turn transition + AI turns). A hung AI turn hits
    /// `LOCAL_AI_TICK_LIMIT` (12 000) — the threshold catches such a regression.
    EndTurnFrames(Cmp, u32),
    /// `assert hint=TEXT|none`: the hint above the map
    /// (`MessageManager_DrawMessage` for the selected builder); the comparison is a
    /// substring, case-insensitive.
    Hint(Option<String>),
    /// `assert upgrade=open|closed`: whether the upgrades screen is open (P6).
    UpgradeOpen(bool),
    /// `assert research-menu=open|closed`: whether the research screen is open (P7).
    ResearchMenuOpen(bool),
    /// `assert unit-menu=open|closed`: whether the unit command menu is open (C++
    /// `GameManager_PopupButtons`).
    UnitMenuOpen(bool),
    /// `assert unit-stats=open|closed`: whether the unit statistics window
    /// (`UnitStats_Menu`, `STATS`) is open.
    UnitStatsOpen(bool),
    /// `assert unit-menu-item=NAME`: the item is in the menu and enabled.
    UnitMenuItem(String),
    /// `assert unit-menu-disabled=NAME`: the item exists but is disabled (the mechanics are
    /// not ported).
    UnitMenuDisabled(String),
    /// `assert unit-menu-enabled=NAME`: the menu item exists and is enabled.
    UnitMenuEnabled(String),
    /// `assert cursor=load|steal|disable|repair|reload|transfer|none`: the cursor
    /// mode of the selected unit (C++ `UnitInfo::cursor`).
    CursorMode(String),
    /// `assert targeting=on|off`: the targeting mode (`targeting_mode`).
    Targeting(bool),
    /// `assert self-destruct=open|closed`: the `UnitsManager_SelfDestructMenu` dialog.
    SelfDestructOpen(bool),
    /// `assert pause=open|closed`: the `Alt+P` pause dialog (`PauseMenu_Menu`).
    PauseOpen(bool),
    /// `assert unit-order=NAME`: the selected unit's order (`ORDER_*`).
    UnitOrder(max_core::enums::UnitOrder),
    /// `assert research-alloc attack=N`: how many centers are assigned to the topic.
    ResearchAlloc(max_core::enums::ResearchTopic, Cmp, u32),
    /// `assert help=open|closed`: whether the help window is open (P7).
    HelpOpen(bool),
    /// `assert help-section=cargo|planet|newgame|options|…`: the window section.
    HelpSection(crate::helpmenu::HelpSection),
    /// `assert help-entry=NAME`: the `help.json` entry shown in the window.
    HelpEntry(String),
    /// `assert help-row>=N`: the first visible line of the help window.
    HelpRow(Cmp, u32),
    /// `assert gold>=N`: the local team's gold.
    Gold(Cmp, u32),
    /// `assert research attack>=1`: the research topic level (P6).
    ResearchLevel(max_core::enums::ResearchTopic, Cmp, u32),
    /// `assert unit=NAME`: the player has a unit with this name (P2: the unit/building
    /// appeared after production turns).
    UnitType(String),
    /// `assert unit-count NAME>=N`: units of this type on the map (the name is as in
    /// `spawn`: `RocketSmoke`, `Rocket`, `TorpedoBubble`, …).
    UnitCount(String, Cmp, u32),
    /// `assert firing=on|off`: the selected unit shows the firing frame
    /// (`UnitInfo::PrepareFire`/`ProgressFire`, `firing_recoil_frames > 0`).
    Firing(bool),
    /// `assert building=on|off`: the selected mobile builder has construction
    /// in progress (`ORDER_BUILD`, a site on the map).
    Building(bool),
    /// `assert trail=on|off`: the map has projectile trail particle units
    /// (`RKTSMOKE`/`TRPBUBLE`, `Paths_DrawMissile`).
    Trail(bool),
    /// `assert site=large|small|none`: the construction site in the world — tape+cones
    /// (+slab) in one cell; `none` — neither tape nor cones for the player
    /// team (after completion the slab under the building remains and does not interfere).
    ConstructionSite(Option<bool>),
    /// `assert site=drawn`: the site decals **are drawn** in the current frame —
    /// each (tape, cones, slab) yields its pixels. The `IsRelevant` check
    /// (`unitinfogroup.cpp:59`): a unit with `ORDER_IDLE` is not drawn.
    ConstructionSiteDrawn,
    /// `assert digest=HEX`: CRC16 of the state snapshot (`App::digest`).
    Digest(u16),
    /// `assert resource-icons=N`: how many cells with a survey marker are drawn
    /// (`Survey_RenderMarkers`): every surveyed cell — a known deposit (`*MK1..16`)
    /// or the `*MK0` circle of an explored cell without a resource.
    ResourceIcons(Cmp, u32),
    /// `assert survey-overlay=yes|no`: whether showing resource icons is enabled
    /// (`GameManager_RenderSurveyIndicator`: the SURVEY button or the selected
    /// scout).
    SurveyOverlay(bool),
    /// `assert unit-selector=yes|no`: whether the selected unit indicator is drawn
    /// (`GameManager_DrawUnitSelector`).
    UnitSelector(bool),
    /// `assert panel=NAME:on|off`: a 3×3 toggle of the left panel
    /// (`CTInfo::display_button_*`, `GameManager_MenuClick*Button`,
    /// `game_manager.cpp:3800-3990`). `NAME` — `survey`, `status`, `colors`,
    /// `hits`, `ammo`, `range`, `scan`, `grid`, `names`.
    PanelToggle(crate::panels::PanelButton, bool),
    /// `assert caption=NAME:up|down`: the **pixels** of the button caption —
    /// `Button::SetCaption` bakes `FontColor(0xA2, 0xA7, 0xE6)` into the up
    /// picture and `FontColor(0xA2, 0xA3, 0x24)` into the down one
    /// (`game_manager.cpp:7840-7845`, `button.cpp:412-449`). `down` is the
    /// checked/pressed picture of a toggle: its shadow must be the green `0x24`,
    /// not the released `0xE6`. This is a point check of the label area, so a
    /// wrong caption colour cannot hide under the global 1 % drift threshold.
    CaptionColor(crate::panels::PanelButton, bool),
    /// `assert overlay>=N`: how many pixels of the 3×3 button overlays are drawn in
    /// the current frame (`crate::overlays`, `RenderStats::overlay_pixels`).
    OverlayPixels(Cmp, u32),
    /// `assert cargo-mode=buy|upgrade`: the `CargoMenu` list mode.
    CargoMode(bool),
    /// `assert cargo-types=N`: the length of the type list (15 in buy mode).
    CargoTypes(Cmp, u32),
    /// `assert cargo-credits>=N`: the remaining credits in `CargoMenu`.
    CargoCredits(Cmp, u32),
    /// `assert cargo-description>=N`: the description length of the selected type
    /// (`Unit::GetDescription()`, characters).
    CargoDescription(Cmp, u32),
    /// `assert cargo-stat-icons>=N`: the number of pips icons in the statistics table
    /// of the selected type (`UnitStats_DrawStats`).
    CargoStatIcons(Cmp, u32),
    /// `assert cargo-portrait=yes|no`: whether the selected type has a big image
    /// portrait `P_*` (`Unit::GetPortrait()`).
    CargoPortrait(bool),
    /// `assert alloc=open|closed`: whether the extraction allocation dialog is open
    /// (C++ `AllocMenu`).
    AllocOpen(bool),
    /// `assert alloc-raw=N`: raw extraction in the mine complex (`production.raw`).
    AllocRaw(Cmp, i32),
    /// `assert alloc-fuel=N`.
    AllocFuel(Cmp, i32),
    /// `assert alloc-gold=N`.
    AllocGold(Cmp, i32),
    /// `assert alloc-free=N`: free extraction units
    /// (`production.free_capacity`).
    AllocFree(Cmp, i32),
    /// `assert complex-raw=N`: the complex raw stock (`Complex::raw`).
    ComplexRaw(Cmp, i32),
    /// `assert complex-fuel=N`: the complex fuel stock.
    ComplexFuel(Cmp, i32),
    /// `assert complex-gold=N`: the complex gold stock.
    ComplexGold(Cmp, i32),
    /// `assert transfer=open|closed`: whether the X-FER window is open (`TransferMenu`).
    TransferOpen(bool),
    /// `assert transfer-amount=N`: the current bar value (signed; plus —
    /// from the unit into the complex, minus — back).
    TransferAmount(Cmp, i32),
    /// `assert unit-storage=N`: the `storage` of the selected unit (cargo by its type).
    UnitStorage(Cmp, i32),
    /// `assert prefs=open|closed`: the `Preferences`/`Setup` dialog is open (in the menu —
    /// `Screen::Preferences`, in game — the modal window `App::preferences_dialog`).
    PrefsOpen(bool),
    /// `assert prefs-value NAME=N`: the option value in the open dialog.
    PrefsValue(crate::preferences::PrefKey, Cmp, i32),
    /// `assert prefs-text NAME=VALUE`: the string option value in the dialog
    /// (`player_name`, `host_address`).
    PrefsText(crate::preferences::PrefKey, String),
    /// `assert prefs-effects=on|off`: the application `settings["effects"]`.
    PrefsEffects(bool),
    /// `assert prefs-sound=on|off`: the sound flag (`!disable_fx`).
    PrefsSound(bool),
    /// `assert prefs-audio=on|off`: the actual state of the audio layer
    /// (`AudioPlayer::enabled`), i.e. the flag reached the audio.
    PrefsAudio(bool),
    /// `assert lobby=host|join`: the mode of the Multiplayer Setup Menu
    /// (`NetworkMenu::is_host_mode`).
    LobbyMode(crate::networkmenu::NetworkMenuMode),
    /// `assert lobby-players=N`: occupied team jars (`remote_player_count`).
    LobbyPlayers(Cmp, u32),
    /// `assert lobby-jar=N:player|remote|computer|closed`: the occupant of a jar.
    LobbyJar(usize, crate::networkmenu::TeamSlotKind),
    /// `assert lobby-control=start|ready:on|off|absent`: the `Start` (host) and the
    /// `Ready` (client) button states — `networkmenu.cpp:864-873`.
    LobbyControl(LobbyControl, LobbyControlState),
    /// `assert lobby-clan=N`: the clan emblem index `0..8` (`player_clan`,
    /// `networkmenu.cpp:291`; `0` — `CLN0LOGO`/"Random").
    LobbyClan(u8),
}

/// The action button of the Multiplayer Setup Menu checked by `assert lobby-control`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LobbyControl {
    /// Control 23 — `Start` (host mode only).
    Start,
    /// Control 22 — `Ready` (client mode only).
    Ready,
}

/// State of a lobby action button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LobbyControlState {
    /// Drawn and clickable (`IsAllowedToStartGame`/`client_state == 1`).
    On,
    /// Present but disabled.
    Off,
    /// Not part of this mode (the oracle creates only one of the two buttons).
    Absent,
}

impl LobbyControl {
    /// Caption used in the log and the error messages.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Ready => "ready",
        }
    }
}

impl LobbyControlState {
    /// Caption used in the log and the error messages.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
            Self::Absent => "absent",
        }
    }
}

/// Where the high-level `menu` command goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuTarget {
    /// `New Game` of the main menu → M-SP setup.
    NewGame,
    /// `Multiplayer Game` → `Multiplayer Menu`.
    Multiplayer,
    /// `Hot Seat Game` → M-HS setup.
    HotSeat,
    /// `Join Network Game` → the Multiplayer Setup Menu, join mode.
    Join,
    /// `Host Network Game` → the Multiplayer Setup Menu, host mode.
    Host,
    /// `Introduction` of the main menu (MVE placeholder).
    Introduction,
    /// `Credits` of the main menu (credits scrolling).
    Credits,
    /// `Setup` of the main menu (`OptionsMenu`, `SETUPPIC`).
    Setup,
}

/// Action on the setup screen (`setup`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupAction {
    /// `Done` button (Options → Planet → Players → match start).
    Done,
    /// `Cancel` button.
    Cancel,
    /// `Random` button (planets screen only).
    Random,
}

/// Action on the mobilization screen (`CargoMenu`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MobilizeAction {
    /// `buy` — buy the selected unit.
    Buy,
    /// `buy N` — select row N and buy it.
    BuyIndex(u32),
    /// `delete` — sell the selected purchased unit.
    Delete,
    /// `step N` — move the selection along the list (may be negative).
    Step(i32),
    /// `mode buy|upgrade` — the `CRGTOG` toggle.
    Mode(bool),
    /// `filter ground|air|sea|building|combat` — the `SEL*` button.
    Filter(FilterName),
    /// `select N` — row N of the type list.
    Select(u32),
    /// `loadout N` — row N of the "Purchased" list.
    Loadout(u32),
    /// `row N up|down` — the upgrade arrow of row N.
    Adjust { row: u32, increase: bool },
    /// `cargo N` — set the cargo slider to N blocks (5·N units).
    Cargo(u32),
    /// `done` — `Done` (close mobilization).
    Done,
    /// `cancel` — `Cancel`.
    Cancel,
}

/// Domain filter of the upgrade list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterName {
    /// Ground (`SELGRD`).
    Ground,
    /// Air (`SELAIR`).
    Air,
    /// Sea (`SELSEA`).
    Sea,
    /// Buildings (`SELBLD`).
    Building,
    /// Combat only (`SELCBT`).
    Combat,
}

impl FilterName {
    /// Index in `Mobilization::filters`.
    pub const fn index(self) -> usize {
        match self {
            Self::Ground => 0,
            Self::Air => 1,
            Self::Sea => 2,
            Self::Building => 3,
            Self::Combat => 4,
        }
    }

    /// Name parsing (case does not matter).
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "ground" | "grd" | "land" => Some(Self::Ground),
            "air" => Some(Self::Air),
            "sea" | "naval" => Some(Self::Sea),
            "building" | "build" | "bld" => Some(Self::Building),
            "combat" | "cbt" => Some(Self::Combat),
            _ => None,
        }
    }
}
