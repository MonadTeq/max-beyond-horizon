//! `game-client` — M.A.X. client CLI (the crate/library is `max_app`).
//!
//! Modes:
//!
//! * without flags (or `--ui`) — the interactive menu (create/select a game) and
//!   a session in an SDL3 window: this is the default mode, the `sdl` feature is part of
//!   default (`sdl-from-source`), i.e. `cargo run -p max_app` immediately opens
//!   the game;
//! * `--demo <save> [--turns N]` — headless: V70 save → N ticks → digest;
//! * `--new-game` — a local match on the planet map + a frame in PPM (`--out`);
//! * `--host [--listen <ip>] [--host-port <port>]` — P2P host: the ENet server
//!   and the server-side lobby 28…34 (`PLAN-host-mode.md` §5 H2, headless);
//! * `--connect <host:port>` (without `--join`) — the direct guest of that host;
//! * `--connect <horizon> --join <game> [--sdl]` — Horizon + ENet session;
//!   without `--sdl` the loop is headless, with `--sdl` — an SDL3 window (feature `sdl`).
//!
//! All game logic is in the library (`max_app`); here there is only argument
//! parsing and the SDL glue. Examples — in the crate's `README.md`.

// Windows: GUI builds (`--features sdl*`) — the `windows` subsystem, so
// double-clicking `maxgame.exe` does not open a console. A console build of the client without
// `sdl` remains console: `--demo`/`--new-game`/`--connect` print to the terminal's
// stdout and CI. `sdl-vcpkg` and `sdl-from-source` enable `sdl` (see
// Cargo.toml), so one cfg is enough for all windowed features.
#![cfg_attr(feature = "sdl", windows_subsystem = "windows")]

use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use max_app::assets::AssetsReport;
#[cfg(feature = "sdl")]
use max_app::audio::AudioPlayer;
use max_app::host::{
    HostRunOptions, HostSessionSettings, SessionPolicy, DEFAULT_HOST_LOBBY_TIMEOUT,
    DEFAULT_MIN_PLAYERS,
};
#[cfg(feature = "sdl")]
use max_app::local::SessionLocal;
#[cfg(feature = "sdl")]
use max_app::music::{MusicDirector, MusicScene};
#[cfg(feature = "sdl")]
use max_app::net::run_network_with_sink;
#[cfg(feature = "sdl")]
use max_app::net::NetworkDispatcher;
use max_app::net::{
    run_network, DirectEndpoint, JoinRetryPolicy, NetworkOptions, NetworkReport, ReconnectPolicy,
};
#[cfg(feature = "sdl")]
use max_app::qa::{RecordContext, Recorder};
#[cfg(feature = "sdl")]
use max_app::settings::Settings;
use max_app::settings::WidescreenSetting;
#[cfg(feature = "sdl")]
use max_app::story::{StoryContinuation, StoryKind, StoryScreen};
#[cfg(feature = "sdl")]
use max_app::subtitles::{SubtitleTrack, DEFAULT_LANGUAGE};
#[cfg(feature = "sdl")]
use max_app::ui::{
    handle_session_input, HorizonMenuClient, InputEvent, Key, Screen, ScreenView, SessionRequest,
    Transition, UiContext,
};
use max_app::{write_ppm, App, AppConfig, AppMode, NewGameConfig, NewGameReport};
use max_core::enums::{Planet, TeamClan};
use max_core::setup::ResourceLevel;
#[cfg(feature = "sdl")]
use max_core::tracy_frame;
#[cfg(feature = "sdl")]
use max_core::tracy_zone;
#[cfg(feature = "sdl")]
use max_core::universe::Dispatcher;
use max_net::{DEFAULT_HEARTBEAT_PERIOD, DEFAULT_HOST_PORT};
use max_render::gpu_sprites::SpriteUpscale;
use max_render::render_scale::{AaMode, PresentationFilter};
#[cfg(feature = "sdl")]
use max_render::sdl_window::{WindowInput, WindowKey};
use max_render::window_resolution::TargetResolution;

