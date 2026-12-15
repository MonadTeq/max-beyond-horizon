//! The UI context: input events, screens, forms and the menu client.
//!
//! Split from `ui` under HR-2.2; behaviour-neutral.

use super::transition::SaveLoadPurpose;
use super::*;

/// Period of the join screen's packet-28 discovery round
/// (`networkmenu.cpp:79-84`: the client broadcasts packet 28 every 3 s).
pub const JOIN_DISCOVERY_REFRESH: std::time::Duration = std::time::Duration::from_secs(3);
/// Listen window of one discovery round started from the UI.
pub const JOIN_DISCOVERY_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(150);
/// Timeout of the click's packet-28/29/30 lobby synchronisation.
pub const JOIN_PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// UI key (the SDL layer translates `WindowKey` into it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// Esc.
    Escape,
    /// Enter.
    Enter,
    /// Tab.
    Tab,
    /// Backspace.
    Backspace,
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
    /// Left arrow.
    Left,
    /// Right arrow.
    Right,
    /// Page Up (list pages, like `GNW_KB_KEY_PAGEUP`).
    PageUp,
    /// Page Down (`GNW_KB_KEY_PAGEDOWN`).
    PageDown,
    /// F1 (`GNW_KB_KEY_F1`): centre on the last spotted enemy
    /// (`GameManager_ProcessKey`, `game_manager.cpp:5574-5590`).
    F1,
    /// Printable character.
    Char(char),
    /// Printable character with Alt held (`Alt+P` — pause, `GNW_KB_KEY_LALT_P`).
    Alt(char),
    /// Other key (ignored).
    Other,
}

/// UI input event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputEvent {
    /// Key.
    Key(Key),
    /// The second press of a **real double click** — two left presses at the same
    /// place no more than 500 ms apart.
    ///
    /// The window layer reports it from the SDL click counter
    /// (`SDL_EVENT_MOUSE_BUTTON_DOWN` with `button.clicks >= 2`, the
    /// `SDL_HINT_MOUSE_DOUBLE_CLICK_TIME` = 500 ms window) or from its own 500 ms
    /// fallback. It is delivered **before** the matching [`Self::MouseClick`]: the
    /// session remembers it for that press, so a menu screen or a lost press cannot
    /// turn it into an action of its own.
    MouseDoubleClick(i32, i32),
    /// Left click in window pixels.
    MouseClick(i32, i32),
    /// Left button release in window pixels — ends the visual press feedback
    /// (`GNW` `MOUSE_RELEASE`, `button.c`).
    MouseRelease(i32, i32),
    /// Right click in window pixels (RMB — select/inspect/cancel the order modes).
    RightClick(i32, i32),
    /// Mouse move in window pixels.
    MouseMove(i32, i32),
    /// Mouse wheel in whole notches, positive = wheel up.
    ///
    /// `WindowInput::MouseWheel` already quantizes the SDL float delta into
    /// notches (the remainder is kept, `mouse_quantize_wheel_axis`, `mouse.c:302`).
    /// The oracle reads `mouse_get_wheel_delta` once per frame (`mouse.c:323`) and
    /// multiplies the notches by `mouse_wheel_sensitivity` (3,
    /// `settings.cpp:109`).
    MouseWheel(i32),
}

