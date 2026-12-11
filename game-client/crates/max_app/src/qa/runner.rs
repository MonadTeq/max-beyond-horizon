//! `.qa` script executor (QA layer 2): an in-process UI driver without SDL.
//!
//! The driver holds the same objects as `main.rs`: [`App`] (match state,
//! assets, camera) and [`Screen`] + [`UiContext`] (the screen machine). Each
//! script command turns into **the same** `InputEvent` that would come
//! from the mouse/keyboard:
//!
//! * menu/setup → [`Screen::handle_input`];
//! * match → [`crate::ui::handle_session_input`] (selection, orders,
//!   the End Turn button, the turn-transition window);
//! * game loop → [`crate::App::local_update`] exactly as the `main.rs` main
//!   loop runs it (tick, AI turn, transition to the victory screen).
//!
//! Therefore the script checks not "internal functions" but the full player path.
//! Steps are written to `log.txt`, `shot` frames — to PNG, a failure of any `assert`
//! sets [`QaReport::passed`] = `false` (the `qa_run` CLI wrapper in this
//! case exits the process with code 1).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use max_assets::MissionRegistry;
use max_core::geo::Point;
use max_core::team::{TeamId, TeamKind};
use max_net::{CreateGameParams, GameInfo, GameStatus};
use max_render::buffer::RgbaBuffer;
use max_render::layout;
use max_render::render_scale::AaMode;
use max_render::window_resolution::TargetResolution;

use crate::hud;
use crate::local::{LocalPhase, LocalSetup};
use crate::menu;
use crate::mobilize::{
    AVAILABLE_AREA, BUY_BUTTON, CANCEL_BUTTON as MOBILIZE_CANCEL, CARGO_BAR, DELETE_BUTTON,
    DONE_BUTTON as MOBILIZE_DONE, LIST_ROW, PURCHASED_AREA, PURCHASE_UNITS, TOGGLE_BUTTON,
};
use crate::qa::png::{self, Image};
use crate::qa::script::{
    self, Assertion, BuildCommand, CenterTarget, ChatWindowCommand, Command, DesyncCommand,
    HelpCommand, LandingCommand, LaunchCommand, MenuTarget, MobilizeAction, PhaseName,
    PrefsCommand, ResearchCommand, ScreenName, SetupAction, Step, TransferCommand, UnitMenuCommand,
    UpgradeCommand,
};
use crate::settings::VideoChoice;
use crate::setup::{self, SetupScreen};
use crate::story::{StoryContinuation, StoryKind, StoryScreen};
use crate::ui::{
    handle_session_input, InputEvent, Key, MenuClient, Screen, SessionRequest, Transition,
    UiContext,
};
use crate::upgrademenu::UpgradeFilter;
use crate::{App, AppConfig, AppMode};

// The `qa::runner` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::qa::runner::*` paths are unchanged.
mod expect;
mod menus;
mod model;
mod run;
mod spawn;
mod unitops;
mod windows;

mod check_a;
mod check_b;
mod check_c;
mod check_d;
mod check_lobby;

// Re-exports of the moved items keep the crate paths unchanged.

/// Repository root (three levels up from `crates/max_app`).
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .to_path_buf()
}

/// Default frame budget of one scenario (hang protection).
///
/// All tracked scripts stay far below it (`soak-100.qa` — about 18 000 frames),
/// so the budget only fires on a runaway turn/loop and a long scenario can
/// raise it with `--max-frames`.
pub const DEFAULT_MAX_FRAMES: usize = 250_000;

/// QA script run settings.
#[derive(Debug, Clone)]
pub struct QaConfig {
    /// `origins/max-original` directory (`MAX.RES`, `COLOR.PAL`, `.WRL`).
    pub data_dir: PathBuf,
    /// `assets` directory (`PATCHES.RES`).
    pub assets_dir: PathBuf,
    /// Where to write `log.txt` and the frame PNGs.
    pub out_dir: PathBuf,
    /// Frame limit per `wait`/`end_turn` command (hang protection).
    pub frame_limit: usize,
    /// Frame budget of the whole scenario (hang protection); `0` disables it.
    pub max_frames: usize,
}