// The SDL-only children are gated so that a `--no-default-features` build
// (the CI headless lane) compiles without the window, audio and HD glue. The
// headless entry points (`cli`, `parse_util`, `prints`, `run`) stay
// unconditional; `ui_loop` keeps its non-SDL `run_ui` stub.
#[cfg(feature = "sdl")]
mod ui_loop_events;
#[cfg(feature = "sdl")]
mod ui_loop_step;

#[cfg(feature = "sdl")]
use ui_loop_events::{advance_start_phases, handle_window_events};
#[cfg(feature = "sdl")]
use ui_loop_step::step_local_session;

// The `main` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::main::*` paths are unchanged.
mod cli;
#[cfg(feature = "sdl")]
mod hd_setup;
mod parse_cli;
mod parse_util;
mod prints;
mod run;
#[cfg(feature = "sdl")]
mod session_ops;
#[cfg(feature = "sdl")]
mod sinks;
mod ui_loop;
#[cfg(feature = "sdl")]
mod ui_loop_frame;
#[cfg(feature = "sdl")]
pub(crate) use self::ui_loop_frame::present_frame;
#[cfg(feature = "sdl")]
mod widescreen_ui;
#[cfg(feature = "sdl")]
mod window;

// Re-exports of the moved items keep the crate paths unchanged.
pub(crate) use self::cli::Mode;
#[cfg(feature = "sdl")]
pub(crate) use self::hd_setup::bloom_regions_for;
#[cfg(feature = "sdl")]
pub(crate) use self::hd_setup::bloom_regions_for_session;
#[cfg(feature = "sdl")]
pub(crate) use self::hd_setup::build_ui_runtime;
#[cfg(feature = "sdl")]
pub(crate) use self::hd_setup::choose_auto_scale;
#[cfg(feature = "sdl")]
pub(crate) use self::hd_setup::load_hd_presenter;
#[cfg(feature = "sdl")]
pub(crate) use self::hd_setup::log_aa_mode;
#[cfg(feature = "sdl")]
pub(crate) use self::hd_setup::log_bloom_mode;
#[cfg(feature = "sdl")]
pub(crate) use self::hd_setup::log_hd_mode;
#[cfg(feature = "sdl")]
pub(crate) use self::hd_setup::probe_gpu_adapters;
pub(crate) use self::parse_util::debug_trace_env_enabled;
#[cfg(feature = "sdl")]
pub(crate) use self::parse_util::input_event;
pub(crate) use self::parse_util::log_level;
#[cfg(feature = "sdl")]
pub(crate) use self::parse_util::normalized_window_scale;
pub(crate) use self::parse_util::parse_direct_endpoint;
pub(crate) use self::parse_util::parse_endpoint;
pub(crate) use self::parse_util::parse_level;
pub(crate) use self::parse_util::parse_u32;
pub(crate) use self::parse_util::parse_u8;
pub(crate) use self::parse_util::print_help;
pub(crate) use self::parse_util::repository_root;
pub(crate) use self::parse_util::resolve_uat_saves_dir;
pub(crate) use self::parse_util::tracy_env_enabled;
pub(crate) use self::prints::print_assets;
pub(crate) use self::prints::print_network;
pub(crate) use self::prints::print_new_game;
#[cfg(feature = "sdl")]
pub(crate) use self::run::join_retry_policy;
pub(crate) use self::run::run;
#[cfg(feature = "sdl")]
pub(crate) use self::session_ops::finish_recording;
#[cfg(feature = "sdl")]
pub(crate) use self::session_ops::finish_story_screen;
#[cfg(feature = "sdl")]
pub(crate) use self::session_ops::leave_session;
#[cfg(feature = "sdl")]
pub(crate) use self::session_ops::load_intro_subtitles;
#[cfg(feature = "sdl")]
pub(crate) use self::session_ops::play_ui_sounds;
#[cfg(feature = "sdl")]
pub(crate) use self::session_ops::run_pending_host_game;
#[cfg(feature = "sdl")]
pub(crate) use self::session_ops::run_ui_session;
#[cfg(feature = "sdl")]
pub(crate) use self::session_ops::start_story_music;
#[cfg(feature = "sdl")]
pub(crate) use self::session_ops::update_window_cursor;
#[cfg(feature = "sdl")]
pub(crate) use self::sinks::UiSessionSink;
#[cfg(feature = "sdl")]
pub(crate) use self::sinks::WindowSink;
pub(crate) use self::ui_loop::run_ui;
#[cfg(feature = "sdl")]
pub(crate) use self::window::WindowPresentation;

