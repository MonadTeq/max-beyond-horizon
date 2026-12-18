//! Application configuration, reports and the digest.
//!
//! Split from `lib` under HR-2.2; behaviour-neutral.

use super::*;

/// Application mode (affects only the CLI and diagnostics, not the simulation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMode {
    /// `--demo`: load a save, run N ticks, print the digest.
    Demo,
    /// `--new-game`: a local match from `setup::generate_map`.
    NewGame,
    /// `--connect`: direct ENet session of the native host mode.
    Connect,
    /// `--host`: ENet server with the server-side lobby (P2P host mode).
    Host,
    /// `--ui`: interactive menu (create/select a game) and session.
    Ui,
}

impl fmt::Display for AppMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Demo => "demo",
            Self::NewGame => "new-game",
            Self::Connect => "connect",
            Self::Host => "host",
            Self::Ui => "ui",
        })
    }
}

/// Application configuration: game data paths, network, player name, mode.
///
/// Default paths — from the repository root (`origins/max-original/MAX.RES`, etc.);
/// the CLI overrides them with flags, and tests — [`AppConfig::with_save`] and
/// [`App::new_game_on_surface`] (without game files).
#[derive(Debug, Clone)]
pub struct AppConfig {
    /// `MAX.RES` (maps `SNOW_*`…`DESERT_*`, sprites, data).
    pub max_res: PathBuf,
    /// `PATCHES.RES` (mission rules, `SC_*`).
    pub patches_res: PathBuf,
    /// `PATCHES.RES` from which **only** the handshake `data_hash` is computed.
    ///
    /// `None` — the same file as [`Self::patches_res`] (old behavior).
    /// A separate path is needed when the server `game_data` does not contain
    /// `PATCHES.RES` (its hash part is empty), while the client must keep
    /// full assets: then `--patches` points to the real archive,
    /// and `--handshake-patches` — to a nonexistent file, repeating the server
    /// semantics (`docs/protocol.md` §7).
    pub handshake_patches: Option<PathBuf>,
    /// `COLOR.PAL` (256 × RGB).
    pub color_pal: PathBuf,
    /// `.WRL` map directory; `None` — next to [`Self::max_res`].
    pub world_dir: Option<PathBuf>,
    /// Save for demo mode (usually `SAVE1.CAM`).
    pub save: Option<PathBuf>,
    /// Player name in the lobby (packet 36).
    pub player_name: String,
    /// Preferred team slot 0..=3 (packet 35).
    pub team_slot: u8,
    /// Team clan (packet 26).
    pub clan: TeamClan,
    /// Planet for [`App::init_assets`] and [`App::new_game`].
    pub planet: Planet,
    /// Frame width (render window / SDL).
    pub screen_width: u32,
    /// Frame height.
    pub screen_height: u32,
    /// Application mode.
    pub mode: AppMode,
    /// How many ticks to run in demo mode.
    pub demo_turns: u32,
    /// Execution mode of the event-driven AI drivers (`plugin.bt-tree`).
    ///
    /// The shipped desktop default is [`max_drivers::ThreadMode::Threaded`] (one
    /// thread per slot). The headless QA/golden lane pins
    /// [`max_drivers::ThreadMode::Inline`]: the engine ticks synchronously inside
    /// `poll`, so a frame depends on the scenario steps, not on thread scheduling.
    pub driver_thread_mode: max_drivers::ThreadMode,
    /// `FilePathGamePref` — the V70 save directory of `Custom`/`HotSeat`/`Multi`
    /// matches (`save1.dta`, autosave `save10.*`) and `preferences.ini`.
    /// `None` — `<user_dir>/saves` (the historical directory next to `MAX.RES`
    /// without a player-data root).
    pub save_dir: Option<PathBuf>,
    /// `FilePathGameData` — the V70 save directory of the mission categories
    /// (campaign, training, demo, scenario, multiplayer scenario), C++
    /// `SaveLoad_GetFilePath` (`saveload.cpp:72-78`). `None` — `<user_dir>/missions`
    /// in the portable layout, otherwise next to `MAX.RES`.
    pub save_data_dir: Option<PathBuf>,
    /// The player-data root (`--user-dir`/`--save-dir`, `distro-installers.md`
    /// §B): `saves/`, `missions/`, `preferences.ini` and the UAT autosaves live
    /// here, **never** in the game data directory.
    ///
    /// `None` — the detected catalog root ([`Self::game_root`], the install
    /// folder) decides; without a catalog the historical directory next to
    /// `MAX.RES` stays in effect (a library/test configuration).
    pub user_dir: Option<PathBuf>,
    /// The portable game catalog (`distro-installers.md` §B): `data/`, `saves/`,
    /// `missions/`, `remaster/`, `preferences.ini` and `settings.jsonc` live here.
    ///
    /// `None` — no catalog was resolved (a library/test configuration): the
    /// historical defaults next to `MAX.RES` stay in effect. The launch code sets
    /// it through [`layout::Catalog`]; QA and tests set the save paths explicitly.
    pub game_root: Option<PathBuf>,
    /// Autosave at the end of the turn (`SETUP.auto_save`, enabled by default).
    pub autosave: bool,
    /// Per-turn UAT autosave (`--uat` / `--autosave-every-turn`): the end of
    /// every round writes its own `save<turn>.dta` instead of overwriting
    /// [`crate::saveload::AUTOSAVE_SLOT`]. The file keeps the state of the last
    /// completed turn, so a crash leaves the turn before it on disk.
    pub autosave_every_turn: bool,
    /// Directory of the per-turn UAT autosaves.
    ///
    /// `None` — [`App::uat_saves_dir`] derives `<user_dir>/qa-uat/saves`
    /// (the launch code always resolves it, so a run never writes next to the
    /// read-only oracle data).
    pub uat_saves_dir: Option<PathBuf>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            max_res: PathBuf::from("origins/max-original/MAX.RES"),
            patches_res: PathBuf::from("assets/PATCHES.RES"),
            handshake_patches: None,
            color_pal: PathBuf::from("origins/max-original/COLOR.PAL"),
            world_dir: None,
            save: None,
            player_name: "max_app".to_string(),
            team_slot: 0,
            clan: TeamClan::Random,
            planet: Planet::Snowcrab,
            screen_width: max_render::layout::WINDOW_WIDTH as u32,
            screen_height: max_render::layout::WINDOW_HEIGHT as u32,
            mode: AppMode::Demo,
            demo_turns: 5,
            driver_thread_mode: max_drivers::ThreadMode::Threaded,
            save_dir: None,
            save_data_dir: None,
            user_dir: None,
            game_root: None,
            autosave: true,
            autosave_every_turn: false,
            uat_saves_dir: None,
        }
    }
}

