//! `max_app` — the M.A.X. application as a library: `max_core` + `max_net` +
//! `max_assets` + `max_render` in one game loop.
//!
//! The crate separates the **testable logic** (this file and the [`assets`],
//! [`render`], [`net`] modules) from the **binary** (`src/main.rs`): SDL3 lives only in
//! `main.rs` under the `sdl` feature, so `cargo test -p max_app` requires no
//! window, display or SDL.
//!
//! # What [`App`] can do
//!
//! | Method | Purpose |
//! |---|---|
//! | [`App::init_assets`] | reads `MAX.RES`, `PATCHES.RES`, `COLOR.PAL`, the planet map (`SNOW_1`…`DESERT_6`) and the [`assets::UNIT_SPRITES`] sprites |
//! | [`App::load_game`] / [`App::load_save`] | V70 save → [`max_core::game::GameState`] (`SaveLoad_LoadFormatV70` normalizations) |
//! | [`App::new_game`] / [`App::new_game_on_surface`] | `setup::generate_map` + settings + alien debris |
//! | [`App::start_mission_from_registry`] | headless mission start: registry → descriptor → `SAVE*.CAM` → the local match (`menu.cpp:2052-2098`) |
//! | [`App::tick`] | one simulation tick (`GameManager_ProcessTick`) |
//! | [`App::submit`] | the single lockstep entry: queues a `max_core::input::Command` (network packet or local input) |
//! | [`App::render_frame`] | a [`max_render::buffer::RgbaBuffer`] frame without SDL |
//! | [`hud::render_hud`] | HUD (M4.2): minimap, unit panel, log, resources, buttons |
//! | [`audio::AudioPlayer`] | sound (M6.2): WAV clips, `play_once`/`play_loop`; output — behind the `sound` feature |
//! | [`hud::build_move_order`] | packet 38 from the selection/click (`Paths_RequestPath`) |
//! | [`hud::build_attack_order`] | packet 08 (`P3`, `ORDER_MOVE_TO_ATTACK`) on an enemy |
//! | [`App::digest`] | CRC/state snapshot for the desync detector and tests |
//! | [`App::run_demo`] | headless scenario "load save → N ticks → digest" |
//!
//! # Determinism
//!
//! Everything that affects the simulation comes from `max_core`: the tick is
//! [`GameState::tick`], the command — [`max_core::events::apply_command`]. The
//! application itself stores no game state other than diagnostics
//! counters (`ticks`, `applied_commands`), so two runs of the same save
//! give the same [`AppDigest`].

// `deny`, not `forbid`: the only exception is reading the process RSS for
// P4 soak runs (`mem.rs`, Windows: `GetProcessMemoryInfo`). It is marked
// `#[allow(unsafe_code)]` locally; the rest of the crate is still unsafe-free.
#![deny(unsafe_code)]

pub mod allocmenu;
pub mod assets;
pub mod audio;
pub mod buildmenu;
pub mod buildsite;
pub mod campaign;
pub mod cargo_unit_data;
pub mod chrome;
pub mod credits;
pub mod cursor;
pub mod debug_text;
pub mod dialog;
pub mod drivers;
pub mod exit_dialog;
pub mod gamesetupmenu;
pub mod hd;
pub mod helpmenu;
pub mod host;
pub mod hotseat;
pub mod hud;
pub mod intro;
pub mod landing;
pub mod layout;
pub mod llm;
pub mod local;
pub mod mem;
pub mod menu;
pub mod mission;
pub mod mobilize;
pub mod music;
pub mod net;
pub mod newgame;
pub mod overlays;
pub mod panel_anim;
pub mod panels;
pub mod portrait;
pub mod preferences;
pub mod pregame;
pub mod presentation;
pub mod press;
pub mod profile;
pub mod qa;
pub mod rename;
pub mod render;
pub mod repairshopmenu;
pub mod reports;
pub mod researchmenu;
pub mod saveload;
pub mod scroll;
pub mod selfdestruct;
pub mod session;
pub mod settings;
pub mod setup;
pub mod sfx;
pub mod soak;
pub mod story;
pub mod subtitles;
pub mod transfermenu;
pub mod ui;
pub mod unit_names;
pub mod unitmenu;
pub mod unitsfx;
pub mod unitstats;
pub mod upgrademenu;
pub mod version;
pub mod vision;
pub mod winloss;

/// Optional Tracy profiler surface (feature `profile-tracy`).
///
/// The wrappers and the macros live in `max_core::tracy`: the rules layer has
/// most of the hot paths, and one client/one feature flag serves both layers
/// (this crate's `profile-tracy` forwards to `max_core/profile-tracy`). Every
/// wrapper is a compile-time no-op without the feature; see
/// `docs/development/profiling.md`.
pub use max_core::tracy;

use std::fmt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use max_core::crc;
use max_core::deploy::TeamDeployment;
use max_core::enums::{
    unit_flags, AiStrategy, GameStateType, Planet, TeamClan, UnitOrder, UnitOrderState, VictoryType,
};
use max_core::events::ApplyOutcome;
use max_core::game::PLAYER_TEAM_COUNT;
use max_core::geo::{Point, MAP_HEIGHT, MAP_WIDTH};
use max_core::input::{Command, Packet09TeamState, Packet38Move};
use max_core::rng::Randomizer;
use max_core::save::SaveFile;
use max_core::setup::{
    generate_map, AlienUnitCosts, GameSetup, GenerationSettings, ResourceLevel, TeamStart,
};
use max_core::team::{TeamId, TeamKind};
use max_core::tracy_zone;
use max_core::unit::{UnitId, UnitInfo};
use max_core::unit_values::{base_unit_values, ATTRIB_TURNS};
use max_core::universe::{
    Dispatcher, GameEvent, GameUniverse, LocalDispatcher, StateRef, SubmitOutcome,
};
use max_core::{SurfaceMap, UnitType};
use max_render::viewport::{Viewport, MAX_ZOOM, MIN_ZOOM};

use crate::net::NetworkDispatcher;

pub use allocmenu::{AllocAction, AllocMenu, AllocMenuAssets};
pub use assets::{
    data_search_roots, resolve_color_pal, resolve_max_res, resolve_patches_res, Assets,
    AssetsReport, LoadedSprite, SpriteInfo, COLOR_PAL_NAME, DATA_DIR_NAME, DATA_DIR_NAMES,
    MAX_RES_NAME, PATCHES_RES_FALLBACKS, PATCHES_RES_NAME, PLANET_GROUP_PICTURES, UNIT_SPRITES,
    UNIT_TYPES_WITHOUT_SHADOW_DATA, UNIT_TYPES_WITHOUT_SPRITE_DATA, WORLD_ASSETS,
};
pub use audio::{AudioBackend, AudioPlayer, NoopBackend, PlayMode, MENU_CLICK};
pub use buildmenu::{BuildMenu, BuildMenuAction, BuildMenuAssets};
pub use cursor::{cursor_for_context, CursorContext, CursorHover, CursorId, CursorImage};
pub use hd::{
    default_remaster_root, vram_quota, HdPresenter, HdStats, REMASTER_DIR, VRAM_QUOTA_X2_BYTES,
    VRAM_QUOTA_X4_BYTES,
};
pub use hotseat::TurnNotice;
pub use hud::{
    build_attack_order, build_move_order, build_power_order, hud_layout, render_hud, team_color,
    unit_at_screen, HudButton, HudLayout, HudState, HudView, MessageLog, MoveOrder, PathPreview,
};
pub use landing::{LandingAction, LandingScreen};
pub use layout::{Catalog, MISSIONS_DIR_NAME, SAVES_DIR_NAME};
pub use local::{
    LocalGame, LocalOutcome, LocalPhase, LocalSetup, LocalUpdate, SessionChannel, LOCAL_TEAM_COUNT,
};
pub use mem::{memory_line, process_memory, ProcessMemory};
pub use mission::MissionStart;
pub use mobilize::Mobilization;
pub use net::{
    connect_horizon, run_network, run_network_with_sink, DirectEndpoint, FrameSink, LobbyInfo,
    NetworkOptions, NetworkReport, PacketHistogram, SharedDigest,
};
pub use panel_anim::{PanelAnimation, PanelPhase};
pub use panels::{PanelButton, PanelState, Panels};
pub use preferences::{
    PrefKey, Preferences, PreferencesAction, PreferencesAssets, PreferencesDialog, PreferencesInfo,
    PreferencesVariant,
};
pub use pregame::{PreGameFlow, PreGameStage, PreGameStep};
pub use presentation::{
    FixedStepClock, FrameLimiter, FramePacer, FrameStats, PresentationState, MAX_RENDER_FPS,
    MAX_STEPS_PER_FRAME, SIMULATION_DT, SIMULATION_HZ,
};
pub use profile::{format_ns, Meter, MeterStats, ProfileSnapshot, FRAME_BUDGET_NS};
pub use render::{
    draw_unit_sprites, draw_unit_sprites_with_angle, draw_unit_sprites_with_base, unit_frame_index,
    unit_frame_index_for_angle, write_ppm, RenderStats, UnitSpriteStats,
};
pub use saveload::{
    save_meta_for_local_game, save_meta_for_local_game_with, save_seed, ConfirmChoice, SaveConfirm,
    SaveConfirmAction, SaveLoadAction, SaveLoadAssets, SaveLoadMenu, SaveLoadMode, AUTOSAVE_SLOT,
    DEFAULT_SAVE_SLOT, LAST_SLOT, SLOTS_PER_PAGE,
};
pub use settings::{
    default_path as default_settings_path, resolve as resolve_presentation, save_gpu_adapter,
    with_gpu_adapter, CliPresentation, DisplaySettings, PresentationSettings, Settings,
    SettingsError, WindowSettings, GPU_ADAPTER_AUTO, SETTINGS_FILE_NAME,
};
pub use soak::{run_soak, SoakOptions, SoakReport, SoakTurn};
pub use subtitles::{SubtitleEntry, SubtitleError, SubtitleTrack};
pub use transfermenu::{TransferAction, TransferMenu, TransferMenuAssets};
pub use ui::{
    handle_session_input, planet_cell_at, planet_cell_rect, planet_grid_rect, planet_name,
    CreateField, CreateForm, HorizonMenuClient, InputEvent, Key, MenuClient, Screen, ScreenView,
    SessionRequest, Transition, UiContext, DEFAULT_GAME_NAME, MAX_WORLD, PLANET_COLUMNS,
    PLANET_COUNT, PLANET_GRID_MIN_HEIGHT, PLANET_NAMES, PLANET_ROWS,
};
pub use unitmenu::{
    MenuEvent, UnitMenu, UnitMenuAssets, UnitMenuItem, CURSOR_LOAD, CURSOR_RELOAD, CURSOR_REPAIR,
    CURSOR_TRANSFER,
};
pub use unitstats::{UnitStatsAction, UnitStatsAssets, UnitStatsMenu};
pub use upgrademenu::{UpgradeAction, UpgradeFilter, UpgradeMenu, UpgradeMenuAssets};

/// Application mode (affects only the CLI and diagnostics, not the simulation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMode {
    /// `--demo`: load a save, run N ticks, print the digest.
    Demo,
    /// `--new-game`: a local match from `setup::generate_map`.
    NewGame,
    /// `--connect`: Horizon + ENet session.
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
    /// Horizon gRPC address (`--connect`).
    pub horizon_host: String,
    /// Horizon gRPC port (`docs/protocol-grpc.md` §4.4: default 8082).
    pub horizon_port: u16,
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
    /// `FilePathGamePref` — the V70 save directory of `Custom`/`HotSeat`/`Multi`
    /// matches (`save1.dta`, autosave `save10.*`) and `preferences.ini`.
    /// `None` — next to `MAX.RES`.
    pub save_dir: Option<PathBuf>,
    /// `FilePathGameData` — the V70 save directory of the mission categories
    /// (campaign, training, demo, scenario, multiplayer scenario), C++
    /// `SaveLoad_GetFilePath` (`saveload.cpp:72-78`). `None` — `<game_root>/missions`
    /// in the portable layout, otherwise next to `MAX.RES`.
    pub save_data_dir: Option<PathBuf>,
    /// The portable game catalog (`distro-installers.md` §B): `data/`, `saves/`,
    /// `missions/`, `remaster/`, `preferences.ini` and `settings.jsonc` live here.
    ///
    /// `None` — no catalog was resolved (a library/test configuration): the
    /// historical defaults next to `MAX.RES` stay in effect. The launch code sets
    /// it through [`layout::Catalog`]; QA and tests set the save paths explicitly.
    pub game_root: Option<PathBuf>,
    /// Autosave at the end of the turn (`SETUP.auto_save`, enabled by default).
    pub autosave: bool,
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
            horizon_host: "127.0.0.1".to_string(),
            horizon_port: 8082,
            player_name: "max_app".to_string(),
            team_slot: 0,
            clan: TeamClan::Random,
            planet: Planet::Snowcrab,
            screen_width: max_render::layout::WINDOW_WIDTH as u32,
            screen_height: max_render::layout::WINDOW_HEIGHT as u32,
            mode: AppMode::Demo,
            demo_turns: 5,
            save_dir: None,
            save_data_dir: None,
            game_root: None,
            autosave: true,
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

    /// Horizon gRPC address/port.
    pub fn with_horizon(mut self, host: impl Into<String>, port: u16) -> Self {
        self.horizon_host = host.into();
        self.horizon_port = port;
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

    /// Enables/disables autosave (`SETUP.auto_save`).
    pub fn with_autosave(mut self, enabled: bool) -> Self {
        self.autosave = enabled;
        self
    }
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
    /// `TeamClan::Random` — C++ will pick a clan at random.
    pub clans: [TeamClan; PLAYER_TEAM_COUNT],
    /// Which team is the local player.
    pub player_team: TeamId,
    /// All **human** teams of the match (`TEAM_TYPE_PLAYER` slots).
    ///
    /// Hot-seat has more than one; a single-player match has exactly
    /// [`Self::player_team`]. The world generator types these slots as
    /// [`TeamKind::Player`], so the AI strategy/landing rule never touches them and
    /// their chosen landing points stay theirs (`analysis/glow-clan-landing.md` §3).
    /// A caller that leaves it empty keeps the former `player_team`-only typing.
    pub human_teams: Vec<TeamId>,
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

/// Application: match state + assets + camera + counters.
///
/// `D` is the transport policy of the facade ([`Dispatcher`]); the default
/// `LocalDispatcher` keeps every existing call-site — `App` means
/// `App<LocalDispatcher>` unless a network driver names the parameter explicitly
/// (`game-universe-stage-c.md` §2). Switching the mode means creating another
/// `App<D>`, not mutating this one (ADR §7.8).
///
/// Created without game files ([`App::new`]); assets are loaded explicitly
/// ([`App::init_assets`]), and the state — from a save ([`App::load_game`]) or by
/// generation ([`App::new_game`]). Everything else (tick, commands, frame,
/// digest) works without assets too: the map is rendered in a simplified way, units —
/// with team markers.
///
/// `Clone` was dropped together with the modular-AI layer (F1): the match owns a
/// [`max_drivers::DriverHost`], and a driver is a process/thread-bound adapter
/// (`Box<dyn PlayerDriver>`) that must not be duplicated by a state copy — a cloned
/// application would silently lead the same slot with two drivers. No caller cloned
/// an `App` (tests copy `AppConfig` or a world), so nothing else changed.
#[derive(Debug)]
pub struct App<D: Dispatcher = LocalDispatcher> {
    config: AppConfig,
    /// The owning facade over the match state (stage A).
    ///
    /// The `GameState` is not a field of `App`: the facade owns it and is the only
    /// mutable entry to the world. Stage C §5 removed the accessor bridge of
    /// stage B. SDL/UI Stage C3 narrows the field to the crate: the driver uses it
    /// in-crate (`self.universe…`), everything outside the crate installs a world
    /// through [`App::install_world`]/[`App::adopt_universe`], and integration
    /// tests use the hidden test accessor [`App::universe_mut`]. The dispatcher type
    /// is the `App` parameter: the universe and the application share the same
    /// transport policy.
    pub(crate) universe: GameUniverse<D>,
    /// The application event cursor (stage A: the combat sounds of a tick are read
    /// from the facade event stream, see [`App::tick`]).
    universe_events: max_core::universe::EventStream,
    /// The turn-machine event cursor (stage A: `local.rs` consumes
    /// `GameEvent::Turn` notices instead of calling `next_team` itself).
    ///
    /// A dedicated cursor is an independent position in the same buffer (owner
    /// decision 6): consuming turn notices cannot steal the combat sounds from
    /// [`App::universe_events`].
    turn_events: max_core::universe::EventStream,
    /// The music layer cursor (D2): its own position in the same event buffer, so the
    /// background music follows the match without touching the simulation state.
    music_events: max_core::universe::EventStream,
    assets: Option<Assets>,
    viewport: Viewport,
    ticks: u64,
    applied_commands: u64,
    /// Session UI state (M4.2): the selected unit, log, route preview
    /// and orders from input. **Not part of** the snapshot/CRC — selection
    /// must not change the simulation determinism ([`AppDigest`] does not see it).
    hud: hud::HudState,
    /// M-SP local match state (`None` — network/demo/menu).
    pub(crate) local: Option<local::LocalGame>,
    /// M-AI (F1): the drivers of this match (`ai-plugin-design.md` §3.2/§4).
    ///
    /// Empty in a match without external drivers, so a default match keeps the
    /// port's own AI for every computer slot (gate G1). The host is application
    /// state: it never enters the snapshot/CRC (N2) and is rebuilt from
    /// `LocalSetup::team_drivers` on every match start.
    pub(crate) driver_host: max_drivers::DriverHost,
    /// The `llm` section of `settings.jsonc` (`ai-plugin-design.md` §6.3, N11).
    ///
    /// Match configuration, not simulation state: an `llm.<model>` slot id is
    /// resolved here at match start, and the document never enters the snapshot/CRC.
    /// `None` — no LLM model is configured (the pre-LLM behavior).
    slot_providers: Option<max_ai_llm::SlotProviders>,
    /// Cycle 6: the `drivers.bt_tree` settings (`settings.jsonc`). Match
    /// configuration, never part of the snapshot/CRC: the `Players` screen shows the
    /// strategy on the `bt-tree` badge and the match start passes the profile of the
    /// **slot's clan** (or the explicit strategy) to the driver as its settings text.
    bt_tree: settings::BtTreeSettings,
    /// Open `BuildMenu` (P2). Not part of the snapshot/CRC — this is UI.
    build_menu: Option<buildmenu::BuildMenu>,
    /// Build site selection mode (`ORDER_STATE_SELECT_SITE`, C++
    /// `GameManager_TempTape` + `GameManager_GetBuilderUnitCursor`). Not part of
    /// the snapshot/CRC — the order is not issued before confirmation.
    pub(crate) build_site: Option<buildsite::BuildSiteSelect>,
    /// Open V70 save/load window (P3). Not part of the snapshot/CRC.
    pub(crate) save_load: Option<saveload::SaveLoadMenu>,
    /// Last V70 slot written or loaded — C++ `SaveLoadMenu_SaveSlot`
    /// (`game_manager.cpp:3053`, `saveloadmenu.cpp:440`). The target of the quick
    /// save/load (`Alt+S`/`Alt+L`, `GameManager_SaveLoadGame`). Not part of the
    /// snapshot/CRC.
    pub(crate) last_save_slot: i32,
    /// Open `OKCancelMenu` of the quick save/load (`okcancelmenu.cpp`). Modal;
    /// not part of the snapshot/CRC.
    pub(crate) save_confirm: Option<saveload::SaveConfirm>,
    /// Open match-exit confirmation (`OKCancelMenu` on `Esc`,
    /// `game_manager.cpp:5478`). Modal; not part of the snapshot/CRC.
    pub(crate) exit_dialog: Option<crate::exit_dialog::ExitDialog>,
    /// Whether the local match was paused before the exit dialog opened, so
    /// `Cancel` restores the previous state (like the pause dialog).
    pub(crate) exit_was_paused: bool,
    /// Open purchasable upgrades screen (P6). Not part of the snapshot/CRC.
    upgrade_menu: Option<upgrademenu::UpgradeMenu>,
    /// Open research screen (P7, `ResearchMenu`). Not part of the snapshot/CRC.
    research_menu: Option<researchmenu::ResearchMenu>,
    /// Open selected unit command menu (C++ `GameManager_PopupButtons`).
    /// Not part of the snapshot/CRC — this is UI.
    unit_menu: Option<unitmenu::UnitMenu>,
    /// Open unit statistics window (`UnitStats_Menu`, `STATS`), opened by
    /// an RMB on the selected unit (`game_manager.cpp:6747-6753`).
    /// Not part of the snapshot/CRC.
    unit_stats: Option<unitstats::UnitStatsMenu>,
    /// Open reports screen (`ReportMenu`, `REP_FRME`), opened by the `Reports`
    /// panel button (`GameManager_MenuClickReportButton`). Not part of the
    /// snapshot/CRC. Boxed: `App` is held on the stack in some tests and the
    /// report lists must not grow it inline.
    reports: Option<Box<reports::ReportsMenu>>,
    /// Open repair shop slot list (`RepairShopMenu`, `DEPOTFRM`/`HANGRFRM`) —
    /// the "which stored unit" selector opened by `activate`
    /// (`units_manager.cpp:997-1009`). Not part of the snapshot/CRC.
    repair_shop: Option<repairshopmenu::RepairShopMenu>,
    /// Open building self-destruct dialog (`UnitsManager_SelfDestructMenu`,
    /// windows `SELFDSTR`/`SLFDOPN`/`SLFDOK`). Not part of the snapshot/CRC.
    self_destruct: Option<selfdestruct::SelfDestructMenu>,
    /// UI sound queue for the current frame ([`sfx::Sfx`]): played by `main.rs`
    /// (`AudioPlayer`), tests check events against it. Not part of the snapshot/CRC.
    sounds: Vec<sfx::Sfx>,
    /// Combat sounds for the frame ([`sfx::CombatSfx`]): a unit's shot/hit/explosion
    /// (`max_core::UnitSound` → `SC_UNITS`). Played by `main.rs`; not part of
    /// the snapshot/CRC.
    unit_sounds: Vec<sfx::CombatSfx>,
    /// Engine/building/turret sounds of the **selected** unit
    /// ([`unitsfx::SelectedUnitSounds`], `SoundManager::PlaySfx(unit, …)`). Frame
    /// state only: the simulation is read, never written; not part of the snapshot/CRC.
    unit_sfx: unitsfx::SelectedUnitSounds,
    /// The loop the selected unit's persistent sound must keep sounding
    /// (`SoundManager::m_sfx`): `Some` — `idle`/`drive`/`building` with the
    /// camera-attenuated gain of the frame. Played/kept by
    /// [`App::present_combat_audio`]; not part of the snapshot/CRC.
    unit_loop: Option<sfx::CombatSfx>,
    /// The loop must restart even when its tag did not change (the selection moved).
    unit_loop_restart: bool,
    /// Open pause dialog (`PauseMenu_Menu` → `DialogMenu`, `Alt+P`).
    pause_dialog: Option<dialog::DialogMenu>,
    /// What the pause was before the dialog was opened (to restore after `OK`).
    pause_was_paused: bool,
    /// Open mine extraction allocation dialog (C++ `AllocMenu`, window
    /// `ALLOCFRM`). Not part of the snapshot/CRC — this is UI; the values live in the unit
    /// fields (`raw_mining`/`fuel_mining`/`gold_mining`).
    alloc_menu: Option<allocmenu::AllocMenu>,
    /// Open X-FER window (C++ `TransferMenu`, `XFERPIC`). Not part of the snapshot/CRC:
    /// the amount goes as order **08/P3** (`transfer_cargo`).
    transfer_menu: Option<transfermenu::TransferMenu>,
    /// Open help window over the game (P7, `HelpMenu`). Not part of the snapshot/CRC.
    help: Option<helpmenu::HelpScreen>,
    /// C++ help mode (`HelpMenu_Menu`, `helpmenu.cpp:315`): cursor
    /// `CURSOR_HELP`, the window opens on a click on an element. Not part of the snapshot/CRC.
    help_mode: Option<helpmenu::HelpMode>,
    /// Visual unit positions in cells (fractional) — drawing only.
    ///
    /// A routed unit is drawn on its simulation position (the simulation itself
    /// walks `x/y` 4-5 pixels per movement-budget window); this map still carries
    /// the fallback position of a unit whose position changed without a walked
    /// route (save/load, transport/state synchronization). These values are not part
    /// of the CRC/snapshot.
    visual_units: std::collections::HashMap<UnitId, (f32, f32)>,
    /// Last known frame target of a unit in cells (fractional): the simulation cell
    /// of a ground/sea unit, the **pixel** position (`unit->x/y / 64`) of an
    /// aircraft — from its changes the fallback visual route is built. UI state, not
    /// part of the snapshot.
    visual_goals: std::collections::HashMap<UnitId, (f32, f32)>,
    /// Queue of route cells the frame still has to pass — the fallback for a
    /// position write the simulation did not walk. A routed unit is drawn on the
    /// simulation position and never uses this queue. Each point stores the movement
    /// direction toward it (`VisualStep.angle`), so that the sprite turns at the turn
    /// cell, not earlier.
    visual_paths: std::collections::HashMap<UnitId, std::collections::VecDeque<VisualStep>>,
    /// Simulation speed of a unit at the previous frame (`UnitInfo::speed`), used by
    /// the fallback route: the difference against the current value is the movement
    /// points the simulation spent since the last frame. Frame-only, not part of the
    /// snapshot/CRC.
    visual_speeds: std::collections::HashMap<UnitId, u16>,
    /// Presentation corpses ([`CorpseVisual`]) — the fallback for a unit removed
    /// while its **frame** route (a save/load/transport jump) was still walking.
    ///
    /// A unit killed while it walks a route is already drawn on the simulation pixel
    /// (the simulation paces the movement and the frame follows it), so the ordinary
    /// combat death needs no record. The walk is finished from here only when the
    /// frame is behind for an un-walked position write. Frame only, not part of the
    /// snapshot/CRC.
    corpse_visuals: std::collections::BTreeMap<UnitId, CorpseVisual>,
    /// Frame-side offset in **pixels** of an explosion effect against the pixel the
    /// simulation stored for it (`UnitsManager_StartExplosion`,
    /// `units_manager.cpp:3991-3994`).
    ///
    /// The oracle deploys the blast on the dying unit's cell and then aligns it with
    /// the unit's `x/y` — the pixel the sprite is drawn at. For a routed unit the
    /// sprite is the simulation pixel, so the offset is zero. The fallback route
    /// (save/load/transport) may still lag the cell, so the blast is drawn at the
    /// corpse instead of jumping ahead. The offset (`frame pixel - simulation pixel`)
    /// follows the walking corpse for the whole animation, so corpse and blast end on
    /// the death pixel together. Frame-only, not part of the snapshot/CRC.
    effect_offsets: std::collections::HashMap<UnitId, (i32, i32)>,
    /// The unit a blast belongs to, remembered by the frame (`effect_offsets`).
    ///
    /// `unit_order::progress_explosion` clears `UnitInfo::parent_unit` half-way
    /// through the animation; the frame keeps the link so the blast stays on the
    /// corpse (which may still be walking to the death pixel) instead of freezing
    /// in mid-air. Frame-only, not part of the snapshot/CRC.
    effect_parents: std::collections::HashMap<UnitId, UnitId>,
    /// The team whose turn closed on the previous frame (`max_core::ClosingTurn`).
    ///
    /// Routed units are drawn on the simulation position in every phase (the
    /// simulation paces them by the movement budget), so the frame keeps the closing
    /// team for one more frame only because the tick that enters the **last** cell
    /// (the halt of an intercept) also ends the closing state: the last cell of the
    /// closing team is drawn on the simulation position as well. Frame only, not part
    /// of the snapshot/CRC.
    closing_visual_team: Option<TeamId>,
    /// Frame-side vision of the local player's team — the live scan coverage
    /// computed from the **visual** anchors, so the radar (the minimap fog and the
    /// unit dots) moves on arrival, not earlier
    /// (`Access_UpdateMapStatus` is called from `UnitInfo::Move` when the sprite
    /// crosses into the cell, `unitinfo.cpp:1787-1816`). The fog closes when the
    /// last scanner leaves (`Access_OnCellHidden`, `access.cpp:576`) — there is no
    /// explored memory. Frame-only: it is not part of the snapshot/CRC, and
    /// `dt = 0` copies the simulation exactly.
    vision: vision::VisionView,
    /// Visual frame clock of units (`FrameAnimation`).
    ///
    /// Three mechanisms: the builder cycle (`ProcessOrderBuild`), the animation of
    /// `ANIMATED` buildings (`ProcessOrderSentry`, e.g. RADAR) and the
    /// `SPINNING_TURRET` radar (`SpinningTurretAdvanceAnimation`, AWAC/SCANNER).
    /// Factory and mine
    /// frames are **not advanced** by time (DOS capture §7.2): they have state
    /// frames, and the visible blinking comes from palette cycles
    /// [`App::color_cycles`]. They are not part of the snapshot/CRC: the simulation does not store
    /// a "frame number" — it stores only `moved`/`image_index`, which C++
    /// uses as a counter. `dt = 0` (QA/headless) — the static C++ frame,
    /// deterministically.
    frame_anims: std::collections::HashMap<UnitId, FrameAnim>,
    /// Flight-bob clock of the hovering air units (`UnitInfo::ShakeAir`).
    ///
    /// `UnitInfo::Animate` shifts the sprite of a `HOVERING` unit by one pixel
    /// every second order tick and the shadow by twice that amount
    /// (`unitinfo.cpp:4636-4678`). The port keeps the C++ 64-step counter from
    /// real `dt`; frame-only, not part of the snapshot/CRC, and `dt = 0`
    /// (QA/headless) leaves the sprite at rest.
    hover_anims: std::collections::HashMap<UnitId, HoverAnim>,
    /// Water-bob clock of the sea units standing on water (`UnitInfo::ShakeWater`).
    ///
    /// `UnitInfo::Animate` shifts the sprite of a `MOBILE_SEA_UNIT`/`SEAMINE` unit
    /// on water by one pixel every 32nd order tick and pulls it back on the next
    /// 32nd (`unitinfo.cpp:4592-4634`). The port keeps the C++ `moved` counter from
    /// real `dt`; frame-only, not part of the snapshot/CRC, and `dt = 0`
    /// (QA/headless) leaves the sprite at rest.
    water_bob_anims: std::collections::HashMap<UnitId, WaterBobAnim>,
    /// Palette cycle clock (`World::InitColorCycles` +
    /// `World::UpdateColorAnimations`): 11 DAC slot ranges that
    /// rotate at 2/6/8/9/10 fps. It is they that make the building beacons blink
    /// and the drill indicator — the sprite frames are not advanced
    /// (`origins/max-original-dasm/formats/unit-animation.md` §7.3). They are not part of the
    /// snapshot/CRC; `dt = 0` (QA/headless) leaves the palette original.
    color_cycles: max_render::palette::ColorCycles,
    /// Snapshot of the system palette with rotated ranges (frame cache).
    ///
    /// `None` — the cycles have not stepped yet (or `dt = 0`): the unchanged
    /// `Assets::system_palette` is drawn.
    cycle_palette: Option<max_render::palette::Palette>,
    /// "Growth" of a just-placed unit (`UnitsManager_ScaleUnit`).
    ///
    /// `scaler_adjust` — a **simulation** field (`UnitInfo::RenderSprite`:
    /// scale `2^-scaler`); here — only the visual transition to the full
    /// size by real `dt`. `dt = 0` (QA/headless) — full size.
    growth_anims: std::collections::HashMap<UnitId, GrowthAnim>,
    /// FLC animation of the selected unit's portrait (`WINDOW_CORNER_FLIC`).
    ///
    /// UI state: not part of the snapshot/CRC. `None` — no unit selected, the type
    /// has no `F_*` resource or the FLC did not load (then the portrait — sprite ×2,
    /// see `panels::draw_portrait`).
    portrait: Option<portrait::PortraitAnim>,
    /// Portrait animation playback — C++ `GameManager_PlayFlic`
    /// (`game_manager.cpp:202`): **stopped by default** (`:3016`), toggled by a
    /// click on the portrait below its 14 px name strip (`:6637-6642`) and by the
    /// `PLAY_OF`/`PAUSE_OF` panel buttons (`:3866-3874`). Frame-only: not part of
    /// the snapshot/CRC.
    portrait_playing: bool,
    /// Opening/closing animation of the left panel cover halves
    /// ([`panel_anim::PanelAnimation`], `MenuLandingSequence`). Started by the
    /// interactive driver ([`App::open_panel`]/[`App::close_panel`]) and advanced
    /// by the real frame time ([`App::advance_panel_animation`]). Frame-only: not
    /// part of the snapshot/CRC, and `dt = 0` leaves it frozen.
    panel_anim: panel_anim::PanelAnimation,
    /// User settings (`SETUP`/`PREFERENCES`/`OPTIONS` from
    /// `settings.cpp`). Not part of the snapshot/CRC: only `effects` (frames)
    /// and sound affect the simulation.
    pub(crate) preferences: Preferences,
    /// Campaign mission count of the mission registry
    /// (`MissionManager::GetMissions(MISSION_CATEGORY_CAMPAIGN).size()`).
    ///
    /// The bound of the victory progression (`menu.cpp:518-545`): the drivers record
    /// it once the registry is built (`App::set_campaign_mission_count`), and the
    /// headless mission start does too. Not part of the snapshot/CRC.
    pub(crate) campaign_mission_count: Option<usize>,
    /// 0-based registry position of the campaign mission being played
    /// (`MissionManager::GetMissionIndex`; `game_file_number - 1`).
    ///
    /// Set by the mission start (`menu.cpp:2052-2056`) or reconstructed from the V70
    /// header mission index on a save load (`saveload.cpp:772`); cleared by
    /// [`App::adopt_universe`]. The victory wrap-up advances from it. Not part of the
    /// snapshot/CRC.
    pub(crate) campaign_mission_index: Option<usize>,
    /// Open `Preferences` dialog (panel button, C++ `OptionsMenu`).
    /// Not part of the snapshot/CRC — this is UI.
    pub(crate) preferences_dialog: Option<PreferencesDialog>,
    /// Frame number of the `BLDMRK1..5` construction markers blinking
    /// (`DrawMap_BuildMarkImageIndex`) and seconds until the next one.
    ///
    /// C++ changes the frame every three map redraws
    /// (`DrawMap_BuildMMarkDelayCounter`), the port — by the visual clock
    /// ([`BUILD_MARKER_FRAME_SECONDS`], 10 frames/s, like the builder cycle); at
    /// `dt = 0` (QA/headless) the frame is static and the goldens deterministic.
    pub(crate) build_marker_step: u8,
    pub(crate) build_marker_elapsed: f32,
    /// Selection indicator color — `GameManager_MarkerColor`
    /// (`game_manager.cpp:222`): `0xFF` (white) or `0x00` (black).
    /// Toggled every [`render::UNIT_SELECTOR_BLINK_SECONDS`] (210 ms,
    /// `game_manager.cpp:1189-1192`); at `dt = 0` (QA/headless) — `0xFF`.
    pub(crate) marker_color_index: u8,
    pub(crate) marker_color_elapsed: f32,
    /// Mouse and the "held" LMB for edge camera scrolling
    /// (`GameManager_ProcessInput`/`GameManager_SetGridOffset`). Not part of the
    /// snapshot/CRC — pure input.
    pub(crate) scroll: scroll::ScrollState,
    /// Target of the running zoom-in series (owner decision 2026-12-01): the cell
    /// the camera glides to while the wheel/keys zoom in. Not part of the
    /// snapshot/CRC — presentation only.
    pub(crate) zoom_anchor: Option<ZoomAnchor>,
}

/// Cursor anchor of the running zoom-in series — [`App::zoom_to`].
///
/// The target of a zoom-in series is **one** cell: the cell under the pointer when
/// the series started. Re-reading "the cell under the pointer" every step would
/// make the target slide away (the camera pan changes the world point under the
/// fixed pointer pixel, and the pointer cell drifts across the cells), so the cell
/// is latched here. A step continues the series only from exactly the camera and
/// pointer state the previous step left; any other step — a pointer move, a camera
/// move between the steps, a zoom-out — starts a new series at the cell under the
/// pointer of that step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ZoomAnchor {
    /// Zoom level the previous step of the series reached.
    pub(crate) zoom: u32,
    /// Camera centre the previous step of the series left.
    pub(crate) center: (i32, i32),
    /// Pointer point in map-view pixels of the series.
    pub(crate) screen: (i32, i32),
    /// Cell under the pointer when the series started.
    pub(crate) cell: (i16, i16),
}