impl QaConfig {
    /// Default settings: data from the repository root, output — `out_dir`.
    pub fn new(out_dir: impl Into<PathBuf>) -> Self {
        let root = repo_root();

        Self {
            data_dir: root.join("origins/max-original"),
            assets_dir: root.join("assets"),
            out_dir: out_dir.into(),
            frame_limit: 40_000,
            max_frames: DEFAULT_MAX_FRAMES,
        }
    }

    /// Another game data directory.
    pub fn with_data_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.data_dir = dir.into();
        self
    }

    /// Another assets directory.
    pub fn with_assets_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.assets_dir = dir.into();
        self
    }

    /// Another frame limit per `wait`/`end_turn`.
    pub fn with_frame_limit(mut self, limit: usize) -> Self {
        self.frame_limit = limit;
        self
    }

    /// Another frame budget of the whole scenario (`0` — unlimited).
    pub fn with_max_frames(mut self, limit: usize) -> Self {
        self.max_frames = limit;
        self
    }
}

/// Result of a script run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QaReport {
    /// All commands executed (and the `assert`s did not fail).
    pub passed: bool,
    /// Failure texts (one per first step failure).
    pub failures: Vec<String>,
    /// Full step log.
    pub log: String,
    /// Recorded frames.
    pub shots: Vec<PathBuf>,
    /// How many game loop frames were run.
    pub frames: usize,
}

impl QaReport {
    /// Writes `log.txt` into the directory and returns the path.
    pub fn write_log(&self, dir: impl AsRef<Path>) -> Result<PathBuf, String> {
        let path = dir.as_ref().join("log.txt");

        std::fs::write(&path, &self.log)
            .map_err(|error| format!("лог {}: {error}", path.display()))?;

        Ok(path)
    }

    /// One line for stdout/CI.
    pub fn summary(&self) -> String {
        if self.passed {
            format!(
                "PASS: {} кадров, {} кадров-файлов",
                self.frames,
                self.shots.len()
            )
        } else {
            format!(
                "FAIL: {} (кадров {}, файлов {})",
                self.failures.join("; "),
                self.frames,
                self.shots.len()
            )
        }
    }
}

/// What to do after a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flow {
    Continue,
    Exit,
}

/// Deterministic lobby client: a `JoinList` screenshot without Horizon.
///
/// The network is not brought up in the QA driver (layer 2 is headless), so `list_games`
/// returns a fixed list — the `join-list` frame is reproducible.
#[derive(Debug, Clone, Copy)]
pub struct QaMenuClient;

impl QaMenuClient {
    fn game(id: &str, name: &str, world: i64, port: u16, players: u32) -> GameInfo {
        GameInfo {
            id: id.to_string(),
            name: name.to_string(),
            world,
            status: GameStatus::Running,
            port,
            players,
            min_players: 2,
            password_protected: false,
        }
    }
}

impl MenuClient for QaMenuClient {
    fn list_games(&mut self) -> Result<Vec<GameInfo>, String> {
        Ok(vec![
            Self::game("qa-session-1", "QA Skirmish", 4, 31_554, 1),
            Self::game("qa-session-2", "QA Duel", 11, 31_555, 2),
        ])
    }

    fn create_game(&mut self, _params: CreateGameParams) -> Result<GameInfo, String> {
        Err("QA: создание сетевой игры в драйвере не поддерживается".to_string())
    }
}

/// In-process UI driver: application + screen machine + frame buffer.
pub struct QaRunner {
    app: App,
    ctx: UiContext,
    screen: Screen,
    config: QaConfig,
    buffer: RgbaBuffer,
    log: String,
    shots: Vec<PathBuf>,
    frames: usize,
    detail: Option<String>,
    /// Frames taken by the last `end_turn` (transition + AI turns).
    last_end_turn_frames: u32,
    /// Sequence number of unnamed `burst` commands (auto frame-name prefix).
    burst_serial: u32,
    /// Campaign stage 3b: the descriptor of the started mission (presentation
    /// memory) and the driver action the story screen returns to.
    active_mission: Option<max_assets::MissionDescriptor>,
    story_next: Option<StoryContinuation>,
}

impl QaRunner {
    // -----------------------------------------------------------------------
    // Input
    // -----------------------------------------------------------------------

    // -----------------------------------------------------------------------
    // Frames
    // -----------------------------------------------------------------------

    // -----------------------------------------------------------------------
    // High-level commands
    // -----------------------------------------------------------------------