impl AppConfig {
    /// Configuration with a save.
    pub fn with_save(mut self, save: impl Into<PathBuf>) -> Self {
        self.save = Some(save.into());
        self
    }

    /// Save `dir/SAVE1.CAM` (convenient for `--data-dir`).
    pub fn with_save_in(mut self, dir: impl AsRef<Path>) -> Self {
        self.save = Some(dir.as_ref().join("SAVE1.CAM"));
        self
    }

    /// Game data directory (`MAX.RES`, `COLOR.PAL`) — `origins/max-original/`.
    pub fn with_data_dir(mut self, dir: impl AsRef<Path>) -> Self {
        let dir = dir.as_ref();
        self.max_res = dir.join("MAX.RES");
        self.color_pal = dir.join("COLOR.PAL");
        self
    }

    /// `.WRL` map directory (if it does not coincide with the `MAX.RES` directory).
    pub fn with_world_dir(mut self, dir: impl AsRef<Path>) -> Self {
        self.world_dir = Some(dir.as_ref().to_path_buf());
        self
    }

    /// `assets/` directory with `PATCHES.RES`.
    pub fn with_assets_dir(mut self, dir: impl AsRef<Path>) -> Self {
        self.patches_res = dir.as_ref().join("PATCHES.RES");
        self
    }

    /// A separate `PATCHES.RES` **only** for the handshake `data_hash`.
    ///
    /// Assets continue to load from [`Self::patches_res`] (or its
    /// fallback), so the path may not exist — like a server whose
    /// `game_data` does not contain `PATCHES.RES` (`docs/protocol.md` §7).
    pub fn with_handshake_patches(mut self, path: impl Into<PathBuf>) -> Self {
        self.handshake_patches = Some(path.into());
        self
    }