/// Visual frame clock of one unit.
///
/// Each counter lives independently: the builder advances frames at 10 Hz
/// ([`BUILDER_ANIM_FRAME_SECONDS`]), an `ANIMATED` building — on every C++ tick
/// ([`SENTRY_ANIM_FRAME_SECONDS`]), a `SPINNING_TURRET` radar — on every C++
/// `UnitsManager_ProcessOrder` tick ([`SPINNING_TURRET_ANIM_FRAME_SECONDS`]).
/// There are no factory frames: C++ does not
/// advance them by time, the palette provides the blinking. All of them — for the frame only and
/// not part of the snapshot/CRC.
#[derive(Debug, Clone, Copy, Default)]
struct FrameAnim {
    /// Seconds since the last builder frame shift.
    builder_elapsed: f32,
    /// `0` — `+16` (construction start), `1` — `+24`, `2` — `+32` (C++ `+8`).
    builder_step: u8,
    /// Seconds since the last `ProcessOrderSentry` tick.
    sentry_elapsed: f32,
    /// `ProcessOrderSentry` tick number (ANIMATED building).
    sentry_step: u32,
    /// Seconds since the last `SpinningTurretAdvanceAnimation` tick.
    turret_elapsed: f32,
    /// `SpinningTurretAdvanceAnimation` tick number (`SPINNING_TURRET`).
    turret_step: u32,
}

/// Visual "growth" transition from `scaler_adjust` to full size.
#[derive(Debug, Clone, Copy)]
struct GrowthAnim {
    /// Scale at the first frame (`render::scaler_scale`), 1/16..1/2.
    start: f32,
    /// Animation seconds; after [`GROWTH_ANIM_SECONDS`] — full size.
    elapsed: f32,
}

/// Flight-bob clock of one hovering air unit — `UnitInfo::ShakeAir`.
///
/// C++ (`unitinfo.cpp:4636-4678`): every `Animate()` call (one order tick,
/// [`ORDER_TICK_SECONDS`]) advances the 6-bit `moved` counter and on every even
/// tick shifts the sprite by one pixel along `DIRECTION_OFFSETS[moved / 8]`,
/// alternating sign every four ticks; the shadow moves three times as far.
/// The offsets add up to a 2-pixel swing and cancel at the end of each 8-tick
/// block. Frame only — not part of the snapshot/CRC.
#[derive(Debug, Clone, Copy, Default)]
struct HoverAnim {
    /// Seconds since the last `ShakeAir` step.
    elapsed: f32,
    /// C++ `moved` counter, `0..64`.
    step: u8,
}

/// Whether the unit hovers (`UnitInfo::Animate`: `flags & HOVERING`).
fn is_hovering_unit(unit: &UnitInfo) -> bool {
    unit.flags & unit_flags::HOVERING != 0
}

/// Water-bob clock of one sea unit — `UnitInfo::ShakeWater`.
///
/// C++ (`unitinfo.cpp:4592-4634`): every `Animate()` call (one order tick,
/// [`ORDER_TICK_SECONDS`]) advances the unbounded `moved` counter; on every 32nd
/// tick the sprite is pushed one pixel along `DIRECTION_OFFSETS[moved / 64]` and
/// on the next 32nd tick pulled back, so a ship rocks around its anchor.
/// Frame only — not part of the snapshot/CRC.
#[derive(Debug, Clone, Copy, Default)]
struct WaterBobAnim {
    /// Seconds since the last `ShakeWater` step.
    elapsed: f32,
    /// C++ `moved` counter of the water bob.
    step: u32,
}

/// Whether the unit takes the water bob (`UnitInfo::Animate`, `unitinfo.cpp:5064`):
/// any `MOBILE_SEA_UNIT` (amphibious included) and the sea mine. The caller still
/// has to check that the unit stands on water.
fn is_water_bobbing_unit(unit: &UnitInfo) -> bool {
    unit.flags & unit_flags::MOBILE_SEA_UNIT != 0 || unit.unit_type == UnitType::SeaMine
}

/// Seconds per frame of the builder working cycle.
///
/// C++ `UnitsManager_ProcessOrderBuild` advances the frame every second tick
/// (`moved & 1`), and the original tick is ~30 Hz; here the frames go by real
/// interface time, 10 frames/s — the `+16 → +24 → +32` cycle in 0.3 s.
pub const BUILDER_ANIM_FRAME_SECONDS: f32 = 0.1;

/// Number of frames in the construction marker cycle — `BLDMRK1..5`
/// (`DrawMap_BuildMarkImages`, `drawmap.cpp:49`).
pub const BUILD_MARKER_FRAMES: usize = 5;

/// Seconds per construction marker blinking frame.
///
/// C++ changes the frame every three map redraws (`DrawMap_BuildMMarkDelayCounter`
/// = 3), and the map is drawn ~30 times per second → ~10 frames/s. The port takes the same
/// frequency through the visual clock, because its frame rate is not 30 Hz.
pub const BUILD_MARKER_FRAME_SECONDS: f32 = 0.1;

/// Seconds per `ProcessOrderSentry` frame (`ANIMATED` building, RADAR).
///
/// C++ advances the frame on every order processing tick (`UnitsManager_ProcessTick`
/// → `UnitsManager_ProcessOrders` → `UnitsManager_ProcessOrderSentry`), and the tick —
/// ~30 Hz (`TickTimer`, `timer_get`). In the interactive mode this clock follows real
/// `dt`: 1/30 s per frame, 16 RADAR frames — a revolution in ~0.53 s.
pub const SENTRY_ANIM_FRAME_SECONDS: f32 = 1.0 / 30.0;

/// Seconds per `SpinningTurretAdvanceAnimation` frame (`SPINNING_TURRET`: AWAC,
/// SCANNER).
///
/// C++ calls `UnitInfo::SpinningTurretAdvanceAnimation`
/// (`units_manager.cpp:3263-3266` → `unitinfo.cpp:3891`) from
/// `UnitsManager_ProcessOrder`, i.e. on every order-processing tick — exactly the
/// tick of [`ORDER_TICK_SECONDS`] (`TIMER_FPS_TO_MS(24)` ≈ 42 ms). One turn:
/// `AWAC`'s 30-frame radar in ~1.25 s, `SCANNER`'s 16-frame one in ~0.67 s.
/// Frame-only: the simulation keeps the C++ `turret_image_index`, the port does
/// not advance it, so the snapshot/CRC do not change; `dt = 0` (QA/headless)
/// gives the static C++ frame.
pub const SPINNING_TURRET_ANIM_FRAME_SECONDS: f32 = ORDER_TICK_SECONDS;

/// Whether the mine drill frames `1..15` are advanced.
///
/// The DOS capture (`origins/max-original-dasm/formats/unit-animation.md` §7.2) showed
/// that when idle the mine body is static; the 16 body frames are **eight clan
/// variants × two state frames** (`UnitInfo::UnitInfo`, `unitinfo.cpp:281-283`),
/// not a drill animation. Frames `16..23` are complex connectors. The visible
/// activity of an active mine is the palette cycle of the drill indicator
/// (`World::InitColorCycles`), so [`render::MINING_DRILL_FRAMES_ENABLED`] stays
/// `false` — see [`crate::render::MINING_DRILL_FRAMES_ENABLED`] for the evidence.
pub use crate::render::MINING_DRILL_FRAMES_ENABLED;

/// Period of one C++ order-processing tick, seconds.
///
/// `GameManager_IsTickDue` (`game_manager.cpp:5103`) lets a tick through when
/// `TickTimer_HaveTimeToThink(TIMER_FPS_TO_MS(24))` is `false`; the tick then
/// re-stamps `TickTimer_LastTimeStamp` (`:5178`), so a tick is due every
/// `TIMER_FPS_TO_MS(24) = 1000/24 ≈ 42 ms` (`timer.h:27`). All per-tick order
/// animations (`UnitsManager_ProcessOrderAwaitScaling`, the builder frame, the
/// `ProcessOrderSentry` step) run at this rate. Frame-only: the constant is not
/// part of the snapshot/CRC.
pub const ORDER_TICK_SECONDS: f32 = 0.042;

/// Number of `scaler_adjust` steps of the building "growth".
///
/// `UnitInfo::PrepareConstructionSite` (`unitinfo.cpp:4141`) sets
/// `scaler_adjust = 4`; `UnitsManager_ProcessOrderAwaitScaling`
/// (`units_manager.cpp:3159-3173`) decrements it once per order tick — 4 → 3 → 2 → 1 → 0,
/// i.e. `2^-n` = 1/16 → 1/8 → 1/4 → 1/2 → 1 (`UnitInfo::RenderSprite`,
/// `unitinfo.cpp:3085`; [`crate::render::scaler_scale`]). Four ticks in total.
pub const GROWTH_ANIM_STEPS: u32 = 4;

/// Duration of the visual unit "growth", seconds.
///
/// C++ takes [`GROWTH_ANIM_STEPS`] order ticks ([`ORDER_TICK_SECONDS`]) to go from
/// `scaler_adjust = 4` to `0`, so a building is at full size at
/// `4 × 42 ms = 168 ms` after the scale order. In the interactive mode the port
/// smooths the same four steps linearly over this time; `dt = 0` (QA/headless)
/// immediately gives full size, so that the frames remain deterministic.
/// (The previous value of 1 s was ~6× slower than the oracle.)
pub const GROWTH_ANIM_SECONDS: f32 = GROWTH_ANIM_STEPS as f32 * ORDER_TICK_SECONDS;

/// Speed of the visible unit movement on the map — cells per second.
///
/// Original: `UnitInfo::Move` (`unitinfo.cpp:1730`) moves the unit by `velocity`
/// pixels per tick, and `Paths_CalculateStep` (`paths.cpp:292`) limits
/// `max_velocity` to eight pixels; the tick is about 30 Hz (`TickTimer`,
/// `timer_get`). One cell — `GFX_MAP_TILE_SIZE = 64` px: 8 × 30 / 64 ≈
/// **3.75 cells/s**. We take 4 — this way the frame passes the route in the same time
/// as the pixel movement in C++.
///
/// The simulation itself paces every routed unit to this rate
/// (`max_core::MOVEMENT_CELLS_PER_SECOND`, the per-tick movement budget), so the
/// sprite is drawn on the simulation position and this value only remains the budget
/// of the fallback frame route (a position write the simulation did not walk).
pub const VISUAL_CELLS_PER_SECOND: f32 = 4.0;

/// A jump larger than this number of cells is not a route but a teleport/state
/// synchronization: the visual position is set to the target without animation.
///
/// The movement budget does **not** reach this branch: a routed unit is drawn on the
/// simulation pixel (`max_core::MOVEMENT_CELLS_PER_SECOND`, 4-5 pixels per tick).
/// A save/load or a transport synchronization keeps the snap: the route is
/// unknown there.
pub const VISUAL_TELEPORT_CELLS: i32 = 6;

/// Frame target of a unit in fractional cells — where the sprite has to be drawn.
///
/// * Ground/sea and air units: the **simulation pixel** `UnitInfo::x/y` divided by
///   `GFX_MAP_TILE_SIZE` — the simulation walks routed units pixel by pixel
///   (`unit_order::unit_move`, `unit_order::air_path_execute`) at the movement-budget
///   pace (`max_core::MOVEMENT_CELLS_PER_SECOND`), so `x/y` is smooth in every
///   frame and the sprite simply follows it.
/// * Missiles: their `x/y` is the projectile pixel, but the oracle draws them
///   through the frame route (they are not paced — `Paths_DrawMissile` batches four
///   air steps per tick); the frame interpolates the projectile cell
///   (`unit.grid`) through [`App::visual_paths`].
pub(crate) fn visual_target(unit: &UnitInfo) -> (f32, f32) {
    if unit.flags & unit_flags::MISSILE_UNIT != 0 {
        return (f32::from(unit.grid.x), f32::from(unit.grid.y));
    }

    let tile = max_core::unit_order::GFX_MAP_TILE_SIZE as f32;

    (f32::from(unit.x) / tile, f32::from(unit.y) / tile)
}

/// Whether the frame draws this unit on the simulation position — the port of the
/// oracle's single sprite state.
///
/// The simulation itself walks every routed unit **pixel by pixel** at the
/// movement-budget pace (`max_core::MOVEMENT_CELLS_PER_SECOND`), so the sprite
/// **is** the simulation: [`UnitInfo::route_pending`] selects those units, of every
/// team and in every phase. Projectiles are excluded: the oracle flies them by
/// `max_velocity` pixel steps — far faster than the budget — and they carry no
/// route sprite, so the frame keeps their pixel route in [`App::visual_paths`].
fn draws_on_simulation_position(unit: &UnitInfo) -> bool {
    unit.route_pending() && unit.flags & unit_flags::MISSILE_UNIT == 0
}

/// Walks a unit's visual route by no more than `budget` cells — the per-frame
/// budget of the **fallback** frame route in [`App::update_visual_units`]
/// ([`VISUAL_CELLS_PER_SECOND`] × the frame time). A routed unit is drawn on the
/// simulation position and never reaches this walk.
///
/// The remaining budget is carried over to the next waypoint, so the speed is
/// constant; a waypoint closer than the budget is reached exactly, so the sprite
/// never overshoots the halt pixel. Used for the units of the simulation and for
/// the presentation corpses ([`CorpseVisual`]) that finish their walk after the
/// simulation removed them.
fn advance_visual_route(
    current: &mut (f32, f32),
    queue: &mut std::collections::VecDeque<VisualStep>,
    budget: f32,
) {
    let mut left = budget;

    while left > 0.0 {
        let Some(&waypoint) = queue.front() else {
            break;
        };
        let dx = waypoint.x - current.0;
        let dy = waypoint.y - current.1;
        let distance = dx.abs().max(dy.abs());

        if distance <= left {
            *current = (waypoint.x, waypoint.y);
            queue.pop_front();
            left -= distance;
        } else {
            let factor = left / distance;
            current.0 += dx * factor;
            current.1 += dy * factor;
            left = 0.0;
        }
    }
}

/// Pixel point the frame draws a unit's sprite at — the C++ `UnitInfo::x/y` of the
/// sprite ([`render::unit_anchor_world`]/[`render::air_pixel_anchor`] without the
/// hover bob and the construction-tape shift).
///
/// Ground/sea and air: the simulation pixel `x/y` (the movement budget walks it,
/// and `UnitInfo::SetPosition` keeps a standing unit on the cell center; a 2×2
/// building on `+31`). Missiles: their frame route is cell-based, so the anchor is
/// the center of the interpolated cell.
///
/// Used by the frame to align effects with the sprite without touching the
/// simulation: `UnitsManager_StartExplosion` aligns the blast with `unit->x/y`
/// (`units_manager.cpp:3991-3994`), which in the port is this frame point.
fn frame_pixel_anchor(unit: &UnitInfo, visual: (f32, f32)) -> (f32, f32) {
    let tile = max_core::unit_order::GFX_MAP_TILE_SIZE as f32;

    if unit.flags & unit_flags::MISSILE_UNIT != 0 {
        // A missile's visual position is its interpolated cell (`visual_target`).
        return (
            (visual.0 * tile + tile / 2.0).round(),
            (visual.1 * tile + tile / 2.0).round(),
        );
    }

    ((visual.0 * tile).round(), (visual.1 * tile).round())
}

/// One step of a unit visual route: the point in cells and the movement direction
/// to it (`Paths_GetAngle`, 0..7).
///
/// The angle is stored **per segment**, not read from `UnitInfo::angle` at
/// the frame moment. This queue is the fallback of a position write the simulation
/// did not walk (save/load, transport/state synchronization): the simulation has
/// already turned toward the next cell — or gone further — while the sprite still
/// walks this segment. Without the angle snapshot the frame would show a turn
/// 45–90° before the sprite reached the turn cell: the unit would "look" sideways
/// while moving straight.
#[derive(Debug, Clone, Copy, PartialEq)]
struct VisualStep {
    /// Cell coordinate (fractional — at intermediate jump points).
    x: f32,
    /// Cell coordinate (fractional).
    y: f32,
    /// Movement direction toward this point: `Paths_GetAngle(dx, dy)`.
    angle: u8,
    /// Movement points the simulation spent to enter this cell
    /// (`Paths_CalculateStep`: `normalized_cost`). It is subtracted from the
    /// displayed speed when the sprite finishes the step, so the corner panel's
    /// `Speed` row falls exactly as the unit visually walks the fallback route.
    speed: u16,
}

/// A dead unit whose sprite still has a route to the point where the simulation
/// killed it — a **presentation corpse**.
///
/// A routed unit is drawn on the simulation position (the simulation paces the
/// route itself), so it needs no record. This is the fallback of a save/load or a
/// transport/state synchronization: the frame walks the un-simulated route at
/// [`VISUAL_CELLS_PER_SECOND`] while the unit may be killed and removed by
/// `unit_order::progress_explosion` → `access::build_clearing` in the middle of its
/// blast. The record keeps the last simulation snapshot and the death point, so the
/// corpse finishes the walk to the death cell instead of freezing (or vanishing) in
/// mid-air.
///
/// Frame only: not part of the snapshot/CRC and never read by the simulation.
#[derive(Debug, Clone, PartialEq)]
pub struct CorpseVisual {
    /// Last simulation snapshot of the unit (drawn while the walk lasts).
    pub unit: UnitInfo,
    /// The frame-space point the simulation died on — the same space as
    /// `visual_target` (cell center for ground/sea, `x/y / 64` for an aircraft).
    pub death: (f32, f32),
}

/// Selected unit order at the tick start — for auto-selection
/// (`Preferences::auto_select`) after the order completes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrderSnapshot {
    /// Unit id at the snapshot moment.
    pub id: UnitId,
    /// Order (`UnitInfo::orders`).
    pub orders: UnitOrder,
    /// Execution state (`UnitInfo::state`).
    pub state: UnitOrderState,
    /// Whether there was a route (`UnitInfo::path`).
    pub has_path: bool,
    /// Movement points at the tick start (`UnitInfo::speed`).
    pub speed: u16,
}

// Dispatcher-agnostic surface (`game-universe-stage-c.md` §2): simulation, the
// HUD/menu/UI layers and rendering. The temporary network bridge of §2 is removed
// in §5 — the driver reaches the facade through the `universe` field.
impl<D: Dispatcher> App<D> {
    /// Configuration.
    pub fn config(&self) -> &AppConfig {
        &self.config
    }

    /// Editable configuration (e.g. before `init_assets`).
    pub fn config_mut(&mut self) -> &mut AppConfig {
        &mut self.config
    }

    /// Assigns the `llm` section of `settings.jsonc` for the next local match
    /// (`ai-plugin-design.md` §6.3, N11).
    pub fn set_slot_providers(&mut self, providers: Option<max_ai_llm::SlotProviders>) {
        self.slot_providers = providers;
    }

    /// The configured LLM document (`None` — no LLM model is configured).
    pub fn slot_providers(&self) -> Option<&max_ai_llm::SlotProviders> {
        self.slot_providers.as_ref()
    }

    /// Assigns the training-tree settings (`drivers.bt_tree` of `settings.jsonc`,
    /// cycle 6) for the next local match.
    ///
    /// Without an explicit strategy (`BtTreeSettings::explicit == false`) the tree
    /// derives its profile from the clan of the slot it leads
    /// ([`settings::BtTreeSettings::profile_for_clan`],
    /// `analysis/glow-clan-landing.md` §2).
    pub fn set_bt_tree_settings(&mut self, settings: settings::BtTreeSettings) {
        self.bt_tree = settings;
    }

    /// Assigns an **explicit** training-tree strategy (the named strategy wins the
    /// clan, as in the oracle).
    pub fn set_bt_tree_profile(&mut self, profile: max_drivers::StrategyProfile) {
        self.bt_tree = settings::BtTreeSettings::with_profile(profile);
    }

    /// The configured training-tree settings (no explicit strategy by default).
    pub const fn bt_tree_settings(&self) -> settings::BtTreeSettings {
        self.bt_tree
    }

    /// Adapter diagnostics of the driver that leads `team` (tokens, prompt, commands).
    ///
    /// The smoke run (`examples/llm_smoke.rs`) uses it to log a live provider match;
    /// the simulation never reads it.
    pub fn driver_report(&self, team: TeamId) -> Option<max_drivers::DriverReport> {
        self.driver_host.report(team)
    }

    /// Assembles the application around a world built by `make_universe` (stage C §4.2).
    ///
    /// The single constructor body of both surfaces: [`App::new`] passes an empty
    /// `LocalDispatcher` world, [`App::new_network`] a `NetworkDispatcher` one.
    /// Everything around the universe is dispatcher-agnostic. The world arrives from
    /// a closure so that the large `GameUniverse` is built once, in place, instead
    /// of being copied through a by-value argument (the state is ~75 KB and debug
    /// builds memcpy it on every move).
    fn with_universe(config: AppConfig, make_universe: impl FnOnce() -> GameUniverse<D>) -> Self {
        let viewport = Viewport::new(config.screen_width, config.screen_height);
        let universe = make_universe();
        let universe_events = universe.subscribe();
        let turn_events = universe.subscribe();
        let music_events = universe.subscribe();

        Self {
            config,
            universe,
            universe_events,
            turn_events,
            music_events,
            assets: None,
            viewport,
            ticks: 0,
            applied_commands: 0,
            hud: hud::HudState::new(),
            local: None,
            driver_host: max_drivers::DriverHost::new(),
            slot_providers: None,
            bt_tree: settings::BtTreeSettings::default(),
            build_menu: None,
            build_site: None,
            save_load: None,
            last_save_slot: saveload::DEFAULT_SAVE_SLOT,
            save_confirm: None,
            exit_dialog: None,
            exit_was_paused: false,
            upgrade_menu: None,
            research_menu: None,
            unit_menu: None,
            unit_stats: None,
            reports: None,
            repair_shop: None,
            self_destruct: None,
            sounds: Vec::new(),
            unit_sounds: Vec::new(),
            unit_sfx: unitsfx::SelectedUnitSounds::default(),
            unit_loop: None,
            unit_loop_restart: false,
            pause_dialog: None,
            pause_was_paused: false,
            alloc_menu: None,
            transfer_menu: None,
            help: None,
            help_mode: None,
            visual_units: std::collections::HashMap::new(),
            visual_goals: std::collections::HashMap::new(),
            visual_paths: std::collections::HashMap::new(),
            visual_speeds: std::collections::HashMap::new(),
            corpse_visuals: std::collections::BTreeMap::new(),
            effect_offsets: std::collections::HashMap::new(),
            effect_parents: std::collections::HashMap::new(),
            closing_visual_team: None,
            vision: vision::VisionView::default(),
            frame_anims: std::collections::HashMap::new(),
            hover_anims: std::collections::HashMap::new(),
            water_bob_anims: std::collections::HashMap::new(),
            color_cycles: max_render::palette::ColorCycles::new(),
            cycle_palette: None,
            growth_anims: std::collections::HashMap::new(),
            portrait: None,
            portrait_playing: false,
            panel_anim: panel_anim::PanelAnimation::new(),
            preferences: Preferences::default(),
            campaign_mission_count: None,
            campaign_mission_index: None,
            preferences_dialog: None,
            build_marker_step: 0,
            build_marker_elapsed: 0.0,
            marker_color_index: 0xFF,
            marker_color_elapsed: 0.0,
            scroll: scroll::ScrollState::new(),
            zoom_anchor: None,
        }
    }

    /// Narrow install API (SDL/UI Stage C3): adopts a world built or loaded elsewhere.
    ///
    /// This is the **install channel** of the application, the counterpart of the
    /// command channel: install code (a new match, a V70 load, the network lobby)
    /// writes the simulation here, UI code never calls it. `App.universe` is
    /// `pub(crate)`, so outside the crate this method and [`App::install_world`]
    /// are the only entries that put a world into the application; inside the crate
    /// this is the only assignment site of the field.
    ///
    /// The adoption is atomic for the application state around the world (shared by
    /// the local generator, the load and the network `initialize_game`): the facade
    /// event cursors are re-subscribed (the buffer of a fresh world starts empty),
    /// the tick/command counters and all per-match UI state start over, and the
    /// camera is focused on the player's team. `enemy_halt` is a live
    /// `Preferences` setting of the simulation, not a save field
    /// (`saveload.cpp:1175` writes only the timers), so it is applied here for
    /// every install path.
    /// Narrow install API (SDL/UI Stage C3): accepts an already-built world.
    ///
    /// The single point that assigns the facade field (outside constructors), and the
    /// single point that resets per-match application state. The install-tail config
    /// (e.g. `set_player_team(ALIEN)` for hot-seat) runs **after** this call: the order
    /// `adopt_universe(focus_player) → install-tail(set_player_team)` is FIXED and
    /// covered by the golden hot-seat frames — do not merge the tail into this method
    /// (it would reorder `focus` before the team switch and break golden).
    pub fn adopt_universe(&mut self, universe: GameUniverse<D>) {
        self.universe = universe;
        self.universe.set_enemy_halt(self.preferences.enemy_halt);
        // `GameManager_InitGame` reads the debug settings when a match starts
        // (`game_manager.cpp:3024-3027`: `real_time`; `disable_fire` is read live by
        // C++, so its persisted value applies from the first step as well). Team
        // control slots are not copied here: they are the setup screen's
        // (`LocalSetup::team_types`), which already built this world.
        self.universe
            .set_disable_fire(self.preferences.disable_fire);
        self.universe.set_real_time(self.preferences.real_time);
        // `fast_movement` ("Double Unit Steps"): the turn-close drain walks the
        // closing routes twice as fast (C++ `GameManager_FastMovement`,
        // `game_manager.cpp:3027`), so the simulation keeps the drawing tempo.
        self.universe
            .set_fast_movement(self.preferences.fast_movement);
        self.universe_events = self.universe.subscribe();
        self.turn_events = self.universe.subscribe();
        self.music_events = self.universe.subscribe();
        self.ticks = 0;
        self.applied_commands = 0;
        self.hud.clear();
        self.local = None;
        // The campaign position belongs to the match that is being replaced: the
        // mission start / V70 load records the new one right after this install
        // (`campaign::`). The mission count of the registry stays known.
        self.campaign_mission_index = None;
        self.build_menu = None;
        self.save_load = None;
        // `GameManager_InitGame` (`game_manager.cpp:3053`): a new match targets the
        // autosave slot for the quick save until a slot is written or loaded.
        self.last_save_slot = saveload::DEFAULT_SAVE_SLOT;
        self.save_confirm = None;
        self.upgrade_menu = None;
        self.research_menu = None;
        self.unit_menu = None;
        self.self_destruct = None;
        self.alloc_menu = None;
        self.transfer_menu = None;
        self.help = None;
        self.help_mode = None;
        self.zoom_anchor = None;
        self.reset_visual_state();
        self.focus_player();
        // Starting snapshot of the visual positions (see `load_game`).
        self.update_visual_units(0.0);
    }

