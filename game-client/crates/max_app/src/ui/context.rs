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

/// Game creation form field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateField {
    /// Game name.
    Name,
    /// Planet (`0..=23`).
    World,
    /// Seconds per turn.
    Timer,
    /// Seconds to finish the turn.
    EndTurn,
    /// Number of opponents (`1..=3`).
    Opponent,
    /// Password (empty — open game).
    Password,
}

impl CreateField {
    /// All fields in Tab order.
    pub const ALL: [Self; 6] = [
        Self::Name,
        Self::World,
        Self::Timer,
        Self::EndTurn,
        Self::Opponent,
        Self::Password,
    ];

    /// Field index in [`CreateField::ALL`].
    pub const fn index(self) -> usize {
        match self {
            Self::Name => 0,
            Self::World => 1,
            Self::Timer => 2,
            Self::EndTurn => 3,
            Self::Opponent => 4,
            Self::Password => 5,
        }
    }

    /// Next field (cyclic).
    pub const fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    /// Previous field (cyclic).
    pub const fn prev(self) -> Self {
        Self::ALL[(self.index() + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    /// Field label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::World => "World",
            Self::Timer => "Turn timer",
            Self::EndTurn => "End turn",
            Self::Opponent => "Opponents",
            Self::Password => "Password",
        }
    }

    /// The field is numeric (edited with digits and arrows).
    pub const fn is_numeric(self) -> bool {
        matches!(
            self,
            Self::World | Self::Timer | Self::EndTurn | Self::Opponent
        )
    }
}

/// Game creation form state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateForm {
    /// Game name.
    pub name: String,
    /// Planet.
    pub world: i64,
    /// Seconds per turn.
    pub timer: i64,
    /// Seconds to finish the turn.
    pub endturn: i64,
    /// Number of opponents.
    pub opponent: i64,
    /// Password.
    pub password: String,
    /// Focused field.
    pub focus: CreateField,
}

impl Default for CreateForm {
    fn default() -> Self {
        Self {
            name: String::new(),
            world: 0,
            timer: 60,
            endturn: 30,
            opponent: 1,
            password: String::new(),
            focus: CreateField::Name,
        }
    }
}

impl CreateForm {
    /// Current field value as a string (for drawing).
    pub fn value(&self, field: CreateField) -> String {
        match field {
            CreateField::Name => self.name.clone(),
            CreateField::World => self.world.to_string(),
            CreateField::Timer => self.timer.to_string(),
            CreateField::EndTurn => self.endturn.to_string(),
            CreateField::Opponent => self.opponent.to_string(),
            CreateField::Password => self.password.clone(),
        }
    }

    /// Enters a character into the focused field.
    pub fn push_char(&mut self, ch: char) {
        match self.focus {
            CreateField::Name => {
                if self.name.chars().count() < 24 && (ch.is_ascii_graphic() || ch == ' ') {
                    self.name.push(ch);
                }
            }
            CreateField::Password => {
                if self.password.chars().count() < 16 && (ch.is_ascii_graphic() || ch == ' ') {
                    self.password.push(ch);
                }
            }
            field => {
                if let Some(digit) = ch.to_digit(10) {
                    let value = self
                        .numeric(field)
                        .saturating_mul(10)
                        .saturating_add(i64::from(digit));
                    self.set_numeric(field, value);
                }
            }
        }
    }

    /// Backspace in the current field.
    pub fn backspace(&mut self) {
        match self.focus {
            CreateField::Name => {
                self.name.pop();
            }
            CreateField::Password => {
                self.password.pop();
            }
            field => {
                let value = self.numeric(field) / 10;
                self.set_numeric(field, value);
            }
        }
    }

    /// Changes the numeric field by `delta` (Left/Right arrows).
    pub fn adjust(&mut self, delta: i64) {
        if self.focus.is_numeric() {
            let value = self.numeric(self.focus).saturating_add(delta);
            self.set_numeric(self.focus, value);
        }
    }