    /// `PATCHES.RES` path for `data_hash` (`docs/protocol.md` §7).
    ///
    /// `handshake_patches == None` → the assets path [`Self::patches_res`]
    /// (behavior before the paths were separated).
    pub fn handshake_patches_path(&self) -> &Path {
        self.handshake_patches
            .as_deref()
            .unwrap_or(&self.patches_res)
    }

    /// Frame size.
    pub fn with_screen(mut self, width: u32, height: u32) -> Self {
        self.screen_width = width;
        self.screen_height = height;
        self
    }

    /// Player name, slot and clan.
    pub fn with_player(mut self, name: impl Into<String>, team_slot: u8, clan: TeamClan) -> Self {
        self.player_name = name.into();
        self.team_slot = team_slot;
        self.clan = clan;
        self
    }

    /// Planet (`settings["world"]`).
    pub fn with_planet(mut self, planet: Planet) -> Self {
        self.planet = planet;
        self
    }

    /// Mode.
    pub fn with_mode(mut self, mode: AppMode) -> Self {
        self.mode = mode;
        self
    }

    /// Number of demo mode ticks.
    pub fn with_demo_turns(mut self, turns: u32) -> Self {
        self.demo_turns = turns;
        self
    }

    /// Execution mode of the event-driven AI drivers.
    pub fn with_driver_thread_mode(mut self, thread_mode: max_drivers::ThreadMode) -> Self {
        self.driver_thread_mode = thread_mode;
        self
    }

    /// V70 save directory (`save/load`, autosave) — C++ `FilePathGamePref`.
    pub fn with_save_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.save_dir = Some(dir.into());
        self
    }

    /// V70 save directory of the mission categories — C++ `FilePathGameData`
    /// (`SaveLoad_GetFilePath`, `saveload.cpp:72-78`).
    pub fn with_save_data_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.save_data_dir = Some(dir.into());
        self
    }

    /// Player-data root (`--user-dir`/`--save-dir`, `distro-installers.md` §B):
    /// `saves/`, `missions/`, `preferences.ini` and the UAT autosaves.
    pub fn with_user_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.user_dir = Some(dir.into());
        self
    }

    /// Enables/disables autosave (`SETUP.auto_save`).
    pub fn with_autosave(mut self, enabled: bool) -> Self {
        self.autosave = enabled;
        self
    }

    /// Enables the per-turn UAT autosave (`--uat`/`--autosave-every-turn`).
    pub fn with_autosave_every_turn(mut self, enabled: bool) -> Self {
        self.autosave_every_turn = enabled;
        self
    }

    /// Directory of the per-turn UAT autosaves.
    pub fn with_uat_saves_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.uat_saves_dir = Some(dir.into());
        self
    }
}

/// Fresh match seed for a **new** match — C++ `Remote_RngSeed = time(nullptr)`
/// (`game_manager.cpp:2980-2985`; network host `networkmenu.cpp:188`).
///
/// The entropy belongs to the app/setup layer: `max_core` stays wall-clock-free
/// (HR-3.4) and always receives the seed explicitly ([`NewGameConfig::seed`]).
/// The world generator and the simulation RNG are both seeded from the value
/// (`boot.rs`), and `GameManager_PopulateMapWithResources` re-seeds from it
/// (`game_manager.cpp:4739`), so the ore/gold/fuel layout is fresh per match.
///
/// Explicit seeds keep their meaning everywhere: `--seed`, tests and the
/// headless QA/soak drivers pass one, and a save loaded from disk carries its own
/// `rng_seed` with the map bytes (`saveload.cpp:493-497/825-829`) — the load is
/// reproducible without calling this function.
pub fn fresh_match_seed() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_nanos() as u32)
        .unwrap_or(0)
}