    /// Narrow install API (SDL/UI Stage C3): builds a new match world and installs it.
    ///
    /// The single world-building entry of the application: it creates the facade for
    /// the match dispatcher, runs the shared generator (`build_world_into`) and
    /// adopts the result through [`App::adopt_universe`]. Both install paths — the
    /// local `new_game_on_surface` and the network `initialize_game` — differ only in
    /// the dispatcher they pass, so the canonical world bytes are identical
    /// (`game-universe-stage-c.md` §4.1).
    ///
    /// The world is built into a local facade and moved into the application once
    /// (the state is ~75 KB): installation happens once per match, while the tick
    /// path never moves it.
    pub fn install_world(
        &mut self,
        config: &NewGameConfig,
        surface: &SurfaceMap,
        dispatcher: D,
    ) -> NewGameReport {
        let mut universe = GameUniverse::with_dispatcher(dispatcher);
        let report = build_world_into(config, surface, &mut universe);
        self.adopt_universe(universe);
        report
    }

    /// Test access to the facade (integration tests and examples only; Stage C3).
    ///
    /// `App.universe` is `pub(crate)` since Stage C3: production code outside the
    /// crate uses the command channel ([`App::submit`]/[`App::tick`]), the install
    /// API ([`App::install_world`]/[`App::adopt_universe`]) or the read-only
    /// [`App::state_ref`]. Integration tests compile as separate crates and cannot
    /// use `#[cfg(test)]` items, so this hidden accessor keeps the raw fixture
    /// access they need (unit placement, team setup, direct `apply_now`). It is
    /// **not** part of the stable API and must not be used by production code.
    #[doc(hidden)]
    pub fn universe_mut(&mut self) -> &mut GameUniverse<D> {
        &mut self.universe
    }

    /// Loads the game data for `planet` and returns its surface map.
    ///
    /// The `.WRL` map is part of the game data, not of the match state: a match on
    /// another planet re-reads [`AppConfig`] (the former body of `new_game`).
    fn ensure_surface(&mut self, planet: Planet) -> Result<SurfaceMap> {
        self.config.planet = planet;

        if self.assets.as_ref().map(|assets| assets.planet) != Some(planet) {
            self.init_assets()?;
        }

        Ok(self
            .assets
            .as_ref()
            .expect("assets loaded above")
            .world
            .surface_map())
    }

    /// Installs the planet of a V70 save — `ResourceManager_InitInGameAssets(world_index)`
    /// (`saveload.cpp:796`, `resource_manager.cpp:1147,1183-1185`).
    ///
    /// The map of a V70 file is **data**: the surface and cargo bytes are read
    /// from the save itself (`saveload.cpp:825-829`). The terrain tiles
    /// (`gfx.cpp:175`), the minimap and the music of the match come from the
    /// planet `World` (`SNOW_1 + world_index`, `resource_manager.cpp:1183-1185`),
    /// which the oracle rebuilds on load and records in `settings["world"]`.
    /// The port keeps that planet in [`AppConfig`]: a headless run without
    /// assets only remembers it for a later [`App::init_assets`], while an
    /// application with loaded assets re-reads them for the save's planet.
    ///
    /// Without this step a loaded match keeps the planet of the menu/`--world`
    /// assets: `SAVE1.CAM` (`world = 16`, Islandia / `GREEN_5`) was drawn with
    /// the `SNOW_1` tiles of the default configuration.
    fn install_save_planet(&mut self, planet: Planet) -> Result<()> {
        let reload = match self.assets.as_ref() {
            // Headless run: nothing to re-read, the planet is kept for `init_assets`.
            None => false,
            Some(assets) => assets.planet != planet,
        };
        let previous = self.config.planet;
        self.config.planet = planet;

        if !reload {
            return Ok(());
        }

        match self.init_assets() {
            Ok(_) => Ok(()),
            Err(error) => {
                self.config.planet = previous;
                Err(error.context(format!("V70 load: no planet assets for {planet:?}")))
            }
        }
    }

    /// Carries the user settings of the lobby application into the network one
    /// (stage C §4.2).
    ///
    /// The interactive client may already have loaded `settings.json` (`--ui`) on
    /// the `App<LocalDispatcher>` that ran the lobby; the match must keep them —
    /// `enemy_halt` is simulation state, not only a UI preference.
    pub(crate) fn adopt_user_settings(&mut self, other: &App<LocalDispatcher>) {
        self.preferences = other.preferences.clone();
    }