const DEFAULT_SAVE: &str = "origins/max-original/SAVE1.CAM";
const DEFAULT_GRPC_PORT: u16 = 8082;

/// Parsed CLI arguments.
#[derive(Debug)]
struct Cli {
    mode: Mode,
    config: AppConfig,
    save: Option<PathBuf>,
    turns: Option<u32>,
    game_id: Option<String>,
    password: Option<String>,
    /// `--host` was given (even if another mode flag came after it).
    host: bool,
    /// Raw `--connect` value: Horizon (with `--join`) or a direct host endpoint.
    connect: Option<String>,
    /// Direct P2P endpoint (`--connect` without `--join`).
    endpoint: Option<DirectEndpoint>,
    /// `--listen` address of the host ENet server.
    listen: Option<Ipv4Addr>,
    /// `--host-port` UDP port of the host ENet server.
    host_port: Option<u16>,
    /// `--min-players` READY threshold of the host lobby.
    min_players: Option<u32>,
    /// `--host-policy` session policy.
    host_policy: Option<SessionPolicy>,
    /// `--host-timeout` (5..=300 s): host-failure detection window (H4).
    host_timeout: Option<Duration>,
    /// `--host-heartbeat-ms` publishing period of numbered heartbeats (H4).
    host_heartbeat_ms: Option<u32>,
    sdl: bool,
    out: Option<PathBuf>,
    seed: Option<u32>,
    raw: Option<u8>,
    fuel: Option<u8>,
    gold: Option<u8>,
    derelicts: Option<u8>,
    /// Reconnect attempts on a disconnect (0 — disable).
    reconnect_attempts: Option<u32>,
    /// Timeout of one reconnect attempt in seconds.
    reconnect_timeout_secs: Option<u32>,
    /// How many first-connection attempts (Create game → Join → start).
    join_retry_attempts: Option<u32>,
    /// Timeout of one first-connection attempt in seconds.
    join_retry_timeout_secs: Option<u32>,
    /// Input window in the session PLAY phase, seconds (`0`/absent — headless: the turn
    /// closes immediately; see `max_app::net::NetworkOptions::turn_wait`).
    turn_wait_secs: Option<u32>,
    /// UI window scale: `0`/absent — fit to the desktop (item F); `N > 0` is the
    /// legacy pixel-perfect window path (`640·N × 480·N`, `S = 1`) unless HD is
    /// named explicitly (`--hd`/`--hd-scale`).
    window_scale: Option<u32>,
    /// Open the window in borderless desktop fullscreen (`--fullscreen`; the
    /// runtime `Alt+Enter` toggle is handled by the SDL window layer).
    fullscreen: bool,
    /// Print the 60 Hz presentation statistics (`PRESENT: …`) to stderr.
    fps_stats: bool,
    /// Debug observation mode (`--no-fow`): draw the game without the fog of war
    /// (presentation only — the simulation state and the CRC are unchanged).
    no_fow: bool,
    /// `--debug-text` (or `MAXBRH_DEBUG_TEXT=1`): draw the port's own diagnostic
    /// text — the screen status line (`LOCAL · turn … · tick=…`), the menu status
    /// rows and the HUD message log. Off by default: a normal run shows only the
    /// original screens. Presentation only — never part of the simulation.
    debug_text: bool,
    /// `--hd`: draw through the HD remaster pipeline (`remaster-hd.md` §R7).
    hd: bool,
    /// `--hd-scale N`: HD multiplier (`2`/`4`); implies `--hd`.
    hd_scale: Option<u32>,
    /// `--resolution WxH`: a standard window target (`window-resolutions.md`).
    ///
    /// The window opens exactly `WxH` points and the render scale follows from
    /// the target; mutually exclusive with `--scale`.
    resolution: Option<TargetResolution>,
    /// `--aa off|fxaa|smaa`: GPU anti-aliasing of the output layer
    /// (`gpu-aa-design.md`).
    aa: Option<AaMode>,
    /// `--filter nearest|linear`: the filter of the final swapchain blit
    /// (`widescreen-and-filter-design.md` §F2).
    filter: Option<PresentationFilter>,
    /// `--widescreen [off|on|auto]`: the wide tactical map switch (W1).
    widescreen: Option<WidescreenSetting>,
    /// `--bloom off|on`: the presentation glow of the output layer
    /// (`bloom-design.md`).
    bloom: Option<bool>,
    /// `--bloom-intensity N` (percent, `0..=100`).
    bloom_intensity: Option<u8>,
    /// `--bloom-radius N` (logical `640×480` pixels, `1..=4`).
    bloom_radius: Option<u8>,
    /// `--bloom-flash-intensity N` (percent, `0..=100`): explosion/muzzle halo.
    bloom_flash_intensity: Option<u8>,
    /// `--bloom-flash-radius N` (logical pixels, `1..=4`).
    bloom_flash_radius: Option<u8>,
    /// `--bloom-fuel-intensity N` (percent, `0..=100`): fuel-strip halo.
    bloom_fuel_intensity: Option<u8>,
    /// `--gpu-sprites`: opt-in GPU sprite pass of the HD map area
    /// (`docs/graphics/gpu-sprite-pass-design.md`, D8). Off by default: the CPU
    /// `draw_units` frame stays the reference and the fallback.
    gpu_sprites: bool,
    /// `--gpu-sprites-upscale none|scalefx`: presentation upscale mode of the
    /// GPU sprite colour pass (`docs/graphics/pixelart-upscaling.md`). Default
    /// `none` keeps the nearest/SDF frame byte-exact; `scalefx` is opt-in and
    /// requires `--gpu-sprites`.
    gpu_sprites_upscale: SpriteUpscale,
    /// `--remaster-dir DIR`: HD asset root (default `<catalog>/remaster` in the
    /// portable layout, `<workspace>/game-client/target/remaster` in a checkout).
    remaster_dir: Option<PathBuf>,
    /// `--settings PATH`: the `settings.jsonc` file (default: next to the
    /// executable/game root, otherwise the working directory or the repository
    /// root of a development checkout).
    settings: Option<PathBuf>,
    /// Where to write the `.qa` manual game script (`--ui --record`).
    record: Option<PathBuf>,
    /// `--uat`: the UAT/debug run — one V70 save per completed turn and a panic
    /// backtrace in `logs/maxgame.log` (`docs/development/uat-debugging.md`).
    uat: bool,
    /// `--autosave-every-turn`: the per-turn saves alone (no panic backtrace).
    autosave_every_turn: bool,
    /// `--uat-save-dir DIR`: directory of the per-turn UAT saves.
    uat_save_dir: Option<PathBuf>,
    /// `--tracy` (or `MAXBRH_TRACY=1`): start the Tracy client for this run
    /// (`docs/development/profiling.md`). The flag only means something
    /// in a `profile-tracy` build; without the feature the run reports it and
    /// continues. Observation only — never part of the simulation.
    tracy: bool,
    /// `--debug-trace` (or `MAXBRH_DEBUG_TRACE=1`): enable the DEBUG spans and
    /// the four catalog metrics (Ar9, `docs/qa/test-infrastructure-design.md`
    /// §11). The OTLP pipeline is initialized only in a `telemetry` build;
    /// without the feature the run reports it and continues. Observation only —
    /// `snapshot_bytes`/CRC are untouched.
    debug_trace: bool,
    /// `--metrics-endpoint <port>`: OTLP HTTP port of the exporter
    /// ([`max_app::telemetry::DEFAULT_METRICS_PORT`] when absent).
    metrics_endpoint: u16,
}