/// New local match parameters.
///
/// [`Self::p2_reference`] — exactly the input of the P2 reference vector
/// `p00_l111_d0_s0` (`game-client/tools/map_vectors/vectors.txt`): planet 0,
/// levels 1/1/1/0, seed 0, starts `(RED, 20, 20)` and `(BLUE, 70, 70)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewGameConfig {
    /// Planet.
    pub planet: Planet,
    /// RNG seed (`Remote_RngSeed`).
    pub seed: u32,
    /// Raw material level (`raw_resource` 0–2).
    pub raw: ResourceLevel,
    /// Fuel level.
    pub fuel: ResourceLevel,
    /// Gold level.
    pub gold: ResourceLevel,
    /// Alien debris level.
    pub derelicts: ResourceLevel,
    /// Starting positions of the teams (mutated by `FindValidStartingPosition`).
    pub teams: Vec<TeamStart>,
    /// Clan of each of the four game teams (`menu_team_clan_setting`).
    /// `TeamClan::Random` is resolved to a concrete clan at match start
    /// (`ResourceManager_InitClanUnitValues`); the final clans are reported in
    /// [`NewGameReport::clans`].
    pub clans: [TeamClan; PLAYER_TEAM_COUNT],
    /// Which team is the local player.
    pub player_team: TeamId,
    /// All **human** teams of the match (`TEAM_TYPE_PLAYER`/`TEAM_TYPE_REMOTE` slots).
    ///
    /// Hot-seat has more than one; a single-player match has exactly
    /// [`Self::player_team`]; a network match has the own slot and every peer slot
    /// (`net::initialize_game`). The world generator types these slots as
    /// [`TeamKind::Player`] and computes its AI setup from the **complement only**, so
    /// the AI strategy/landing rule never touches them and the generated world does
    /// not depend on which of them is the local slot
    /// (`analysis/glow-clan-landing.md` §3, QA-CRC45-HOST-1). A caller that leaves it
    /// empty keeps the former `player_team`-only typing.
    pub human_teams: Vec<TeamId>,
    /// QA-only: the match has **no human slots**; every participating slot is a
    /// computer (an all-AI observation match). Overrides the legacy fallback that
    /// types `player_team` as a human team when `human_teams` is empty.
    pub no_humans: bool,
    /// `start_gold` — the starting deposit (`settings.cpp:118`, 150).
    ///
    /// It is spendable only in the start phases (`CargoMenu`/AI loadout): the
    /// unspent remainder burns at landing and the team treasury starts at zero
    /// (see [`max_core::deploy::TeamDeployment::gold`]). Purchases made during
    /// mobilization are already included in [`Self::deployments`].
    pub start_gold: u32,
    /// Teams ready for landing after the start phases (`CargoMenu` + site select).
    ///
    /// Empty — the old path: everyone gets [`Self::start_gold`] and
    /// [`max_core::deploy::DEFAULT_MISSION_LOADOUT`] per [`Self::teams`].
    pub deployments: Vec<TeamDeployment>,
    /// AI difficulty (`settings["opponent"]`, `OpponentType`).
    ///
    /// The world generator selects the strategy of every computer slot before the
    /// landing (`Ai_SetupStrategy`, `game_manager.cpp:3098`), so the difficulty has
    /// to be part of the match creation instead of being applied to the built world.
    pub opponent: u8,
    /// Forced AI strategy per slot (`menu_team_strategy_setting`); `None` — the
    /// score-weighted roll of `AiPlayer::SelectStrategy`.
    pub team_strategy: [Option<AiStrategy>; PLAYER_TEAM_COUNT],
    /// `ini_setting_victory_type` — read by `GetVictoryConditionsFactor`
    /// (`aiplayer.cpp:1286`) during the AI mobilization roll.
    pub victory_type: VictoryType,
    /// `ini_setting_victory_limit` — the turn/point limit of the same factor.
    pub victory_limit: i32,
}

impl Default for NewGameConfig {
    fn default() -> Self {
        Self::p2_reference()
    }
}