    /// The facade view of the match state (pull model, stage A).
    ///
    /// This is the renderer-facing read path: a borrowed snapshot without a clone.
    /// The name is `state_ref`, not `snapshot`, because [`App::snapshot`] already
    /// returns the canonical state bytes and the stage-A task keeps it as is.
    pub fn state_ref(&self) -> StateRef<'_> {
        self.universe.snapshot()
    }

    /// Takes the outgoing transport DTOs (`drain_outgoing`, stage B §6b).
    ///
    /// `submit(Broadcast)` accumulates `NetworkCommand::Command` in the facade; the
    /// network driver is the only owner of the transport, so it drains them after
    /// [`App::tick`] and broadcasts them through the session.
    pub fn drain_outgoing(&mut self) -> Vec<max_core::universe::NetworkCommand> {
        self.universe.drain_outgoing()
    }

    /// Submits a command through the facade (the single point of change).
    ///
    /// This is the lockstep entry: the facade routes it (`Local`/`Broadcast`/
    /// `Drop`), queues it and plans the outgoing DTOs. The immediate barrier/FSM
    /// packets do not come here (stage C §5; decisions A5/A6).
    pub fn submit(&mut self, command: Command) -> SubmitOutcome {
        self.universe.submit(command)
    }

    /// Applies a command immediately and counts it (the FSM/immediate channel).
    ///
    /// Stage C §5 removed the public `App::apply` bridge: the lockstep path is
    /// [`App::submit`]. The HUD order flush, the build menus and the network
    /// pacing packet (`01`) still need the effect before the next tick, so they
    /// call the facade FSM channel [`GameUniverse::apply_now`] here, and the
    /// diagnostic counter [`App::applied_commands`] keeps counting only the
    /// commands that the application applies itself.
    ///
    /// SDL/UI Stage B (B3): this is not a second command API — the argument is
    /// always a `Command` from the channel (the same one `submit` would queue), and
    /// `tests/channel_equivalence.rs` proves the byte equivalence with
    /// `submit` + `tick` for every UI command kind. A command that is *not*
    /// equivalent (a barrier consent, `06`) must not be routed here.
    fn apply_immediate(&mut self, command: Command) -> ApplyOutcome {
        let outcome = self.universe.apply_now(command);

        if outcome == ApplyOutcome::Applied {
            self.applied_commands += 1;
        }

        outcome
    }

    /// Open `BuildMenu` (P2); `None` — the screen is closed.
    pub fn build_menu(&self) -> Option<&buildmenu::BuildMenu> {
        self.build_menu.as_ref()
    }

    /// Open `BuildMenu` for input (editable).
    pub fn build_menu_mut(&mut self) -> Option<&mut buildmenu::BuildMenu> {
        self.build_menu.as_mut()
    }

    /// Opens `BuildMenu` for the selected unit — the `Build` button in C++
    /// (`GameManager_MenuClickBuildButton` → `BuildMenu_Menu`).
    ///
    /// `false` if no unit is selected or it cannot build.
    pub fn open_build_menu(&mut self) -> bool {
        let Some(id) = self.hud.selected else {
            return false;
        };

        let Some(menu) = buildmenu::BuildMenu::new(self.state_ref(), id) else {
            return false;
        };

        if menu.team != self.state_ref().player_team() {
            return false;
        }

        self.build_menu = Some(menu);
        true
    }

    /// Closes `BuildMenu` (Esc/`Cancel`/after an order) and centres the camera on
    /// the unit that opened it.
    ///
    /// # Owner specification
    ///
    /// Leaving the construction screen — a type confirmed, the site selection
    /// opened, or the screen cancelled — must leave the camera on the builder or,
    /// for a factory screen, on the production building (hangar/garage/barracks/…).
    /// Both modes are one screen in C++ (`BuildMenu_Menu` picks `FactoryBuildMenu`
    /// for `STATIONARY` and `MobileBuildMenu` otherwise, `buildmenu.cpp:669-686`),
    /// and the menu keeps the same unit id in both, so the focus target is
    /// [`buildmenu::BuildMenu::unit`] without a mode branch.
    ///
    /// # Oracle
    ///
    /// The C++ port does **not** move the camera on this path: `AbstractBuildMenu::Run`
    /// (`buildmenu.cpp:796-819`) only ends the modal loop and calls
    /// `GameManager_EnableMainMenu(unit)`, which re-enables the buttons and selects
    /// the unit (`game_manager.cpp:5242-5277`, `:7141`) — neither touches
    /// `GameManager_MapViewCenter`. C++ centres the map view only on explicit
    /// requests: `GameManager_SelectNextUnit` when the target is outside the map
    /// window (`:1556-1558`), `UnitInfo::FollowUnit` (`unitinfo.cpp:3600-3602`), the
    /// minimap/report screens and team switches. The centring is therefore a port
    /// addition by the owner's decision (2026-12-01), not a 1:1 oracle path.
    ///
    /// Presentation only: the camera is not part of the match state, so the
    /// snapshot and the CRC do not change (`state-model.md`). A unit that has left
    /// the match has no cell to show, and the camera stays where it is.
    pub fn close_build_menu(&mut self) {
        let Some(menu) = self.build_menu.take() else {
            return;
        };

        self.center_camera_on_unit(menu.unit);
    }

    /// `GameManager_UpdateMainMapView(MAP_VIEW_CENTER, unit->grid_x, unit->grid_y)`
    /// (`game_manager.cpp:1755-1759`): puts the camera centre on the unit's cell,
    /// clamped by the map window ([`Viewport::center_on_grid`]).
    ///
    /// Returns `false` — no such unit, the camera was not moved.
    fn center_camera_on_unit(&mut self, id: UnitId) -> bool {
        let Some(grid) = self.state_ref().unit(id).map(|unit| unit.grid) else {
            return false;
        };

        self.viewport.center_on_grid(grid.x, grid.y);
        true
    }

    /// Open upgrades screen (P6); `None` — closed.
    pub fn upgrade_menu(&self) -> Option<&upgrademenu::UpgradeMenu> {
        self.upgrade_menu.as_ref()
    }

    /// Open upgrades screen for input.
    pub fn upgrade_menu_mut(&mut self) -> Option<&mut upgrademenu::UpgradeMenu> {
        self.upgrade_menu.as_mut()
    }

    /// Opens the upgrades screen — C++ `UpgradeMenu(team, complex).Run()`
    /// (the `buy upg` item of the command menu, `units_manager.cpp:956`).
    ///
    /// Called by the popup `buy upg` item ([`unitmenu::ItemId::BuyUpgrade`]) and
    /// the `U` key (shortcut) — for a selected unit of own team.
    pub fn open_upgrade_menu(&mut self) -> bool {
        let Some(team) = self.hud.selected.and_then(|id| self.state_ref().unit(id)) else {
            return false;
        };
        let team = team.team;
        if team != self.state_ref().player_team() {
            return false;
        }
        let Some(menu) = upgrademenu::UpgradeMenu::new(self.state_ref(), team) else {
            return false;
        };
        self.upgrade_menu = Some(menu);
        true
    }

    /// Closes the upgrades screen without committing.
    pub fn close_upgrade_menu(&mut self) {
        self.upgrade_menu = None;
    }

    /// Commits the changes (`CommitUpgradeChanges`) and closes the screen.
    ///
    /// SDL/UI Stage B (B2): the menu is read-only; the application turns its records
    /// into the command channel. Packet-**10** records go to
    /// [`hud::HudState::pending`] as `Command::UpgradeUnitType` (the type upgrades),
    /// and the team economy side (`UpgradeMenu::CommitUpgradeChanges`,
    /// `upgrademenu.cpp:94-101`) goes there as packet **09** —
    /// `Command::TeamState` with the absolute `gold` and `gold_spent_on_upgrades`,
    /// exactly the fields the oracle sends (`Remote_SendNetPacket_09`,
    /// `remote.cpp:2067`). In a local/demo match the queue is flushed right away, so
    /// `Done` still shows the new values on the same frame; in a network match the
    /// commands are submitted by the session driver (`net::flush_hud_orders`) as a
    /// broadcast.
    pub fn commit_upgrade_menu(&mut self, channel: SessionChannel) -> Option<String> {
        let mut menu = self.upgrade_menu.take()?;
        let changed = menu.commit();

        for (unit_type, values) in &changed {
            self.hud.pending.push(Command::UpgradeUnitType(
                max_core::Packet10UpgradeUnitType {
                    team: menu.team,
                    unit_type: *unit_type,
                    values: *values,
                },
            ));
        }

        // Team economy (C++ `stats_gold_spent_on_upgrades += start_gold - team_gold`,
        // then `SetGold(team_gold)`, then 09). The packet carries absolute values:
        // the current cumulative spending plus this commit's difference.
        let research = self
            .state_ref()
            .teams()
            .get(menu.team.0 as usize)
            .map(|team| team.research_topics)
            .unwrap_or_default();
        let spent = self
            .state_ref()
            .teams()
            .get(menu.team.0 as usize)
            .map(|team| team.stats_gold_spent_on_upgrades)
            .unwrap_or(0)
            .saturating_add(menu.start_gold.saturating_sub(menu.gold));

        self.hud.pending.push(Command::TeamState(Packet09TeamState {
            team: menu.team,
            gold: menu.gold,
            gold_spent_on_upgrades: spent,
            research,
            name: self.team_state_name(menu.team),
        }));

        if channel.is_local() {
            self.flush_orders();
        }

        let gold = self
            .state_ref()
            .team_units()
            .get(menu.team.0 as usize)
            .map(|units| units.gold)
            .unwrap_or(0);

        Some(if changed.is_empty() {
            format!("Upgrades: no changes (gold {gold})")
        } else {
            format!(
                "Upgrades: {} unit type(s) changed (gold {gold})",
                changed.len()
            )
        })
    }

    /// `menu_team_name_setting[team]` for packet 09 (`remote.cpp:2077-2083`).
    ///
    /// The oracle reads the name from `settings.json` and asserts it is non-empty;
    /// the port keeps the same value in the local match's team names (edited by the
    /// in-game `OptionsMenu`) and falls back to the canonical `menu_team_names[]`
    /// entry. It never returns an empty string, so the `SmartString` on the wire is
    /// always the same shape as the oracle's.
    fn team_state_name(&self, team: TeamId) -> String {
        let name = self
            .local
            .as_ref()
            .map(|local| local.display_name(team))
            .unwrap_or_default();

        if name.is_empty() {
            crate::local::team_name(team).to_string()
        } else {
            name
        }
    }

    /// Input in the open upgrades screen — like `AbstractUpgradeMenu::ProcessKey`.
    pub fn upgrade_menu_input(&mut self, event: InputEvent) -> Option<upgrademenu::UpgradeAction> {
        let Some(mut menu) = self.upgrade_menu.take() else {
            return None;
        };
        let action = match event {
            InputEvent::MouseClick(x, y) => menu.click(self.state_ref(), x, y),
            InputEvent::Key(key) => menu.key(self.state_ref(), key),
            _ => upgrademenu::UpgradeAction::None,
        };
        self.upgrade_menu = Some(menu);
        Some(action)
    }

    /// Selection of a type list row in the open upgrades screen (QA/keyboard).
    pub fn upgrade_menu_select(&mut self, index: usize) -> bool {
        let Some(mut menu) = self.upgrade_menu.take() else {
            return false;
        };
        if index >= menu.unit_types.len() {
            self.upgrade_menu = Some(menu);
            return false;
        }
        menu.selected = index;
        menu.page_min = menu.page_min.min(
            menu.unit_types
                .len()
                .saturating_sub(crate::upgrademenu::LIST_ROWS as usize),
        );
        menu.rebuild_controls(self.state_ref());
        self.upgrade_menu = Some(menu);
        true
    }

    /// Upgrade arrow of row `row` in the open screen (QA).
    pub fn upgrade_menu_adjust(&mut self, row: usize, increase: bool) -> bool {
        let Some(mut menu) = self.upgrade_menu.take() else {
            return false;
        };
        let changed = menu.adjust(self.state_ref(), row, increase);
        self.upgrade_menu = Some(menu);
        changed
    }

    // -----------------------------------------------------------------------
    // Research screen (`ResearchMenu`, P7)
    // -----------------------------------------------------------------------

    /// Open research screen; `None` — closed.
    pub fn research_menu(&self) -> Option<&researchmenu::ResearchMenu> {
        self.research_menu.as_ref()
    }

    /// Open research screen for input.
    pub fn research_menu_mut(&mut self) -> Option<&mut researchmenu::ResearchMenu> {
        self.research_menu.as_mut()
    }

    /// Opens the research screen for a selected powered-on
    /// `RESEARCH` center of own team — C++ popup `Research`
    /// (`UnitsManager_Popup_OnClick_Research`, the `resrch` command menu item);
    /// called by the popup item and the `R` key (shortcut).
    pub fn open_research_menu(&mut self) -> bool {
        let Some(id) = self.hud.selected else {
            return false;
        };
        let Some(unit) = self.state_ref().unit(id) else {
            return false;
        };
        if unit.team != self.state_ref().player_team()
            || unit.unit_type != UnitType::ResearchCentre
            || unit.orders != max_core::enums::UnitOrder::PowerOn
        {
            return false;
        }
        let Some(menu) = researchmenu::ResearchMenu::new(self.state_ref(), unit.team) else {
            return false;
        };

        self.research_menu = Some(menu);
        true
    }

    /// Closes the research screen without applying the allocation.
    pub fn close_research_menu(&mut self) {
        self.research_menu = None;
    }

    /// `ResearchMenu_OnClick_Done`: emit packet **09** with the committed research
    /// allocation and close the screen.
    ///
    /// SDL/UI Stage B (B2): the screen is read-only. C++ reassigns the centers inline
    /// and then broadcasts `Remote_SendNetPacket_09` (`researchmenu.cpp:518-560`);
    /// the port puts the committed allocation into `Command::TeamState` — the
    /// `allocation` field of every topic, with the current `research_level`/
    /// `turns_to_complete` and the unchanged gold/spending — and
    /// `events::apply_packet_09` runs the same reassignment loop
    /// (`GameState::set_research_allocation`) on every peer, the owner included.
    /// Closing the screen with released centers still powers them off.
    ///
    /// `channel` mirrors [`Self::commit_upgrade_menu`]: a local match flushes the
    /// queue immediately (`App::flush_orders`), a lockstep session leaves it for the
    /// session driver, which submits it as a broadcast (`net::flush_hud_orders`).
    pub fn commit_research_menu(&mut self, channel: SessionChannel) -> Option<String> {
        let mut menu = self.research_menu.take()?;
        let target = menu.commit();
        let total: u32 = target.iter().sum();

        let team = menu.team;
        let mut research = self
            .state_ref()
            .teams()
            .get(team.0 as usize)
            .map(|info| info.research_topics)
            .unwrap_or_default();

        for (topic, count) in research.iter_mut().zip(target.iter()) {
            topic.allocation = *count;
        }

        let gold = self
            .state_ref()
            .team_units()
            .get(team.0 as usize)
            .map(|units| units.gold)
            .unwrap_or(0);
        let spent = self
            .state_ref()
            .teams()
            .get(team.0 as usize)
            .map(|info| info.stats_gold_spent_on_upgrades)
            .unwrap_or(0);

        self.hud.pending.push(Command::TeamState(Packet09TeamState {
            team,
            gold,
            gold_spent_on_upgrades: spent,
            research,
            name: self.team_state_name(team),
        }));

        if channel.is_local() {
            self.flush_orders();
        }

        Some(format!("Research: {total} center(s) assigned (Done)"))
    }

    /// Input in the open research screen — like `ResearchMenu::Run`.
    pub fn research_menu_input(
        &mut self,
        event: InputEvent,
    ) -> Option<researchmenu::ResearchAction> {
        let Some(mut menu) = self.research_menu.take() else {
            return None;
        };
        let action = menu.input(event);
        self.research_menu = Some(menu);
        Some(action)
    }

    /// Topic selection (keyboard/QA).
    pub fn research_menu_select(&mut self, index: usize) -> bool {
        let Some(menu) = self.research_menu.as_mut() else {
            return false;
        };
        if index >= max_core::enums::RESEARCH_TOPIC_COUNT {
            return false;
        }
        menu.selected = index;
        true
    }

    /// Topic `row` arrow (QA): `+1`/`−1` center, like a click on `UPGRGT`/`UPGLFT`.
    pub fn research_menu_adjust(&mut self, row: usize, increase: bool) -> bool {
        let Some(menu) = self.research_menu.as_mut() else {
            return false;
        };
        menu.adjust(row, increase)
    }

    // -----------------------------------------------------------------------
    // Selected unit command menu (C++ `GameManager_PopupButtons`)
    // -----------------------------------------------------------------------

    /// Open unit command menu; `None` — closed.
    pub fn unit_menu(&self) -> Option<&unitmenu::UnitMenu> {
        self.unit_menu.as_ref()
    }

    /// Open command menu for input.
    pub fn unit_menu_mut(&mut self) -> Option<&mut unitmenu::UnitMenu> {
        self.unit_menu.as_mut()
    }

    /// Opens the selected unit command menu — C++ `GameManager_InitPopupButtons`.
    ///
    /// `false` if there is no unit, it is foreign, or no items were collected (C++
    /// `popup_count == 0`, `unit->GetOrder() == ORDER_DISABLE`, `UNIT_READY`
    /// for a ground unit — see [`unitmenu::can_open`]).
    pub fn open_unit_menu(&mut self) -> bool {
        let Some(id) = self.hud.selected else {
            return false;
        };
        let Some(unit) = self.state_ref().unit(id).cloned() else {
            return false;
        };

        if unit.team != self.state_ref().player_team() {
            return false;
        }

        if unit.team != self.state_ref().active_turn_team() {
            return false;
        }

        // `UnitsManager_Popup_InitFactories` (`units_manager.cpp:869-872`): for
        // a factory in `ORDER_STATE_UNIT_READY` the menu does not open —
        // `UnitsManager_Popup_PlaceNewUnit` (`:833`) immediately selects the **ready
        // unit** (`GameManager_EnableMainMenu(parent)`, `parent` — the one whose
        // parent the factory is) and waits for a click on the adjacent cell: the same click
        // later gives `CURSOR_ACTIVATE` → `ORDER_ACTIVATE`
        // (`game_manager.cpp:6918-6926`).
        if unit.orders == UnitOrder::Build && unit.state == UnitOrderState::UnitReady {
            if let Some(stored) = unit.parent_unit {
                if let Some(stored_unit) = self.state_ref().unit(stored) {
                    if stored_unit.orders == UnitOrder::Idle {
                        self.hud.select(Some(stored));
                        self.hud.preview = None;
                        // `GameManager_MenuUnitSelect` → `DrawUnitStatusMessage`:
                        // a ready unit has no hint of its own, the previous
                        // («Finished building …») is cleared.
                        self.hud.clear_hint();
                        self.hud.push_log(format!(
                            "Unit ready in {}: click a cell next to the plant to launch it",
                            crate::buildmenu::unit_name(unit.unit_type)
                        ));
                        self.unit_menu = None;

                        return true;
                    }
                }
            }
        }

        let area = if self.chrome_active() {
            max_render::layout::MAIN_MAP
        } else {
            let (width, height) = self.viewport.screen();
            max_render::buffer::PixelRect::new(0, 0, width as i32, height as i32)
        };

        // Popup anchor — exactly like C++ `GameManager_InitPopupButtons`:
        // `ulx = (unit->x + 32)`, `uly = unit->y - height / 2`, where `unit->x/y`
        // — the cell center (`UnitInfo::SetPosition`: `grid*64 + 32`), i.e.
        // the menu stands to the right of the unit cell and centered on its height.
        let viewport = self.map_viewport();
        let (center_x, center_y) = crate::hud::tile_center(&viewport, unit.grid);
        let zoom = viewport.zoom();
        let anchor = (center_x + zoom as i32 / 2 + area.ulx, center_y + area.uly);

        let Some(mut menu) = unitmenu::UnitMenu::new(self.state_ref(), &unit, anchor, area, zoom)
        else {
            return false;
        };

        // C++ `state[i]`: the item is pressed if its mode is on
        // (`unit->cursor == 3/4/6/7`, `unit->enter_mode`).
        for item in &mut menu.items {
            item.pressed = match item.id {
                unitmenu::ItemId::Transfer => self.hud.cursor_mode == unitmenu::CURSOR_TRANSFER,
                unitmenu::ItemId::Repair => self.hud.cursor_mode == unitmenu::CURSOR_REPAIR,
                unitmenu::ItemId::Reload => self.hud.cursor_mode == unitmenu::CURSOR_RELOAD,
                unitmenu::ItemId::Load => self.hud.cursor_mode == unitmenu::CURSOR_LOAD,
                unitmenu::ItemId::Disable => self.hud.cursor_mode == unitmenu::CURSOR_DISABLE,
                unitmenu::ItemId::Steal => self.hud.cursor_mode == unitmenu::CURSOR_STEAL,
                unitmenu::ItemId::Attack => self.hud.targeting_mode,
                unitmenu::ItemId::Enter => self.hud.enter_mode,
                _ => item.pressed,
            };
        }

        self.unit_menu = Some(menu);
        true
    }

    /// Closes the command menu (`GameManager_DeinitPopupButtons`).
    pub fn close_unit_menu(&mut self) {
        self.unit_menu = None;
    }

    /// A map view change (scroll/zoom/center) closes the command popup.
    ///
    /// Oracle: `GameManager_UpdateMainMapView` (`game_manager.cpp:1745-1775`) runs
    /// `GameManager_DeinitPopupButtons(false)` after a **successful**
    /// `MAP_VIEW_ZOOM`/`MAP_VIEW_CENTER`/`MAP_VIEW_SCROLL` — the popup buttons would
    /// otherwise hang in screen space while the map moves under them (the playtest
    /// defect: scrolling the map left the unit/building command menu open).
    pub fn deinit_popup_buttons(&mut self) {
        self.unit_menu = None;
    }

    /// Input in the open command menu — [`unitmenu::menu_event`].
    pub fn unit_menu_input(&mut self, event: InputEvent) -> Option<unitmenu::MenuEvent> {
        let Some(mut menu) = self.unit_menu.take() else {
            return None;
        };
        let outcome = unitmenu::menu_event(&menu, event);
        menu.hover = match outcome {
            unitmenu::MenuEvent::Hover(index) => index,
            _ => menu.hover,
        };
        self.unit_menu = Some(menu);
        Some(outcome)
    }

    // -----------------------------------------------------------------------
    // Unit statistics window (C++ `UnitStats_Menu`)
    // -----------------------------------------------------------------------

    /// Open unit statistics window; `None` — closed.
    pub fn unit_stats(&self) -> Option<&unitstats::UnitStatsMenu> {
        self.unit_stats.as_ref()
    }

    /// Opens `UnitStats_Menu` for the unit (`game_manager.cpp:6747-6753`).
    ///
    /// It is a full-screen modal (`STATS`); the command menu is closed first
    /// (`GameManager_ManagePlayerAction`). `false` — no such unit.
    pub fn open_unit_stats(&mut self, id: max_core::unit::UnitId) -> bool {
        let Some(menu) = unitstats::open_for(self.state_ref(), id, self.assets.as_ref()) else {
            return false;
        };

        self.unit_menu = None;
        self.unit_stats = Some(menu);

        true
    }

    /// Closes the statistics window (`UnitStatsMenu::~UnitStatsMenu`).
    pub fn close_unit_stats(&mut self) {
        self.unit_stats = None;
    }

    /// Input in the open statistics window ([`unitstats::UnitStatsMenu::input`]).
    pub fn unit_stats_input(&mut self, event: InputEvent) -> Option<unitstats::UnitStatsAction> {
        let menu = self.unit_stats.as_ref()?;

        Some(menu.input(event))
    }

    // -----------------------------------------------------------------------
    // Reports screen (C++ `ReportMenu`, `REP_FRME`)
    // -----------------------------------------------------------------------

    /// Opens the reports screen — `GameManager_MenuClickReportButton`
    /// (`game_manager.cpp:3792-3798`): a full-screen modal over the disabled
    /// main menu. The unit lists are built from the current state
    /// (`ReportMenu::UpdateStatistics`); the command menu is closed first.
    pub fn open_reports(&mut self) -> bool {
        let team = self.player_team();
        let menu = reports::ReportsMenu::new(self.state_ref(), team);

        self.unit_menu = None;
        self.reports = Some(Box::new(menu));

        true
    }

    /// The open reports screen, if any.
    pub fn reports(&self) -> Option<&reports::ReportsMenu> {
        self.reports.as_deref()
    }

    /// `ReportMenu` destructor — `Done`/`Esc`/`Enter` (`reportmenu.cpp:480-483`).
    pub fn close_reports(&mut self) {
        self.reports = None;
    }

    /// Input in the open reports screen ([`reports::ReportsMenu::input`]).
    pub fn reports_input(&mut self, event: InputEvent) -> Option<reports::ReportAction> {
        let selected = self.hud.selected;
        let mut menu = self.reports.take()?;
        let action = menu.input(event, self.state_ref(), selected);
        self.reports = Some(menu);

        Some(action)
    }

    // -----------------------------------------------------------------------
    // In-place unit rename (C++ `GameManager_TextEditUnitName`)
    // -----------------------------------------------------------------------

    /// Opens the rename field over the corner portrait —
    /// `GameManager_FlicButtonRFunction` (`game_manager.cpp:3993-4023`).
    ///
    /// The C++ corner portrait is a button (`Gamemanager_FlicButton`) that is
    /// enabled only when `unit->team == GameManager_PlayerTeam` and
    /// `UnitsManager_TeamInfo[PlayerTeam].team_type == TEAM_TYPE_PLAYER`
    /// (`game_manager.cpp:7140`); a click on it creates the `TextEdit` unless one
    /// is already open. The same gate is repeated here, so a click on the
    /// portrait of a foreign/AI unit does nothing.
    ///
    /// `true` — the field is open (freshly opened or already open).
    pub fn open_unit_rename(&mut self) -> bool {
        let team = self.player_team();

        let Some(unit) = self.selected_unit() else {
            return false;
        };

        if unit.team != team
            || self.state_ref().teams()[team.0 as usize].team_type != TeamKind::Player
        {
            return false;
        }

        let unit = unit.clone();

        self.hud_mut().open_rename(&unit)
    }

    /// Open rename field (read-only) — the drawing path of the corner portrait.
    pub fn unit_rename(&self) -> Option<&rename::RenameEditor> {
        self.hud().rename()
    }

    /// Closes the rename field without committing (`Esc`, selection change).
    pub fn close_unit_rename(&mut self) -> Option<Box<rename::RenameEditor>> {
        self.hud_mut().close_rename()
    }

    // -----------------------------------------------------------------------
    // Repair shop slot list (C++ `RepairShopMenu`, `DEPOTFRM`/`HANGRFRM`)
    // -----------------------------------------------------------------------

    /// Open the slot list of the selected container; `false` — not a repair shop.
    ///
    /// `UnitsManager_Popup_OnClick_Activate` (`units_manager.cpp:997-1009`) →
    /// `RepairShopMenu_Menu(unit)` (`repairshopmenu.cpp:735`). The command menu
    /// is closed first (`GameManager_DeinitPopupButtons`), the map stays modal
    /// until `Done`/`Esc` (`GameManager_DisableMainMenu`/`EnableMainMenu`).
    pub fn open_repair_shop_menu(&mut self) -> bool {
        let Some(id) = self.hud.selected else {
            return false;
        };
        let Some(unit) = self.state_ref().unit(id) else {
            return false;
        };
        if unit.team != self.state_ref().player_team() {
            return false;
        }

        let Some(menu) = repairshopmenu::RepairShopMenu::new(self.state_ref(), id) else {
            return false;
        };

        self.unit_menu = None;
        self.repair_shop = Some(menu);
        true
    }

    /// The open slot list, if any.
    pub fn repair_shop(&self) -> Option<&repairshopmenu::RepairShopMenu> {
        self.repair_shop.as_ref()
    }

    /// `RepairShopMenu_OnClick_Done` (`repairshopmenu.cpp:908-916`): the window
    /// closes, the selection stays (`GameManager_EnableMainMenu`).
    pub fn close_repair_shop_menu(&mut self) {
        self.repair_shop = None;
    }

    /// Input in the open slot list ([`repairshopmenu::RepairShopMenu::input`]).
    pub fn repair_shop_input(
        &mut self,
        event: InputEvent,
    ) -> Option<repairshopmenu::RepairShopAction> {
        let mut menu = self.repair_shop.take()?;
        let action = menu.input(event);
        self.repair_shop = Some(menu);

        Some(action)
    }

    /// `RepairShopMenu::Activate` (`repairshopmenu.cpp:661-690`) for the stored
    /// unit the player picked in the slot list.
    ///
    /// The screen is closed first (C++ `Deinit()` at the top of `Activate`).
    /// * `AIRTRANS`: the carrier releases the unit on its own cell —
    ///   `Access_IsAccessible(cargo type, cargo team, repairshop->grid,
    ///   SameClassBlocks)`, then `SetParent(target)` +
    ///   `SetNewOrder(ORDER_UNLOAD, ORDER_STATE_INIT)`;
    /// * `CLNTRANS`/`SEATRANS`/`BARRACKS`/`DEPOT`/`HANGAR`/`DOCK`: only
    ///   `Access_FindReachableSpot` is a go/no-go; on success the stored unit is
    ///   selected (`GameManager_EnableMainMenu(target_unit)`) and `_(755b)` asks
    ///   for the drop cell. The next LMB next to the container is
    ///   `CURSOR_ACTIVATE` (`game_manager.cpp:5937-5962`) and gives the container
    ///   `ORDER_ACTIVATE`/`EXECUTING_ORDER` (`:6936-6946`);
    ///   `UnitsManager_ActivateUnit` (`units_manager.cpp:3826`) sets the unit down
    ///   on that cell.
    ///
    /// Returns the UI log line (`App::activate_unit_menu_item` contract).
    pub fn repair_shop_activate(&mut self, cargo: max_core::unit::UnitId) -> String {
        let Some(menu) = self.repair_shop.take() else {
            return "activate: экран не открыт".to_string();
        };
        let shop = menu.shop;

        let Some(transport) = self.state_ref().unit(shop).cloned() else {
            return "activate: юнит исчез".to_string();
        };
        let Some(cargo_unit) = self.state_ref().unit(cargo).cloned() else {
            return "activate: груз не найден".to_string();
        };

        if cargo_unit.parent_unit != Some(shop) {
            return "activate: юнит не в трюме".to_string();
        }

        if transport.unit_type == max_core::enums::UnitType::AirTransport {
            // `Access_IsAccessible(target->type, target->team, repairshop->grid,
            // SameClassBlocks)` — the carrier must be able to drop the unit on its
            // own cell.
            if self.state_ref().is_accessible(
                cargo_unit.unit_type,
                cargo_unit.team,
                transport.grid,
                max_core::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
            ) == 0
            {
                self.hud.set_hint_styled(
                    unitmenu::UNABLE_TO_ACTIVATE,
                    crate::panels::MessageBoxStyle::Notice,
                );

                return "activate: место выгрузки недоступно".to_string();
            }

            return match unitmenu::p2_order(
                self.state_ref(),
                shop,
                max_core::enums::UnitOrder::Unload,
                max_core::enums::UnitOrderState::Init,
                Some(cargo),
            ) {
                Some(command) => {
                    self.hud.pending.push(command);
                    format!("activate: выгрузка — ORDER_UNLOAD ({})", cargo.0)
                }
                None => "activate: юнит исчез".to_string(),
            };
        }

        // `Access_FindReachableSpot(passenger type, passenger, grid = container
        // cell, range 1, exclusion = building, mode 0)`.
        if !self
            .state_ref()
            .transport_drop_possible(&transport, &cargo_unit)
        {
            self.hud.set_hint_styled(
                unitmenu::UNABLE_TO_ACTIVATE,
                crate::panels::MessageBoxStyle::Notice,
            );

            return "activate: некуда высадить — рядом с контейнером нет подходящей клетки"
                .to_string();
        }

        // `GameManager_EnableMainMenu(target_unit)` → `MenuUnitSelect`: the stored
        // unit becomes the selected one (portrait + reset of
        // `cursor`/`enter_mode`/`targeting_mode` — `HudState::select`), and
        // `_(755b)` asks for the drop cell.
        self.select_unit(Some(cargo));
        self.hud.set_hint(unitmenu::SELECT_DROP_SQUARE);

        format!("activate: выберите клетку высадки ({})", cargo.0)
    }

    // -----------------------------------------------------------------------
    // Mine extraction allocation (C++ `AllocMenu`, window `ALLOCFRM`)
    // -----------------------------------------------------------------------

    /// Open extraction allocation dialog; `None` — closed.
    pub fn alloc_menu(&self) -> Option<&allocmenu::AllocMenu> {
        self.alloc_menu.as_ref()
    }

    /// Complex of the selected unit (`unit->GetComplex()`), for QA/log.
    pub fn selected_complex(&self) -> Option<u16> {
        let id = self.hud.selected?;

        Some(self.state_ref().unit(id)?.complex?.0 as u16)
    }

    /// Complex for QA economic checks: of the selected unit, and if it has no
    /// complex (or nothing is selected) — the first complex of the player team
    /// (the smallest id, like `TeamUnits::complexes[0]` in the C++ list).
    pub fn economy_complex(&self) -> Option<u16> {
        if let Some(complex) = self.selected_complex() {
            return Some(complex);
        }

        self.state_ref()
            .team_units()
            .get(self.state_ref().player_team().0 as usize)
            .and_then(|units| units.complexes().first())
            .map(|complex| complex.id as u16)
    }

    /// Open allocation dialog for input/QA.
    pub fn alloc_menu_mut(&mut self) -> Option<&mut allocmenu::AllocMenu> {
        self.alloc_menu.as_mut()
    }

    /// Opens the dialog for the selected mine — C++ `AllocMenu_Menu(unit)`.
    ///
    /// The command menu `allocate` item (`UnitsManager_Popup_OnClick_Allocate`)
    /// calls this. `false` — the unit is not a mine, not own team, disabled or
    /// has no complex.
    ///
    /// **B2 audit — documented exception (allocator protocol gap).** The dialog and
    /// its `alloc_menu_input`/`alloc_menu_set`/`alloc_menu_adjust` writers drive the
    /// facade allocator calls on every click, because the dialog reads the complex
    /// stock and the mine distribution back before the next tick and
    /// `AllocMenu_Balance` (the distribution normalization) has no packet carrier.
    /// The broadcast side is the 08/P5 queue (`queue_alloc_orders`). Full rationale:
    /// [`allocmenu::AllocMenu`].
    pub fn open_alloc_menu(&mut self) -> bool {
        let Some(id) = self.hud.selected else {
            return false;
        };
        let Some(unit) = self.state_ref().unit(id) else {
            return false;
        };
        if unit.team != self.state_ref().player_team() {
            return false;
        }

        let Some(menu) = allocmenu::AllocMenu::new(&mut self.universe, id) else {
            return false;
        };

        self.unit_menu = None;
        self.alloc_menu = Some(menu);
        true
    }

    /// Closes the dialog (`AllocMenu::Run` → `GameManager_EnableMainMenu`).
    ///
    /// The values are already applied by clicks (as in C++): `Done`/`Esc` only
    /// close the window. Returns a log line.
    pub fn close_alloc_menu(&mut self) -> Option<String> {
        let menu = self.alloc_menu.take()?;
        let [raw, fuel, gold] = allocmenu::totals(&menu);

        Some(format!("allocate: raw {raw}, fuel {fuel}, gold {gold}"))
    }

    /// Input in the open dialog — [`allocmenu::AllocMenu::input`].
    pub fn alloc_menu_input(&mut self, event: InputEvent) -> Option<allocmenu::AllocAction> {
        let Some(mut menu) = self.alloc_menu.take() else {
            return None;
        };
        let action = menu.input(&mut self.universe, event);
        self.alloc_menu = Some(menu);
        Some(action)
    }

    /// `allocate set N`/QA: the resource extraction level in the complex.
    pub fn alloc_menu_set(&mut self, kind: max_core::alloc::MiningKind, target: i32) -> bool {
        let Some(mut menu) = self.alloc_menu.take() else {
            return false;
        };
        menu.set_level(&mut self.universe, kind, target);
        self.alloc_menu = Some(menu);
        true
    }

    /// `allocate row …`/QA: `+1`/`−1` resource unit.
    pub fn alloc_menu_adjust(&mut self, kind: max_core::alloc::MiningKind, increase: bool) -> bool {
        let Some(mut menu) = self.alloc_menu.take() else {
            return false;
        };
        let changed = if increase {
            menu.increase(&mut self.universe, kind)
        } else {
            menu.decrease(&mut self.universe, kind)
        };
        self.alloc_menu = Some(menu);
        changed
    }

    /// `ORDER_NEW_ALLOCATE` commands (packet 08, **P5**) for all mines of the complex —
    /// `Remote_SendNetPacket_11` (`remote.cpp:2195`) at the end of `AllocMenu::Run`.
    ///
    /// C++ sends them only in the network; here the orders are always put into
    /// [`hud::HudState::pending`] — offline they are applied by
    /// [`App::flush_orders`] (the fields are already set by the dialog, the order is only
    /// a transient `ORDER_NEW_ALLOCATE`, as in C++), in the network they go
    /// as packet 08/P5 and deliver the extraction to the other clients. Returns the number
    /// commands.
    ///
    /// Call **before** [`Self::close_alloc_menu`] — the complex is taken from
    /// the open dialog.
    pub fn queue_alloc_orders(&mut self) -> usize {
        let Some(menu) = self.alloc_menu.as_ref() else {
            return 0;
        };
        let complex_id = menu.complex.0;
        let team = menu.team;
        let ids = self
            .state_ref()
            .unit_list(max_core::unit::UnitListKind::Stationary)
            .to_vec();
        let mut packets = Vec::new();

        for id in ids {
            let Some(unit) = self.state_ref().unit(id) else {
                continue;
            };
            if unit.team != team
                || unit.complex.map(|complex| complex.0) != Some(complex_id)
                || !max_core::alloc::is_active_mine(unit)
            {
                continue;
            }
            // `UnitsManager_SetNewOrderInt` does not touch `prior_order` if
            // the current order is already `ORDER_NEW_ALLOCATE`.
            let (prior_order, prior_state) =
                if unit.orders == max_core::enums::UnitOrder::NewAllocate {
                    (unit.prior_orders, unit.prior_state)
                } else {
                    (unit.orders, unit.state)
                };
            let fire_on = self.state_ref().order_data(id).fire_on;

            packets.push(max_core::input::Command::Order(
                max_core::input::Packet08Order {
                    unit: id,
                    payload: max_core::input::OrderPayload::P5(max_core::input::PayloadP5 {
                        p3: max_core::input::PayloadP3 {
                            p2: max_core::input::PayloadP2 {
                                p1: max_core::input::PayloadP1 {
                                    order: max_core::enums::UnitOrder::NewAllocate,
                                    state: max_core::enums::UnitOrderState::Init,
                                    prior_order,
                                    prior_state,
                                    disabled_reaction_fire: unit.disabled_reaction_fire,
                                },
                                parent_unit: unit.parent_unit,
                                experience: unit.experience,
                            },
                            move_to: unit.target_grid,
                            fire_on,
                            enemy_unit: None,
                            transfer_cargo: unit.transfer_cargo,
                            stealth_dice_roll: unit.stealth_dice_roll,
                        },
                        total_mining: unit.total_mining,
                        raw_mining: unit.raw_mining,
                        fuel_mining: unit.fuel_mining,
                        gold_mining: unit.gold_mining,
                    }),
                },
            ));
        }

        let count = packets.len();
        self.hud.pending.extend(packets);
        count
    }

    // -----------------------------------------------------------------------
    // X-FER (C++ `TransferMenu`, window `XFERPIC`)
    // -----------------------------------------------------------------------

    /// Open X-FER window; `None` — closed.
    pub fn transfer_menu(&self) -> Option<&transfermenu::TransferMenu> {
        self.transfer_menu.as_ref()
    }

    /// X-FER window for input/QA.
    pub fn transfer_menu_mut(&mut self) -> Option<&mut transfermenu::TransferMenu> {
        self.transfer_menu.as_mut()
    }

    /// Opens the X-FER window between `source` and `target` —
    /// `GameManager_TransferCargo` (`game_manager.cpp:4634`).
    ///
    /// C++ first does `unit1->SetParent(unit2)`; this field travels in packet
    /// 08/P3, so it is set immediately (as in the original — cancelling the dialog does not
    /// restore the parent). `false` — the window did not open (no
    /// complex/cargo type).
    ///
    /// **B2 audit — documented exception (no packet at open).** This is C++-exact
    /// pre-order staging: the original writes `parent_unit` when the window opens
    /// and keeps it after `Cancel` — there is no packet for "set the parent" on its
    /// own, so a command cannot carry it (the same field *does* travel in the P3
    /// command that `Done` builds). Kept as the documented direct write; removing it
    /// would change the observable `Cancel` semantics.
    pub fn open_transfer_menu(&mut self, source: UnitId, target: UnitId) -> bool {
        let Some(menu) = transfermenu::TransferMenu::new(self.state_ref(), source, target) else {
            return false;
        };

        if let Some(unit) = self.universe.unit_mut(source) {
            unit.parent_unit = Some(target);
        }

        self.unit_menu = None;
        self.transfer_menu = Some(menu);
        true
    }

    /// Takes the open X-FER window out of the screen (every closing path) and
    /// returns the camera to the transport.
    ///
    /// # Owner specification
    ///
    /// Leaving the cargo (load/unload) screen — `Done` with either transfer
    /// direction, `Cancel`, `Esc` or a right click — must leave the camera on the
    /// unit that opened it: the transport being loaded or unloaded
    /// ([`transfermenu::TransferMenu::unit`], the C++ `source_unit`,
    /// `transfermenu.cpp:148-166`). The window keeps one unit id for both directions
    /// (the bar value only changes the sign), so the focus target needs no branch.
    ///
    /// # Oracle
    ///
    /// The C++ port does **not** move the camera on this path: `TransferMenu::Run`
    /// (`transfermenu.cpp:289-303`) only ends the modal loop, and `~TransferMenu`
    /// calls `GameManager_EnableMainMenu(SelectedUnit)` → `GameManager_MenuUnitSelect`
    /// (`game_manager.cpp:5242-5277`, `:7141`), which re-enables the buttons and
    /// resets `cursor`/`enter_mode` — neither touches `GameManager_MapViewCenter`.
    /// C++ centres the map view only on explicit requests
    /// (`GameManager_SelectNextUnit` `:1556-1558`, `UnitInfo::FollowUnit`
    /// `unitinfo.cpp:3600-3602`, the minimap/report screens and team switches). Like
    /// the build-menu centring (`ba20fb9e`), this is a port addition by the owner's
    /// decision (2026-12-01), not a 1:1 oracle path.
    ///
    /// Presentation only: the camera is not part of the match state, so the snapshot
    /// and the CRC do not change (`state-model.md`). A unit that has left the match
    /// has no cell to show, and the camera stays where it is.
    fn leave_transfer_menu(&mut self) -> Option<transfermenu::TransferMenu> {
        let menu = self.transfer_menu.take()?;

        self.center_camera_on_unit(menu.unit);

        Some(menu)
    }

    /// Closes the X-FER window without an order (C++ `Esc`/`Cancel`) and returns the
    /// camera to the transport ([`App::leave_transfer_menu`]).
    pub fn cancel_transfer(&mut self) -> Option<String> {
        let menu = self.leave_transfer_menu()?;
        // `TransferMenu::~TransferMenu` → `GameManager_EnableMainMenu(&*SelectedUnit)`
        // → `GameManager_MenuUnitSelect` resets `cursor`/`enter_mode`.
        self.hud.cursor_mode = 0;
        self.hud.enter_mode = false;

        Some(format!(
            "x-fer: отменено (было {})",
            transfermenu::amount_to_transfer(&menu)
        ))
    }

    /// `Done`/`Enter` — `unit1->transfer_cargo = cargo_transferred;
    /// ORDER_TRANSFER` (packet 08/**P3**).
    ///
    /// A zero amount, as in C++, gives no order (the menu simply
    /// closes). Returns a log line and the flag "the order was put into
    /// [`hud::HudState::pending`]».
    ///
    /// SDL/UI Stage B (B2): the two fields C++ stages on the unit before
    /// `Remote_SendNetPacket_08` (`transfer_cargo`, `parent_unit`) are carried **by
    /// packet 08/P3 itself** ([`transfermenu::transfer_order`] writes both), so the
    /// order command is the only mutation path here — no `unit_mut` write. Applied
    /// by [`App::flush_orders`] in a demo match or by the session driver in a
    /// network one.
    pub fn confirm_transfer(&mut self) -> Option<(String, bool)> {
        let menu = self.leave_transfer_menu()?;
        // As in `~TransferMenu`: `EnableMainMenu` → `MenuUnitSelect` resets
        // the cursor mode of the selected unit.
        self.hud.cursor_mode = 0;
        self.hud.enter_mode = false;
        let amount = transfermenu::amount_to_transfer(&menu);

        if amount == 0 {
            return Some(("x-fer: 0 — приказ не отдан".to_string(), false));
        }

        let Some(command) =
            transfermenu::transfer_order(self.state_ref(), menu.unit, menu.target, amount)
        else {
            return Some(("x-fer: юнит исчез".to_string(), false));
        };

        self.hud.pending.push(command);
        // `GameManager_TransferCargo` (`game_manager.cpp:4675`): voice `V_M224`
        // after a successful transfer.
        self.play_sfx(sfx::Sfx::Transfer);

        Some((
            format!("x-fer: {amount} ({:?} → {:?})", menu.cargo, menu.target),
            true,
        ))
    }

    /// `transfer amount N`/QA: the bar value with clipping (like a click on the bar).
    pub fn transfer_set_amount(&mut self, amount: i32) -> bool {
        let Some(menu) = self.transfer_menu.as_mut() else {
            return false;
        };
        menu.set_amount(amount);
        true
    }

    /// `transfer right|left`/QA: one bar step.
    pub fn transfer_adjust(&mut self, increase: bool) -> bool {
        let Some(menu) = self.transfer_menu.as_mut() else {
            return false;
        };
        menu.adjust(increase)
    }

    /// Input in the open X-FER window — [`transfermenu::TransferMenu::input`].
    ///
    /// A right click cancels the transfer like `Esc`: in C++ the window does not
    /// assign `RMB` (`TransferMenu::ProcessKey`, `transfermenu.cpp:101-154`), so this
    /// is a port addition by the owner's decision (2026-12-01), the same as the
    /// `RightClick` close of `BuildMenu` ([`crate::buildmenu`]).
    pub fn transfer_menu_input(
        &mut self,
        event: InputEvent,
    ) -> Option<transfermenu::TransferAction> {
        let mut menu = self.transfer_menu.take()?;
        let action = match event {
            InputEvent::RightClick(..) => {
                // `Esc` zeroes the amount before closing (`:105-107`); the right click
                // takes the same path so the log line reads the same.
                menu.amount = 0;
                transfermenu::TransferAction::Cancel
            }
            other => menu.input(other),
        };
        self.transfer_menu = Some(menu);
        Some(action)
    }

    /// Triggers the command-menu item selected by a printable key on the selected
    /// unit, without the menu being open.
    ///
    /// Oracle: `GameManager_ProcessPopupMenuInput` (`game_manager.cpp:2607-2700`) is
    /// reached from the `default:` arm of `GameManager_ProcessKey` for every key a
    /// global shortcut did not take. When the popup is closed it still builds the item
    /// list on the fly (`:2661-2665`), matches the key against the position character
    /// or the first letter of the caption (`:2670-2680`), drops the temporary list and
    /// calls the item's `r_func` (`:2688-2692`). So `S`/`8` reach the sentry item,
    /// `A`/`3` the attack item, and so on — exactly the original unit-command hotkeys.
    ///
    /// `None` — no selected own unit in the active player turn, the key matches no
    /// item, or the unit is in a state where the oracle's matcher refuses
    /// ([`unitmenu::accepts_command_keys`]).
    pub fn unit_command(&mut self, key: char) -> Option<String> {
        let unit_id = self.hud.selected?;
        let unit = self.state_ref().unit(unit_id)?.clone();
        let active = self.state_ref().active_turn_team();

        // `GameManager_ProcessPopupMenuInput` (`game_manager.cpp:2608-2613`): only the
        // player's own unit in the active turn of a player team; foreign units (an
        // inspected enemy) never take a command hotkey.
        if unit.team != active
            || !self
                .state_ref()
                .teams()
                .get(active.0 as usize)
                .is_some_and(|team| team.team_type == TeamKind::Player)
            || !unitmenu::accepts_command_keys(&unit)
        {
            return None;
        }

        let items = unitmenu::items_for(self.state_ref(), &unit);
        let index = unitmenu::item_index_by_key(&items, key)?;

        self.activate_unit_item(unit_id, items[index].clone())
    }

    /// Activates a menu item — C++ `GameManager_PopupButtons.r_func[i]`.
    ///
    /// The menu closes (like `GameManager_DeinitPopupButtons(true)` in each
    /// C++ handler). The order, if the item gives one, is put into
    /// [`hud::HudState::pending`] — then [`App::flush_orders`] (offline) or
    /// the network layer. Returns a log line.
    ///
    /// `None` — the item is absent/disabled (the mechanics are not ported, see
    /// [`unitmenu::UnitMenuItem::note`]).
    pub fn activate_unit_menu_item(&mut self, index: usize) -> Option<String> {
        let menu = self.unit_menu.take()?;
        let item = menu.items.get(index)?.clone();
        let unit_id = menu.unit;

        if !item.enabled {
            // A disabled item remains in the menu (like a C++ button without a handler).
            self.unit_menu = Some(menu);
            return Some(unitmenu::disabled_line(&item));
        }

        self.activate_unit_item(unit_id, item)
    }

    /// Triggers one command item of `unit_id` — the C++ `r_func` call of
    /// `GameManager_ProcessPopupMenuInput` (`game_manager.cpp:2690`).
    ///
    /// Extracted from [`App::activate_unit_menu_item`] so that a global command
    /// hotkey (the same oracle matcher reached from `GameManager_ProcessKey`) can
    /// trigger an item without an open menu.
    fn activate_unit_item(
        &mut self,
        unit_id: UnitId,
        item: unitmenu::UnitMenuItem,
    ) -> Option<String> {
        let line = match item.id {
            unitmenu::ItemId::Build => {
                if self.open_build_menu() {
                    format!("{} — BuildMenu", item.caption)
                } else {
                    format!("{}: юнит не умеет строить", item.caption)
                }
            }
            unitmenu::ItemId::BuyUpgrade => {
                if self.open_upgrade_menu() {
                    "buy upg — UpgradeMenu".to_string()
                } else {
                    "buy upg: экран апгрейдов недоступен".to_string()
                }
            }
            unitmenu::ItemId::Research => {
                if self.open_research_menu() {
                    "resrch — ResearchMenu".to_string()
                } else {
                    "resrch: экран исследований недоступен".to_string()
                }
            }
            unitmenu::ItemId::PowerOn | unitmenu::ItemId::PowerOff => {
                match crate::hud::build_power_order(self.state_ref(), unit_id) {
                    Some(command) => {
                        self.hud.pending.push(command);
                        format!("{} — {}", item.caption, "Power toggled")
                    }
                    None => format!("{}: питание недоступно", item.caption),
                }
            }
            unitmenu::ItemId::Sentry => {
                // `UnitsManager_Popup_OnClick_Sentry` (`units_manager.cpp:385-406`):
                // every click drops the route (`:389`), the Manual flag (`:390`) and
                // Auto mode (`:391`), and only then flips SENTRY ↔ AWAIT (`:397-405`).
                let Some(unit) = self.state_ref().unit(unit_id).cloned() else {
                    return Some("sentry: юнит исчез".to_string());
                };

                let sentry = unit.orders == max_core::enums::UnitOrder::Sentry;
                let (order, order_state) = if sentry {
                    (
                        max_core::enums::UnitOrder::Await,
                        max_core::enums::UnitOrderState::ExecutingOrder,
                    )
                } else {
                    (
                        max_core::enums::UnitOrder::Sentry,
                        max_core::enums::UnitOrderState::ExecutingOrder,
                    )
                };

                // `unit->path = nullptr` (`:389`) — packet 38, the one the oracle sends
                // right after the reset (`Remote_SendNetPacket_38`, `:394`). It still
                // carries the *old* order/state: C++ calls `UnitsManager_SetNewOrder`
                // after the send (`:397`).
                self.hud.pending.push(Command::Move(Packet38Move {
                    unit: unit_id,
                    order: unit.orders,
                    state: unit.state,
                    grid: unit.grid,
                    move_to: unit.target_grid,
                    group_speed: unit.group_speed,
                    path: None,
                }));

                // `unit->auto_survey = false` (`:391`) is the owner-local control flag:
                // C++ never transmits it (`remote.cpp` does not touch the field) — see
                // the `Auto` item below.
                if let Some(unit) = self.universe.unit_mut(unit_id) {
                    unit.auto_survey = false;
                }

                // `unit->disabled_reaction_fire = false` (`:390`) and the order change
                // (`:397-405`) ride one packet 08/P1 — the oracle's `SetNewOrder`
                // broadcasts it too (`Remote_SendNetPacket_08`, `units_manager.cpp:1989-1991`).
                match unitmenu::order_with_reaction_fire(
                    self.state_ref(),
                    unit_id,
                    order,
                    order_state,
                    false,
                ) {
                    Some(command) => {
                        self.hud.pending.push(command);
                        if sentry {
                            "sentry off — Await".to_string()
                        } else {
                            "sentry — ORDER_SENTRY".to_string()
                        }
                    }
                    None => "sentry: юнит исчез".to_string(),
                }
            }
            unitmenu::ItemId::Stop => {
                let move_to = self
                    .state_ref()
                    .unit(unit_id)
                    .map(|unit| unit.target_grid)
                    .unwrap_or(Point::ZERO);

                match unitmenu::p3_order(
                    self.state_ref(),
                    unit_id,
                    max_core::enums::UnitOrder::Await,
                    max_core::enums::UnitOrderState::ClearPath,
                    move_to,
                    None,
                ) {
                    Some(command) => {
                        self.hud.pending.push(command);
                        "stop — ORDER_AWAIT/CLEAR_PATH".to_string()
                    }
                    None => "stop: юнит исчез".to_string(),
                }
            }
            unitmenu::ItemId::Upgrade => {
                match unitmenu::p2_order(
                    self.state_ref(),
                    unit_id,
                    max_core::enums::UnitOrder::Upgrade,
                    max_core::enums::UnitOrderState::Init,
                    Some(unit_id),
                ) {
                    Some(command) => {
                        self.hud.pending.push(command);
                        "upgrade — ORDER_UPGRADE".to_string()
                    }
                    None => "upgrade: юнит исчез".to_string(),
                }
            }
            unitmenu::ItemId::Done => {
                // `UnitsManager_PerformAction` to the extent present in our
                // stack: `Await` + `STATIONARY` → `READY_TO_EXECUTE_ORDER`
                // (by an order, so that the state goes to the network too), then the selection
                // is cleared (`auto_select` in C++).
                let ready = self.state_ref().unit(unit_id).is_some_and(|unit| {
                    unit.orders == max_core::enums::UnitOrder::Await
                        && !unit.is_mobile()
                        && unit.state != max_core::enums::UnitOrderState::ReadyToExecuteOrder
                });

                if ready {
                    if let Some(command) = unitmenu::p3_order(
                        self.state_ref(),
                        unit_id,
                        max_core::enums::UnitOrder::Await,
                        max_core::enums::UnitOrderState::ReadyToExecuteOrder,
                        self.state_ref()
                            .unit(unit_id)
                            .map(|unit| unit.target_grid)
                            .unwrap_or(Point::ZERO),
                        None,
                    ) {
                        self.hud.pending.push(command);
                    }
                }

                // `UnitsManager_PerformAction` (`units_manager.cpp:779-796`): a unit
                // that carries a **plotted** route and still has movement points
                // starts walking it on `Done` —
                //
                // ```c
                // if (unit->path != nullptr && unit->speed > 0 && unit->GetOrder() != ORDER_CLEAR &&
                //     unit->GetOrder() != ORDER_BUILD && !unit->GetUnitList()) {
                //     … UnitsManager_SetNewOrder(unit, ORDER_MOVE, ORDER_STATE_INIT);
                // }
                // ```
                //
                // This is how the Shift+click route of the original is executed: the
                // plot leaves the unit in its previous order (`AWAIT`) with the
                // finished `path` (`PathRequest::Finish` → `RestoreOrders`,
                // `pathrequest.cpp:193-205`), so nothing else would ever walk it.
                let plotted = self.state_ref().unit(unit_id).is_some_and(|unit| {
                    unit.path.is_some()
                        && unit.speed > 0
                        && unit.orders != max_core::enums::UnitOrder::Clear
                        && unit.orders != max_core::enums::UnitOrder::Build
                }) && self.state_ref().group_members_of(unit_id).is_none();

                if plotted {
                    if let Some(command) = unitmenu::p3_order(
                        self.state_ref(),
                        unit_id,
                        max_core::enums::UnitOrder::Move,
                        max_core::enums::UnitOrderState::Init,
                        self.state_ref()
                            .unit(unit_id)
                            .map(|unit| unit.target_grid)
                            .unwrap_or(Point::ZERO),
                        None,
                    ) {
                        self.hud.pending.push(command);
                        self.hud.push_log("Route: walk the plotted route");
                    }
                }

                self.hud.clear_interaction();
                "Done".to_string()
            }
            unitmenu::ItemId::Manual => {
                let unit = self.state_ref().unit(unit_id).cloned()?;

                // `UnitsManager_Popup_OnClick_Manual` (`units_manager.cpp:532-541`):
                // the click toggles `disabled_reaction_fire` (`:534`), and a unit on
                // `ORDER_SENTRY` leaves the stance for
                // `ORDER_AWAIT`/`ORDER_STATE_EXECUTING_ORDER` (`:536-538`) — the modes
                // are mutually exclusive. Without the order change the flag stayed
                // inert: `UnitsManager_ShouldAttack` fires on sentry before it ever
                // looks at `disabled_reaction_fire` (`:4653-4654`).
                let (order, order_state) = if unit.orders == max_core::enums::UnitOrder::Sentry {
                    (
                        max_core::enums::UnitOrder::Await,
                        max_core::enums::UnitOrderState::ExecutingOrder,
                    )
                } else {
                    (unit.orders, unit.state)
                };

                // The flag rides packet 08/P1, so the toggle reaches the peers with
                // the order; the payload level follows the new order
                // (`Remote_SendNetPacket_08`).
                if let Some(command) = unitmenu::order_with_reaction_fire(
                    self.state_ref(),
                    unit_id,
                    order,
                    order_state,
                    !unit.disabled_reaction_fire,
                ) {
                    self.hud.pending.push(command);
                }

                if unit.disabled_reaction_fire {
                    "Manual: ответный огонь включён".to_string()
                } else {
                    "Manual: ответный огонь выключен".to_string()
                }
            }
            unitmenu::ItemId::Auto => {
                // `UnitsManager_Popup_OnClick_Auto` (`units_manager.cpp:590-606`):
                //   1. flip `unit->auto_survey`;
                //   2. a `SENTRY` surveyor goes back to `AWAIT` — otherwise
                //      `UnitsManager_PerformAutoSurvey` (`:2584-2603`), which only
                //      looks at `ORDER_AWAIT`/`ORDER_MOVE`, would never run and the
                //      Auto mode did nothing (defect 2 of the manual 1.2 run);
                //   3. on — `Ai_EnableAutoSurvey(unit)` creates `TaskAutoSurvey`
                //      right away; off — `unit->RemoveTasks()`.
                //
                // `auto_survey` itself is not part of any order payload (P1–P5 carry
                // order/state/parent/target/cargo/mining/build fields only) — C++ does
                // not transmit it either (`unitinfo.cpp` serializes it only into the
                // V70 save, `remote.cpp` never touches it): it is the owner's local
                // control flag for its own surveyor, flipped here as in C++. The order
                // change and the task bookkeeping do go through the command/state
                // channels.
                let Some((order, disabled_reaction_fire)) = self
                    .state_ref()
                    .unit(unit_id)
                    .map(|unit| (unit.orders, unit.disabled_reaction_fire))
                else {
                    return Some("Auto: юнит исчез".to_string());
                };
                let toggled_on = !self
                    .state_ref()
                    .unit(unit_id)
                    .is_some_and(|unit| unit.auto_survey);

                // 1. `unit->auto_survey = !unit->auto_survey`.
                let Some(unit) = self.universe.unit_mut(unit_id) else {
                    return Some("Auto: юнит исчез".to_string());
                };
                unit.auto_survey = toggled_on;

                // 2. `if (unit->GetOrder() == ORDER_SENTRY) SetNewOrder(AWAIT, …)`.
                // The processor follows the *new* order (`Remote_Init`,
                // `remote.cpp:661-724`): `ORDER_AWAIT` is processor 3, so the packet
                // must carry the P3 tail (`Remote_OrderProcessor3_Write`, `:443-460`).
                // The P1 builder wrote a P1 body under an `ORDER_AWAIT` byte, which
                // `events::apply_packet_08` rejects as malformed (`:311`) and the
                // wire decoder cannot read (`read_order_payload` selects the P3
                // shape from the order byte). `Auto` does not touch the Manual flag:
                // it only rides the common processor fields unchanged.
                if order == max_core::enums::UnitOrder::Sentry {
                    match unitmenu::order_with_reaction_fire(
                        self.state_ref(),
                        unit_id,
                        max_core::enums::UnitOrder::Await,
                        max_core::enums::UnitOrderState::ExecutingOrder,
                        disabled_reaction_fire,
                    ) {
                        Some(command) => self.hud.pending.push(command),
                        None => return Some("Auto: юнит исчез".to_string()),
                    }
                }

                // 3. On — `Ai_EnableAutoSurvey(unit)` creates `TaskAutoSurvey` right
                // away (the surveyor re-enters it through the "movement finished"
                // reminder); off — `unit->RemoveTasks()`.
                if toggled_on {
                    self.universe.ai_enable_auto_survey(unit_id);
                } else {
                    self.universe.ai_remove_unit_tasks(unit_id);
                }

                if toggled_on {
                    "Auto: авто-разведка включена".to_string()
                } else {
                    "Auto: авто-разведка выключена".to_string()
                }
            }
            unitmenu::ItemId::Enter => {
                // C++ `UnitsManager_Popup_OnClick_Enter`: the `enter_mode` toggle.
                self.hud.enter_mode = !self.hud.enter_mode;
                if self.hud.enter_mode {
                    "enter: клик по своему транспорту — посадка".to_string()
                } else {
                    "enter: выключено".to_string()
                }
            }
            unitmenu::ItemId::Allocate => {
                // C++ `UnitsManager_Popup_OnClick_Allocate` → `AllocMenu_Menu(unit)`.
                if self.open_alloc_menu() {
                    "allocate — Allocation Menu".to_string()
                } else {
                    "allocate: нужна включённая шахта с комплексом".to_string()
                }
            }
            unitmenu::ItemId::Activate => {
                // C++ `UnitsManager_Popup_OnClick_Activate`
                // (`units_manager.cpp:997-1009`):
                // * `ORDER_POWER_OFF` — power the shop on (`UnitsManager_Popup_OnClick_PowerOn`),
                //   the caption is `_(cec1)` "start";
                // * `MOBILE_AIR_UNIT` — `Popup_OnClick_ActivateAirUnit`;
                // * otherwise — `Popup_OnClick_ActivateNonAirUnit`;
                // both call `RepairShopMenu_Menu(unit)`.
                //
                // `RepairShopMenu` is the slot list of the hold: the player picks the
                // stored unit with the per-slot `Activate` button, so the port opens
                // the screen instead of releasing the first stored unit (the
                // manual-run defect). [`App::repair_shop_activate`] then reproduces
                // `RepairShopMenu::Activate` (`repairshopmenu.cpp:661-690`) for the
                // chosen unit.
                let power_off = self
                    .state_ref()
                    .unit(unit_id)
                    .is_some_and(|unit| unit.orders == max_core::enums::UnitOrder::PowerOff);

                if power_off {
                    match crate::hud::build_power_order(self.state_ref(), unit_id) {
                        Some(command) => {
                            self.hud.pending.push(command);
                            format!("{} — Power on", item.caption)
                        }
                        None => format!("{}: питание недоступно", item.caption),
                    }
                } else if self.open_repair_shop_menu() {
                    format!("{} — RepairShopMenu", item.caption)
                } else {
                    format!("{}: список хранимых юнитов недоступен", item.caption)
                }
            }
            unitmenu::ItemId::Transfer
            | unitmenu::ItemId::Reload
            | unitmenu::ItemId::Repair
            | unitmenu::ItemId::Load
            | unitmenu::ItemId::Disable
            | unitmenu::ItemId::Steal => {
                // C++ cursor modes (`unit->cursor = 3/6/4/7/9/8`).
                let (cursor, label) = match item.id {
                    unitmenu::ItemId::Transfer => (unitmenu::CURSOR_TRANSFER, "x-fer"),
                    unitmenu::ItemId::Reload => (unitmenu::CURSOR_RELOAD, "reload"),
                    unitmenu::ItemId::Repair => (unitmenu::CURSOR_REPAIR, "repair"),
                    unitmenu::ItemId::Disable => (unitmenu::CURSOR_DISABLE, "disable"),
                    unitmenu::ItemId::Steal => (unitmenu::CURSOR_STEAL, "steal"),
                    _ => (unitmenu::CURSOR_LOAD, "load"),
                };

                self.hud.cursor_mode = if self.hud.cursor_mode == cursor {
                    0
                } else {
                    cursor
                };

                if self.hud.cursor_mode == cursor {
                    format!("{label}: выберите цель кликом")
                } else {
                    format!("{label}: режим выключен")
                }
            }
            unitmenu::ItemId::Attack => {
                // `UnitsManager_Popup_OnClick_TargetingMode`
                // (`units_manager.cpp:617`): the `targeting_mode` toggle, the cursor and
                // `enter_mode` are reset.
                self.hud.targeting_mode = !self.hud.targeting_mode;
                self.hud.cursor_mode = 0;
                self.hud.enter_mode = false;

                if self.hud.targeting_mode {
                    "attack: наведение включено — клик по врагу или клетке в радиусе".to_string()
                } else {
                    "attack: наведение выключено".to_string()
                }
            }
            unitmenu::ItemId::RemoveStationary => {
                // `UnitsManager_Popup_OnClick_Remove` → `UnitsManager_SelfDestructMenu`.
                if self.open_self_destruct(unit_id) {
                    format!("{}: подтвердите уничтожение здания", item.caption)
                } else {
                    format!("{}: здание сейчас нельзя уничтожить", item.caption)
                }
            }
            unitmenu::ItemId::RemoveRubble => {
                // `UnitsManager_Popup_OnClick_StopRemove` (`units_manager.cpp:1082`):
                // `Access_GetRemovableRubble` → `parent = rubble`,
                // `build_time` 4/1 and `ORDER_CLEAR`/`INIT`.
                let Some(unit) = self.state_ref().unit(unit_id).cloned() else {
                    return Some("remove: юнит исчез".to_string());
                };
                let team = unit.team;
                let grid = unit.grid;

                let Some(rubble) = unitmenu::removable_rubble(self.state_ref(), team, grid) else {
                    return Some("Unable to clear at current location.".to_string());
                };

                let rubble_is_building = self
                    .state_ref()
                    .unit(rubble)
                    .is_some_and(|unit| unit.is_quad());
                let clearing_time = if rubble_is_building { 4 } else { 1 };

                // The staged parent and `build_time` (4 for a building, 1 for
                // other rubble) are exactly what `UnitsManager_Popup_OnClick_StopRemove`
                // writes before `UnitsManager_SetNewOrder` (`units_manager.cpp:1098-1109`);
                // `ORDER_CLEAR` is processor 4 (`Remote_Init`, `remote.cpp:686-692`),
                // so both travel in the packet's build tail
                // (`Remote_OrderProcessor4_Write`, `:484-500`).
                if let Some(unit) = self.universe.unit_mut(unit_id) {
                    unit.parent_unit = Some(rubble);
                    unit.build_time = clearing_time;
                }

                match unitmenu::clear_order(self.state_ref(), unit_id) {
                    Some(command) => {
                        self.hud.pending.push(command);
                        format!("Number of turns to clear site: {clearing_time}.")
                    }
                    None => "remove: юнит исчез".to_string(),
                }
            }
            unitmenu::ItemId::StopRemove => {
                // `UnitsManager_Popup_OnClick_StopRemove` (`units_manager.cpp:1088`)
                // routes `ORDER_CLEAR` through `GameManager_SelectBuildSite`
                // (`game_manager.cpp:3548-3552`): `move_to = own cell` +
                // `ORDER_BUILD`/`BUILD_CANCEL`; `CancelBuilding` of a
                // non-stationary unit returns `AWAIT`.
                // `ORDER_BUILD` is processor 4 (`Remote_Init`, `remote.cpp:686-692`),
                // so the packet carries the P4 tail (`build_cancel_order`).
                match self.build_cancel_order(unit_id) {
                    Some(command) => {
                        self.hud.pending.push(command);
                        "stop: расчистка отменена".to_string()
                    }
                    None => "stop: юнит исчез".to_string(),
                }
            }
            unitmenu::ItemId::UpgradeAll => {
                // `UnitsManager_Popup_OnClick_UpgradeAll` (`units_manager.cpp:414`).
                match unitmenu::upgrade_all_orders(self.state_ref(), unit_id) {
                    Some(report) => {
                        self.hud.pending.extend(report.commands);
                        report.message
                    }
                    None => "Upg. All: юнит исчез".to_string(),
                }
            }
            unitmenu::ItemId::StartBuild => {
                // C++ `UnitsManager_Popup_OnClick_BuildOrder` →
                // `UnitInfo::BuildOrder`: the queue and `build_time` remained from
                // `CancelBuilding` (factory), so `ORDER_BUILD` +
                // `ORDER_STATE_INIT` is enough — `start_building` resumes the construction.
                // `ORDER_BUILD` is processor 4 (`Remote_Init`, `remote.cpp:686-692`);
                // `order_for_unit` puts the retained queue in the P4 tail.
                match unitmenu::order_for_unit(
                    self.state_ref(),
                    unit_id,
                    max_core::enums::UnitOrder::Build,
                    max_core::enums::UnitOrderState::Init,
                ) {
                    Some(command) => {
                        self.hud.pending.push(command);
                        format!("{} — ORDER_BUILD/INIT (продолжение)", item.caption)
                    }
                    None => format!("{}: юнит исчез", item.caption),
                }
            }
            unitmenu::ItemId::StopBuild => {
                // C++ `GameManager_SelectBuildSite` (`game_manager.cpp:3529-3557`):
                // `move_to = own cell`, then `ORDER_BUILD` +
                // `ORDER_STATE_BUILD_CANCEL` — `CancelBuilding` gives `ORDER_AWAIT`
                // for a mobile builder and `HaltBuilding` for a factory (the
                // construction can be resumed by the `start` item).
                // `ORDER_BUILD` is processor 4 (`Remote_Init`, `remote.cpp:686-692`);
                // `order_for_unit` puts the retained queue in the P4 tail and
                // `build_cancel_order` stages the cell first.
                match self.build_cancel_order(unit_id) {
                    Some(command) => {
                        self.hud.pending.push(command);
                        format!("{} — ORDER_BUILD/BUILD_CANCEL", item.caption)
                    }
                    None => format!("{}: юнит исчез", item.caption),
                }
            }
            unitmenu::ItemId::PlaceMine | unitmenu::ItemId::RemoveMine => {
                let state_order = if item.id == unitmenu::ItemId::PlaceMine {
                    max_core::enums::UnitOrderState::PlacingMines
                } else {
                    max_core::enums::UnitOrderState::RemovingMines
                };

                match unitmenu::p1_order(
                    self.state_ref(),
                    unit_id,
                    max_core::enums::UnitOrder::LayMine,
                    state_order,
                ) {
                    Some(command) => {
                        self.hud.pending.push(command);
                        format!("{} — ORDER_LAY_MINE", item.caption)
                    }
                    None => format!("{}: юнит исчез", item.caption),
                }
            }
            // The other items are disabled when the list is built.
            _ => unitmenu::disabled_line(&item),
        };

        Some(line)
    }

    /// `stop` of a construction — `GameManager_SelectBuildSite`
    /// (`game_manager.cpp:3548-3552`): the cancel path stages
    /// `move_to = own cell` **before** the new order and only then issues
    /// `ORDER_BUILD`/`ORDER_STATE_BUILD_CANCEL` (the `SELECT_SITE` branch above
    /// is not this path: there no order is sent).
    ///
    /// The staged cell is not a UI-only value: `ORDER_BUILD` is processor 4
    /// (`Remote_Init`, `remote.cpp:686-692`) and
    /// `Remote_OrderProcessor3_Write` carries `move_to_grid_x/y`
    /// (`:446-447`), so the P4 tail delivers it to every peer. The receiver's
    /// `UnitInfo::CancelBuilding` (`unitinfo.cpp:4280-4284`) uses it for
    /// `ORDER_AWAIT_TAPE_POSITIONING`/`TAPE_POSITIONING_DEINIT`, and the port's
    /// `target_grid` (the `move_to` mirror) stops pointing at the site. Without
    /// the staging the packet sent whatever cell the builder was heading to.
    fn build_cancel_order(&mut self, unit: UnitId) -> Option<Command> {
        let grid = self.state_ref().unit(unit)?.grid;
        let mut data = self.state_ref().order_data(unit);
        data.move_to = grid;
        self.universe.set_order_data(unit, data);

        unitmenu::order_for_unit(
            self.state_ref(),
            unit,
            max_core::enums::UnitOrder::Build,
            max_core::enums::UnitOrderState::BuildCancel,
        )
    }

    /// `load` click (`cursor = 7`) — `GameManager_ProcessMouse`, `CURSOR_LOAD`
    /// (`game_manager.cpp:6807-6842`): the order of
    /// [`unitmenu::load_mode_click`] plus the branch's local `SetParent`.
    ///
    /// The same-cell case gives the passenger `ORDER_LAND`/`INIT`; the order is
    /// processor 1 (`Remote_Init`, `remote.cpp:661-724`), and the P1 body has no
    /// parent field (`Remote_OrderProcessor1_Write`, `:371-377`). C++ therefore
    /// stages the carrier with `GameManager_Unit->SetParent(GameManager_SelectedUnit)`
    /// (`:6830`) **before** `UnitsManager_SetNewOrder`, and only order/state ride
    /// the wire — the parent is local state (as in the original, a peer applies the
    /// P1 body without it).
    pub fn load_mode_click(
        &mut self,
        selected: UnitId,
        target: UnitId,
    ) -> Result<Option<Command>, String> {
        let command = unitmenu::load_mode_click(self.state_ref(), selected, target)?;

        if let Some(Command::Order(packet)) = &command {
            if packet.payload.order() == Some(UnitOrder::Land) {
                if let Some(passenger) = self.universe.unit_mut(target) {
                    passenger.parent_unit = Some(selected);
                }
            }
        }

        Ok(command)
    }

    // -----------------------------------------------------------------------
    // Help window (`HelpMenu`, P7)
    // -----------------------------------------------------------------------

    /// Open help window over the game.
    pub fn help_screen(&self) -> Option<&helpmenu::HelpScreen> {
        self.help.as_ref()
    }

    /// Open help window for input.
    pub fn help_screen_mut(&mut self) -> Option<&mut helpmenu::HelpScreen> {
        self.help.as_mut()
    }

    /// Enables help mode — C++ `HelpMenu_Menu(section, WINDOW_MAIN_MAP)`
    /// (`helpmenu.cpp:315`): cursor `CURSOR_HELP`, the window opens on a click on
    /// an element with a `help.json` entry under the point.
    pub fn open_help(&mut self, section: helpmenu::HelpSection) -> bool {
        self.open_help_with(section, helpmenu::HelpPlacement::Game)
    }

    /// Help mode with an explicit window position.
    pub fn open_help_with(
        &mut self,
        section: helpmenu::HelpSection,
        placement: helpmenu::HelpPlacement,
    ) -> bool {
        self.help = None;
        self.help_mode = Some(helpmenu::HelpMode::new(section, placement));
        true
    }

    /// Opens the help window directly on entry `name` (QA/tests; in C++ the window
    /// opens only on a click on an element).
    pub fn open_help_entry(
        &mut self,
        section: helpmenu::HelpSection,
        placement: helpmenu::HelpPlacement,
        name: &str,
    ) -> bool {
        let Some(index) = helpmenu::entry_by_name(section, name) else {
            return false;
        };

        self.help = Some(helpmenu::HelpScreen::for_entry(section, placement, index));
        true
    }

    /// Window for the first section entry (without the mode; a safeguard for tests).
    pub fn open_help_first(
        &mut self,
        section: helpmenu::HelpSection,
        placement: helpmenu::HelpPlacement,
    ) -> bool {
        self.help = Some(helpmenu::HelpScreen::new(section, placement));
        true
    }

    /// Active help mode.
    pub fn help_mode(&self) -> Option<helpmenu::HelpMode> {
        self.help_mode
    }

    /// A click in help mode: `true` — the entry was found and the window opened.
    ///
    /// C++ `HelpMenu_Menu`: a click on an empty place does not open the window and does not
    /// disable the mode; `Esc`/right button/`Shift-/` disable the mode.
    pub fn help_mode_click(&mut self, x: i32, y: i32) -> bool {
        let Some(mode) = self.help_mode else {
            return false;
        };
        let Some(screen) = mode.click(x, y) else {
            return false;
        };

        self.help = Some(screen);
        true
    }

    /// Exit from help mode (`Esc`/RMB/`Shift-/`).
    pub fn exit_help_mode(&mut self) {
        self.help = None;
        self.help_mode = None;
    }

    /// Closes the help window (like `Done`/`Enter`/`Esc`); the mode remains
    /// active — C++ `HelpMenu::Run` returns control to `HelpMenu_Menu`.
    pub fn close_help(&mut self) {
        self.help = None;
    }

    /// Input in the help window; returns the action (close/no).
    pub fn help_input(&mut self, event: InputEvent) -> Option<helpmenu::HelpAction> {
        let Some(mut help) = self.help.take() else {
            return None;
        };
        let action = help.input(event);
        self.help = Some(help);
        Some(action)
    }

    // -----------------------------------------------------------------------
    // Building self-destruct (C++ `UnitsManager_SelfDestructMenu`)
    // -----------------------------------------------------------------------

    /// Open self-destruct dialog; `None` — closed.
    pub fn self_destruct(&self) -> Option<&selfdestruct::SelfDestructMenu> {
        self.self_destruct.as_ref()
    }

    /// Opens the dialog for a building — `UnitsManager_Popup_OnClick_Remove`
    /// (`units_manager.cpp:506`): only for a stationary own unit.
    pub fn open_self_destruct(&mut self, unit_id: UnitId) -> bool {
        let Some(unit) = self.state_ref().unit(unit_id) else {
            return false;
        };

        if unit.team != self.state_ref().player_team() || unit.is_mobile() {
            return false;
        }

        self.unit_menu = None;
        self.self_destruct = Some(selfdestruct::SelfDestructMenu::new(unit_id));
        true
    }

    /// Input in the dialog (`SelfDestructMenu`).
    ///
    /// `Explode` — `ORDER_EXPLODE`/`ORDER_STATE_EXPLODE` into the order queue,
    /// like `UnitsManager_SetNewOrder(unit, ORDER_EXPLODE, ORDER_STATE_EXPLODE)`.
    pub fn self_destruct_input(
        &mut self,
        event: InputEvent,
    ) -> Option<selfdestruct::SelfDestructAction> {
        let mut menu = self.self_destruct.take()?;
        let action = menu.input(event);

        match action {
            selfdestruct::SelfDestructAction::None => {
                self.self_destruct = Some(menu);
            }
            selfdestruct::SelfDestructAction::Cancel => {}
            selfdestruct::SelfDestructAction::Explode => {
                if let Some(command) = unitmenu::explode_order(self.state_ref(), menu.unit) {
                    self.hud.pending.push(command);
                }
            }
        }

        Some(action)
    }

    /// Advances the `SLFDOPN1..6` frames by the visual clock.
    pub fn advance_self_destruct(&mut self, dt: f32) {
        if let Some(menu) = self.self_destruct.as_mut() {
            menu.advance(dt);
        }
    }

    // -----------------------------------------------------------------------
    // Left panel opening/closing (`MenuLandingSequence`)
    // -----------------------------------------------------------------------

    /// `MenuLandingSequence::OpenPanel` (`menulandingsequence.cpp:112-139`):
    /// starts the 12-frame uncovering of the panel and plays `IOPEN0` (`:114`).
    ///
    /// Called by the interactive driver when a match's first frame is about to be
    /// drawn; the animation itself ([`panel_anim`]) is presentation only, so a
    /// headless run or a QA `shot` frame (`dt = 0`) never sees it.
    ///
    /// `false` — the animation is already running (a repeated trigger is ignored).
    pub fn open_panel(&mut self) -> bool {
        if !self.panel_anim.open() {
            return false;
        }

        self.play_sfx(sfx::Sfx::PanelOpen);

        true
    }

    /// `MenuLandingSequence::ClosePanel` (`menulandingsequence.cpp:141-157`):
    /// starts the reverse 12-frame covering of the panel and plays `ICLOS0`
    /// (`:148`).
    ///
    /// The oracle runs it only for a match whose display controls were
    /// initialized (`GameManager_DisplayControlsInitialized`, `:142`), i.e. only
    /// when the panel is really open — the same condition as `false` here.
    pub fn close_panel(&mut self) -> bool {
        if !self.panel_anim.close() {
            return false;
        }

        self.play_sfx(sfx::Sfx::PanelClose);

        true
    }

    /// Advances the panel animation by the real frame time; `true` when the phase
    /// ended. `dt = 0` (QA/golden/headless frames) keeps the current frame.
    pub fn advance_panel_animation(&mut self, dt: f32) -> bool {
        self.panel_anim.advance(dt)
    }

    /// Offset of the panel cover halves in pixels, `None` — the plates are not on
    /// screen and the panel shows the interface.
    pub fn panel_cover_offset(&self) -> Option<i32> {
        self.panel_anim.cover_offset()
    }

    /// `true` while `OpenPanel` runs.
    ///
    /// The original draws the live panel controls only after the animation
    /// (`GameManager_MenuAnimateDisplayControls` is called after
    /// `GameManager_LandingSequence.OpenPanel()`, `game_manager.cpp:1907/1970`), so
    /// the revealed strip shows the static `FRAMEPIC` chrome until the plates are
    /// gone.
    pub fn panel_opening(&self) -> bool {
        self.panel_anim.phase() == panel_anim::PanelPhase::Opening
    }

    /// `true` while `ClosePanel` runs — the driver defers leaving the match until
    /// the cover is back.
    pub fn panel_closing(&self) -> bool {
        self.panel_anim.phase() == panel_anim::PanelPhase::Closing
    }

    // -----------------------------------------------------------------------
    // UI sounds (C++ `SoundManager::PlaySfx`)
    // -----------------------------------------------------------------------

    /// Puts a sound into the frame queue (played by `main.rs` via `AudioPlayer`).
    pub fn play_sfx(&mut self, sfx: sfx::Sfx) {
        self.sounds.push(sfx);
    }

    /// Sounds accumulated since the previous call.
    pub fn take_sounds(&mut self) -> Vec<sfx::Sfx> {
        std::mem::take(&mut self.sounds)
    }

    /// Current sound queue (for tests/QA).
    pub fn sounds(&self) -> &[sfx::Sfx] {
        &self.sounds
    }

    /// Takes combat events from the simulation and turns them into frame sounds.
    ///
    /// Called right after `GameState::tick` (in [`App::tick`] and
    /// `App::local_update`): the simulation accumulates `max_core::UnitSound`
    /// (`PrepareFire`/`StartExplosion`), while the resource and volume are chosen by the
    /// `SC_UNITS` table ([`sfx::combat_sound`]). The queue is played once per frame by
    /// [`App::present_combat_audio`] (`main.rs`), which is what keeps a shot's sound
    /// in the frame of its flash; a mock player is used in tests.
    pub fn collect_combat_sounds(&mut self) -> usize {
        // The frame queue: `main.rs` takes it every frame. QA/headless runs
        // do not play sound, so old events are trimmed so that the queue
        // does not grow over tens of thousands of soak frames.
        const MAX_QUEUED: usize = 64;

        let events = self.universe.take_unit_sounds();
        let camera = sfx::CameraAttenuation::for_viewport(&self.map_viewport());
        let mut added = 0;

        for event in events {
            if let Some(sound) = sfx::combat_sound(event) {
                // `PlaySfx` multiplies the table volume by the positional factors
                // (`sound_manager.cpp:483-484`) at the event's cell (`:465-466`).
                self.unit_sounds.push(camera.apply(sound, event.grid));
                added += 1;
            }
        }

        if self.unit_sounds.len() > MAX_QUEUED {
            let excess = self.unit_sounds.len() - MAX_QUEUED;
            self.unit_sounds.drain(0..excess);
        }

        added
    }

    /// Takes the combat sounds of the facade event stream ([`App::tick`], stage A).
    ///
    /// The facade publishes `GameEvent::Sound` from `GameState::unit_sounds`, so the
    /// frame queue stays exactly the same as with [`App::collect_combat_sounds`].
    ///
    /// It also consumes [`GameEvent::EnemySpotted`] — the radar ping of
    /// `UnitInfo::SpotByTeam` (`unitinfo.cpp:2833-2834`): the `MESSAGE_BOX_NOTICE`
    /// «Enemy %s in radar range.» (`GameManager_NotifyEvent`,
    /// `game_manager.cpp:3458`) and the log line. The other events are ignored in
    /// stage A: the local match still reads its UI reports from the state
    /// (`local.rs`, the `local_update` tick path).
    fn collect_facade_sounds(&mut self) -> usize {
        const MAX_QUEUED: usize = 64;

        // Separate field borrows: the cursor and the facade are disjoint fields.
        let events = self.universe_events.drain(&mut self.universe);
        let camera = sfx::CameraAttenuation::for_viewport(&self.map_viewport());
        let mut added = 0;

        for event in events {
            match event {
                GameEvent::Sound(event) => {
                    if let Some(sound) = sfx::combat_sound(event) {
                        self.unit_sounds.push(camera.apply(sound, event.grid));
                        added += 1;
                    }
                }
                GameEvent::EnemySpotted { unit } => {
                    // `UnitInfo::SpotByTeam` → `RadarPing`
                    // (`unitinfo.cpp:2833-2834/3711-3717`) →
                    // `GameManager_NotifyEvent(this, 0)` (`game_manager.cpp:3458`):
                    // the `MESSAGE_BOX_NOTICE` «Enemy %s in radar range.» at the top
                    // of the map, and the same line in the log. `enemy_halt` is what
                    // stopped the moving unit (`access.cpp:827-868`).
                    if let Some(spotted) = self.state_ref().unit(unit) {
                        let message = panels::enemy_spotted_message(spotted.unit_type);
                        // `GameManager_NotifyEvent` records the unit *and* its
                        // position for F1 (`GameManager_UnknownUnit3` /
                        // `GameManager_SpottedEnemyPosition`, `:3453-3456`).
                        self.hud.spotted = Some(crate::hud::SpottedTarget {
                            unit: Some(unit),
                            grid: spotted.grid,
                        });
                        self.hud.push_log(message.clone());
                        self.hud
                            .set_hint_styled(message, panels::MessageBoxStyle::Notice);
                    }
                }
                GameEvent::Sabotage(report) => self.report_sabotage(report),
                _ => {}
            }
        }

        if self.unit_sounds.len() > MAX_QUEUED {
            let excess = self.unit_sounds.len() - MAX_QUEUED;
            self.unit_sounds.drain(0..excess);
        }

        added
    }

    /// The notification of a successful capture/disable — the two sides of
    /// `GameManager_NotifyEvent` (`game_manager.cpp:3445-3527`).
    ///
    /// * the attacker's client: «%s has been captured!» (`_(3206)`, `V_M243`) /
    ///   «%s has been disabled!» (`_(20c3)`, `V_M249`);
    /// * the victim's client: «Enemy unit captured.» (`_(8c00)`, `V_M239`) /
    ///   «Enemy unit disabled for %i turns.» (`_(ea13)`/`_(836d)`, `V_M244`,
    ///   `units_manager.cpp:4418-4433`).
    ///
    /// `PlayVoice(id1, id2)` picks one of the male/female variants at random in C++;
    /// the port always plays the first id of the range (audio is presentation only).
    fn report_sabotage(&mut self, report: max_core::game::SabotageReport) {
        let player = self.state_ref().player_team();
        let name = crate::buildmenu::unit_name(report.unit_type);

        let (message, voice) = if report.attacker == player {
            if report.captured {
                (
                    format!("{name} has been captured!"),
                    sfx::Sfx::CaptureAttacker,
                )
            } else {
                (
                    format!("{name} has been disabled!"),
                    sfx::Sfx::DisableAttacker,
                )
            }
        } else if report.team == player {
            if report.captured {
                ("Enemy unit captured.".to_string(), sfx::Sfx::CaptureVictim)
            } else if report.turns <= 1 {
                (
                    "Enemy unit disabled for 1 turn.".to_string(),
                    sfx::Sfx::DisableVictim,
                )
            } else {
                (
                    format!("Enemy unit disabled for {} turns.", report.turns),
                    sfx::Sfx::DisableVictim,
                )
            }
        } else {
            // Neither the saboteur's nor the victim's player: the oracle draws no
            // message (`GameManager_PlayerTeam` gates both branches).
            return;
        };

        self.hud.push_log(message.clone());
        self.hud
            .set_hint_styled(message, panels::MessageBoxStyle::Notice);
        self.play_sfx(voice);
    }

    /// Takes the facade events for the presentation music layer (D2).
    ///
    /// The music director reads [`GameEvent`]s only — it never gets a [`StateRef`] or the
    /// universe itself, so it cannot mutate the simulation. The cursor is a dedicated
    /// position in the facade event buffer (owner decision 6): draining it here does not
    /// steal the combat sounds or the turn notices, and the buffer is not part of
    /// `snapshot_bytes`/CRC.
    pub fn take_music_events(&mut self) -> Vec<GameEvent> {
        // Disjoint field borrows: the music cursor and the facade.
        self.music_events.drain(&mut self.universe)
    }

    /// Takes the combat sounds accumulated since the previous call.
    ///
    /// The frame loop must drain the queue once per **frame** through
    /// [`Self::present_combat_audio`]: draining it from an input-event loop (as
    /// the UI once did) defers every shot to the next mouse/key event.
    pub fn take_unit_sounds(&mut self) -> Vec<sfx::CombatSfx> {
        std::mem::take(&mut self.unit_sounds)
    }

    /// Queues the engine/building/turret sounds of the selected unit for this tick.
    ///
    /// Oracle: `SoundManager::PlaySfx(unit, SfxType)` is called for
    /// `GameManager_SelectedUnit` only — `UnitInfo::Move` (`unitinfo.cpp:1749-1758`),
    /// `UnitsManager_ProcessOrderBuild` (`units_manager.cpp:2856-2872`) and
    /// `ORDER_STATE_ATTACK_BEGINNING` (`:2817-2822`). The tags and volumes come from
    /// `SC_UNITS` ([`sfx::unit_sound`]); the state machine is
    /// [`unitsfx::SelectedUnitSounds`]. Presentation only.
    pub fn collect_selected_unit_sounds(&mut self) -> usize {
        const MAX_QUEUED: usize = 64;

        let selected = self.hud.selected;
        let camera = sfx::CameraAttenuation::for_viewport(&self.map_viewport());
        let update = self
            .unit_sfx
            .update(self.universe.snapshot(), selected, Some(camera));
        let added = update.plays.len();

        self.unit_loop = update.looping;
        self.unit_loop_restart = update.restart;
        self.unit_sounds.extend(update.plays);

        if self.unit_sounds.len() > MAX_QUEUED {
            let excess = self.unit_sounds.len() - MAX_QUEUED;
            self.unit_sounds.drain(0..excess);
        }

        added
    }

    /// Current combat sound queue (for tests/QA).
    pub fn unit_sounds(&self) -> &[sfx::CombatSfx] {
        &self.unit_sounds
    }

    /// The persistent loop of the selected unit that must keep sounding
    /// (`idle`/`drive`/`building`), with the camera-attenuated gain of the frame.
    pub fn unit_loop(&self) -> Option<sfx::CombatSfx> {
        self.unit_loop
    }

    /// Plays the combat sounds of the frame that has just been simulated.
    ///
    /// Oracle: `UnitInfo::PrepareFire` (`unitinfo.cpp:4725`) calls
    /// `PlaySfx(this, Unit::SFX_TYPE_FIRE)` **synchronously**, a few lines before it
    /// draws the firing frame (`DrawSpriteFrame(unit_angle + firing_image_base)`,
    /// `unitinfo.cpp:4730-4745`), so the gunshot and the flash belong to one frame.
    /// `PlaySfx` only queues a `SoundJob`, which the background process starts on
    /// the same frame's message pump (`process_bk`, `input.cpp:326`/`gnw.c:909` →
    /// `SoundManager::ProcessJobs`, `sound_manager.cpp:646/680`) and never on a
    /// game input event.
    ///
    /// The port keeps the simulation free of the audio device (DESIGN §6.1): the
    /// tick accumulates [`max_core::game::UnitSound`]s, and the driver hands them
    /// to the device here — once per frame, after the fixed-step ticks of the frame
    /// and before that frame is drawn, so the shot is heard with its flash.
    /// Returns the number of clips submitted to the device.
    pub fn present_combat_audio(&mut self, audio: &mut crate::audio::AudioPlayer) -> usize {
        let enabled = self.sound_enabled();
        let mut submitted = 0;

        for sound in self.take_unit_sounds() {
            if enabled && audio.play_gain(sound.tag, crate::audio::PlayMode::Once, sound.gain) {
                submitted += 1;
            }
        }

        // The persistent unit loop — `SoundManager::m_sfx` (`sound_manager.cpp:783-789`):
        // `PlaySfx` starts it only on a kind change (`:431`), and
        // `UpdateSfxPosition` (`:496-539`) re-applies its positional volume every
        // camera move, so an unchanged loop only gets a new gain.
        match (enabled, self.unit_loop) {
            (true, Some(unit_loop)) => {
                let restart =
                    self.unit_loop_restart || audio.unit_loop_name() != Some(unit_loop.tag);

                if restart {
                    if audio.play_unit_loop(unit_loop.tag, unit_loop.gain) {
                        submitted += 1;
                    }
                } else {
                    audio.set_unit_loop_gain(unit_loop.gain);
                }
            }
            _ => {
                if audio.unit_loop_name().is_some() {
                    audio.stop_unit_loop();
                }
            }
        }

        self.unit_loop_restart = false;

        submitted
    }

    // -----------------------------------------------------------------------
    // Pause (`PauseMenu_Menu` → `DialogMenu`, `Alt+P`)
    // -----------------------------------------------------------------------

    /// Whether the pause dialog is open.
    pub fn pause_dialog(&self) -> Option<&dialog::DialogMenu> {
        self.pause_dialog.as_ref()
    }

    /// Opens the pause — `PauseMenu_Menu` (`menu.cpp:1747`): only in a match,
    /// ticks and the turn timer stop (C++ adjusts
    /// `menu_turn_timer_value` for the duration of the dialog).
    pub fn open_pause_dialog(&mut self) -> bool {
        if self.local.is_none() || self.pause_dialog.is_some() {
            return false;
        }

        self.pause_was_paused = self.local.as_ref().is_some_and(|local| local.paused);

        if let Some(local) = self.local.as_mut() {
            local.paused = true;
        }

        self.pause_dialog = Some(dialog::DialogMenu::pause());
        self.play_sfx(sfx::Sfx::Button);
        true
    }

    /// Input in the pause dialog; `OK`/`Enter`/`Esc` close it.
    pub fn pause_dialog_input(&mut self, event: InputEvent) -> Option<dialog::DialogAction> {
        let mut dialog = self.pause_dialog.take()?;
        let action = dialog.input(event);

        match action {
            dialog::DialogAction::None => {
                self.pause_dialog = Some(dialog);
            }
            dialog::DialogAction::Close => {
                if let Some(local) = self.local.as_mut() {
                    local.paused = self.pause_was_paused;
                }
                self.play_sfx(if matches!(event, InputEvent::Key(ui::Key::Escape)) {
                    sfx::Sfx::Cancel
                } else {
                    sfx::Sfx::Done
                });
            }
        }

        Some(action)
    }

    // -----------------------------------------------------------------------
    // Match-exit confirmation (`OKCancelMenu` on `Esc`,
    // `game_manager.cpp:5455-5480`)
    // -----------------------------------------------------------------------

    /// The open exit confirmation, if any.
    pub fn exit_dialog(&self) -> Option<&crate::exit_dialog::ExitDialog> {
        self.exit_dialog.as_ref()
    }

    /// Opens the match-exit confirmation. The local match is paused while the
    /// window is open (`OKCancelMenu` blocks `GameManager_ProcessState` in C++).
    ///
    /// Returns `false` when the dialog is already open or no match is running.
    pub fn open_exit_dialog(&mut self) -> bool {
        if self.exit_dialog.is_some() || self.local.is_none() {
            return false;
        }

        self.exit_was_paused = self.local.as_ref().is_some_and(|local| local.paused);

        if let Some(local) = self.local.as_mut() {
            local.paused = true;
        }

        self.exit_dialog = Some(crate::exit_dialog::ExitDialog::new());
        self.play_sfx(sfx::Sfx::Button);
        true
    }

    /// Input in the exit confirmation.
    ///
    /// `Ok` leaves the dialog open decision to the caller (it then leaves the
    /// match); `Cancel`/`Esc`/`Enter` (the default button) close it and restore
    /// the pause state. Returns the choice; `None` — the dialog was not open.
    pub fn exit_dialog_input(
        &mut self,
        event: InputEvent,
    ) -> Option<crate::exit_dialog::ExitChoice> {
        use crate::exit_dialog::ExitChoice;

        let dialog = self.exit_dialog.clone()?;
        let choice = dialog.input(event);

        match choice {
            ExitChoice::None => {}
            ExitChoice::Ok => {
                // The caller leaves the match; the window must not stay open.
                self.exit_dialog = None;
                self.play_sfx(sfx::Sfx::Done);
            }
            ExitChoice::Cancel => {
                self.close_exit_dialog();
            }
        }

        Some(choice)
    }

    /// Closes the exit confirmation without leaving the match, restoring the
    /// pause state the match had before (`Cancel`).
    pub fn close_exit_dialog(&mut self) {
        if self.exit_dialog.take().is_none() {
            return;
        }

        if let Some(local) = self.local.as_mut() {
            local.paused = self.exit_was_paused;
        }

        self.play_sfx(sfx::Sfx::Cancel);
    }

    /// Game assets (`None` before [`App::init_assets`]).
    pub fn assets(&self) -> Option<&Assets> {
        self.assets.as_ref()
    }

    /// Camera/frame scale.
    pub fn viewport(&self) -> &Viewport {
        &self.viewport
    }

    /// Whether the 1:1 window chrome is active (`FRAMEPIC` and the frame exactly 640×480).
    pub fn chrome_active(&self) -> bool {
        self.viewport.screen()
            == (
                max_render::layout::WINDOW_WIDTH as u32,
                max_render::layout::WINDOW_HEIGHT as u32,
            )
            && self
                .assets
                .as_ref()
                .and_then(|assets| assets.chrome.as_ref())
                .is_some_and(|chrome| chrome.is_ready())
    }

    /// Camera of the window map area: 448×448, the same center and zoom.
    ///
    /// With active chrome the map is drawn into its own 448×448 buffer
    /// (`WINDOW_MAIN_MAP`), so the mouse is also converted by this camera and not
    /// by the camera of the whole window.
    pub fn map_viewport(&self) -> Viewport {
        if self.chrome_active() {
            crate::panels::map_viewport(&self.viewport)
        } else {
            self.viewport
        }
    }

    /// Editable camera.
    pub fn viewport_mut(&mut self) -> &mut Viewport {
        &mut self.viewport
    }

    // -----------------------------------------------------------------------
    // Zoom (cursor anchor, owner decision 2026-12-01)
    // -----------------------------------------------------------------------

    /// The pointer in map-view pixels, when it is over the map window and its
    /// cell is inside the map; `None` — beyond the frame, over the panels, or no
    /// pointer has been reported yet.
    ///
    /// With the 1:1 chrome the map window is [`max_render::layout::MAIN_MAP`], so
    /// the window point is converted by [`crate::panels::screen_to_map`]; without
    /// chrome the whole frame is the map view. The cell check matches the hover
    /// code that fills `Panels::cursor_grid`, so "the cell under the pointer"
    /// means the same cell here and in the coordinates line.
    fn cursor_map_point(&self) -> Option<(i32, i32)> {
        let (x, y) = self.scroll.pointer()?;

        let (map_x, map_y) = if self.chrome_active() {
            crate::panels::screen_to_map(x, y)?
        } else {
            let (width, height) = self.viewport.view_size();

            if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 {
                return None;
            }

            (x, y)
        };

        let (grid_x, grid_y) = self.map_viewport().screen_to_grid(map_x, map_y);
        let inside = grid_x >= 0 && grid_y >= 0 && grid_x < MAP_WIDTH && grid_y < MAP_HEIGHT;

        inside.then_some((map_x, map_y))
    }

    /// One zoom step; zooming **in** with the pointer over the map steers the
    /// camera to the centre of the cell under the pointer by 1:1.
    ///
    /// The step goes through [`Viewport::zoom_in_to_cell`], which covers the share
    /// of the remaining zoom path `k = (z' - z) / (64 - z)` of the distance to the
    /// cell centre; a step that reaches 1:1 has `k = 1` and stands exactly on that
    /// centre. The cell is latched for the whole series ([`App::zoom_anchor`]): the
    /// first step takes the cell under the pointer, the following ones keep it
    /// while the pointer and the camera have not moved. Re-reading the pointer cell
    /// every step would chase a moving target — the camera pan slides the world
    /// under the fixed pointer pixel, and the "cell under the pointer" drifts one
    /// cell ahead per few notches. With the latch the series ends on the centre of
    /// the cell the player pointed at (owner decision 2026-12-01).
    ///
    /// Zooming **out**, a pointer outside the map window and a pointer over a panel
    /// keep the standard [`Viewport::set_zoom`] behaviour: only the scale changes,
    /// and the zoom-in series ends.
    ///
    /// Presentation only: the camera is not part of the match state, so the
    /// snapshot and the CRC do not change (`state-model.md`).
    ///
    /// Returns the actual zoom.
    pub fn zoom_to(&mut self, target_zoom: u32) -> u32 {
        let target_zoom = target_zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        let before = self.viewport.zoom();

        if target_zoom <= before {
            self.zoom_anchor = None;

            return self.viewport.set_zoom(target_zoom);
        }

        let Some(screen) = self.cursor_map_point() else {
            self.zoom_anchor = None;

            return self.viewport.set_zoom(target_zoom);
        };

        // Continue the series only from exactly the state its previous step left:
        // the same zoom, the same camera centre and the same pointer pixel. Any
        // other step latches the cell under the pointer again.
        let cell = match self.zoom_anchor {
            Some(anchor)
                if anchor.zoom == before
                    && anchor.center == self.viewport.center()
                    && anchor.screen == screen =>
            {
                anchor.cell
            }
            _ => self.map_viewport().screen_to_grid(screen.0, screen.1),
        };

        let zoom = self.viewport.zoom_in_to_cell(target_zoom, cell);

        self.zoom_anchor = Some(ZoomAnchor {
            zoom,
            center: self.viewport.center(),
            screen,
            cell,
        });

        zoom
    }

    // -----------------------------------------------------------------------
    // Camera scrolling (Preferences: click_scroll / quick_scroll)
    // -----------------------------------------------------------------------

    /// Remembers the mouse position for edge scrolling (`MouseMove`).
    pub fn note_mouse_move(&mut self, x: i32, y: i32) {
        if x < 0 || y < 0 {
            self.scroll.clear_pointer();
        } else {
            self.scroll.set_pointer(x, y);
        }
    }

    /// LMB click: with `click_scroll` enables the "hold" for scrolling.
    pub fn note_mouse_click(&mut self, x: i32, y: i32) {
        if x >= 0 && y >= 0 {
            self.scroll.press(x, y);
        }
    }

    /// Arms the GNW press state of a left button press (`MouseClick`).
    ///
    /// `button.c:562-644`: the pressed picture appears while the pointer is held over
    /// the button — the action itself runs only on the release
    /// ([`crate::press::released_in`], `button.c:670-760`).
    pub fn note_button_press(&mut self, x: i32, y: i32) {
        if x >= 0 && y >= 0 {
            crate::press::arm(x, y);
        }
    }

    /// `MouseMove`: the pressed picture follows the cursor
    /// (`button.c:478-503` — leaving the button restores `*U`).
    pub fn track_button_pointer(&mut self, x: i32, y: i32) {
        crate::press::track(x, y);
    }

    /// Left button release at `(x, y)`: ends the hold and starts the release pulse.
    pub fn release_button_press_at(&mut self, x: i32, y: i32) {
        crate::press::release(x, y);
    }

    /// Left button release without a coordinate (an input source that only reports
    /// the event): keeps the last tracked pointer.
    pub fn release_button_press(&mut self) {
        crate::press::release_here();
    }

    /// Drops the press feedback immediately (the click changed the screen).
    pub fn clear_button_press(&mut self) {
        crate::press::clear();
    }

    /// The pressed point, if the feedback is still visible (for tests/frames).
    pub fn button_press(&self) -> Option<(i32, i32)> {
        crate::press::point()
    }

    /// One drawn frame: shrinks the release pulse.
    pub fn advance_button_press(&self) {
        crate::press::advance();
    }

    /// Scroll state (pointer/hold) — for tests and the live UI.
    pub fn scroll_state(&self) -> &scroll::ScrollState {
        &self.scroll
    }

    /// One frame of edge scrolling — a port of `GameManager_ProcessInput` →
    /// `GameManager_SetGridOffset` → `GameManager_ScrollMainMapView`.
    ///
    /// Returns the camera shift in screen pixels, if any. The shift
    /// is applied to [`App::viewport`] by the same function
    /// [`Viewport::scroll_by_screen`] as the rest of the mouse input, so clicks
    /// after scrolling hit the same cells.
    ///
    /// `click_scroll`: with `true` the map moves only while the LMB is "held"
    /// (`GameManager_SetGridOffset`, `game_manager.cpp:6352`); with `false` — on
    /// hover. `quick_scroll` — "Scroll Speed" (`GridStepLevel`,
    /// `game_manager.cpp:1711`).
    pub fn update_scroll(&mut self, dt: f32) -> Option<(i32, i32)> {
        self.scroll.tick(dt);

        let (dx, dy) = self.scroll.step(
            dt,
            self.preferences.click_scroll,
            self.preferences.quick_scroll,
        )?;

        if dx == 0 && dy == 0 {
            return None;
        }

        let before = self.viewport.center();
        self.viewport.scroll_by_screen(dx, dy);

        // `GameManager_ScrollMainMapView` returns `false` if the map boundaries
        // did not change; at the map edge the step is not counted as scrolling.
        if self.viewport.center() == before {
            return None;
        }

        // A real scroll is a `MAP_VIEW_SCROLL` update: the command popup closes
        // (`GameManager_DeinitPopupButtons`, `game_manager.cpp:1769`).
        self.deinit_popup_buttons();

        Some((dx, dy))
    }

    // -----------------------------------------------------------------------
    // Camera following the selected unit (Preferences: follow_unit)
    // -----------------------------------------------------------------------

    /// A port of `UnitInfo::FollowUnit` (`unitinfo.cpp:3597`).
    ///
    /// With `follow_unit` the camera centers on the selected unit as soon as it
    /// leaves the map window. The visibility conditions — literally C++:
    /// turn-based, or the unit's team turn, or it has already finished the turn; the unit
    /// is visible to the local team.
    ///
    /// Returns `true` if the camera moved.
    pub fn follow_selected_unit(&mut self) -> bool {
        if !self.preferences.follow_unit {
            return false;
        }

        let Some(id) = self.hud.selected else {
            return false;
        };
        let player = self.state_ref().player_team();
        let Some(unit) = self.state_ref().unit(id) else {
            return false;
        };

        if !unit.is_visible_to_team(player) {
            return false;
        }

        let finished_turn = self.state_ref().teams()[player.0 as usize].finished_turn;
        let allowed = self.state_ref().play_mode() == max_core::enums::PlayMode::TurnBased
            || unit.team == player
            || finished_turn;

        if !allowed {
            return false;
        }

        let grid = unit.grid;

        if self.map_viewport().is_tile_visible(grid.x, grid.y) {
            return false;
        }

        self.viewport.center_on_grid(grid.x, grid.y);
        // `UnitInfo::FollowUnit` (`unitinfo.cpp:3602`) goes through
        // `GameManager_UpdateMainMapView(MAP_VIEW_CENTER, …)`, which closes the
        // command popup (`game_manager.cpp:1769`).
        self.deinit_popup_buttons();

        true
    }

    // -----------------------------------------------------------------------
    // Auto-selection of the next unit (Preferences: auto_select)
    // -----------------------------------------------------------------------

    /// Snapshot of the selected unit's order before the tick — to distinguish
    /// "the order has just completed" from "the unit stands and waits".
    fn selected_order_snapshot(&self) -> Option<OrderSnapshot> {
        let id = self.hud.selected?;
        let unit = self.state_ref().unit(id)?;

        Some(OrderSnapshot {
            id,
            orders: unit.orders,
            state: unit.state,
            has_path: unit.path.is_some(),
            speed: unit.speed,
        })
    }

    /// Reacts to the completion of the selected unit's order, like
    /// `UnitsManager_PerformAction`/`UnitInfo::MoveFinished`
    /// (`unitinfo.cpp:3654` → `GameManager_AutoSelectNext`, `game_manager.cpp:1779`).
    ///
    /// * the move order (`ORDER_MOVE`/`MOVE_TO_UNIT`/`MOVE_TO_ATTACK`) was in
    ///   progress and completed (`AWAIT` without a path) or the unit was destroyed;
    /// * if `auto_select` is off or the unit is still "interactive"
    ///   (`GameManager_IsInteractable`) — the selection remains;
    /// * otherwise the next unit of the team is selected (`GameManager_SelectNextUnit`).
    pub fn auto_select_after_tick(&mut self, before: Option<OrderSnapshot>) {
        if !self.preferences.auto_select {
            return;
        }

        let Some(before) = before else {
            return;
        };

        // The player managed to select another unit — do not override it.
        if self.hud.selected != Some(before.id) {
            return;
        }

        let moved_order = matches!(
            before.orders,
            UnitOrder::Move | UnitOrder::MoveToUnit | UnitOrder::MoveToAttack
        );

        if !moved_order {
            return;
        }

        let was_moving = before.has_path
            || matches!(
                before.state,
                UnitOrderState::InProgress
                    | UnitOrderState::InTransition
                    | UnitOrderState::Init
                    | UnitOrderState::MoveInit
                    | UnitOrderState::IssuingPath
                    | UnitOrderState::ExecutingOrder
            );

        if !was_moving {
            return;
        }

        let finished = match self.state_ref().unit(before.id) {
            // The unit was destroyed on this tick (`CheckIfDestroyed` in C++ calls
            // `GameManager_AutoSelectNext` for the selected one).
            None => true,
            Some(unit) => {
                unit.hits == 0
                    || (matches!(unit.orders, UnitOrder::Await | UnitOrder::Idle)
                        && unit.path.is_none())
            }
        };

        if !finished {
            return;
        }

        if let Some(unit) = self.state_ref().unit(before.id) {
            if unit.hits > 0 && self.is_interactable(unit) {
                return;
            }
        }

        self.select_next_unit();
    }

    /// After `BuildMenu` (`UnitsManager_Popup_OnClick_Build` →
    /// `GameManager_AutoSelectNext`) — auto-select the next unit if
    /// the current one is no longer interactive.
    pub fn auto_select_after_order(&mut self) {
        if !self.preferences.auto_select {
            return;
        }

        let Some(id) = self.hud.selected else {
            return;
        };

        if let Some(unit) = self.state_ref().unit(id) {
            if unit.hits > 0 && self.is_interactable(unit) {
                return;
            }
        }

        self.select_next_unit();
    }

    /// `GameManager_IsInteractable` (`game_manager.cpp:3230`): the unit can still
    /// act, so auto-selection does not skip it.
    ///
    /// An exact port of `Access_FindReachableSpot` is absent in max_core; "there is
    /// something to shoot at" is estimated as `shots > 0` and an enemy within `RANGE`
    /// (the squared distance, as in [`max_core::access::is_within_attack_range`]).
    fn is_interactable(&self, unit: &max_core::unit::UnitInfo) -> bool {
        if matches!(
            unit.orders,
            UnitOrder::Sentry
                | UnitOrder::Idle
                | UnitOrder::Disable
                | UnitOrder::Explode
                | UnitOrder::AwaitScaling
        ) || matches!(
            unit.state,
            UnitOrderState::Destroy | UnitOrderState::ReadyToExecuteOrder
        ) {
            return false;
        }

        if matches!(unit.orders, UnitOrder::Build | UnitOrder::Clear) {
            return unit.state == UnitOrderState::SelectSite;
        }

        if unit.speed > 0 {
            return true;
        }

        if unit.shots > 0 {
            let range = i32::from(
                unit.base_values
                    .get_attribute(max_core::unit_values::ATTRIB_RANGE),
            );
            let squared = range * range;

            for id in self.state_ref().unit_ids_in_order() {
                let Some(enemy) = self.state_ref().unit(id) else {
                    continue;
                };

                if enemy.team == unit.team
                    || enemy.hits == 0
                    || !enemy.is_visible_to_team(unit.team)
                {
                    continue;
                }

                if max_core::access::squared_distance(unit.grid, enemy.grid) <= squared {
                    return true;
                }
            }
        }

        false
    }

    /// `GameManager_SelectNextUnit(1)` (`game_manager.cpp:1544`): the next
    /// valid team unit in `Access_UnitsLists` order, wrapping to
    /// the start; the camera centers if it is outside the window.
    pub fn select_next_unit(&mut self) -> Option<UnitId> {
        let player = self.state_ref().player_team();
        let current = self.hud.selected;
        let next = self.next_valid_unit(player, current)?;

        self.close_unit_menu();
        self.select_unit(Some(next));

        let grid = self.state_ref().unit(next).map(|unit| unit.grid);

        if let Some(grid) = grid {
            if !self.map_viewport().is_tile_visible(grid.x, grid.y) {
                self.viewport.center_on_grid(grid.x, grid.y);
            }
        }

        Some(next)
    }

    /// `Access_SeekNextUnit(team, unit, +1)` over the five lists in
    /// `Access_UnitsLists` (mobile land/sea → air → stationary → ground cover →
    /// order), then `GameManager_GetFirstRelevantUnit`.
    fn next_valid_unit(&self, team: TeamId, current: Option<UnitId>) -> Option<UnitId> {
        const ORDER_: [max_core::unit::UnitListKind; 5] = [
            max_core::unit::UnitListKind::MobileLandSea,
            max_core::unit::UnitListKind::MobileAir,
            max_core::unit::UnitListKind::Stationary,
            max_core::unit::UnitListKind::GroundCover,
            max_core::unit::UnitListKind::Particle,
        ];

        // Flat traversal order + the position of the current unit in it.
        let mut flat: Vec<UnitId> = Vec::new();

        for kind in ORDER_ {
            flat.extend_from_slice(self.state_ref().unit_list(kind));
        }

        let start = current
            .and_then(|id| flat.iter().position(|candidate| *candidate == id))
            .map(|index| index + 1)
            .unwrap_or(0);

        for step in 0..flat.len() {
            let id = flat[(start + step) % flat.len()];
            let Some(unit) = self.state_ref().unit(id) else {
                continue;
            };

            // C++ `Access_SeekNextUnit` does not return the current unit itself.
            if Some(id) == current {
                continue;
            }

            if unit.team == team && Self::is_valid_next_unit(unit) {
                return Some(id);
            }
        }

        // `GameManager_GetFirstRelevantUnit`: a mine, otherwise the first active unit.
        for kind in ORDER_ {
            for id in self.state_ref().unit_list(kind) {
                let Some(unit) = self.state_ref().unit(*id) else {
                    continue;
                };

                if unit.team == team && unit.hits > 0 && unit.unit_type == UnitType::MiningStation {
                    return Some(*id);
                }
            }
        }

        for kind in ORDER_ {
            for id in self.state_ref().unit_list(kind) {
                let Some(unit) = self.state_ref().unit(*id) else {
                    continue;
                };

                if unit.team == team && unit.hits > 0 && Self::is_valid_next_unit(unit) {
                    return Some(*id);
                }
            }
        }

        None
    }

    /// `Access_IsValidNextUnit` (`access.cpp:1377`).
    fn is_valid_next_unit(unit: &max_core::unit::UnitInfo) -> bool {
        if matches!(
            unit.orders,
            UnitOrder::Sentry | UnitOrder::Idle | UnitOrder::Disable | UnitOrder::Explode
        ) || matches!(
            unit.state,
            UnitOrderState::Destroy | UnitOrderState::ReadyToExecuteOrder
        ) || (unit.orders == UnitOrder::Build && unit.state != UnitOrderState::UnitReady)
        {
            return false;
        }

        if unit.speed > 0 || unit.shots > 0 || unit.storage != 0 {
            return true;
        }

        unit.orders != UnitOrder::Await
    }

    /// How many ticks have run since loading/generation.
    pub fn ticks(&self) -> u64 {
        self.ticks
    }

    /// How many commands were applied successfully.
    pub fn applied_commands(&self) -> u64 {
        self.applied_commands
    }

    /// Loads game data from the [`AppConfig`] paths.
    ///
    /// Returns a report; a repeated call re-reads the files.
    pub fn init_assets(&mut self) -> Result<AssetsReport> {
        let assets = Assets::load(&self.config)?;
        let report = assets.report();

        for warning in &report.warnings {
            tracing::warn!("assets: {warning}");
        }
        tracing::info!(
            "assets: MAX.RES={} PATCHES.RES={} world={} ({}) {}x{} sprites={}",
            report.max_res_entries,
            report.patches_res_entries,
            report.world,
            report.world_source,
            report.world_size.0,
            report.world_size.1,
            report.sprite_count()
        );

        self.assets = Some(assets);

        // `WINDOW_MAIN_MAP` (180,18) 448×448: with the 1:1 chrome the map is drawn
        // into that window of the 640×480 frame, so the camera view is the map
        // window, not the whole frame (`WindowManager_MapWidth/MapHeight`,
        // `window_manager.cpp:202-230`). Clamping against the 640×480 frame kept the
        // camera at least 96 px away from the map's left/top edge, so the first cell
        // (`001-001`) was never visible in the map window.
        if self.chrome_active() {
            let area = max_render::layout::MAIN_MAP;
            self.viewport
                .set_view_size(area.width as u32, area.height as u32);
        } else {
            self.viewport
                .set_view_size(self.config.screen_width, self.config.screen_height);
        }

        Ok(report)
    }

    /// One simulation tick (`GameManager_ProcessTick`) — the single application
    /// clock of the network loop **and** of the local match.
    ///
    /// SDL/UI Stage B (B3): the local loop (`local.rs::local_update`) calls this
    /// method instead of repeating the sequence (`selected_order_snapshot` →
    /// `universe.tick` → `collect_facade_sounds` → `auto_select_after_tick` →
    /// `ticks += 1`) inline. The order of the steps is the former inline one, so
    /// the local frame stays byte-identical.
    ///
    /// It also repeats the UI hook `UnitInfo::MoveFinished` → `AutoSelectNext`
    /// (`auto_select`) for the network loop: selection is local UI state,
    /// so the setting works in a lockstep match too.
    pub fn tick(&mut self) -> TickReport {
        tracy_zone!("App::tick");

        let before = self.selected_order_snapshot();
        // Stage A: the tick goes through the facade (the single time-advance point).
        self.universe.tick();
        // Combat sounds of this tick (`UnitInfo::PrepareFire`/`StartExplosion`):
        // the facade moved them from the state into the event stream.
        self.collect_facade_sounds();
        // The engine/building/turret sounds of the selected unit
        // (`UnitInfo::Move`, `UnitsManager_ProcessOrderBuild`, `ORDER_STATE_ATTACK_BEGINNING`).
        self.collect_selected_unit_sounds();
        self.auto_select_after_tick(before);
        self.ticks += 1;

        TickReport {
            tick: self.ticks,
            turn_counter: self.state_ref().turn_counter(),
            game_state: self.state_ref().game_state(),
            units: self.state_ref().unit_count(),
        }
    }

    /// Resets the visual state (positions, targets and unit routes).
    ///
    /// Called when loading a save and starting a new match: otherwise the frame could
    /// animate the "move" of units from the old match into the new one.
    fn reset_visual_state(&mut self) {
        self.visual_units.clear();
        self.visual_goals.clear();
        self.visual_paths.clear();
        self.visual_speeds.clear();
        self.corpse_visuals.clear();
        self.effect_offsets.clear();
        self.effect_parents.clear();
        self.closing_visual_team = None;
        self.hover_anims.clear();
        self.water_bob_anims.clear();
        // The frame-side vision belongs to the previous match: the next frame
        // reseeds it from the new simulation (`App::update_visual_units`).
        self.vision.reset();
        self.frame_anims.clear();
        self.growth_anims.clear();
        // The site selection mode belongs to the previous match: the ghost must not
        // move into the new one.
        self.build_site = None;
        // The engine/building sounds of the selected unit belong to the old match.
        self.unit_sfx.reset();
        self.unit_loop = None;
        self.unit_loop_restart = false;
        // The corner portrait and its playback belong to the old match:
        // `GameManager_InitGame` resets `GameManager_PlayFlic = false`
        // (`game_manager.cpp:3016`), and the next selection decodes frame 0.
        self.portrait = None;
        self.portrait_playing = false;
        // The panel cover halves of the previous match: a new match starts with an
        // uncovered panel and runs `OpenPanel` from its own first frame.
        self.panel_anim.reset();
    }

    /// Visual unit position in cells (fractional) for the frame.
    ///
    /// If [`App::update_visual_units`] has not been called yet,
    /// the simulation cell is returned — headless frames and tests see exactly `grid`.
    ///
    /// A presentation corpse ([`CorpseVisual`]) keeps its position after the
    /// simulation removed the unit, so the frame can finish its walk to the death
    /// point and draw it there.
    pub fn visual_position(&self, id: UnitId) -> Option<(f32, f32)> {
        if let Some(unit) = self.state_ref().unit(id) {
            return Some(
                self.visual_units
                    .get(&id)
                    .copied()
                    .unwrap_or_else(|| visual_target(unit)),
            );
        }

        self.corpse_visuals.get(&id)?;
        self.visual_units.get(&id).copied()
    }

    /// Presentation corpses of the frame ([`CorpseVisual`]) — the dead units whose
    /// sprite still walks to the pixel where the simulation killed them.
    ///
    /// Read-only frame state: the renderer draws them
    /// (`render::App::draw_presentation_corpses`) and the frame tests assert that an
    /// intercepted unit stops on the cell where the attack started. Not part of the
    /// snapshot/CRC.
    pub fn presentation_corpses(&self) -> &std::collections::BTreeMap<UnitId, CorpseVisual> {
        &self.corpse_visuals
    }

    /// Whether the local turn close is waiting for the closing team's movement
    /// (`max_core::universe::GameUniverse::turn_close_pending`).
    ///
    /// Read-only: while this is `true` the local clock keeps ticking
    /// (`local.rs::local_clock`, the `LocalPhase::Advancing` branch). The movement
    /// itself is paced by the simulation-wide budget
    /// (`max_core::MOVEMENT_CELLS_PER_SECOND`), so the frame keeps drawing every
    /// routed unit on the simulation position.
    pub fn turn_close_pending(&self) -> bool {
        self.universe.turn_close_pending()
    }

    /// Frame-side vision of the local player's team ([`vision::VisionView`]).
    ///
    /// The **live** scan coverage of the **visual** anchors of the frame (no
    /// explored memory — the original's fog also closes on `Access_OnCellHidden`);
    /// `VisionView::follow_visual() == false` means the values are a copy of the
    /// simulation (`dt = 0`, QA/headless, `GameManager_AllVisible`).
    pub fn vision(&self) -> &vision::VisionView {
        &self.vision
    }

    /// Whether a unit is drawn by the frame (`DrawMap_RenderUnits` /
    /// `DrawMap_RenderMiniMapUnitList`: `IsVisibleToTeam(GameManager_PlayerTeam)`).
    ///
    /// Delegates to [`vision::presented_visible`]: stealth stays gated by the
    /// simulation flag, and while the frame follows the visual anchors a foreign
    /// unit also has to be inside the **current** scan of an own unit at its visual
    /// cell — the radar of a moving unit reveals the enemy when the sprite arrives
    /// and hides it again when the scan leaves (`Access_UpdateMapStatus`,
    /// `access.cpp:762`; `Access_OnCellHidden`, `access.cpp:576`).
    pub fn presented_visible(&self, unit: &UnitInfo) -> bool {
        vision::presented_visible(self.state_ref(), &self.vision, unit)
    }

    /// Body angle for the frame: the direction of the current visual segment.
    ///
    /// A routed unit is drawn on the simulation position, so its angle is the
    /// simulation `UnitInfo::angle` (the hull may already have made its one-step
    /// boundary turn toward the next segment, `GroundPath::UpdateUnitAngle`). The
    /// queue is only the fallback of a position write the simulation did not walk
    /// (save/load, transport/state synchronization); then the sprite turns at the
    /// turn cell and does not run ahead of the simulation.
    ///
    /// The value is for drawing only: not part of the snapshot/CRC and does not
    /// change the simulation.
    ///
    /// A presentation corpse ([`CorpseVisual`]) keeps the angle of the segment its
    /// sprite still walks — its `UnitInfo` is no longer in the state.
    pub fn visual_angle(&self, id: UnitId) -> Option<u8> {
        let unit = match self.state_ref().unit(id) {
            Some(unit) => unit,
            None => &self.corpse_visuals.get(&id)?.unit,
        };

        // A projectile keeps the launch angle for the whole flight: C++
        // `AirPath::AirPath` (`airpath.cpp:52-59`) takes `m_angle = unit->angle` and
        // `AirPath::Execute` compares it with `Paths_UpdateAngle`, which returns
        // `false` while the angles match — the sprite never turns. That angle is the
        // 16-direction firing angle of `UnitsManager_GetFiringAngle`, not the
        // 8-direction route step, so the visual segment of a missile must not
        // override it (otherwise the projectile is drawn with a wrong frame).
        if unit.flags & unit_flags::MISSILE_UNIT != 0 {
            return Some(unit.angle);
        }

        Some(
            match self.visual_paths.get(&id).and_then(|queue| queue.front()) {
                Some(step) => step.angle,
                None => unit.angle,
            },
        )
    }

    /// Movement points shown in the corner panel's `Speed` row — synchronized with
    /// the **visual** movement.
    ///
    /// C++ decrements `UnitInfo::speed` in `Paths_CalculateStep` as the sprite walks
    /// a cell, so the number in `GameManager_UpdateInfoDisplay` falls together with
    /// the sprite. The port simulation paces the route itself (the movement budget,
    /// pixels per window) and the frame draws the sprite on the simulation pixel, so
    /// the panel reads the simulation value. The fallback frame route
    /// ([`VisualStep::speed`]) still adds the points of the cells the sprite has not
    /// walked yet. Frame-only, not part of the CRC.
    pub fn displayed_speed(&self, id: UnitId) -> Option<u16> {
        let unit = self.state_ref().unit(id)?;
        let pending: u32 = self
            .visual_paths
            .get(&id)
            .map(|queue| queue.iter().map(|step| u32::from(step.speed)).sum())
            .unwrap_or(0);
        let shown = u32::from(unit.speed) + pending;
        let max = u32::from(unit.speed).max(u32::from(
            unit.base_values
                .get_attribute(max_core::unit_values::ATTRIB_SPEED)
                .clamp(0, u16::MAX as i32) as u16,
        ));

        Some(shown.min(max) as u16)
    }

    /// Builder working cycle frame number for drawing (`0..3`).
    ///
    /// `0` — frame `+16` (`DrawSpriteFrame(image_index + 16)` in C++
    /// `StartBuilding`); then `+24`, `+32` — the `UnitsManager_ProcessOrderBuild` cycle
    /// (`+8`, and if `image_index + 8 >= 40` — `-16`). The value is advanced by
    /// [`App::update_unit_animations`] by real `dt`; `dt = 0` leaves
    /// `0`, so QA frames are deterministic.
    pub fn build_animation_step(&self, id: UnitId) -> u8 {
        self.frame_anims
            .get(&id)
            .map(|anim| anim.builder_step)
            .unwrap_or(0)
    }

    /// Unit frame clock for drawing ([`render::FrameAnimation`]).
    ///
    /// Contains the builder cycle, the `ProcessOrderSentry` tick
    /// (ANIMATED buildings) and the `SpinningTurretAdvanceAnimation` tick
    /// (`SPINNING_TURRET` radars). There are no factory/mine frames: C++ does not
    /// advance them by time — buildings have two state frames, a powered-on factory blinks
    /// with palette cycles. The value is advanced by [`App::update_unit_animations`]
    /// by real `dt`; `dt = 0` — all counters zero, i.e. the static
    /// C++ frame (the goldens do not drift).
    pub fn unit_animation(&self, id: UnitId) -> crate::render::FrameAnimation {
        self.frame_anims
            .get(&id)
            .map(|anim| crate::render::FrameAnimation {
                builder_step: anim.builder_step,
                sentry_step: anim.sentry_step,
                turret_step: anim.turret_step,
            })
            .unwrap_or_default()
    }

    /// Flight-bob offset of a unit for drawing, in map pixels.
    ///
    /// A port of `UnitInfo::ShakeAir` (`unitinfo.cpp:4636-4678`, see
    /// [`render::shake_air_offset`]): a hovering aircraft swings up to two pixels
    /// along the rotating direction. The shadow is shifted three times as far by
    /// the renderer (`shadow_offset -= 2 * offset` on top of
    /// `OffsetDrawZones(offset)`). `(0, 0)` for a grounded unit and for `dt = 0`
    /// frames — the goldens do not drift. Frame only, not part of the snapshot/CRC.
    pub fn hover_offset(&self, id: UnitId) -> (i32, i32) {
        self.hover_anims
            .get(&id)
            .map(|anim| crate::render::shake_air_offset(anim.step))
            .unwrap_or((0, 0))
    }

    /// Water-bob offset of a unit for drawing, in map pixels.
    ///
    /// A port of `UnitInfo::ShakeWater` (`unitinfo.cpp:4592-4634`, see
    /// [`render::shake_water_offset`]): a sea unit on water rocks one pixel along
    /// the rotating direction and returns 32 ticks later. The shadow is shifted
    /// twice as far by the renderer (`shadow_offset -= offset` on top of
    /// `OffsetDrawZones(offset)`). `(0, 0)` off the water, for a land unit and for
    /// `dt = 0` frames — the goldens do not drift. Frame only, not part of the
    /// snapshot/CRC.
    pub fn sea_bob_offset(&self, id: UnitId) -> (i32, i32) {
        self.water_bob_anims
            .get(&id)
            .map(|anim| crate::render::shake_water_offset(anim.step))
            .unwrap_or((0, 0))
    }

    /// Snapshot of the system palette with palette cycles (`None` — no changes).
    ///
    /// `Some` only after the [`App::color_cycles`] clock has stepped at least
    /// once (i.e. at `dt > 0`). Unit drawing takes this snapshot, otherwise —
    /// `Assets::system_palette`. The palette is frame-only: not part of the snapshot/CRC.
    pub fn animated_palette(&self) -> Option<&max_render::palette::Palette> {
        self.cycle_palette.as_ref()
    }

    /// The palette the terrain is drawn with: the `.WRL` palette with the cycle
    /// ranges rotated once the clock has stepped, else `None` (the static atlas
    /// palette — the golden path).
    ///
    /// The original blits 8-bit tiles and rotates system-palette slots 96–127;
    /// the RGBA port has to apply that snapshot explicitly. Water is exactly
    /// those slots, so without this the water surface stands still.
    pub fn terrain_palette(&self) -> Option<max_render::terrain::PaletteRgba> {
        if self.color_cycles.is_static() {
            return None;
        }

        self.assets().map(|assets| {
            max_render::palette::rotate_palette_rgba(assets.terrain.palette(), &self.color_cycles)
        })
    }

    /// Palette cycle clock (for tests/diagnostics).
    pub fn color_cycles(&self) -> &max_render::palette::ColorCycles {
        &self.color_cycles
    }

    /// Advances the palette cycles by real `dt` and updates the palette snapshot.
    ///
    /// A port of `World::UpdateColorAnimations` (`world.cpp:190`): each cycle
    /// rotates its slot range when `time_limit` ms have accumulated. `dt <= 0`
    /// (QA/headless) resets the clock — the palette is original again, golden frames
    /// are deterministic.
    fn update_color_cycles(&mut self, dt: f32) {
        // Clamp to 0.5 s: a real frame is ~16 ms, while a big jump (window pause)
        // must not rotate the palette by hundreds of steps.
        let dt = dt.clamp(0.0, 0.5);

        if !(dt > 0.0) {
            self.color_cycles.reset();
            self.cycle_palette = None;
            return;
        }

        if !self.color_cycles.advance(dt) {
            return;
        }

        let palette = self.assets.as_ref().map(|assets| {
            max_render::palette::rotate_palette(&assets.system_palette, &self.color_cycles)
        });

        self.cycle_palette = palette;
    }

    /// Visual unit scale (`1.0` — full size).
    /// `2^-scaler_adjust`: `1/16 … 1` as `UnitsManager_ProcessOrderAwaitScaling` runs.
    /// In the interactive mode the transition is smoothed by real `dt`
    /// ([`GROWTH_ANIM_SECONDS`]); `dt = 0` and units without `scaler_adjust` — `1.0`.
    pub fn unit_growth_scale(&self, id: UnitId) -> f32 {
        self.growth_anims.get(&id).map_or(1.0, |anim| {
            let progress = (anim.elapsed / GROWTH_ANIM_SECONDS).clamp(0.0, 1.0);
            anim.start + (1.0 - anim.start) * progress
        })
    }

    /// Camera scale for drawing a unit taking the "growth" into account.
    ///
    /// `UnitInfo::RenderSprite` does not change `Gfx_ZoomLevel`: it divides the frame
    /// size by `2^scaler_adjust`. In the port the same is expressed by a reduced
    /// sprite `zoom` (1:1 — `64`), the shadow/turret are scaled by the same code.
    pub fn unit_render_zoom(&self, id: UnitId, zoom: u32) -> u32 {
        let scale = self.unit_growth_scale(id);
        if scale >= 1.0 {
            return zoom.max(1);
        }
        ((zoom as f32) * scale).round().max(1.0) as u32
    }

    /// Visual frame animation clock: builder, `ANIMATED` buildings and "growth".
    ///
    /// Like [`App::update_visual_units`], this is **frame only**: `frame_anims`/
    /// `growth_anims` are not part of the snapshot/CRC and do not affect the simulation.
    /// `dt <= 0` (QA/headless) resets them: builder — pose `+16`, building —
    /// the static C++ frame, any "growing" construction — full size,
    /// so the golden frames are deterministic.
    /// Construction marker blink clock (`DrawMap_BuildMMarkDelayCounter`,
    /// `drawmap.cpp:47`): the `BLDMRK1..5` frame changes every three map
    /// redraws. The port counts by visual time: `dt = 0` (QA/headless) —
    /// frame 0, deterministically.
    fn update_build_marker(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);

        if !(dt > 0.0) {
            self.build_marker_step = 0;
            self.build_marker_elapsed = 0.0;
            return;
        }

        self.build_marker_elapsed += dt;

        while self.build_marker_elapsed >= BUILD_MARKER_FRAME_SECONDS {
            self.build_marker_elapsed -= BUILD_MARKER_FRAME_SECONDS;
            self.build_marker_step = (self.build_marker_step + 1) % BUILD_MARKER_FRAMES as u8;
        }
    }

    /// Selection indicator color (`GameManager_MarkerColor`,
    /// `game_manager.cpp:1189-1192`): `0xFF ^= 0xFF` every
    /// [`render::UNIT_SELECTOR_BLINK_SECONDS`] = 210 ms (`TIMER_FPS_TO_MS(24) * 5`).
    /// `dt = 0` (QA/headless) returns `0xFF` — the goldens are deterministic.
    fn update_marker_color(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);

        if !(dt > 0.0) {
            self.marker_color_index = 0xFF;
            self.marker_color_elapsed = 0.0;
            return;
        }

        self.marker_color_elapsed += dt;

        while self.marker_color_elapsed >= crate::render::UNIT_SELECTOR_BLINK_SECONDS {
            self.marker_color_elapsed -= crate::render::UNIT_SELECTOR_BLINK_SECONDS;
            self.marker_color_index ^= 0xFF;
        }
    }

    /// Visual frame clock: builder cycle, `ANIMATED` buildings and the
    /// `SPINNING_TURRET` radar.
    ///
    /// Frame only — nothing here enters the snapshot/CRC. `dt <= 0` (QA/headless)
    /// clears the clocks, so the goldens keep the static C++ frames.
    fn update_unit_animations(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);

        if !(dt > 0.0) {
            self.frame_anims.clear();
            self.hover_anims.clear();
            self.water_bob_anims.clear();
            self.growth_anims.clear();
            return;
        }

        let ids = self.state_ref().unit_ids_in_order();
        // C++ `settings["effects"]` (`settings.cpp:128`): with effects
        // disabled `UnitsManager_ProcessOrderBuild`/`ProcessOrderSentry`/
        // `SpinningTurretAdvanceAnimation` (`units_manager.cpp:2857/3030/3263`)
        // do not advance frames, so our frame clock does not run either — the
        // frame stays static.
        let effects = self.preferences.effects;
        let state = self.universe.snapshot();

        self.frame_anims.retain(|id, _| state.unit(*id).is_some());

        for id in &ids {
            let Some(unit) = state.unit(*id) else {
                continue;
            };

            let builder = crate::render::builder_animation_active(unit);
            let sentry = effects && crate::render::sentry_animation_active(unit);
            // `UnitInfo::SpinningTurretAdvanceAnimation` from
            // `UnitsManager_ProcessOrder` (`units_manager.cpp:3263-3266`):
            // the rotating radar of `AWAC`/`SCANNER`, every tick of any order
            // except `ORDER_DISABLE`, only with effects enabled.
            let turret = effects && crate::render::spinning_turret_animation_active(unit);

            if !(builder || sentry || turret) {
                self.frame_anims.remove(id);
                continue;
            }

            let anim = self.frame_anims.entry(*id).or_default();

            if builder {
                anim.builder_elapsed += dt;

                while anim.builder_elapsed >= BUILDER_ANIM_FRAME_SECONDS {
                    anim.builder_elapsed -= BUILDER_ANIM_FRAME_SECONDS;
                    anim.builder_step =
                        (anim.builder_step + 1) % crate::render::BUILDER_WORK_FRAME_STEPS;
                }
            } else {
                anim.builder_elapsed = 0.0;
                anim.builder_step = 0;
            }

            if sentry {
                anim.sentry_elapsed += dt;

                while anim.sentry_elapsed >= SENTRY_ANIM_FRAME_SECONDS {
                    anim.sentry_elapsed -= SENTRY_ANIM_FRAME_SECONDS;
                    anim.sentry_step = anim.sentry_step.wrapping_add(1);
                }
            } else {
                anim.sentry_elapsed = 0.0;
                anim.sentry_step = 0;
            }

            if turret {
                anim.turret_elapsed += dt;

                while anim.turret_elapsed >= SPINNING_TURRET_ANIM_FRAME_SECONDS {
                    anim.turret_elapsed -= SPINNING_TURRET_ANIM_FRAME_SECONDS;
                    anim.turret_step = anim.turret_step.wrapping_add(1);
                }
            } else {
                anim.turret_elapsed = 0.0;
                anim.turret_step = 0;
            }
        }

        // Flight bob of hovering air units — `UnitInfo::ShakeAir`. C++
        // calls it from `UnitInfo::Animate` once per order tick and only with
        // `settings["effects"]` enabled (`unitinfo.cpp:5056-5062`), so the clock
        // follows [`ORDER_TICK_SECONDS`] of real frame time.
        if effects {
            self.hover_anims
                .retain(|id, _| state.unit(*id).is_some_and(is_hovering_unit));

            for id in &ids {
                let Some(unit) = state.unit(*id) else {
                    continue;
                };

                if !is_hovering_unit(unit) {
                    continue;
                }

                let anim = self.hover_anims.entry(*id).or_default();

                anim.elapsed += dt;

                while anim.elapsed >= ORDER_TICK_SECONDS {
                    anim.elapsed -= ORDER_TICK_SECONDS;
                    anim.step = (anim.step + 1) & 0x3F;
                }
            }
        } else {
            self.hover_anims.clear();
        }

        // Water bob of sea units — `UnitInfo::ShakeWater`. C++ calls it from
        // `UnitInfo::Animate` for `MOBILE_SEA_UNIT`/`SEAMINE` standing on water,
        // once per order tick and only with `settings["effects"]` enabled
        // (`unitinfo.cpp:5056-5067`). The clock counts real frame time at the same
        // [`ORDER_TICK_SECONDS`] pace.
        if effects {
            self.water_bob_anims.retain(|id, _| {
                state.unit(*id).is_some_and(|unit| {
                    is_water_bobbing_unit(unit)
                        && state.modified_surface_type(unit.grid, false)
                            == max_core::access::SURFACE_TYPE_WATER
                })
            });

            for id in &ids {
                let Some(unit) = state.unit(*id) else {
                    continue;
                };

                if !is_water_bobbing_unit(unit)
                    || state.modified_surface_type(unit.grid, false)
                        != max_core::access::SURFACE_TYPE_WATER
                {
                    continue;
                }

                let anim = self.water_bob_anims.entry(*id).or_default();

                anim.elapsed += dt;

                while anim.elapsed >= ORDER_TICK_SECONDS {
                    anim.elapsed -= ORDER_TICK_SECONDS;
                    anim.step = anim.step.wrapping_add(1);
                }
            }
        } else {
            self.water_bob_anims.clear();
        }

        // "Growth": start from the simulation `scaler_adjust` (C++ 2^-n).
        // A field borrow of the facade keeps `growth_anims` disjoint.
        let universe = &self.universe;
        for id in &ids {
            let Some(unit) = universe.snapshot().unit(*id) else {
                continue;
            };

            if unit.scaler_adjust == 0 {
                continue;
            }

            self.growth_anims.entry(*id).or_insert(GrowthAnim {
                start: crate::render::scaler_scale(unit.scaler_adjust),
                elapsed: 0.0,
            });
        }

        for anim in self.growth_anims.values_mut() {
            anim.elapsed = (anim.elapsed + dt).min(GROWTH_ANIM_SECONDS);
        }

        // Ready animations live until the unit is removed: otherwise a unit with a not yet
        // reset `scaler_adjust` (in QA the simulation does not tick between frames)
        // would start "growing" anew on every frame.
        self.growth_anims
            .retain(|id, _| universe.snapshot().unit(*id).is_some());
    }

    /// Pulls the visual positions toward the simulation ones.
    ///
    /// The simulation itself walks every routed unit a cell at the original visual
    /// speed ([`max_core::MOVEMENT_CELLS_PER_SECOND`], the per-tick movement budget
    /// in `max_core::game`), so the frame draws such a unit **on the simulation
    /// position**: a shot, an intercept or a death happens on the cell the player
    /// sees. The old interpolation below is the fallback for a position change the
    /// simulation did **not** walk — a save/load or a transport/state
    /// synchronization — where the route is unknown
    /// ([`VISUAL_TELEPORT_CELLS`]).
    ///
    /// `dt <= 0` — snapshot without interpolation: headless/QA frames remain
    /// deterministic and match the references. The same rule applies to the
    /// visual animation clock: the builder shows the working pose `+16`, and
    /// a "growing" unit — full size.
    ///
    /// **The routes.** A unit with a pending route ([`UnitInfo::route_pending`])
    /// is drawn at its simulation cell/pixel every frame, of every team and in
    /// every phase — not only while a team turn closes. A position change without
    /// such a route — save/load, transport/state synchronization — is a snap
    /// (`VISUAL_TELEPORT_CELLS`), because its route is unknown.
    ///
    /// **Death.** A unit killed while walking is already on the simulation pixel
    /// (its sprite followed the state), so the blast is drawn there too. The
    /// presentation record [`CorpseVisual`] and [`Self::effect_offsets`] remain only
    /// for the fallback: a save/load/transport position write that leaves the
    /// sprite mid-route.
    ///
    /// P4: the map is updated in place (`retain` + `insert`), not rebuilt
    /// every frame. This removes the `HashMap` allocation of `ids.len()`
    /// cells per 60 Hz frame; the values/traversal order are not used
    /// by the simulation or the CRC (visual positions are frame-only).
    pub fn update_visual_units(&mut self, dt: f32) {
        tracy_zone!("update_visual_units");

        // The site ghost belongs to a live `SELECT_SITE` builder: C++ keeps it as
        // `GameManager_TempTape` with the builder as its parent and removes it in
        // `UnitsManager_DestroyUnit` (`units_manager.cpp:2289-2293`) when that
        // parent dies. The port draws the ghost as UI state (no world unit), so the
        // frame drops the mode when the builder is gone or its order changed.
        self.prune_build_site();

        // The portrait goes by the same frames as the map: `dt = 0` (QA) does not move it.
        self.update_portrait(dt);
        // The builder frame-by-frame animation and "growth" — also by real dt.
        self.update_unit_animations(dt);
        // Construction marker blinking (`DrawMap_RenderBuildMarker`).
        self.update_build_marker(dt);
        // Selection indicator blinking (`GameManager_MarkerColor`).
        self.update_marker_color(dt);
        // Palette cycles (building beacons, drill indicator) — frame only too.
        self.update_color_cycles(dt);
        // `SLFDOPN1..6` frames of the self-destruct dialog (`TIMER_FPS_TO_MS(48)`).
        self.advance_self_destruct(dt);

        // The team whose turn is closing (`max_core::ClosingTurn`): its units are
        // drawn on the simulation position, like every routed unit (see the branch
        // in the loop below). The team is remembered for one more frame: the tick
        // that enters the closing unit's last cell (an intercept's halt) also ends
        // the closing state, and that cell must be drawn on the simulation position
        // too.
        let active_closing = self.universe.closing_turn_team();
        let closing_team = active_closing.or(self.closing_visual_team.take());
        self.closing_visual_team = active_closing;

        let ids = self.state_ref().unit_ids_in_order();
        let dt = dt.clamp(0.0, 0.1);
        // `fast_movement` ("Double Unit Steps"): C++ doubles the
        // movement speed (`UnitInfo::Move`: `velocity += FastMovement ? 2 : 1`,
        // `unitinfo.cpp:1742`; `Paths_CalculateStep`: `max_velocity` 16 instead of
        // 8, `paths.cpp:297`). The simulation doubles the per-tick movement budget
        // (`max_core::game`), and the fallback frame route scales its budget to the
        // same pace.
        let speed_scale = if self.preferences.fast_movement {
            2.0
        } else {
            1.0
        };

        // Separate field borrows: `retain` reads the state.
        let state = self.universe.snapshot();
        let visual = &mut self.visual_units;
        let goals = &mut self.visual_goals;
        let paths = &mut self.visual_paths;
        let speeds = &mut self.visual_speeds;
        // Visual anchors of this frame (the cell the sprite stands in) — the input
        // of the frame-side vision (`App::vision`).
        let mut anchors: std::collections::BTreeMap<UnitId, (i16, i16)> =
            std::collections::BTreeMap::new();

        // A presentation corpse ([`CorpseVisual`]) outlives the unit in the state:
        // the frame keeps its sprite until the walk to the death pixel is over
        // (see the ghost pass below). A record whose route is exhausted lives one
        // more call, so the arrival frame is drawn with the corpse exactly on the
        // death pixel; the next frame drops the record and with it the sprite.
        {
            let corpses = &self.corpse_visuals;

            visual.retain(|id, _| state.unit(*id).is_some() || corpses.contains_key(id));
            goals.retain(|id, _| state.unit(*id).is_some() || corpses.contains_key(id));
            paths.retain(|id, _| state.unit(*id).is_some() || corpses.contains_key(id));
            speeds.retain(|id, _| state.unit(*id).is_some() || corpses.contains_key(id));
            self.corpse_visuals
                .retain(|id, _| paths.get(id).is_some_and(|queue| !queue.is_empty()));
        }

        // `dt = 0` (headless/QA): the snapshot — the frame reads exactly the simulation
        // cell. The route queue is reset, so the goldens do not drift.
        if dt <= 0.0 {
            for id in ids {
                let Some(unit) = state.unit(id) else {
                    continue;
                };
                let target = visual_target(unit);
                visual.insert(id, target);
                goals.insert(id, target);
                paths.remove(&id);
                speeds.insert(id, unit.speed);
            }
            // A pure snapshot has no presentation corpses (and no walk to finish).
            self.corpse_visuals.clear();
            // No frame time: the vision is the simulation one (the radar, the fog
            // and the golden frames read exactly the scan of the tick).
            self.vision.reset_from_sim(state);
            return;
        }

        let budget = VISUAL_CELLS_PER_SECOND * speed_scale * dt;

        for &id in &ids {
            let Some(unit) = state.unit(id) else {
                continue;
            };
            let target = visual_target(unit);
            let current = visual.entry(id).or_insert(target);
            let goal = goals.entry(id).or_insert(target);
            let queue = paths.entry(id).or_default();
            let last_speed = speeds.entry(id).or_insert(unit.speed);

            // A routed unit is drawn on the simulation pixel itself: the
            // simulation walks the route by the movement budget
            // (`max_core::MOVEMENT_CELLS_PER_SECOND`, 4-5 pixels per pass), so
            // there is nothing to interpolate. No frame-side route report, no snap,
            // no corpse walk: a shot, an intercept or a death of such a unit happens
            // on the pixel the player sees. The closing team keeps the same rule for
            // its last pixel.
            //
            // The tick that **ends** the route (arrival, intercept halt) clears the
            // path, so the unit is no longer `route_pending`: the last walked pixel
            // must be drawn at the simulation position too, not interpolated as a
            // save/load teleport. A small goal change is always a walked step.
            //
            // Projectiles keep the frame route: their pixel flight is much faster
            // than the budget, and they carry no route sprite (see
            // [`draws_on_simulation_position`]).
            let walked_step = {
                let dx = target.0 - goal.0;
                let dy = target.1 - goal.1;

                dx.abs().max(dy.abs()) <= 1.0 + 1e-3 && unit.flags & unit_flags::MISSILE_UNIT == 0
            };

            if closing_team == Some(unit.team) || draws_on_simulation_position(unit) || walked_step
            {
                *current = target;
                *goal = target;
                queue.clear();
                *last_speed = unit.speed;
                // The frame's vision anchor: the cell the sprite's **pixel** stands
                // in (`grid_x = x >> 6`); the visual position is pixel / 64, so the
                // floor is that cell even mid-transition.
                anchors.insert(id, (target.0.floor() as i16, target.1.floor() as i16));
                continue;
            }

            // The **fallback** route: a position write the simulation did not walk
            // (save/load, transport/state synchronization, a projectile's pixel
            // flight). We append the actual route cells so that the frame walks them,
            // not cutting the path in a straight line; a big jump — a teleport/sync.
            if *goal != target {
                let dx = target.0 - goal.0;
                let dy = target.1 - goal.1;
                let distance = dx.abs().max(dy.abs());
                // Movement points the simulation spent on these cells since the
                // previous frame (`Paths_CalculateStep` decrements `speed`), split
                // evenly between the visual steps: the panel's `Speed` value drops
                // when the sprite enters the cell, exactly like the C++ pixel walk.
                let spent = last_speed.saturating_sub(unit.speed);

                if distance > VISUAL_TELEPORT_CELLS as f32 {
                    // A jump this large is not a route: it is a save/load or a
                    // transport/state synchronization. The route is unknown, so the
                    // sprite is set to the target without animation.
                    queue.clear();
                    *current = target;
                } else {
                    // Whole-cell route steps are split so the sprite walks the cells;
                    // an aircraft's sub-cell pixel step is one waypoint.
                    let divisor = distance.ceil().max(1.0) as u16;
                    let per_step = spent / divisor;
                    let remainder = spent % divisor;
                    let mut previous = *goal;

                    for step in 1..=divisor {
                        let fraction = f32::from(step) / f32::from(divisor);
                        let x = goal.0 + dx * fraction;
                        let y = goal.1 + dy * fraction;
                        let step_dx = x - previous.0;
                        let step_dy = y - previous.1;
                        // The segment direction — from the actual displacement,
                        // not from the current `unit.angle`: by the frame moment
                        // the simulation may have already turned toward the next step
                        // (`GroundPath::UpdateUnitAngle`) or gone further.
                        // `f32::signum` returns 1.0 for +0.0, so the sign is taken
                        // by comparison: an axial segment must not turn diagonal.
                        let sign_x = if step_dx > 0.0 {
                            1
                        } else if step_dx < 0.0 {
                            -1
                        } else {
                            0
                        };
                        let sign_y = if step_dy > 0.0 {
                            1
                        } else if step_dy < 0.0 {
                            -1
                        } else {
                            0
                        };

                        // The air route is a single straight segment: the oracle
                        // turns the aircraft to `m_angle` once
                        // (`UnitsManager_GetTargetAngle` of the segment,
                        // `airpath.cpp:56-58`) and keeps that angle for the whole
                        // flight (`Paths_UpdateAngle` then always matches).
                        // `paths_get_angle` of the frame displacement is the
                        // 8-direction **sign** angle: for a segment with a slope
                        // between 1:2 and 1:4 it says "diagonal" while the oracle
                        // says "axial", so the plane looked 45° sideways, and the
                        // halved last pixel step could flip the sign — the angle
                        // jumped on a straight line. The air waypoint therefore
                        // takes the angle of the segment it belongs to, not the
                        // sign of the sub-cell step. On the arrival tick the path
                        // is already cleared by `Paths_FinishMove`; the previous
                        // waypoint of the same segment (or the final `unit.angle`,
                        // which the oracle never turned away from the segment) is
                        // then the right value.
                        let air_angle = if unit.is_air()
                            && unit.flags & unit_flags::MISSILE_UNIT == 0
                        {
                            match unit.path.as_ref() {
                                Some(max_core::unit::UnitPath::Air(path)) => {
                                    Some(path.angle.max(0) as u8)
                                }
                                // A taxiing aircraft on a ground route moves cell
                                // by cell like a ground unit — the sign-based
                                // step angle applies.
                                Some(_) => None,
                                None => queue.back().map(|step| step.angle).or(Some(unit.angle)),
                            }
                        } else {
                            None
                        };

                        let angle = if let Some(air_angle) = air_angle {
                            air_angle
                        } else if sign_x == 0 && sign_y == 0 {
                            unit.angle
                        } else {
                            max_core::unit_order::paths_get_angle(sign_x, sign_y) as u8
                        };

                        queue.push_back(VisualStep {
                            x,
                            y,
                            angle,
                            speed: per_step + if step == divisor { remainder } else { 0 },
                        });
                        previous = (x, y);
                    }
                }

                *goal = target;
            }

            // Speed may also change without a cell move (a blocked step, the turn
            // refill) — keep the reference in sync so the next delta is correct.
            *last_speed = unit.speed;

            // A dead unit stops on the pixel where the simulation killed it — the
            // halt cell of the intercept, i.e. the point where the anti-aircraft
            // opened fire — and **not** in mid-air behind that cell.
            //
            // Oracle: the sprite is drawn at `UnitInfo::x/y`, and an emergency stop
            // (`UnitInfo::StopMovement`, `unitinfo.cpp:3222` → `BlockedOnPathRequest`,
            // `:3628`) only clears the path — it never rewrites `x/y`.
            //
            // A unit killed while it walks a route needs none of this: the simulation
            // paces the route and the frame draws the sprite on the simulation pixel,
            // so the queue is empty on the death frame. The record is the fallback for
            // a sprite still walking an un-walked position write (save/load,
            // transport/state synchronization): the corpse keeps that route to the
            // death pixel and stays drawable after
            // `unit_order::progress_explosion` removes the unit in the middle of its
            // blast.
            //
            // Projectiles (`MISSILE_UNIT`) and effects (`EXPLODING`) are excluded:
            // both have `hits == 0` for their whole life by `SC_ATTRI`, not because
            // they were just killed. A "corpse" of a flying rocket walked its visual
            // cell queue as a second sprite (the live one already follows the pixel
            // line) and kept gliding cell-by-cell after the impact — the missile
            // animation regression. The oracle destroys them instantly at
            // `Paths_FinishMove`/`ProgressExplosion` without any walk.
            let dead = unit.hits == 0
                && unit.flags & (unit_flags::MISSILE_UNIT | unit_flags::EXPLODING) == 0;

            if dead && !queue.is_empty() {
                // The corpse of a unit the simulation has just killed (or killed
                // earlier: it stays dead and stops getting cells).
                self.corpse_visuals.insert(
                    id,
                    CorpseVisual {
                        unit: unit.clone(),
                        death: target,
                    },
                );
            }

            // We pass no more than `budget` cells per frame; the remaining budget
            // is carried over to the next route points — the speed is constant.
            advance_visual_route(current, queue, budget);

            // The anchor of the frame's vision: the cell the sprite's pixel stands in
            // (`grid_x = x >> 6`, as in `Access_UpdateMapStatus`).
            anchors.insert(id, (current.0.floor() as i16, current.1.floor() as i16));
        }

        // Presentation corpses whose unit the simulation already removed: the walk
        // to the death pixel continues here. This is the fallback of an un-walked
        // position write (save/load, transport/state synchronization): the sprite
        // still walks a frame route and would vanish in mid-air when the hull is
        // deleted in the middle of its blast. A killed routed unit needs no record —
        // its sprite already stands on the simulation death pixel.
        let ghost_ids: Vec<UnitId> = self
            .corpse_visuals
            .keys()
            .copied()
            .filter(|id| state.unit(*id).is_none())
            .collect();

        for id in ghost_ids {
            let Some(death) = self.corpse_visuals.get(&id).map(|corpse| corpse.death) else {
                continue;
            };
            let current = visual.entry(id).or_insert(death);
            let queue = paths.entry(id).or_default();

            advance_visual_route(current, queue, budget);
        }

        // Frame-side anchor of the explosion effects — the port of the
        // `OffsetDrawZones(unit->x - explosion->x, unit->y - explosion->y)` call of
        // `UnitsManager_StartExplosion` (`units_manager.cpp:3991-3994`): the blast is
        // drawn at the **dying unit's pixel**, i.e. at the sprite the original draws.
        //
        // The oracle's `unit->x/y` and its sprite are the same point; the port draws
        // a routed unit on the simulation pixel too, so the offset is zero. Only the
        // fallback route of an un-walked position write may lag; then the frame keeps
        // the blast on the sprite: the stored offset is
        // `frame pixel - simulation pixel` of the dead unit, so the blast lands on the
        // cell the player sees.
        //
        // While the effect still references its parent the offset follows the corpse.
        // `unit_order::progress_explosion` releases the parent in the middle of the
        // animation; the frame remembers the link (`effect_parents`) so the blast keeps
        // riding the corpse for the rest of its walk and ends on the death pixel.
        self.effect_offsets
            .retain(|id, _| state.unit(*id).is_some());
        self.effect_parents
            .retain(|id, _| state.unit(*id).is_some());
        for id in &ids {
            let Some(unit) = state.unit(*id) else {
                continue;
            };

            if unit.flags & unit_flags::EXPLODING == 0 {
                continue;
            }

            let parent_id = unit
                .parent_unit
                .or_else(|| self.effect_parents.get(id).copied());
            let Some(parent_id) = parent_id else {
                continue;
            };
            self.effect_parents.insert(*id, parent_id);
            // A presentation corpse keeps its owner known after the simulation
            // removed it, so the blast stays on the walking corpse all the way to
            // the death pixel.
            let parent = state.unit(parent_id).or_else(|| {
                self.corpse_visuals
                    .get(&parent_id)
                    .map(|corpse| &corpse.unit)
            });
            let Some(parent) = parent else {
                continue;
            };
            let Some(&(visual_x, visual_y)) = visual.get(&parent_id) else {
                continue;
            };

            let (frame_x, frame_y) = frame_pixel_anchor(parent, (visual_x, visual_y));
            self.effect_offsets.insert(
                *id,
                (
                    (frame_x - f32::from(parent.x)).round() as i32,
                    (frame_y - f32::from(parent.y)).round() as i32,
                ),
            );
        }

        // Rebuild the player's scan from the visual anchors: the radar and the
        // minimap fog move together with the sprite, not with the simulation cell
        // (`Access_UpdateMapStatus` is called on the cell crossing in
        // `UnitInfo::Move`, `unitinfo.cpp:1787-1816`).
        self.vision.rebuild(state, &anchors);
    }

    /// Drawn pixel offset of an explosion effect (`UnitsManager_StartExplosion`,
    /// `units_manager.cpp:3991-3994`): `frame pixel - simulation pixel` of the dead
    /// unit whose blast this is. `None` when the effect is unknown to the frame (or
    /// is not an explosion).
    ///
    /// The renderer adds it to the effect's pixel anchor, so the blast is drawn on
    /// the corpse (`App::update_visual_units`). Read-only frame state — for the
    /// renderer and the frame tests.
    pub fn explosion_draw_offset(&self, id: UnitId) -> Option<(i32, i32)> {
        self.effect_offsets.get(&id).copied()
    }

    /// Canonical state digest.
    pub fn digest(&self) -> AppDigest {
        AppDigest::capture(self.state_ref(), self.ticks)
    }

    /// Canonical state bytes ([`GameState::snapshot_bytes`]).
    ///
    /// The same snapshot whose CRC is part of [`AppDigest::state_digest`];
    /// convenient to save to a file and compare two runs byte by byte.
    pub fn snapshot(&self) -> Vec<u8> {
        self.state_ref().snapshot_bytes()
    }

    /// Centers the camera on the first significant unit of the local player.
    ///
    /// This is `GameManager_GetFirstRelevantUnit` (`game_manager.cpp:3140`), not
    /// "the first unit in the list": C++ looks for a **mine** (`Access_GetFirstMiningStation`),
    /// then the first active ground/sea, air and, finally,
    /// stationary unit. Earlier the camera stood on the first unit of the canonical
    /// traversal — which is `GROUND_COVER` (`SMLSLAB`/`LRGSLAB`), one cell
    /// down-left of the base. Because of the shift, clicks computed from the base hit
    /// the neighboring cell with the stationary mine: it was selected, the move
    /// order answered «Unit cannot move (air/stationary)», and the unit did not move.
    pub fn focus_player(&mut self) {
        self.focus_team(self.state_ref().player_team());
    }

    /// The same camera anchor for `team` — the hot-seat first-turn view of a human
    /// whose `camera_position` is not known yet (`GameManager_UpdatePanelButtons`
    /// restores the site-select camera, `game_manager.cpp:3750`; its place in the
    /// port is the team's base).
    pub fn focus_team(&mut self, team: TeamId) {
        let mut grid = None;

        // 1. `Access_GetFirstMiningStation`: a team mine in `StationaryUnits`.
        for id in self
            .state_ref()
            .unit_list(max_core::unit::UnitListKind::Stationary)
        {
            if let Some(unit) = self.state_ref().unit(*id) {
                if unit.team == team && unit.unit_type == UnitType::MiningStation {
                    grid = Some(unit.grid);
                    break;
                }
            }
        }

        // 2. `Access_GetFirstActiveUnit` over three lists in C++ order.
        if grid.is_none() {
            for kind in [
                max_core::unit::UnitListKind::MobileLandSea,
                max_core::unit::UnitListKind::MobileAir,
                max_core::unit::UnitListKind::Stationary,
            ] {
                for id in self.state_ref().unit_list(kind) {
                    if let Some(unit) = self.state_ref().unit(*id) {
                        if unit.team == team && unit.orders != max_core::enums::UnitOrder::Idle {
                            grid = Some(unit.grid);
                            break;
                        }
                    }
                }

                if grid.is_some() {
                    break;
                }
            }
        }

        if let Some(grid) = grid {
            self.viewport.center_on_grid(grid.x, grid.y);
        }
    }
}