    /// `CreateGame` parameters.
    pub fn create_params(&self) -> CreateGameParams {
        let name = self.name.trim();

        CreateGameParams {
            name: Some(if name.is_empty() {
                DEFAULT_GAME_NAME.to_string()
            } else {
                name.to_string()
            }),
            world: Some(self.world.clamp(0, MAX_WORLD)),
            timer: Some(self.timer.clamp(0, 3600)),
            endturn: Some(self.endturn.clamp(0, 600)),
            play_mode: None,
            start_gold: None,
            victory_type: None,
            victory_limit: None,
            min_players: Some((self.opponent.clamp(1, 3) + 1) as u32),
            password: if self.password.is_empty() {
                None
            } else {
                Some(self.password.clone())
            },
        }
    }

    /// Password for `JoinGame`, if the game is protected.
    pub fn password_value(&self) -> Option<String> {
        (!self.password.is_empty()).then(|| self.password.clone())
    }

    fn numeric(&self, field: CreateField) -> i64 {
        match field {
            CreateField::World => self.world,
            CreateField::Timer => self.timer,
            CreateField::EndTurn => self.endturn,
            CreateField::Opponent => self.opponent,
            _ => 0,
        }
    }

    fn set_numeric(&mut self, field: CreateField, value: i64) {
        match field {
            CreateField::World => self.world = value.clamp(0, MAX_WORLD),
            CreateField::Timer => self.timer = value.clamp(0, 3600),
            CreateField::EndTurn => self.endturn = value.clamp(0, 600),
            CreateField::Opponent => self.opponent = value.clamp(1, 3),
            _ => {}
        }
    }
}

/// Client screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Screen {
    /// Main menu.
    MainMenu,
    /// Game list from `list_games`.
    JoinList {
        /// Lobby games.
        games: Vec<GameInfo>,
        /// Selected game.
        selected: usize,
    },
    /// Game creation form.
    CreateForm(CreateForm),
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

/// Minimal Horizon client the menu needs.
///
/// Synchronous, so that [`Screen::handle_input`] remains a pure function without
/// `async`: the network is called only on an explicit action (Join/Refresh/Create).
pub trait MenuClient {
    /// `ListGames` of the lobby.
    fn list_games(&mut self) -> Result<Vec<GameInfo>, String>;
    /// `CreateGame`; returns the created game.
    fn create_game(&mut self, params: CreateGameParams) -> Result<GameInfo, String>;
}

/// Real Horizon client: a synchronous wrapper over `max_net::HorizonClient`.
///
/// Each call brings up a short-lived `tokio` runtime and closes the gRPC
/// channel after the response — that is enough for menu operations (list/create),
/// while the long session goes through [`crate::run_network`].
#[derive(Debug, Clone)]
pub struct HorizonMenuClient {
    host: String,
    port: u16,
}

impl HorizonMenuClient {
    /// Client for Horizon `host:port`.
    pub fn new(host: impl Into<String>, port: u16) -> Self {
        Self {
            host: host.into(),
            port,
        }
    }

    fn runtime() -> Result<tokio::runtime::Runtime, String> {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| format!("tokio runtime: {error}"))
    }

    async fn connect(host: &str, port: u16) -> Result<HorizonClient, String> {
        let mut client = HorizonClient::connect(host, port)
            .await
            .map_err(|error| format!("Horizon {host}:{port}: {error}"))?;

        client
            .hello(HORIZON_PROTOCOL_VERSION, CLIENT_NAME)
            .await
            .map_err(|error| format!("Horizon Hello: {error}"))?;

        Ok(client)
    }
}

impl MenuClient for HorizonMenuClient {
    fn list_games(&mut self) -> Result<Vec<GameInfo>, String> {
        let runtime = Self::runtime()?;

        runtime.block_on(async {
            let mut client = Self::connect(&self.host, self.port).await?;
            client
                .list_games()
                .await
                .map_err(|error| format!("Horizon ListGames: {error}"))
        })
    }