fn main() -> ExitCode {
    let cli = match Cli::parse() {
        Ok(cli) => cli,
        Err(error) => {
            eprintln!("maxgame: {error:#}");
            return ExitCode::FAILURE;
        }
    };

    // The crash report is appended to `logs/maxgame.log` (and stderr) even in the
    // windowed build; `--uat` adds the forced backtrace. Observation only — the
    // simulation is untouched.
    max_app::diagnostics::install_panic_hook(cli.uat);

    // `--debug-trace`: install the telemetry pipeline before the first tick
    // (the exporter guard lives until the run returns). Without the flag this
    // only installs the file `fmt` subscriber — no OTLP, no background task.
    let _telemetry = start_telemetry(&cli);

    println!(
        "maxgame {} — клиент M.A.X. (M4.2 HUD)",
        max_app::version::DISPLAY_VERSION
    );

    // One line for the operator: where the UAT artifacts land. The absolute
    // location is what the owner needs after a crash, not a relative guess.
    if let (true, Some(dir)) = (
        cli.config.autosave_every_turn,
        cli.config.uat_saves_dir.as_ref(),
    ) {
        println!("UAT: автосейв каждого хода: {}", dir.display());
    }
    if cli.uat {
        println!(
            "UAT: паника с backtrace пишется в {}",
            max_app::diagnostics::log_path().display()
        );
    }

    // `--tracy` / `MAXBRH_TRACY`: before the first frame, so every loop
    // iteration of the run is already inside the trace.
    cli.start_tracy();

    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("maxgame: {error:#}");
            ExitCode::FAILURE
        }
    }
}