/// Client screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Screen {
    /// Main menu.
    MainMenu,
    /// `New Game` submenu (`menu_new_game_menu_loop`, `menu.cpp:2171`):
    /// Training/Scenario/Custom/Multiplayer Scenario/Campaign/Tips/Cancel.
    ///
    /// `tips` — the tips window state (`menu_draw_tips`), toggled by the `Tips`
    /// button.
    NewGameMenu {
        /// Open tips window; `None` — closed.
        tips: Option<TipsWindow>,
    },
    /// `GameSetupMenu` — the mission list of one category (`gamesetupmenu.cpp`).
    MissionSelect(MissionSelectForm),
    /// `GameSetupMenu_Menu(MISSION_CATEGORY_MULTI_PLAYER_SCENARIO, false, false)`
    /// opened by the `NetworkMenu` `Scenarios` button (`EventScenarioButton`,
    /// `networkmenu.cpp:474-509`): the scenario list replaces the party screen, and a
    /// pick applies the scenario to the party and returns to it.
    NetworkScenario {
        /// The Multiplayer Setup Menu under the list.
        screen: Box<Screen>,
        /// The `MultiPlayerScenario` list (`single_player = false`).
        form: MissionSelectForm,
    },
    /// `Multiplayer Menu` (`menu_multiplayer_menu_loop`): host/join/hot-seat.
    MultiplayerMenu,
    /// `NetworkMenu` — the Multiplayer Setup Menu (`MULTGAME`, `networkmenu.cpp`):
    /// the party settings, the four team jars, the chat bars and the `Start`/`Ready`
    /// gate of both transports (host and join share one screen).
    NetworkMenu(Box<crate::networkmenu::NetworkMenuForm>),
    /// `GameConfigMenu` over the host lobby (`NetworkMenu::EventOptions`): `Done`
    /// applies the party block (packet 37 for a live host), `Cancel` discards it.
    NetworkOptions {
        /// The Multiplayer Setup Menu under the options screen.
        screen: Box<Screen>,
        /// The party settings draft.
        options: Box<crate::networkmenu::NetworkOptionsForm>,
    },
    /// `ClanSelectMenu` (`clanselectmenu.cpp`), opened by the `NetworkMenu` clan
    /// button (`EventSelectClan` → `menu_clan_select_menu_loop`): the eight clan
    /// cards with their emblems and names, `Random`/`Cancel`/`?`/`Done`.
    ClanSelect {
        /// The screen under the clan selection (the Multiplayer Setup Menu).
        screen: Box<Screen>,
        /// The highlighted clan card (`team_clan_selection`; `Random` — no card
        /// pressed).
        selection: max_core::enums::TeamClan,
    },
    /// `Introduction` (`Movie_PlayIntro`): MVE video `INTROFLC` (`maxint.mve`).
    Introduction(intro::IntroScreen),
    /// `Credits` (`menu_credits_menu_loop`): credits scrolling over `CREDITS`.
    Credits(credits::CreditsScreen),
    /// Local match setup (M-SP/M-HS): Options → Planet → Players.
    LocalSetup(GameSetupForm),
    /// `Preferences`/`Setup` dialog (`OptionsMenu`, `PREFSPIC`/`SETUPPIC`).
    ///
    /// Modal, like `OptionsMenu::Run` in C++: while open, the other screens
    /// receive no input. Closing (`Done`/`Cancel`) returns to the main menu.
    Preferences(Box<PreferencesDialog>),
    /// Start phases after `Players`: mobilization (`CargoMenu`) and landing point
    /// selection (`GameManager_SelectSite`).
    PreGame(PreGameFlow),
    /// Victory/defeat screen of the local match.
    GameOver,
    /// Campaign story screen (intro/victory/defeat), `menu.cpp:766-864`.
    ///
    /// Presentation only: the screen sequence of an already resolved mission. The
    /// driver keeps the action to resume (enter the session / leave to the menu) and
    /// executes it on [`Transition::StoryFinished`]; see [`crate::story`].
    MissionStory(Box<story::StoryScreen>),
    /// Modal help window over the previous screen (`HelpMenu`).
    ///
    /// In C++ `HelpMenu` is modal too: it is drawn over the menu/`CargoMenu`, and
    /// after closing control returns to the previous screen. The nested
    /// `screen` stores exactly it.
    Help {
        /// The screen under the help window.
        screen: Box<Screen>,
        /// Open help window; `None` — the element selection mode is active
        /// (`HelpMenu_Menu`, `helpmenu.cpp:315`).
        help: Option<helpmenu::HelpScreen>,
        /// Help mode section.
        mode: helpmenu::HelpMode,
    },
    /// The game is running: map + status; the network loop is launched by `main.rs`.
    InSession {
        /// Where to connect.
        request: SessionRequest,
    },
    /// `SaveLoadMenu` (`LOADPIC`) as a screen, opened by the main menu and by the
    /// Multiplayer Setup Menu:
    ///
    /// * `Load Game` (`menu.cpp:2603-2619`) and `Load Hot Seat Game`
    ///   (`menu.cpp:2404-2419`) — the load-only window over the category slots;
    /// * the lobby `Load` (`networkmenu.cpp:440-472`) — the `Multiplayer` slots.
    ///
    /// The window is a `Screen`, not a popup: in C++ `SaveLoadMenu_MenuLoop` is a
    /// separate screen that returns either a chosen slot or cancels back to the
    /// origin. The load itself is executed by the driver ([`Transition::LoadSave`])
    /// for a local match, and by the screen machine for a network party
    /// ([`SaveLoadPurpose::NetworkParty`]).
    SaveLoad {
        /// The open `LOADPIC` window (load mode).
        menu: Box<crate::saveload::SaveLoadMenu>,
        /// The screen to return to on `Cancel`.
        origin: Box<Screen>,
        /// What a chosen slot does (see [`SaveLoadPurpose`]).
        purpose: SaveLoadPurpose,
    },
}