impl NewGameConfig {
    /// Input of the P2 reference vector `p00_l111_d0_s0`.
    pub fn p2_reference() -> Self {
        Self {
            planet: Planet::Snowcrab,
            seed: 0,
            raw: ResourceLevel::NORMAL,
            fuel: ResourceLevel::NORMAL,
            gold: ResourceLevel::NORMAL,
            derelicts: ResourceLevel::LOW,
            teams: vec![
                TeamStart::new(TeamId::RED, Point::new(20, 20)),
                TeamStart::new(TeamId::BLUE, Point::new(70, 70)),
            ],
            clans: [TeamClan::Random; PLAYER_TEAM_COUNT],
            player_team: TeamId::RED,
            human_teams: vec![TeamId::RED],
            no_humans: false,
            start_gold: max_core::deploy::DEFAULT_START_GOLD,
            deployments: Vec::new(),
            opponent: max_core::enums::Opponent::Apprentice as u8,
            team_strategy: [None; PLAYER_TEAM_COUNT],
            victory_type: VictoryType::Duration,
            victory_limit: 50,
        }
    }
}

/// Result of [`App::new_game`] / [`App::new_game_on_surface`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewGameReport {
    /// Planet.
    pub planet: Planet,
    /// RNG seed.
    pub seed: u32,
    /// How many teams participate.
    pub teams: usize,
    /// Clan of each of the four game teams after the match-start resolution.
    ///
    /// `TeamClan::Random` never appears here: the oracle resolves it to a concrete
    /// `1..=8` clan inside `ResourceManager_InitClanUnitValues` (the AI setup may
    /// then choose another concrete clan for a computer slot).
    pub clans: [TeamClan; PLAYER_TEAM_COUNT],
    /// How many alien debris `setup::generate_map` returned (the
    /// `UnitsManager_DeployUnit` order; all of them are deployed into `GameState` under
    /// `TeamId::ALIEN`).
    pub aliens: usize,
    /// How many starting units `deploy::deploy_starting_units` landed
    /// (`GameManager_ProcessTeamMissionSupplyUnits` for each team).
    pub start_units: usize,
    /// How many units are in the state after generation (`aliens` + `start_units`).
    pub units: usize,
    /// CRC16 of the map surface.
    pub surface_crc: u16,
    /// CRC16 of the resource map.
    pub resources_crc: u16,
}

/// Result of one [`App::tick`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TickReport {
    /// Application tick number (1-based).
    pub tick: u64,
    /// `GameManager_TurnCounter`.
    pub turn_counter: i32,
    /// `GameManager_GameState`.
    pub game_state: GameStateType,
    /// Number of units after the tick.
    pub units: usize,
}

/// Canonical state digest — the application desync detector.
///
/// Three independent `max_core::crc` values:
///
/// * `state_digest` — CRC16 of the full [`GameState::snapshot_bytes`] (all
///   simulation fields);
/// * `state_checksum` — CRC16 of packet 45 (`GameManager_CheckDesync`), the same
///   one the server compares in a lockstep session;
/// * `replay_crc` — CRC16 of the replay digest (`crc::replay_digest_bytes`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppDigest {
    /// How many ticks the application ran.
    pub ticks: u64,
    /// Turn number.
    pub turn_counter: i32,
    /// Match phase.
    pub game_state: GameStateType,
    /// Number of units.
    pub units: usize,
    /// CRC16 of the state snapshot.
    pub state_digest: u16,
    /// CRC16 of packet 45.
    pub state_checksum: u16,
    /// CRC16 of the replay digest.
    pub replay_crc: u16,
    /// Snapshot length in bytes.
    pub snapshot_len: usize,
}

impl AppDigest {
    /// Takes the digest of the state.
    pub fn capture(state: StateRef<'_>, ticks: u64) -> Self {
        let snapshot = state.snapshot_bytes();

        Self {
            ticks,
            turn_counter: state.turn_counter(),
            game_state: state.game_state(),
            units: state.unit_count(),
            state_digest: crc::crc16(&snapshot),
            state_checksum: state.state_checksum(),
            replay_crc: state.replay_digest_crc(),
            snapshot_len: snapshot.len(),
        }
    }

    /// One-line representation for CLI logs.
    pub fn to_line(self) -> String {
        format!(
            "ticks={} turn={} state={:?} units={} state_digest=0x{:04X} state_checksum=0x{:04X} replay_crc=0x{:04X} snapshot={}B",
            self.ticks,
            self.turn_counter,
            self.game_state,
            self.units,
            self.state_digest,
            self.state_checksum,
            self.replay_crc,
            self.snapshot_len
        )
    }
}

impl fmt::Display for AppDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_line())
    }
}