/// Keeps the telemetry guard and its runtime alive for the whole run.
///
/// Field order is the drop order: the guard (flush + shutdown) drops before
/// the runtime it was initialized on.
#[allow(dead_code)] // the fields exist for their `Drop` order, never read
struct TelemetrySession {
    guard: Option<max_app::telemetry::TelemetryGuard>,
    runtime: Option<tokio::runtime::Runtime>,
}

/// Installs the log sink and, under `--debug-trace`, the OTLP pipeline.
///
/// The batch span processor and the periodic metric reader are created inside
/// [`tokio::runtime::Runtime::block_on`]; the runtime stays alive in
/// [`TelemetrySession`] until the run ends.
fn start_telemetry(cli: &Cli) -> TelemetrySession {
    if !cli.debug_trace {
        max_app::telemetry::init_logging(log_level());
        return TelemetrySession {
            guard: None,
            runtime: None,
        };
    }

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("TELEMETRY: cannot start the runtime: {error}");
            max_app::telemetry::init_logging(log_level());
            return TelemetrySession {
                guard: None,
                runtime: None,
            };
        }
    };

    let guard = runtime.block_on(max_app::telemetry::init(cli.trace_exporter()));

    TelemetrySession {
        guard,
        runtime: Some(runtime),
    }
}

/// Launch of `--connect --sdl`: the network loop draws frames into the window.
async fn connect_interactive(
    app: &mut App,
    options: &NetworkOptions,
    config: &AppConfig,
    scale: Option<u32>,
    fullscreen: bool,
) -> Result<NetworkReport> {
    #[cfg(feature = "sdl")]
    {
        let mut window = max_render::SdlWindow::new_scaled(
            &format!(
                "M.A.X. — max_app (R2.4) v{}",
                max_app::version::DISPLAY_VERSION
            ),
            config.screen_width,
            config.screen_height,
            normalized_window_scale(scale),
        )
        .map_err(|error| anyhow!("{error}"))?;

        if fullscreen {
            if let Err(error) = window.set_fullscreen(true) {
                eprintln!("SDL: полноэкранный режим недоступен ({error})");
            }
        }

        println!(
            "SDL: кадр {}x{}, окно {}x{} точек / {}x{} пикселей (DPI×{:.2}, масштаб {}, \
             fullscreen={}); Esc/закрытие — выход",
            config.screen_width,
            config.screen_height,
            window.size().0,
            window.size().1,
            window.output_size().0,
            window.output_size().1,
            window.dpi_scale(),
            window.frame_scale().scale(),
            window.is_fullscreen()
        );
        let mut sink = WindowSink { window };

        run_network_with_sink(app, options, Some(&mut sink)).await
    }

    #[cfg(not(feature = "sdl"))]
    {
        let _ = (app, options, config, scale, fullscreen);
        bail!(
            "--sdl требует сборки с feature sdl (входит в default-features): \
             cargo run -p max_app -- --connect ... --join ... --sdl"
        )
    }
}

// ---------------------------------------------------------------------------
// --ui: interactive menu in an SDL3 window
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Value parsing
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "main_tests.rs"]
mod tests;