/// UI context: frame size, mouse, status and the live lobby state.
pub struct UiContext {
    /// Frame width.
    pub width: u32,
    /// Frame height.
    pub height: u32,
    /// Status/error line under the button row.
    pub status: String,
    /// Mouse position (for hover).
    pub mouse: Option<Point>,
    /// Draw the software mouse cursor into the frame. `false` in the interactive
    /// window (the SDL hardware cursor is the only pointer); `true` in headless
    /// captures (QA/golden), where no window cursor exists.
    pub frame_cursor: bool,
    /// Main menu focus (`0..=2`).
    pub focus: usize,
    /// Default player name (`--player`) for M-SP setup.
    pub player_name: String,
    /// `.WRL` map directory for the planet screen minimaps.
    pub world_dir: std::path::PathBuf,
    /// Sound (M6.2): menu clicks. Without the `sound` feature — a silent no-op.
    pub audio: AudioPlayer,
    /// Intro video path (`INTROFLC` → `maxint.mve`); `None` — placeholder.
    pub intro_mve_path: Option<std::path::PathBuf>,
    /// Intro subtitles (`INTROSUB` → JSON next to `MAX.RES`); `None` — no captions.
    pub intro_subtitles: Option<crate::subtitles::SubtitleTrack>,
    /// Current user settings (for the `Setup` dialog).
    pub preferences: Preferences,
    /// The running presentation (`RenderScale` + `AaMode`) the `Setup` dialog's
    /// video rows show; the driver keeps it in sync with the SDL window.
    pub video: crate::settings::VideoChoice,
    /// Vulkan adapters the presentation device can be created on, by name
    /// (`display.gpu_adapter`); the driver fills it from the SDL probe.
    pub gpu_adapters: Vec<String>,
    /// The adapter the AA device really runs on (`None` — `Auto`).
    pub gpu_adapter: Option<String>,
    /// Mission registry for the `GameSetupMenu` (`GameSetupMenu_Menu` reads
    /// `MissionManager::GetMissions`); built once from `PATCHES.RES` + the game
    /// data directory. `None` — the menu shows the visible fallback.
    pub missions: Option<Arc<MissionRegistry>>,
    /// Campaign clamp reported by the campaign list (`GameSetupMenu_Menu`,
    /// `menu.cpp:1972-1977`): the persistent `last_campaign` was above the mission
    /// count, so the oracle writes the clamped value back and saves the settings.
    ///
    /// The menu layer never writes the application (rule C3); the driver executes
    /// this through [`crate::App::apply_campaign_clamp`] and clears the field.
    pub campaign_clamp: Option<i32>,
    /// Application configuration for the live lobby: the handshake `data_hash`
    /// and the game data of a host/join started from the screen.
    pub config: crate::AppConfig,
    /// IPv4 address the live host binds (`preferences.host_address`).
    pub host_address: String,
    /// UDP port of the live host's ENet server (`preferences.host_port`).
    pub host_port: u16,
    /// UDP port of the packet-28 discovery beacon (`host_port + 1`).
    pub discovery_port: u16,
    /// Whether the host screen binds the live P2P lobby on entry
    /// (`Remote_Lobby` creates the transport before `NetworkMenu_MenuLoop`).
    /// `false` is the offline QA/golden mode (no UDP bind); the client uses `true`.
    pub live_transport: bool,
    /// `FilePathGamePref` root of the mission save categories (`App::save_dir`):
    /// the `Load Hot Seat Game` window reads `save<slot>.hot` from here.
    pub save_dir: std::path::PathBuf,
    /// A live P2P host lobby created when the host screen opens.
    pub live_host: Option<crate::host::LiveHostLobby>,
    /// A lobby that reached packet 34; the driver enters its match.
    pub host_game: Option<crate::host::LiveHostGame>,
    /// Deterministic host rows of the transport-free QA/golden driver.
    ///
    /// Empty in the client: the join mode then fills the list from the live
    /// packet-28/44 discovery round. The QA driver disables discovery and uses
    /// this fixed roster so that a host on the developer machine cannot change a
    /// golden frame or a script assertion.
    pub fixture_hosts: Vec<crate::networkmenu::LobbyHost>,
    /// When the join screen last ran its packet-28 discovery round.
    join_discovery_at: std::time::Instant,
}