// Local (single-player) surface: constructors and loading on `LocalDispatcher`.
impl App<LocalDispatcher> {
    /// Empty application (no assets; the state — an empty `GameState::new` match).
    pub fn new(config: AppConfig) -> Self {
        Self::with_universe(config, GameUniverse::default)
    }

    /// Loads the save from [`AppConfig::save`].
    ///
    /// # Errors
    ///
    /// The save is not set or cannot be read/parsed as V70.
    pub fn load_game(&mut self) -> Result<()> {
        let save = self
            .config
            .save
            .clone()
            .context("в AppConfig не задан путь к сейву (--demo <save>)")?;

        self.load_save(save)
    }

    /// Loads a V70 save by path.
    ///
    /// Then the state is normalized ([`GameState::from_save`]) and ready for
    /// [`App::tick`]; the tick/command counters are reset.
    pub fn load_save(&mut self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        let bytes = std::fs::read(path)
            .with_context(|| format!("не удалось прочитать сейв {}", path.display()))?;

        self.load_save_bytes(&bytes)
            .with_context(|| format!("не удалось разобрать сейв {}", path.display()))
    }

    /// Loads a V70 save from bytes (tests and embedded fixtures).
    ///
    /// Stage C3: the load is an install path and replaces the world through
    /// [`App::adopt_universe`] — the same adoption the generator uses, so the
    /// application state around a loaded match is reset exactly like around a
    /// generated one.
    ///
    /// The planet assets are installed from the save header
    /// (`install_save_planet`, `saveload.cpp:796`): the map bytes are the
    /// save's (surface/cargo), the terrain/minimap/music are the header's
    /// `world`. A headless application without assets only records the planet
    /// for a later [`App::init_assets`].
    pub fn load_save_bytes(&mut self, bytes: &[u8]) -> Result<()> {
        let save = SaveFile::parse(bytes).map_err(|error| anyhow::anyhow!("{error}"))?;

        // `SaveLoad_LoadFormatV70` (`saveload.cpp:796`): the loader installs the
        // planet of the header (`ResourceManager_InitInGameAssets(world_index)`)
        // before the map is used. The state below (surface/cargo maps included)
        // comes from the save; the terrain/minimap/music follow the header's `world`.
        self.install_save_planet(save.header.world)?;

        // Stage A: the facade owns the state, so a load replaces the universe
        // (`GameUniverse::from_save` counts the load as a state version).
        self.adopt_universe(max_core::universe::GameUniverse::from_save(&save));

        Ok(())
    }