    // -----------------------------------------------------------------------
    // Saves
    // -----------------------------------------------------------------------

    // -----------------------------------------------------------------------
    // Asserts
    // -----------------------------------------------------------------------

    fn check(&mut self, assertion: Assertion) -> Result<Flow, String> {
        match &assertion {
            Assertion::Turn(..)
            | Assertion::Units(..)
            | Assertion::Team(..)
            | Assertion::Screen(..)
            | Assertion::Phase(..)
            | Assertion::Notice(..)
            | Assertion::Victory
            | Assertion::Defeat
            | Assertion::BuildOpen(..)
            | Assertion::BuildSiteOpen(..)
            | Assertion::BuildSiteValid(..)
            | Assertion::BuildCenter(..)
            | Assertion::SitePos(..)
            | Assertion::BuilderInside(..)
            | Assertion::BuildReady(..)
            | Assertion::FactoryReady(..)
            | Assertion::UnitStored(..)
            | Assertion::EndTurnPressed(..) => self.check_group_a(assertion),
            Assertion::Hint(..)
            | Assertion::UpgradeOpen(..)
            | Assertion::ResearchMenuOpen(..)
            | Assertion::UnitMenuOpen(..)
            | Assertion::UnitStatsOpen(..)
            | Assertion::UnitMenuItem(..)
            | Assertion::UnitMenuDisabled(..)
            | Assertion::UnitMenuEnabled(..)
            | Assertion::CursorMode(..)
            | Assertion::Targeting(..)
            | Assertion::SelfDestructOpen(..)
            | Assertion::PauseOpen(..)
            | Assertion::UnitOrder(..)
            | Assertion::EndTurnFrames(..)
            | Assertion::ResearchAlloc(..)
            | Assertion::AllocOpen(..)
            | Assertion::AllocRaw(..)
            | Assertion::AllocFuel(..)
            | Assertion::AllocGold(..)
            | Assertion::AllocFree(..)
            | Assertion::ComplexRaw(..)
            | Assertion::ComplexFuel(..)
            | Assertion::ComplexGold(..)
            | Assertion::TransferOpen(..)
            | Assertion::TransferAmount(..)
            | Assertion::UnitStorage(..)
            | Assertion::HelpOpen(..)
            | Assertion::HelpEntry(..)
            | Assertion::HelpSection(..)
            | Assertion::HelpRow(..)
            | Assertion::Gold(..)
            | Assertion::ResearchLevel(..)
            | Assertion::UnitCount(..)
            | Assertion::MissileLine
            | Assertion::Firing(..)
            | Assertion::Building(..)
            | Assertion::Trail(..) => self.check_group_b(assertion),
            Assertion::UnitType(..)
            | Assertion::ConstructionSite(..)
            | Assertion::ConstructionSiteDrawn
            | Assertion::PrefsOpen(..)
            | Assertion::PrefsValue(..)
            | Assertion::PrefsText(..)
            | Assertion::PrefsEffects(..)
            | Assertion::PrefsSound(..)
            | Assertion::PrefsAudio(..)
            | Assertion::Selected
            | Assertion::Preview
            | Assertion::Log(..)
            | Assertion::UnitPos(..)
            | Assertion::Angle(..)
            | Assertion::Digest(..)
            | Assertion::ResourceIcons(..)
            | Assertion::SurveyOverlay(..)
            | Assertion::UnitSelector(..)
            | Assertion::PanelToggle(..) => self.check_group_c(assertion),
            Assertion::CaptionColor(..)
            | Assertion::OverlayPixels(..)
            | Assertion::CargoMode(..)
            | Assertion::CargoTypes(..)
            | Assertion::CargoCredits(..)
            | Assertion::CargoDescription(..)
            | Assertion::CargoStatIcons(..)
            | Assertion::CargoPortrait(..) => self.check_group_d(assertion),
            Assertion::LobbyMode(..)
            | Assertion::LobbyPlayers(..)
            | Assertion::LobbyJar(..)
            | Assertion::LobbyControl(..)
            | Assertion::LobbyClan(..) => self.check_lobby(assertion),
        }
    }

    // -----------------------------------------------------------------------
    // State diagnostics
    // -----------------------------------------------------------------------
}

#[cfg(test)]
#[path = "runner_tests.rs"]
mod tests;