impl UiContext {
    /// Window size context with an empty status.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            status: String::new(),
            mouse: None,
            frame_cursor: false,
            focus: 0,
            player_name: "Player".to_string(),
            world_dir: std::path::PathBuf::from("origins/max-original"),
            audio: AudioPlayer::new(),
            intro_mve_path: None,
            intro_subtitles: None,
            preferences: Preferences::default(),
            video: crate::settings::VideoChoice::default(),
            gpu_adapters: Vec::new(),
            gpu_adapter: None,
            missions: None,
            campaign_clamp: None,
            config: crate::AppConfig::default(),
            host_address: "127.0.0.1".to_string(),
            host_port: max_net::DEFAULT_HOST_PORT,
            discovery_port: max_net::DEFAULT_DISCOVERY_PORT,
            live_transport: true,
            save_dir: std::path::PathBuf::from("."),
            live_host: None,
            host_game: None,
            fixture_hosts: Vec::new(),
            join_discovery_at: std::time::Instant::now(),
        }
    }

    /// Context with a ready status.
    pub fn with_status(width: u32, height: u32, status: impl Into<String>) -> Self {
        Self {
            status: status.into(),
            ..Self::new(width, height)
        }
    }

    /// Drawing parameters (without borrowing the client).
    pub fn view<'a>(&'a self, app: Option<&'a App>) -> ScreenView<'a> {
        ScreenView {
            width: self.width,
            height: self.height,
            status: &self.status,
            mouse: self.mouse,
            frame_cursor: self.frame_cursor,
            focus: self.focus,
            app,
            missions: self.missions.as_deref(),
        }
    }

    /// Menu click sound (`KBUY0` → `kbuy0.spw`).
    ///
    /// Called on button/row activation in the menu. An error/missing file do not
    /// change the UI state: sound is not a blocker (M6.2).
    pub fn click(&mut self) {
        let _ = self.audio.play_once(MENU_CLICK);
    }

    /// The join list's discovery round: the live packet-28/44 beacons.
    ///
    /// The original client broadcasts packet 28 and fills `Remote_Hosts` from the
    /// packet-44 answers (`networkmenu.cpp:79-84`, `remote.cpp:2921-2942`,
    /// `:3528-3556`). The host answers that exchange on the discovery port
    /// (`max_net::discovery`). The transport-free QA/golden driver uses
    /// [`Self::fixture_hosts`] instead.
    pub fn discover_hosts(&mut self) -> Vec<crate::networkmenu::LobbyHost> {
        self.join_discovery_at = std::time::Instant::now();

        if !self.fixture_hosts.is_empty() {
            return self.fixture_hosts.clone();
        }

        self.live_beacon_hosts()
    }

    /// The packet-28/44 round.
    fn live_beacon_hosts(&self) -> Vec<crate::networkmenu::LobbyHost> {
        if self.discovery_port == 0 {
            // Port 0 disables the live beacon (QA/golden and mock-only tests).
            return Vec::new();
        }

        match max_net::discovery::discover(self.discovery_port, JOIN_DISCOVERY_TIMEOUT) {
            Ok(hosts) => hosts
                .iter()
                .map(crate::networkmenu::LobbyHost::from_discovered)
                .collect(),
            Err(error) => {
                tracing::debug!("discovery: {error}");

                Vec::new()
            }
        }
    }

    /// Runs one packet-28/29/30 round against the clicked host and returns the
    /// `LobbyInfo` the host sent in packet 30 (`NetworkMenu::EventTextWindow`).
    pub fn probe_join(
        &self,
        endpoint: &crate::net::DirectEndpoint,
    ) -> Result<crate::net::LobbyInfo, String> {
        crate::net::probe_p2p_host(
            &self.config,
            endpoint,
            &self.player_name,
            0,
            max_core::enums::TeamClan::Random,
            JOIN_PROBE_TIMEOUT,
        )
    }

    /// Repeats the packet-28 round of the open join list every
    /// [`JOIN_DISCOVERY_REFRESH`] while no host is joined.
    ///
    /// A round that finds nothing keeps the rows the screen already shows — the
    /// oracle's `Remote_Hosts` is not cleared by an empty answer either.
    pub fn refresh_join_list(&mut self, form: &mut crate::networkmenu::NetworkMenuForm) {
        if form.mode != crate::networkmenu::NetworkMenuMode::Join || form.shows_party() {
            return;
        }
        if self.join_discovery_at.elapsed() < JOIN_DISCOVERY_REFRESH {
            return;
        }
        self.join_discovery_at = std::time::Instant::now();

        let hosts = self.live_beacon_hosts();

        if !hosts.is_empty() {
            let count = hosts.len();

            form.replace_hosts(hosts);
            form.status = format!("Join: {count} host(s) - click a host");
        }
    }
}