    /// Creates a local match from [`NewGameConfig`] on the planet map from the assets.
    ///
    /// If the assets are not loaded yet or were loaded for another planet, they
    /// are re-read from [`AppConfig`] with `planet = config.planet`: the map
    /// (`.WRL`) is part of the game data, not of the match state.
    pub fn new_game(&mut self, config: &NewGameConfig) -> Result<NewGameReport> {
        let surface = self.ensure_surface(config.planet)?;
        Ok(self.new_game_on_surface(config, &surface))
    }

    /// Creates a local match on a ready surface map.
    ///
    /// The world itself is built by the shared generator ([`build_world_into`],
    /// stage C A3) through the narrow install API ([`App::install_world`]): only
    /// the dispatcher differs between the local and the network constructor.
    pub fn new_game_on_surface(
        &mut self,
        config: &NewGameConfig,
        surface: &SurfaceMap,
    ) -> NewGameReport {
        // `GameManager_InitGame`: the live `enemy_halt` setting. Generation has no
        // armed unit in range (`Access_UpdateMapStatus` reads the flag per unit
        // step), so applying it at adoption is the same world (`adopt_universe`
        // applies it for every install path).
        self.install_world(config, surface, LocalDispatcher)
    }

    /// Headless demo: load a save, run `turns` ticks, return the digest.
    ///
    /// This is exactly the `--demo` scenario, so the test and the CLI check the same code.
    pub fn run_demo(&mut self, save: impl AsRef<Path>, turns: u32) -> Result<AppDigest> {
        self.load_save(save)?;

        for _ in 0..turns {
            self.tick();
        }

        Ok(self.digest())
    }
}