    fn create_game(&mut self, params: CreateGameParams) -> Result<GameInfo, String> {
        let runtime = Self::runtime()?;

        runtime.block_on(async {
            let mut client = Self::connect(&self.host, self.port).await?;
            let created = client
                .create_game(params)
                .await
                .map_err(|error| format!("Horizon CreateGame: {error}"))?;
            Ok(created.game)
        })
    }
}

/// UI context: screen sizes, mouse, status and the Horizon client.
pub struct UiContext {
    /// Lobby client (a mock in tests).
    pub client: Box<dyn MenuClient>,
    /// Frame width.
    pub width: u32,
    /// Frame height.
    pub height: u32,
    /// Status/error line under the button row.
    pub status: String,
    /// Mouse position (for hover).
    pub mouse: Option<Point>,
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
    /// The `llm` section of `settings.jsonc` (`ai-plugin-design.md` §6.3, N11):
    /// the setup form offers its models after the scripted demo and the training tree.
    pub llm_providers: Option<max_ai_llm::SlotProviders>,
    /// Cycle 6: the `drivers.bt_tree` settings (`settings.jsonc`). The setup form
    /// shows the slot's profile — explicit or derived from its clan — on the
    /// `bt-tree` badge, and the match start plays it.
    pub bt_tree: crate::settings::BtTreeSettings,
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
    /// When the join screen last ran its packet-28 discovery round.
    join_discovery_at: std::time::Instant,
}

impl UiContext {
    /// Window size context with an empty status.
    pub fn new(client: Box<dyn MenuClient>, width: u32, height: u32) -> Self {
        Self {
            client,
            width,
            height,
            status: String::new(),
            mouse: None,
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
            llm_providers: None,
            bt_tree: crate::settings::BtTreeSettings::default(),
            config: crate::AppConfig::default(),
            host_address: "127.0.0.1".to_string(),
            host_port: max_net::DEFAULT_HOST_PORT,
            discovery_port: max_net::DEFAULT_DISCOVERY_PORT,
            live_transport: true,
            save_dir: std::path::PathBuf::from("."),
            live_host: None,
            host_game: None,
            join_discovery_at: std::time::Instant::now(),
        }
    }

    /// Context with a ready status.
    pub fn with_status(
        client: Box<dyn MenuClient>,
        width: u32,
        height: u32,
        status: impl Into<String>,
    ) -> Self {
        Self {
            status: status.into(),
            ..Self::new(client, width, height)
        }
    }

    /// Drawing parameters (without borrowing the client).
    pub fn view<'a>(&'a self, app: Option<&'a App>) -> ScreenView<'a> {
        ScreenView {
            width: self.width,
            height: self.height,
            status: &self.status,
            mouse: self.mouse,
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

    /// The join list's discovery round: live packet-28 beacons first, the Horizon
    /// `ListGames` table when no P2P host answered.
    ///
    /// The original client broadcasts packet 28 and fills `Remote_Hosts` from the
    /// packet-44 answers (`networkmenu.cpp:79-84`, `remote.cpp:2921-2942`,
    /// `:3528-3556`). The P2P port answers that exchange on the discovery port
    /// (`max_net::discovery`); the Horizon transport keeps its lobby table as the
    /// fallback, so both sources appear in the same screen.
    pub fn discover_hosts(&mut self) -> Result<Vec<crate::networkmenu::LobbyHost>, String> {
        self.join_discovery_at = std::time::Instant::now();

        let p2p = self.live_beacon_hosts();

        if !p2p.is_empty() {
            return Ok(p2p);
        }

        self.client.list_games().map(|games| {
            games
                .iter()
                .map(crate::networkmenu::LobbyHost::from_game)
                .collect()
        })
    }

    /// The packet-28/44 round only (no Horizon fallback).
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
    /// Only the live beacon is polled here: the Horizon `ListGames` call has its own
    /// (long) timeout and belongs to the screen's open, not to the per-frame loop.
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