impl fmt::Debug for UiContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UiContext")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("status", &self.status)
            .field("mouse", &self.mouse)
            .field("focus", &self.focus)
            .field("audio", &self.audio)
            .finish_non_exhaustive()
    }
}

/// Everything [`Screen::render`] needs besides the screen itself.
///
/// `D` is the dispatcher of the session application (stage C §4.2): menus use the
/// `LocalDispatcher` default, the network sink renders `App<NetworkDispatcher>`.
pub struct ScreenView<'a, D: Dispatcher = LocalDispatcher> {
    /// Frame width.
    pub width: u32,
    /// Frame height.
    pub height: u32,
    /// Status line.
    pub status: &'a str,
    /// Mouse position.
    pub mouse: Option<Point>,
    /// Draw the software cursor into the frame (headless captures only; the
    /// interactive window shows the SDL hardware cursor).
    pub frame_cursor: bool,
    /// Main menu focus.
    pub focus: usize,
    /// Match state for [`Screen::InSession`] — the dispatcher of the match.
    pub app: Option<&'a App<D>>,
    /// Mission registry of the `GameSetupMenu` (`PATCHES.RES` descriptors).
    ///
    /// `None` — the archive is unavailable: the mission screen shows a visible
    /// "registry unavailable" fallback and refuses to start anything.
    pub missions: Option<&'a MissionRegistry>,
}

// `Copy`/`Clone` are structural here; the derived bounds would wrongly require
// `D: Copy` (a dispatcher holds an FSM and is not `Copy`).
impl<D: Dispatcher> Clone for ScreenView<'_, D> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<D: Dispatcher> Copy for ScreenView<'_, D> {}

/// Input action on the start phase screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PreGameInput {
    /// Nothing.
    None,
    /// Cancel the whole chain (back to `Players`).
    Cancel,
    /// Click on the mobilization screen (`CargoMenu`).
    MobilizeClick(i32, i32),
    /// Key on the mobilization screen.
    MobilizeKey(Key),
    /// Confirm the landing point.
    LandingConfirm,
    /// Move the landing cursor.
    LandingStep(i32, i32),
    /// Click on the landing screen.
    LandingClick(i32, i32),
}