/// Whether `team` is a **human** slot of the match: the local player or another
/// `NewGameConfig::human_teams` entry (a hot-seat or a remote player).
///
/// The game data types every human slot as `TEAM_TYPE_PLAYER` before
/// `Ai_SetupStrategy` runs (`ResourceManager_InitTeamInfo`), so the AI landing rule
/// must never move a human's chosen point (`analysis/glow-clan-landing.md` §3).
fn is_human_team(config: &NewGameConfig, team: TeamId) -> bool {
    team == config.player_team || config.human_teams.contains(&team)
}

/// The common world generator of the local and the network constructors (stage C A3).
///
/// The body is the former `App::new_game_on_surface` without the application state:
/// only the dispatcher differs between `App<LocalDispatcher>` and
/// `App<NetworkDispatcher>`, so the canonical world bytes are identical
/// (`game-universe-stage-c.md` §4.1). SDL/UI Stage C3: the only caller is the
/// narrow install API [`App::install_world`], which builds the facade for the match
/// dispatcher and adopts it; the generator writes the world **in place**, so the
/// 75 KB state is not moved while it is being built (`start_local_game` →
/// `new_game` → `new_game_on_surface` is a deep debug-build stack). The resulting
/// state is exactly [`GameUniverse::with_setup_and_dispatcher`] + the deployment
/// tail, so the bytes are identical.
///
/// A port of `GameManager_InitGame` to the extent of P2 + M3.2: `setup::generate_map`
/// (resources + alien debris), then `GameState::with_setup`, deployment of
/// alien debris (`UnitsManager_DeployUnit` with `team = PLAYER_TEAM_ALIEN`),
/// landing of the starting armies
/// ([`max_core::deploy::deploy_starting_units`] —
/// `GameManager_ProcessTeamMissionSupplyUnits`) and continuation of the RNG stream
/// (as in C++, where `Randomizer_SetSeed` stands at the start of the match generation).
///
/// # Starting armies
///
/// Each playing team gets a mine, a generator, two slabs and the `SC_L0001`
/// loadout (`CONSTRCT` 40, `ENGINEER` 20, `SURVEYOR` 0), gold —
/// [`NewGameConfig::start_gold`]. Without this the victory/defeat conditions
/// (`SC_L0002`) consider the team eliminated already on the first turn.
///
/// # Alien debris
///
/// The [`NewGameReport::aliens`] order is the `setup::generate_map` order
/// (slab → building → bridges → units), in which C++
/// `GameManager_SpawnAlienDerelicts` calls `UnitsManager_DeployUnit`.
/// The units are created in `GameState` on behalf of `TeamId::ALIEN`; heat maps
/// and team statistics/victory conditions do not see them (as in C++:
/// `PLAYER_TEAM_ALIEN` has `team_type == TEAM_TYPE_NONE` and `heat_map == null`).
pub(crate) fn build_world_into<D: Dispatcher>(
    config: &NewGameConfig,
    surface: &SurfaceMap,
    out: &mut GameUniverse<D>,
) -> NewGameReport {
    let settings = GenerationSettings::from_menu_levels(
        config.raw,
        config.fuel,
        config.gold,
        config.derelicts,
    );
    let alien_costs = AlienUnitCosts {
        alien_tank: base_unit_values(UnitType::AlienTank).get_attribute(ATTRIB_TURNS),
        juggernaut: base_unit_values(UnitType::Juggernaut).get_attribute(ATTRIB_TURNS),
        alien_assault_gun: base_unit_values(UnitType::AlienAssaultGun).get_attribute(ATTRIB_TURNS),
        alien_plane: base_unit_values(UnitType::AlienPlane).get_attribute(ATTRIB_TURNS),
    };
    let mut setup = GameSetup {
        planet: config.planet,
        settings,
        teams: config.teams.clone(),
        alien_costs,
    };
    let mut rng = Randomizer::new(config.seed);

    // The start phases (`CargoMenu` + site select) have already run: the humans
    // chose their points themselves and **first** (`GameManager_InitGame`,
    // `game_manager.cpp:3056-3124`). The computers do not get a pre-chosen point:
    // the oracle has exactly one rule for them — `Ai_SetupStrategy` →
    // `SelectStrategy` → `Continent::SelectLandingSite`
    // (`continent.cpp:135-144`), which writes `TeamMissionSupplies[team].starting_position`
    // and is the point the landing then uses. The former
    // `Ai_SelectStartingPosition` pre-choice (`ai.cpp:105`) was the *fallback* of the
    // point-confirmation branch, not the standard computer landing, and it hid the
    // humans from the primary rule (`analysis/glow-clan-landing.md` §3.2).
    let mut deployments = config.deployments.clone();
    // The interactive path: the start phases produced the deployments, so the
    // oracle's two-stage landing (humans first, computers after) applies. The legacy
    // path (no start phases: lobby/network and unit-level callers) keeps its former
    // order of the loadout rolls ([`max_core::deploy::deploy_starting_units`]).
    let interactive = !deployments.is_empty();

    let output = generate_map(&mut setup, surface, &mut rng);
    // Resource map snapshot **right after generation**
    // (`GameManager_PopulateMapWithResources`, `game_manager.cpp:4730`):
    // `NewGameReport::resources_crc` is checked against the P2 generation vector and must
    // not contain the team survey accumulated by the landed
    // scouts (`Survey_SurveyArea` → `CargoMap |= hash_team_id`).
    let generated_resources_crc = crc::crc16(&output.map.resources.to_le_bytes());

    // `GameManager_PopulateMapWithResources` (`game_manager.cpp:4730`) before
    // landing moves `TeamMissionSupplies[team].starting_position` of
    // **each** playing team: `FindValidStartingPosition`, then
    // `Optimize` of materials/fuel. Therefore `ProcessTeamMissionSupplyUnits`
    // (and `GetStartPositionMiningStation`) sees the final point — for
    // the AI and for a human who chose the point in the site select phase.
    //
    // Previously only the points added here for the AI were synchronized;
    // the interactive path (`start_positions` from the landing phase) went into
    // `deploy_starting_units_with` with its own original value. While the point
    // is valid (checked by `LandingScreen`), the result matches, but with
    // any future change of `Optimize` the layout would diverge from C++.
    for deployment in deployments.iter_mut() {
        if let Some(start) = setup
            .teams
            .iter()
            .find(|start| start.team == deployment.team)
        {
            deployment.position = start.position;
        }
    }

    // Teams from setup (positions could have been moved by `FindValidStartingPosition`).
    let mut team_kinds = [TeamKind::None; PLAYER_TEAM_COUNT];
    for start in &setup.teams {
        let index = start.team.0 as usize;
        if index < PLAYER_TEAM_COUNT {
            team_kinds[index] = if start.team == config.player_team {
                TeamKind::Player
            } else {
                TeamKind::Computer
            };
        }
    }

    // Stage B §7: the generated world enters the facade through its config
    // layer — `GameState` fields are crate-private now. Stage C A3: the world
    // generator is generic over the dispatcher (`build_world`), so the local and
    // the network constructor produce the same bytes.
    // A3: the generated world is written into the universe in place (the
    // dispatcher is kept; the facade counters start over).
    out.reset_world(output.map, team_kinds);
    let state = out;
    state.set_player_team(config.player_team);
    // Clans from the settings — before deploying units: `deploy_starting_units`
    // takes the attributes from `team_units` (`ResourceManager_InitClanUnitValues`).
    // The call rebuilds base and current values from `SC_ATTRI` and clears the
    // team complexes, exactly like the C++ initialization; the derelict slot
    // (`PLAYER_TEAM_ALIEN`) was already set by `GameState::with_setup`.
    for index in 0..PLAYER_TEAM_COUNT {
        let clan = config.clans.get(index).copied().unwrap_or(TeamClan::Random);
        let team = TeamId(index as u8);
        state.team_mut(team).expect("team slot").team_clan = clan;
        state
            .team_units_mut(team)
            .expect("team economy")
            .init_clan_unit_values(clan);
    }

    // `CargoMenu::CommitUpgradeChanges`: upgrades bought before landing
    // (`unitvalues_actual`) replace the team's current values before
    // `GameManager_ProcessTeamMissionSupplyUnits`, so the landed units
    // get the already improved attributes.
    for deployment in &deployments {
        let index = deployment.team.0 as usize;

        if index >= PLAYER_TEAM_COUNT {
            continue;
        }

        for (unit_type, values) in &deployment.upgrades {
            let slot = *unit_type as usize;
            if slot < state.snapshot().team_units()[index].current_values.len() {
                state
                    .team_units_mut(deployment.team)
                    .expect("team economy")
                    .current_values[slot] = *values;
            }
        }
        state
            .team_mut(deployment.team)
            .expect("team slot")
            .stats_gold_spent_on_upgrades = deployment.gold_spent_on_upgrades;
    }
    // `GameManager_InitGame` (`game_manager.cpp:3088-3104`): `Ai_Init`, then
    // `Ai_SetupStrategy(team)` for every computer slot — the strategy, the clan and
    // the mission supplies (`RollTeamMissionSupplies`) are decided **before** the
    // landings (`:3110`). The AI settings of the match are applied first: the setup
    // reads `opponent` (`SelectStrategy`), the victory settings
    // (`GetVictoryConditionsFactor`) and the forced per-slot strategy.
    //
    // The setup draws from its **own** stream seeded with the match seed: in C++ the
    // generator is seeded with `Remote_RngSeed` before `Ai_SetupStrategy` and
    // re-seeded with the same value in `GameManager_PopulateMapWithResources`
    // (`game_manager.cpp:4730`). Keeping the two streams apart makes the AI loadout
    // independent of the map/debris generation (the level of alien debris must not
    // change the starting armies) and keeps the landing stream exactly where it was.
    *state.rng_mut() = Randomizer::new(config.seed);
    state.ai_mut().settings.opponent = config.opponent;
    state.ai_mut().settings.team_strategy = config.team_strategy;
    state.set_victory_type(config.victory_type);
    state.set_victory_limit(config.victory_limit);

    if interactive {
        // `GameManager_PlayerMissionSetup` (`game_manager.cpp:3078-3082`) runs before
        // `Ai_SetupStrategy`: the humans' `TeamMissionSupplies` already carry their
        // units and landing points, which is what
        // `Continent::IsDangerousProximity` (`continent.cpp:32-47`) reads when the
        // first computer picks its own site. The port keeps the same records in the
        // deployments, so they are copied into the world's mission supplies here.
        let mut supplies = state.snapshot().mission_supplies().clone();

        for deployment in &deployments {
            let index = deployment.team.0 as usize;

            if index >= PLAYER_TEAM_COUNT || !is_human_team(config, deployment.team) {
                continue;
            }

            supplies[index] = Some(max_core::input::Packet12MissionSupply {
                team: deployment.team,
                round: 0,
                start_gold: config.start_gold.min(u32::from(u16::MAX)) as u16,
                team_gold: deployment.gold.min(u32::from(u16::MAX)) as u16,
                units: deployment
                    .supplies
                    .iter()
                    .map(|supply| max_core::input::MissionSupplyEntry {
                        unit_type: supply.unit_type,
                        cargo: supply.cargo,
                    })
                    .collect(),
                gold_spent_on_upgrades: deployment.gold_spent_on_upgrades,
                starting_position: deployment.position,
                proximity_alert_ack: 0,
            });
        }

        state.set_mission_supplies(supplies);
    }

    state.ai_init();
    for index in 0..PLAYER_TEAM_COUNT {
        let team = TeamId(index as u8);

        if team_kinds[index] != TeamKind::Computer {
            continue;
        }

        // The strategy, the clan and the landing site (`AiPlayer::SelectStrategy`).
        // The loadout is rolled at the landing (`deploy::ai_mission_supplies`) as
        // before; the site is already in `target_location` and steers the next
        // computer slot's proximity check (`is_dangerous_proximity`).
        let _ = state.ai_setup_strategy(team);
    }

    if interactive {
        // One landing point per computer: the site the primary rule selected. The
        // oracle writes it to `TeamMissionSupplies[team].starting_position` and lands
        // by it; the port lands by `TeamDeployment.position`, so the two are made the
        // same point — no second (fallback) choice
        // (`analysis/glow-clan-landing.md` §3.2/§3.3).
        for index in 0..PLAYER_TEAM_COUNT {
            if team_kinds[index] != TeamKind::Computer {
                continue;
            }

            let team = TeamId(index as u8);

            // A hot-seat/remote human already chose the point in the site select:
            // only a computer slot gets the AI landing site
            // (`analysis/glow-clan-landing.md` §3.1).
            if is_human_team(config, team) {
                continue;
            }

            let state_ref = state.snapshot();

            if state_ref.teams()[index].team_type != TeamKind::Computer {
                // The strategy stage eliminated the team (`TEAM_TYPE_NONE`): it is not
                // landed (`deploy_starting_units_with` skips a `None` team), so it
                // needs no deployment.
                continue;
            }

            // A caller-supplied `TeamMissionSupplies` record (a lobby packet 12) is
            // the point; otherwise the freshly selected site is.
            let position = state_ref.mission_supplies()[index]
                .as_ref()
                .map(|record| record.starting_position)
                .unwrap_or_else(|| state_ref.ai().players[index].target_location);

            match deployments
                .iter_mut()
                .find(|deployment| deployment.team == team)
            {
                Some(deployment) => deployment.position = position,
                None => deployments.push(TeamDeployment::default_loadout(
                    team,
                    position,
                    config.start_gold,
                )),
            }
        }
    }

    // The RNG stream continues after generation — as in the original.
    *state.rng_mut() = rng;

    // `GameManager_SpawnAlienDerelicts`: all placements — `DeployUnit` with
    // `team = PLAYER_TEAM_ALIEN`, in generation order. C++ passes
    // `skip_map_status_update = true`; in max_core `update_map_status`
    // ignores `ALIEN` itself (the team has no heat map), so
    // the result is the same — the team layers are not touched.
    for placement in &output.aliens {
        let _ = state.spawn_unit(placement.unit_type, TeamId::ALIEN, placement.position, 0);
    }

    // `GameManager_ProcessTeamMissionSupplyUnits` for each team
    // (`team_type != NONE`), in ascending team index order and already
    // after the alien debris — exactly as in `GameManager_InitGame`. Without this
    // `menu_check_end_game_conditions` ends the match right after the first
    // turn: the teams have neither infrastructure nor troops.
    //
    // If the start phases have already run (`Mobilization` + site select), each
    // team has its own landing point, credits and loadout
    // (`TeamMissionSupplies` in C++).
    let start_units = if !interactive {
        state.deploy_starting_units(
            config.start_gold,
            setup.settings.max_resources,
            &setup.teams,
        )
    } else {
        state.deploy_starting_units_with(setup.settings.max_resources, &deployments)
    };

    // `Access_UpdateVisibilityStatus` after landing (`game_manager.cpp:1965`):
    // resets unit visibility by `InitStealthStatus` and rebuilds
    // the scanning coverage/heat maps. Without this the landing order
    // left "one-way" visibility (whoever landed later sees
    // those landed earlier, but not vice versa), and `visible_to_team` from spawn
    // made foreign bases visible to everyone without survey.
    state.update_visibility_status(true);

    let report = NewGameReport {
        planet: config.planet,
        seed: config.seed,
        teams: setup.teams.len(),
        aliens: output.aliens.len(),
        start_units,
        units: state.snapshot().unit_count(),
        surface_crc: crc::crc16(&state.snapshot().map().surface.to_bytes()),
        resources_crc: generated_resources_crc,
    };

    tracing::info!(
            "new game: planet={:?} seed={} teams={} aliens={} start_units={} units={} surface_crc=0x{:04X}",
            report.planet,
            report.seed,
            report.teams,
            report.aliens,
            report.start_units,
            report.units,
            report.surface_crc
        );

    // Stage A/C3: the generated state becomes the facade-owned state of the match;
    // `App::install_world` adopts it through `App::adopt_universe`, which also
    // re-subscribes the event cursors because the buffer starts empty.
    report
}

// Network surface: constructing the client after the lobby (stage C §4.2).
impl App<NetworkDispatcher> {
    /// A network client application for `local_team` in `play_mode` (stage C §4.2).
    ///
    /// The universe is still empty: [`App::initialize_game`] replaces it with the
    /// world built from the lobby settings on a [`NetworkDispatcher`] (A3/A4).
    /// Switching the mode is creating another `App<D>`, never mutating an existing
    /// one (ADR §7.8): the local and the network surfaces are different types.
    pub fn new_network(
        config: AppConfig,
        local_team: TeamId,
        play_mode: max_core::enums::PlayMode,
    ) -> Self {
        let mut app = Self::with_universe(config, || {
            GameUniverse::with_dispatcher(NetworkDispatcher::new(local_team, play_mode))
        });
        // Constructor configuration of the empty world (install code, Stage C3): the
        // match itself arrives through `initialize_game` → `App::install_world`.
        app.universe.set_player_team(local_team);
        app.universe.set_play_mode(play_mode);
        app
    }
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
