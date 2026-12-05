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
// double-clicking `max-brh.exe` does not open a console. A console build of the client without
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
use max_app::local::LocalSetup;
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
use max_render::render_scale::AaMode;
#[cfg(feature = "sdl")]
use max_render::sdl_window::{WindowInput, WindowKey};
use max_render::window_resolution::TargetResolution;

const DEFAULT_SAVE: &str = "origins/max-original/SAVE1.CAM";
const DEFAULT_GRPC_PORT: u16 = 8082;

/// What to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Demo,
    NewGame,
    Connect,
    /// P2P host: ENet server + server-side lobby (`PLAN-host-mode.md` §5 H2)
    /// and the host's own lockstep match (H3).
    Host,
    Ui,
}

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
    /// `--remaster-dir DIR`: HD asset root (default `<catalog>/remaster` in the
    /// portable layout, `<workspace>/game-client/target/remaster` in a checkout).
    remaster_dir: Option<PathBuf>,
    /// `--settings PATH`: the `settings.jsonc` file (default: next to the
    /// executable/game root, otherwise the working directory or the repository
    /// root of a development checkout).
    settings: Option<PathBuf>,
    /// Where to write the `.qa` manual game script (`--ui --record`).
    record: Option<PathBuf>,
    /// `--tracy` (or `MAXBRH_TRACY=1`): start the Tracy client for this run
    /// (`docs/development/profiling.md`). The flag only means something
    /// in a `profile-tracy` build; without the feature the run reports it and
    /// continues. Observation only — never part of the simulation.
    tracy: bool,
}

impl Cli {
    /// The presentation mode and render scale of `--hd` / `--hd-scale`
    /// (`remaster-hd.md` §R7), **flags only**: an empty flag set normalizes to
    /// `S = 1`. The launch default is HD ×2 through
    /// [`Self::presentation_settings`] and `settings::DEFAULT_RENDER_SCALE`; the
    /// pixel-perfect `640×480` pipeline is the explicit reference path and never
    /// loads a remaster asset.
    ///
    /// This is the CLI-only normalization used by the tests of the flags;
    /// [`Self::presentation_settings`] adds the `settings.jsonc` layer.
    #[cfg(test)]
    fn presentation(&self) -> Result<(max_render::PresentationMode, max_render::RenderScale)> {
        max_render::PresentationMode::from_flags(self.hd, self.hd_scale)
            .map_err(|error| anyhow!("{error}"))
    }

    /// The effective presentation: `CLI > settings.jsonc > default`
    /// (`max_app::settings`). The CLI flags are the same parameters
    /// [`Self::presentation`] normalizes; the file supplies the values the
    /// command line did not name.
    #[cfg_attr(not(feature = "sdl"), allow(dead_code))]
    fn presentation_settings(
        &self,
        settings: &max_app::settings::Settings,
    ) -> Result<max_app::settings::PresentationSettings> {
        max_app::settings::resolve(
            max_app::settings::CliPresentation {
                hd: self.hd,
                hd_scale: self.hd_scale,
                resolution: self.resolution,
                aa: self.aa,
                bloom: self.bloom,
                bloom_intensity: self.bloom_intensity,
                bloom_radius: self.bloom_radius,
                bloom_flash_intensity: self.bloom_flash_intensity,
                bloom_flash_radius: self.bloom_flash_radius,
                bloom_fuel_intensity: self.bloom_fuel_intensity,
                window_scale: self.window_scale,
                fullscreen: self.fullscreen,
            },
            settings,
        )
        .map_err(|error| anyhow!("{error}"))
    }

    fn parse() -> Result<Self> {
        let cli = Self::parse_from(std::env::args().skip(1))?;
        cli.ensure_gui_available()?;
        Ok(cli)
    }

    /// Starts the Tracy client when this run asked for a profile: `--tracy` or
    /// `MAXBRH_TRACY=1` (`docs/development/profiling.md`).
    ///
    /// Called once from [`main`], before the first frame, so the zones of the
    /// startup and of the first frame are already recorded. A build without the
    /// `profile-tracy` feature links no profiler: the request is reported and the
    /// run continues unchanged (the flag is not an error).
    fn start_tracy(&self) {
        if !self.tracy && !tracy_env_enabled() {
            return;
        }

        if max_core::tracy::start() {
            println!(
                "TRACY: клиент запущен — подключите Tracy.exe для записи зон \
                 (localhost; on-demand: сбор начинается с подключением сервера)"
            );
        } else {
            println!(
                "TRACY: сборка без feature profile-tracy — профилирование недоступно \
                 (соберите: cargo build -p max_app --features profile-tracy)"
            );
        }
    }

    /// Argument parsing without checking for the SDL feature (it is checked by
    /// [`Cli::parse`]): this way CLI tests do not depend on the build's feature set.
    fn parse_from(args: impl IntoIterator<Item = String>) -> Result<Self> {
        let mut cli = Self {
            mode: Mode::Ui,
            config: AppConfig::default(),
            save: None,
            turns: None,
            game_id: None,
            password: None,
            host: false,
            connect: None,
            endpoint: None,
            listen: None,
            host_port: None,
            min_players: None,
            host_policy: None,
            host_timeout: None,
            host_heartbeat_ms: None,
            sdl: false,
            out: None,
            seed: None,
            raw: None,
            fuel: None,
            gold: None,
            derelicts: None,
            reconnect_attempts: None,
            reconnect_timeout_secs: None,
            join_retry_attempts: None,
            join_retry_timeout_secs: None,
            turn_wait_secs: None,
            window_scale: None,
            fullscreen: false,
            fps_stats: false,
            no_fow: false,
            debug_text: false,
            hd: false,
            hd_scale: None,
            resolution: None,
            aa: None,
            bloom: None,
            bloom_intensity: None,
            bloom_radius: None,
            bloom_flash_intensity: None,
            bloom_flash_radius: None,
            bloom_fuel_intensity: None,
            remaster_dir: None,
            settings: None,
            record: None,
            tracy: false,
        };
        let mut mode_set = false;
        let mut data_dir_set = false;
        let mut assets_dir_set = false;
        let mut patches_explicit = false;
        // `--data-dir`/`--max-res`/`--palette` name the data explicitly: the
        // portable catalog must not silently replace those paths.
        let mut data_paths_explicit = false;
        let mut args = args.into_iter();

        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--demo" => {
                    let save = args.next().context("--demo требует путь к сейву")?;
                    cli.save = Some(PathBuf::from(save));
                    if !mode_set {
                        cli.mode = Mode::Demo;
                        mode_set = true;
                    }
                }
                "--new-game" => {
                    cli.mode = Mode::NewGame;
                    mode_set = true;
                }
                "--host" => {
                    cli.mode = Mode::Host;
                    cli.host = true;
                    mode_set = true;
                }
                "--listen" => {
                    let value = args.next().context("--listen требует IPv4-адрес")?;
                    cli.listen =
                        Some(value.parse().map_err(|_| {
                            anyhow!("--listen: ожидался IPv4-адрес, получено {value}")
                        })?);
                }
                "--host-port" => {
                    let value = parse_u32(&mut args, "--host-port")?;
                    cli.host_port = Some(u16::try_from(value).map_err(|_| {
                        anyhow!("--host-port должен быть 1..=65535, получено {value}")
                    })?);
                }
                "--min-players" => {
                    cli.min_players = Some(parse_u32(&mut args, "--min-players")?);
                }
                "--host-policy" => {
                    let value = args
                        .next()
                        .context("--host-policy требует pause|eliminate")?;
                    cli.host_policy = Some(SessionPolicy::parse(&value).ok_or_else(|| {
                        anyhow!("--host-policy: ожидалось pause|eliminate, получено {value}")
                    })?);
                }
                "--host-timeout" => {
                    let value = parse_u32(&mut args, "--host-timeout")?;
                    let timeout = Duration::from_secs(u64::from(value));
                    max_net::validate_host_timeout(timeout).map_err(|_| {
                        anyhow!("--host-timeout должен быть 5..=300 с, получено {value}")
                    })?;
                    cli.host_timeout = Some(timeout);
                }
                "--host-heartbeat-ms" => {
                    let value = parse_u32(&mut args, "--host-heartbeat-ms")?;
                    if value == 0 || value > 60_000 {
                        bail!("--host-heartbeat-ms должен быть 1..=60000, получено {value}");
                    }
                    cli.host_heartbeat_ms = Some(value);
                }
                "--ui" => {
                    cli.mode = Mode::Ui;
                    mode_set = true;
                }
                "--connect" => {
                    cli.connect = Some(args.next().context("--connect требует <host[:port]>")?);
                    cli.mode = Mode::Connect;
                    mode_set = true;
                }
                "--join" => {
                    cli.game_id = Some(args.next().context("--join требует game_id")?);
                }
                "--password" => {
                    cli.password = Some(args.next().context("--password требует значение")?);
                }
                "--turns" => {
                    cli.turns = Some(parse_u32(&mut args, "--turns")?);
                }
                "--reconnect-attempts" => {
                    cli.reconnect_attempts = Some(parse_u32(&mut args, "--reconnect-attempts")?);
                }
                "--reconnect-timeout" => {
                    cli.reconnect_timeout_secs = Some(parse_u32(&mut args, "--reconnect-timeout")?);
                }
                "--join-retry-attempts" => {
                    cli.join_retry_attempts = Some(parse_u32(&mut args, "--join-retry-attempts")?);
                }
                "--join-retry-timeout" => {
                    cli.join_retry_timeout_secs =
                        Some(parse_u32(&mut args, "--join-retry-timeout")?);
                }
                "--turn-wait" => {
                    cli.turn_wait_secs = Some(parse_u32(&mut args, "--turn-wait")?);
                }
                "--scale" => {
                    cli.window_scale = Some(parse_u32(&mut args, "--scale")?);
                }
                "--fullscreen" => {
                    cli.fullscreen = true;
                }
                "--fps" => {
                    cli.fps_stats = true;
                }
                // Tracy profiler for this run (`development/profiling.md`):
                // the flag itself is accepted by every build; a build without
                // `profile-tracy` reports it and continues (no profiling).
                "--tracy" => {
                    cli.tracy = true;
                }
                // Debug observation mode: draw the world without the fog of war
                // (live AI observation; presentation only, the CRC is unchanged).
                "--no-fow" => {
                    cli.no_fow = true;
                }
                // The port's own diagnostic text on the screens (status line,
                // menu status rows, HUD message log). Off by default; presentation
                // only — the simulation and the CRC are unchanged.
                "--debug-text" => {
                    cli.debug_text = true;
                }
                // HD presentation (`remaster-hd.md` §R7): the frame is drawn at
                // `640·S × 480·S` from the remaster layers. Presentation only.
                "--hd" => {
                    cli.hd = true;
                }
                "--hd-scale" => {
                    let value = parse_u32(&mut args, "--hd-scale")?;
                    if max_render::RenderScale::from_scale(value).is_none() {
                        bail!(
                            "--hd-scale: ожидалось 1, 2 или 4 (ремастер поставляется в ×2/×4), \
                             получено {value}"
                        );
                    }
                    cli.hd_scale = Some(value);
                }
                // Standard window target (`window-resolutions.md`): the window
                // opens exactly WxH points, the render scale follows from it.
                "--resolution" => {
                    let value = args.next().context("--resolution требует WxH")?;
                    cli.resolution = Some(TargetResolution::parse(&value).map_err(|_| {
                        anyhow!(
                            "--resolution: ожидалось одно из стандартных разрешений окна \
                                 (640x480, 800x600, 1024x768, 1280x960, 1280x720, \
                                 1366x768, 1600x900, 1920x1080, 1920x1440; скрытый legacy \
                                 2560x1920), получено {value}"
                        )
                    })?);
                }
                // GPU anti-aliasing of the output layer (`gpu-aa-design.md`):
                // `off`, `fxaa` or `smaa`; the frame itself stays at `S`.
                "--aa" => {
                    let value = args.next().context("--aa требует значение")?;
                    cli.aa = Some(AaMode::parse_flag(&value).map_err(|_| {
                        anyhow!(
                            "--aa: ожидалось off, fxaa или smaa (GPU-сглаживание выходного слоя; \
                             числа 2/4 из прежнего SSAA не поддерживаются), получено {value}"
                        )
                    })?);
                }
                // Factory-light glow of the output layer (`bloom-design.md`):
                // `off`/`on`, the strength in percent and the radius in logical
                // 640x480 pixels. Out-of-range values are launch errors, not
                // silent clamps (the same rule as `--aa`).
                "--bloom" => {
                    let value = args.next().context("--bloom требует значение")?;
                    cli.bloom =
                        Some(max_render::BloomSettings::parse_flag(&value).map_err(|_| {
                            anyhow!(
                                "--bloom: ожидалось off или on (мягкое свечение огней работающих \
                                 заводов), получено {value}"
                            )
                        })?);
                }
                "--bloom-intensity" => {
                    let value = args.next().context("--bloom-intensity требует значение")?;
                    let percent = value.parse::<u8>().map_err(|_| {
                        anyhow!("--bloom-intensity: ожидалось целое 0..=100, получено {value}")
                    })?;

                    if percent > max_render::BLOOM_INTENSITY_MAX {
                        bail!("--bloom-intensity: ожидалось 0..=100 (процент), получено {percent}");
                    }

                    cli.bloom_intensity = Some(percent);
                }
                "--bloom-radius" => {
                    let value = args.next().context("--bloom-radius требует значение")?;
                    let radius = value.parse::<u8>().map_err(|_| {
                        anyhow!("--bloom-radius: ожидалось целое 1..=4, получено {value}")
                    })?;

                    if !(max_render::BLOOM_RADIUS_MIN..=max_render::BLOOM_RADIUS_MAX)
                        .contains(&radius)
                    {
                        bail!(
                            "--bloom-radius: ожидалось 1..=4 (логические пиксели 640x480), \
                             получено {radius}"
                        );
                    }

                    cli.bloom_radius = Some(radius);
                }
                "--bloom-flash-intensity" => {
                    let value = args
                        .next()
                        .context("--bloom-flash-intensity требует значение")?;
                    let percent = value.parse::<u8>().map_err(|_| {
                        anyhow!(
                            "--bloom-flash-intensity: ожидалось целое 0..=100, получено {value}"
                        )
                    })?;

                    if percent > max_render::BLOOM_INTENSITY_MAX {
                        bail!(
                            "--bloom-flash-intensity: ожидалось 0..=100 (процент), получено \
                             {percent}"
                        );
                    }

                    cli.bloom_flash_intensity = Some(percent);
                }
                "--bloom-flash-radius" => {
                    let value = args
                        .next()
                        .context("--bloom-flash-radius требует значение")?;
                    let radius = value.parse::<u8>().map_err(|_| {
                        anyhow!("--bloom-flash-radius: ожидалось целое 1..=4, получено {value}")
                    })?;

                    if !(max_render::BLOOM_RADIUS_MIN..=max_render::BLOOM_RADIUS_MAX)
                        .contains(&radius)
                    {
                        bail!(
                            "--bloom-flash-radius: ожидалось 1..=4 (логические пиксели 640x480), \
                             получено {radius}"
                        );
                    }

                    cli.bloom_flash_radius = Some(radius);
                }
                "--bloom-fuel-intensity" => {
                    let value = args
                        .next()
                        .context("--bloom-fuel-intensity требует значение")?;
                    let percent = value.parse::<u8>().map_err(|_| {
                        anyhow!("--bloom-fuel-intensity: ожидалось целое 0..=100, получено {value}")
                    })?;

                    if percent > max_render::BLOOM_INTENSITY_MAX {
                        bail!(
                            "--bloom-fuel-intensity: ожидалось 0..=100 (процент), получено \
                             {percent}"
                        );
                    }

                    cli.bloom_fuel_intensity = Some(percent);
                }
                "--remaster-dir" => {
                    cli.remaster_dir = Some(PathBuf::from(
                        args.next().context("--remaster-dir требует каталог")?,
                    ));
                }
                // `settings.jsonc` — the window/display settings (presentation
                // only). Read once at launch; the CLI flags override it.
                "--settings" => {
                    cli.settings = Some(PathBuf::from(
                        args.next()
                            .context("--settings требует путь к settings.jsonc")?,
                    ));
                }
                "--record" => {
                    cli.record = Some(PathBuf::from(
                        args.next().context("--record требует путь к .qa")?,
                    ));
                }
                "--seed" => {
                    cli.seed = Some(parse_u32(&mut args, "--seed")?);
                }
                "--raw" => cli.raw = Some(parse_level(&mut args, "--raw")?),
                "--fuel" => cli.fuel = Some(parse_level(&mut args, "--fuel")?),
                "--gold" => cli.gold = Some(parse_level(&mut args, "--gold")?),
                "--derelicts" => cli.derelicts = Some(parse_level(&mut args, "--derelicts")?),
                "--world" | "--planet" => {
                    let value = parse_u8(&mut args, &arg)?;
                    cli.config.planet = Planet::try_from(value)
                        .map_err(|_| anyhow!("планета должна быть 0..=23, получено {value}"))?;
                }
                "--player" => {
                    cli.config.player_name = args.next().context("--player требует имя")?;
                }
                "--team" => {
                    let slot = parse_u8(&mut args, "--team")?;
                    if slot > 3 {
                        bail!("--team должен быть 0..=3, получено {slot}");
                    }
                    cli.config.team_slot = slot;
                }
                "--clan" => {
                    let value = parse_u8(&mut args, "--clan")?;
                    cli.config.clan = TeamClan::try_from(value)
                        .map_err(|_| anyhow!("клан должен быть 0..=8, получено {value}"))?;
                }
                "--data-dir" => {
                    let dir = args.next().context("--data-dir требует каталог")?;
                    cli.config = cli.config.with_data_dir(dir);
                    data_dir_set = true;
                    data_paths_explicit = true;
                }
                "--assets-dir" => {
                    let dir = args.next().context("--assets-dir требует каталог")?;
                    cli.config = cli.config.with_assets_dir(dir);
                    assets_dir_set = true;
                }
                "--world-dir" => {
                    let dir = args.next().context("--world-dir требует каталог")?;
                    cli.config = cli.config.with_world_dir(dir);
                }
                "--max-res" => {
                    cli.config.max_res =
                        PathBuf::from(args.next().context("--max-res требует путь")?);
                    data_paths_explicit = true;
                }
                "--patches" => {
                    cli.config.patches_res =
                        PathBuf::from(args.next().context("--patches требует путь")?);
                    patches_explicit = true;
                }
                "--handshake-patches" => {
                    cli.config.handshake_patches = Some(PathBuf::from(
                        args.next().context("--handshake-patches требует путь")?,
                    ));
                }
                "--palette" => {
                    cli.config.color_pal =
                        PathBuf::from(args.next().context("--palette требует путь")?);
                    data_paths_explicit = true;
                }
                "--width" => {
                    cli.config.screen_width = parse_u32(&mut args, "--width")?;
                }
                "--height" => {
                    cli.config.screen_height = parse_u32(&mut args, "--height")?;
                }
                "--out" => {
                    cli.out = Some(PathBuf::from(args.next().context("--out требует путь")?));
                }
                "--sdl" => cli.sdl = true,
                "--help" | "-h" => {
                    print_help();
                    std::process::exit(0);
                }
                other => bail!("неизвестный аргумент: {other} (см. --help)"),
            }
        }

        // `--connect` is finalized here because `--join` may come after it:
        // with `--join` it is Horizon, without it — a direct P2P host endpoint
        // (`PLAN-host-mode.md` §5 H2).
        if cli.mode == Mode::Connect {
            let value = cli
                .connect
                .clone()
                .context("--connect требует <host[:port]>")?;
            if cli.game_id.is_some() {
                let (host, port) = parse_endpoint(&value)?;
                cli.config.horizon_host = host;
                cli.config.horizon_port = port;
            } else {
                let (host, port) = parse_direct_endpoint(&value)?;
                cli.endpoint = Some(DirectEndpoint { host, port });
            }
        }

        if cli.host && cli.mode != Mode::Host {
            bail!("--host не сочетается с другими режимами (--demo/--new-game/--connect/--ui)");
        }
        if cli.host && (cli.connect.is_some() || cli.game_id.is_some()) {
            bail!("--host не сочетается с --connect/--join (режим хоста поднимает сервер сам)");
        }
        if !cli.host
            && (cli.listen.is_some()
                || cli.host_port.is_some()
                || cli.min_players.is_some()
                || cli.host_policy.is_some()
                || cli.host_heartbeat_ms.is_some())
        {
            bail!("--listen/--host-port/--min-players/--host-policy/--host-heartbeat-ms требуют --host");
        }
        if let Some(min_players) = cli.min_players {
            if !(1..=4).contains(&min_players) {
                bail!("--min-players должен быть 1..=4, получено {min_players}");
            }
        }
        if cli.sdl && cli.mode != Mode::Connect {
            bail!("--sdl имеет смысл только с --connect <host> --join <game>");
        }
        if cli.sdl && cli.endpoint.is_some() {
            bail!("--sdl не поддерживается для прямого --connect (режим хоста, H2)");
        }
        if (cli.reconnect_attempts.is_some() || cli.reconnect_timeout_secs.is_some())
            && !matches!(cli.mode, Mode::Connect | Mode::Ui)
        {
            bail!("--reconnect-* имеет смысл только с --connect/--ui");
        }
        if (cli.join_retry_attempts.is_some() || cli.join_retry_timeout_secs.is_some())
            && !matches!(cli.mode, Mode::Connect | Mode::Ui)
        {
            bail!("--join-retry-* имеет смысл только с --connect/--ui");
        }
        if cli.record.is_some() && cli.mode != Mode::Ui {
            bail!(
                "--record работает только с GUI (запись ручной игры); \
                 без SDL доступен API max_app::qa::Recorder"
            );
        }
        // `--hd` is a presentation switch of the GUI window (`--ui`). The
        // headless modes and the direct `--connect --sdl` window do not build
        // the HD frame, so asking for it there would be a silent no-op.
        if cli.hd && cli.mode != Mode::Ui {
            bail!(
                "--hd/--hd-scale работают только в GUI (без флагов или --ui): \
                 остальные режимы headless, а прямой --connect --sdl рисует 1:1-окно"
            );
        }
        // `--aa` is the same kind of presentation switch as `--hd`: it changes
        // the HD frame of the GUI window only, so naming it in a headless mode
        // would be a silent no-op.
        if cli.aa.is_some() && cli.mode != Mode::Ui {
            bail!(
                "--aa работает только в GUI (без флагов или --ui): остальные режимы headless, \
                 а прямой --connect --sdl рисует 1:1-окно"
            );
        }
        // The glow is the same kind of output-layer switch as `--aa`: it changes
        // what the GUI window presents, so a headless mode would ignore it.
        if (cli.bloom.is_some()
            || cli.bloom_intensity.is_some()
            || cli.bloom_radius.is_some()
            || cli.bloom_flash_intensity.is_some()
            || cli.bloom_flash_radius.is_some()
            || cli.bloom_fuel_intensity.is_some())
            && cli.mode != Mode::Ui
        {
            bail!(
                "--bloom* работают только в GUI (без флагов или --ui): остальные режимы \
                 headless, а прямой --connect --sdl рисует 1:1-окно"
            );
        }
        // `--resolution` is the same kind of GUI-window switch as `--hd`: a
        // standard window target has no meaning in a headless mode.
        if cli.resolution.is_some() && cli.mode != Mode::Ui {
            bail!(
                "--resolution работает только в GUI (без флагов или --ui): остальные режимы \
                 headless, а прямой --connect --sdl рисует 1:1-окно"
            );
        }
        // The standard target is the exact window size: the legacy window
        // multiplier on top of it is a visible conflict, not a silent override.
        if let Some(target) = cli.resolution {
            if cli.window_scale.is_some() {
                bail!(
                    "--resolution {} нельзя сочетать с --scale: целевое разрешение уже задаёт \
                     точный размер окна — оставьте только один флаг",
                    target.label()
                );
            }

            if let Some(scale) = cli.hd_scale {
                if scale != target.render_scale().scale() {
                    bail!(
                        "--hd-scale {scale} не совпадает с --resolution {}: у этой цели \
                         S = {}",
                        target.label(),
                        target.render_scale().scale()
                    );
                }
            }

            if cli.hd && !target.render_scale().is_hd() {
                bail!(
                    "--hd требует HD-кадр, а разрешение {} работает при S = 1 (pixel-perfect)",
                    target.label()
                );
            }
        }

        cli.config.mode = match cli.mode {
            Mode::Demo => AppMode::Demo,
            Mode::NewGame => AppMode::NewGame,
            Mode::Connect => AppMode::Connect,
            Mode::Host => AppMode::Host,
            Mode::Ui => AppMode::Ui,
        };
        cli.config.save = cli.save.clone();
        cli.config.demo_turns = cli.turns.unwrap_or(5);

        // Default directories — from the repository root; if not set explicitly and
        // the relative path does not exist, try running from `game-client/`.
        if !data_dir_set && !cli.config.max_res.exists() {
            if let Some(root) = repository_root() {
                cli.config = cli.config.with_data_dir(root.join("origins/max-original"));
            }
        }
        // An explicit --patches disables the fallback: the client may deliberately point
        // to a nonexistent file, repeating the semantics of the C++ server (a missing
        // file gives an empty data_hash part in the handshake).
        if !assets_dir_set && !patches_explicit && !cli.config.patches_res.exists() {
            if let Some(root) = repository_root() {
                cli.config = cli.config.with_assets_dir(root.join("assets"));
            }
        }

        // Portable catalog (`distro-installers.md` §B): the data marker (`data/`
        // in an installed build, `origins/max-original/` in a checkout) is searched from
        // the executable directory, so the game reads and writes inside its own
        // catalog even when the working directory is foreign. Explicitly named
        // data paths (`--data-dir`/`--max-res`/`--palette`) keep priority.
        if !data_paths_explicit {
            let exe = std::env::current_exe().ok();
            let cwd = std::env::current_dir().ok();

            if let Some(catalog) =
                max_app::layout::detect(&cli.config, exe.as_deref(), cwd.as_deref())
            {
                cli.config = cli.config.with_catalog(&catalog);
            }
        }

        Ok(cli)
    }

    /// GUI (default mode, also `--ui`) requires the `sdl` feature — it is in
    /// default (`sdl-from-source`), so we get here only with a build using
    /// `--no-default-features`. Headless modes (`--demo`/`--new-game`/
    /// `--connect` without `--sdl`) do not require SDL.
    #[cfg(not(feature = "sdl"))]
    fn ensure_gui_available(&self) -> Result<()> {
        if self.mode == Mode::Ui {
            bail!(
                "GUI-режим (запуск без флагов или --ui) требует сборки с feature sdl \
                 (в default-features), а этот бинарь собран с --no-default-features: \
                 cargo run -p max_app (без --no-default-features)\n\
                 headless-режимы: --demo <save>, --new-game, --host, \
                 --connect <host> --join <game>"
            );
        }
        Ok(())
    }

    #[cfg(feature = "sdl")]
    fn ensure_gui_available(&self) -> Result<()> {
        Ok(())
    }

    fn new_game_config(&self) -> NewGameConfig {
        let mut config = NewGameConfig::p2_reference();

        config.planet = self.config.planet;
        if let Some(seed) = self.seed {
            config.seed = seed;
        }
        if let Some(raw) = self.raw {
            config.raw = ResourceLevel::new(raw).expect("level validated by CLI");
        }
        if let Some(fuel) = self.fuel {
            config.fuel = ResourceLevel::new(fuel).expect("level validated by CLI");
        }
        if let Some(gold) = self.gold {
            config.gold = ResourceLevel::new(gold).expect("level validated by CLI");
        }
        if let Some(derelicts) = self.derelicts {
            config.derelicts = ResourceLevel::new(derelicts).expect("level validated by CLI");
        }
        config.player_team = max_core::team::TeamId(self.config.team_slot);
        config.human_teams = vec![config.player_team];
        config.clans[self.config.team_slot as usize] = self.config.clan;

        config
    }
}

/// Log level from `MAX_LOG`/`RUST_LOG`.
///
/// `tracing-subscriber` is built without `env-filter`, so `RUST_LOG` by
/// itself does not work. For smoke logs (passing 52/54/45 and the relay)
/// we accept a simple level (`debug`, `trace`, …); `target=level` is also
/// accepted, but the target is ignored — the level is applied globally.
fn log_level() -> tracing_subscriber::filter::LevelFilter {
    for name in ["MAX_LOG", "RUST_LOG"] {
        let Ok(value) = std::env::var(name) else {
            continue;
        };
        let value = value.trim();
        if let Ok(level) = value.parse() {
            return level;
        }
        if let Some((_, level)) = value.rsplit_once('=') {
            if let Ok(level) = level.trim().parse() {
                return level;
            }
        }
    }
    tracing_subscriber::filter::LevelFilter::INFO
}

fn main() -> ExitCode {
    tracing_subscriber::fmt().with_max_level(log_level()).init();
    println!(
        "game-client {} — клиент M.A.X. (M4.2 HUD)",
        max_app::version::DISPLAY_VERSION
    );

    let result = Cli::parse().and_then(|cli| {
        // `--tracy` / `MAXBRH_TRACY`: before the first frame, so every loop
        // iteration of the run is already inside the trace.
        cli.start_tracy();
        run(cli)
    });

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("game-client: {error:#}");
            ExitCode::FAILURE
        }
    }
}

/// `MAXBRH_TRACY=1|true|yes|on` — the environment form of `--tracy`.
///
/// Same truthiness as `MAX_TICK_PROFILE` (`max_app::profile`): a value the user
/// did not mean as "on" (`0`, an empty string) keeps the client off.
fn tracy_env_enabled() -> bool {
    std::env::var("MAXBRH_TRACY")
        .map(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
        .unwrap_or(false)
}

fn run(cli: Cli) -> Result<()> {
    if cli.mode == Mode::Ui {
        return run_ui(&cli);
    }

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("tokio runtime")?;

    runtime.block_on(async move {
        match cli.mode {
            Mode::Demo => run_demo(&cli),
            Mode::NewGame => run_new_game(&cli),
            Mode::Connect => run_connect(&cli).await,
            Mode::Host => run_host(&cli).await,
            Mode::Ui => unreachable!("--ui разобран выше"),
        }
    })
}

/// `--demo <save> [--turns N]`: headless run of a save.
fn run_demo(cli: &Cli) -> Result<()> {
    let explicit = cli.save.is_some() || cli.config.save.is_some();
    let mut save = cli
        .save
        .clone()
        .or_else(|| cli.config.save.clone())
        .unwrap_or_else(|| PathBuf::from(DEFAULT_SAVE));

    // The default path is set from the repository root: we try the same file next to
    // MAX.RES (the data directory is already found). An explicitly given path is not substituted.
    if !explicit && !save.is_file() {
        if let Some(candidate) = cli
            .config
            .max_res
            .parent()
            .map(|dir| dir.join("SAVE1.CAM"))
            .filter(|candidate| candidate.is_file())
        {
            save = candidate;
        }
    }

    let mut app = App::new(cli.config.clone());
    let turns = cli.turns.unwrap_or(5);
    let digest = app
        .run_demo(&save, turns)
        .with_context(|| format!("demo: {}", save.display()))?;

    println!(
        "demo: save={} turns={} units={}",
        save.display(),
        turns,
        digest.units
    );
    println!("{digest}");

    Ok(())
}

/// `--new-game`: local map generation, frame in PPM (`--out`).
fn run_new_game(cli: &Cli) -> Result<()> {
    let mut app = App::new(cli.config.clone());

    if let Err(error) = app.init_assets() {
        bail!(
            "new-game требует данные игры ({}): {error:#}",
            cli.config.max_res.display()
        );
    }
    print_assets(app.assets().map(|assets| assets.report()).as_ref());

    let report = app.new_game(&cli.new_game_config())?;
    print_new_game(&report);

    // As in the original: at the start of the match the first combat-capable unit of the player
    // with a sprite is selected — then the `--new-game` frame immediately shows the portrait,
    // statistics and description rather than empty panels.
    let selected = app
        .state_ref()
        .unit_ids_in_order()
        .into_iter()
        .filter_map(|id| app.state_ref().unit(id))
        .find(|unit| {
            unit.team == app.player_team()
                && unit.hits > 0
                && app
                    .assets()
                    .is_some_and(|assets| assets.sprite(unit.unit_type).is_some())
        })
        .map(|unit| unit.id);

    if let Some(id) = selected {
        app.hud_mut().select(Some(id));
    }

    let (frame, stats) = app.render_frame_with_stats();
    println!(
        "frame: {}x{} rgba8 ({} байт), tiles={} units={} sprite={} marker={} team={:?}",
        frame.width(),
        frame.height(),
        frame.pixels().len(),
        stats.map_tiles,
        stats.units(),
        stats.units_drawn,
        stats.units_marker,
        app.state_ref().player_team()
    );

    if let Some(path) = &cli.out {
        write_ppm(path, &frame).with_context(|| format!("запись {}", path.display()))?;
        println!("ppm: {}", path.display());
    }

    println!("digest: {}", app.digest());

    Ok(())
}

/// `--connect <horizon> --join <game> [--sdl]`.
async fn run_connect(cli: &Cli) -> Result<()> {
    let mut app = App::new(cli.config.clone());
    let mut reconnect = ReconnectPolicy::default();
    if let Some(attempts) = cli.reconnect_attempts {
        reconnect.attempts = attempts;
    }
    if let Some(seconds) = cli.reconnect_timeout_secs {
        reconnect.timeout = Duration::from_secs(u64::from(seconds));
    }
    let options = NetworkOptions {
        game_id: cli.game_id.clone().unwrap_or_default(),
        password: cli.password.clone(),
        endpoint: cli.endpoint.clone(),
        max_turns: cli.turns.unwrap_or(0),
        reconnect,
        join_retry: join_retry_policy(cli),
        turn_wait: Duration::from_secs(u64::from(cli.turn_wait_secs.unwrap_or(0))),
        host_timeout: cli.host_timeout.unwrap_or(max_net::DEFAULT_HOST_TIMEOUT),
        ..NetworkOptions::default()
    };

    let report = if cli.sdl {
        connect_interactive(
            &mut app,
            &options,
            &cli.config,
            cli.window_scale,
            cli.fullscreen,
        )
        .await?
    } else {
        run_network(&mut app, &options).await?
    };

    print_network(&report);

    Ok(())
}

/// `--host [--listen <ip>] [--host-port <port>] [--min-players <n>] [--host-policy <p>]`.
///
/// H3: the host runs the ENet server, the server-side lobby (28…34) **and**
/// plays its own team through the same lockstep driver as a guest; `--turns N`
/// limits the number of turns of that match (`0` — until the match ends).
async fn run_host(cli: &Cli) -> Result<()> {
    let game = cli.new_game_config();
    let options = HostRunOptions {
        bind_ip: cli.listen.unwrap_or(Ipv4Addr::UNSPECIFIED),
        port: cli.host_port.unwrap_or(DEFAULT_HOST_PORT),
        host_name: cli.config.player_name.clone(),
        host_team: cli.config.team_slot.min(3),
        min_players: cli
            .min_players
            .map_or(DEFAULT_MIN_PLAYERS, |value| value as usize),
        policy: cli.host_policy.unwrap_or_default(),
        session: HostSessionSettings {
            planet: game.planet,
            seed: game.seed,
            raw: game.raw.value(),
            fuel: game.fuel.value(),
            gold: game.gold.value(),
            derelicts: game.derelicts.value(),
            start_gold: game.start_gold,
        },
        lobby_timeout: DEFAULT_HOST_LOBBY_TIMEOUT,
        max_turns: cli.turns.unwrap_or(0),
        host_timeout: cli.host_timeout.unwrap_or(max_net::DEFAULT_HOST_TIMEOUT),
        heartbeat: Duration::from_millis(u64::from(
            cli.host_heartbeat_ms
                .unwrap_or(DEFAULT_HEARTBEAT_PERIOD.as_millis() as u32),
        )),
    };

    println!(
        "host: слушаю {}:{} (min_players={}, policy={}, turns={})",
        options.bind_ip, options.port, options.min_players, options.policy, options.max_turns
    );

    let report = max_app::host::run_host(&cli.config, &options).await?;
    let settings = report.lobby.settings.as_ref();
    println!(
        "host: лобби=34 игроков={} (готовы {}) host_node={} team_nodes={:?} rng_seed={} world={} policy={}",
        report.status.remote_players + 1,
        report.status.ready_players,
        report.lobby.host_node,
        report.lobby.team_nodes,
        settings.map_or(0, |settings| settings.rng_seed),
        settings.map_or_else(String::new, |settings| settings.world_name.to_string()),
        report.policy
    );

    let game = &report.game;
    println!(
        "host-game: team={} ticks={} commands={} turns={} barrier_timeouts={} desyncs={} sent=[{}] recv=[{}]",
        game.local_team.0,
        game.ticks,
        game.commands_applied,
        game.turns_finished,
        game.barrier_timeouts,
        game.desyncs,
        game.sent.to_line(),
        game.received.to_line()
    );
    println!("digest: {}", game.digest);
    println!("shared: {}", game.shared.to_line());
    // H5: one line per desync audit (23/24/49); the report file is written by
    // the host into the process directory.
    for audit in &game.audits {
        println!("host-audit: {}", audit.to_line());
    }

    Ok(())
}

/// First-connection retry policy from the CLI (`--join-retry-*`).
fn join_retry_policy(cli: &Cli) -> JoinRetryPolicy {
    let mut policy = JoinRetryPolicy::default();
    if let Some(attempts) = cli.join_retry_attempts {
        policy.attempts = attempts;
    }
    if let Some(seconds) = cli.join_retry_timeout_secs {
        policy.timeout = Duration::from_secs(u64::from(seconds));
    }
    policy
}

fn print_assets(report: Option<&AssetsReport>) {
    let Some(report) = report else { return };

    println!(
        "assets: MAX.RES={} PATCHES.RES={} world={} ({}; {}x{}) sprites={} flics={}",
        report.max_res_entries,
        report.patches_res_entries,
        report.world,
        report.world_source,
        report.world_size.0,
        report.world_size.1,
        report.sprite_count(),
        report.flics
    );
    for sprite in &report.sprites {
        println!(
            "  sprite {:<10} type={:?} frames={} shadow={}",
            sprite.name, sprite.unit_type, sprite.frames, sprite.shadow_frames
        );
    }
    for warning in &report.warnings {
        println!("  warning: {warning}");
    }
}

fn print_new_game(report: &NewGameReport) {
    println!(
        "new-game: planet={:?} seed={} teams={} aliens={} start_units={} units={} surface_crc=0x{:04X} resources_crc=0x{:04X}",
        report.planet,
        report.seed,
        report.teams,
        report.aliens,
        report.start_units,
        report.units,
        report.surface_crc,
        report.resources_crc
    );
}

fn print_network(report: &NetworkReport) {
    println!(
        "network: game={} handshake={} lobby={} team={} ticks={} commands={} turns={} barrier_timeouts={} desyncs={} sent=[{}] recv=[{}] reconnects={} reconnect_attempts={} reconnect_pending_state={} join_attempts={} data_hash={}({})",
        report.game_id,
        report.handshake,
        report.lobby_complete,
        report.local_team.0,
        report.ticks,
        report.commands_applied,
        report.turns_finished,
        report.barrier_timeouts,
        report.desyncs,
        report.sent.to_line(),
        report.received.to_line(),
        report.reconnects,
        report.reconnect_attempts,
        report.reconnect_pending_state,
        report.join_attempts,
        &report.data_hash[..report.data_hash.len().min(8)],
        report.data_hash.len()
    );
    println!("digest: {}", report.digest);
    println!("shared: {}", report.shared.to_line());
    // H5: the desync audit round this guest took part in (if the CRC diverged).
    for audit in &report.audits {
        println!("audit: {}", audit.to_line());
    }
}

/// One SDL window input → the UI [`InputEvent`].
///
/// Left button — select/attack, right — move order/cancel (M4.3).
#[cfg(feature = "sdl")]
fn input_event(input: WindowInput) -> InputEvent {
    match input {
        WindowInput::Key(WindowKey::Escape) => InputEvent::Key(Key::Escape),
        WindowInput::Key(WindowKey::Enter) => InputEvent::Key(Key::Enter),
        WindowInput::Key(WindowKey::Tab) => InputEvent::Key(Key::Tab),
        WindowInput::Key(WindowKey::Backspace) => InputEvent::Key(Key::Backspace),
        WindowInput::Key(WindowKey::Up) => InputEvent::Key(Key::Up),
        WindowInput::Key(WindowKey::Down) => InputEvent::Key(Key::Down),
        WindowInput::Key(WindowKey::Left) => InputEvent::Key(Key::Left),
        WindowInput::Key(WindowKey::Right) => InputEvent::Key(Key::Right),
        WindowInput::Key(WindowKey::PageUp) => InputEvent::Key(Key::PageUp),
        WindowInput::Key(WindowKey::PageDown) => InputEvent::Key(Key::PageDown),
        WindowInput::Key(WindowKey::F1) => InputEvent::Key(Key::F1),
        WindowInput::Key(WindowKey::Char(character)) => InputEvent::Key(Key::Char(character)),
        WindowInput::Key(WindowKey::Alt(character)) => InputEvent::Key(Key::Alt(character)),
        WindowInput::Key(WindowKey::Other) => InputEvent::Key(Key::Other),
        WindowInput::MouseMove { x, y } => InputEvent::MouseMove(x, y),
        WindowInput::MouseClick { x, y } => InputEvent::MouseClick(x, y),
        WindowInput::MouseRelease { x, y } => InputEvent::MouseRelease(x, y),
        WindowInput::MouseRightClick { x, y } => InputEvent::RightClick(x, y),
        WindowInput::MouseWheel { notches } => InputEvent::MouseWheel(notches),
    }
}

/// SDL3 window: library frame → texture → screen.
#[cfg(feature = "sdl")]
struct WindowSink {
    window: max_render::SdlWindow,
}

#[cfg(feature = "sdl")]
impl max_app::net::FrameSink for WindowSink {
    /// The window-only sink has no input: `--connect --sdl` without the HUD.
    fn poll_input(&mut self, _app: &mut App<NetworkDispatcher>) -> bool {
        true
    }

    fn render(&mut self, app: &mut App<NetworkDispatcher>) -> bool {
        app.update_visual_units(1.0 / 60.0);
        let buffer = app.render_frame();
        // One drawn frame of the press feedback: this sink bypasses `Screen::render`.
        app.advance_button_press();

        // Presentation only: a hidden window is not drawn, the lockstep loop
        // keeps running (barriers/timers are not tied to focus).
        if self.window.should_present() {
            self.window
                .set_bloom_regions(bloom_regions_for_session(app));
            if let Err(error) = self.window.present(&buffer) {
                eprintln!("SDL: {error}");
                return false;
            }
        }

        // One Tracy frame per drawn loop iteration (no-op without `profile-tracy`).
        tracy_frame!();

        self.window.poll()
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

#[cfg(feature = "sdl")]
fn build_ui_runtime() -> Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("tokio runtime (UI)")
}

/// Which glow classes may seed the frame of `screen` (`bloom-design.md` §2.6).
///
/// The map classes (factory lights and flashes) are only trusted while the map
/// is visible without a UI overlay: modal dialogs, the unit command popup, the
/// reports window, the chat line and the panel info overlays all draw text or
/// icons over the map (the measured yellow `(255,255,0)` unit labels/circles are
/// the pale-yellow flash `+3`), so they turn the map classes off. The fuel bars
/// are only visible in the allocation, X-FER and cargo dialogs, so the fuel class
/// is on only there. Any other screen shows no target of the effect.
#[cfg(feature = "sdl")]
fn bloom_regions_for<D: Dispatcher>(screen: &Screen, app: &App<D>) -> max_render::BloomRegions {
    use max_render::BloomRegions;

    match screen {
        Screen::InSession { .. } => bloom_regions_for_session(app),
        Screen::PreGame(flow) => match flow.stage {
            max_app::pregame::PreGameStage::Mobilize(_) => BloomRegions::for_frame(false, true),
            _ => BloomRegions::none(),
        },
        _ => BloomRegions::none(),
    }
}

/// The classes of a plain session frame: the map unless a UI overlay is over it,
/// otherwise a fuel-bar dialog, otherwise nothing.
#[cfg(feature = "sdl")]
fn bloom_regions_for_session<D: Dispatcher>(app: &App<D>) -> max_render::BloomRegions {
    use max_render::BloomRegions;

    if app.alloc_menu().is_some() || app.transfer_menu().is_some() {
        return BloomRegions::for_frame(false, true);
    }

    let hud = app.hud();

    if app.unit_menu().is_some()
        || app.reports().is_some()
        || hud.chat.is_active()
        || panel_map_overlay(hud.panels)
    {
        return BloomRegions::none();
    }

    BloomRegions::for_frame(true, false)
}

/// The info toggles that draw text/icons over the map (`Panels`).
#[cfg(feature = "sdl")]
fn panel_map_overlay(panels: max_app::PanelState) -> bool {
    panels.survey
        || panels.status
        || panels.colors
        || panels.hits
        || panels.ammo
        || panels.range
        || panels.scan
        || panels.grid
        || panels.names
        || panels.lock
}

/// Presentation resources of the interactive window.
///
/// One owner for the SDL window, the HD layers and the buffers they draw into,
/// so a video setting chosen in the game's `Setup` dialog
/// (`max_app::preferences`) can rebuild exactly these resources while the
/// [`App`], the running session and the screen state stay untouched
/// (presentation only).
///
/// The window shows the game frame itself — no chrome is added above it: in the
/// pixel-perfect mode the presented image is the byte-for-byte 640×480 frame
/// `Screen::render` produced, in HD it is the `640·S × 480·S` HD frame.
///
/// `aa` is the **output-layer** anti-aliasing mode of the window
/// (`docs/development/gpu-aa-design.md`), not a render factor: the HD
/// frame is always built at `R = S` ([`Self::hd_buffer`]), and
/// [`max_render::SdlWindow`] applies FXAA (or the Canvas fallback) on the way to
/// the screen.
#[cfg(feature = "sdl")]
struct WindowPresentation {
    /// SDL window; recreated on a resolution change, never on a state change.
    window: max_render::SdlWindow,
    /// The running render scale (`S = 1` for [`max_render::RenderScale::PixelPerfect`]).
    render_scale: max_render::RenderScale,
    /// Auto mode: `S` follows the window (`adaptive-scale.md`); an explicit
    /// launch switch or a `Setup` choice turns this off.
    auto_scale: bool,
    /// Requested output-layer anti-aliasing mode (`Off` at `S = 1`); kept so a
    /// temporary `S = 1` from the adaptive rule can restore it in HD.
    aa: AaMode,
    /// Requested factory-light glow (`bloom-design.md`); kept so a temporary
    /// `S = 1` from the adaptive rule can restore it in HD.
    bloom: max_render::BloomSettings,
    /// HD layers of the current scale; `None` in pixel-perfect (nothing loaded).
    hd: Option<max_app::HdPresenter>,
    /// `640·S × 480·S` game frame built for the HD presentation.
    hd_buffer: max_render::buffer::RgbaBuffer,
    /// Logical **game** frame size (640×480 in the client; `--width/--height` otherwise).
    base_size: (u32, u32),
    /// HD asset root, reused when a resolution change reloads the HD layers.
    remaster_root: PathBuf,
    /// Interface draws recorded while the 1:1 screen was rendered (non-session
    /// screens); consumed by [`Self::render_hd`].
    ui_capture: Option<max_render::hd_ui::HdUiCapture>,
    /// Vulkan adapters SDL reported (`probe_gpu_adapters`): the list the `Setup`
    /// dialog offers. `None` — not probed yet (an `aa = Off` run creates no GPU
    /// device until the dialog asks for the names); `Some(empty)` — probed, no
    /// Vulkan device.
    gpu_adapters: Option<max_render::GpuAdapters>,
    /// Requested GPU adapter (`display.gpu_adapter` / the `Setup` dialog);
    /// `None` — `Auto`, SDL's own choice.
    gpu_adapter: Option<String>,
}

#[cfg(feature = "sdl")]
impl WindowPresentation {
    /// Opens the window at `resolution` (a standard target) or at `render_scale`
    /// (the legacy `--hd-scale` rule) and loads the HD layers of that scale.
    ///
    /// With `auto_scale` (no presentation switch named at launch) the initial
    /// `render_scale` is only a placeholder: the multiplier is re-measured from
    /// the real drawable after the window (and a possible fullscreen
    /// transition) exists, before the HD layers are resolved.
    #[allow(clippy::too_many_arguments)]
    fn new(
        title: &str,
        base_size: (u32, u32),
        resolution: Option<TargetResolution>,
        render_scale: max_render::RenderScale,
        aa: AaMode,
        bloom: max_render::BloomSettings,
        gpu_adapter: Option<String>,
        window_scale: Option<u32>,
        fullscreen: bool,
        auto_scale: bool,
        remaster_root: PathBuf,
        assets: Option<&max_app::Assets>,
    ) -> Result<Self> {
        let frame_size = base_size;
        let mut render_scale = render_scale;
        let mut window = match resolution {
            Some(target) => max_render::SdlWindow::new_with_resolution(
                title,
                frame_size.0,
                frame_size.1,
                target,
            ),
            None => max_render::SdlWindow::new_with_render_scale(
                title,
                frame_size.0,
                frame_size.1,
                render_scale,
                window_scale,
            ),
        }
        .map_err(|error| anyhow!("{error}"))?;

        if fullscreen {
            // Presentation only: the 640×480 frame is unchanged, the geometry is
            // recomputed for the display (task 1.4.2).
            if let Err(error) = window.set_fullscreen(true) {
                eprintln!("UI: полноэкранный режим недоступен ({error}); окно остаётся оконным");
            }
        }

        if auto_scale {
            render_scale = choose_auto_scale(&mut window, render_scale);
        }

        // `S = 1` has no HD geometry to anti-alias: the mode is forced off so
        // the pixel-perfect frame stays byte-for-byte. The glow follows the same
        // rule (`bloom-design.md` §4.3).
        let aa = if render_scale.is_hd() {
            aa
        } else {
            AaMode::Off
        };
        let bloom = bloom.for_scale(render_scale);

        window.set_aa(aa);
        window.set_bloom(bloom);

        // GPU adapter (`display.gpu_adapter`, `gpu-aa-design.md`): the AA device
        // is a Vulkan device, and SDL 3.5 lets the application choose only the
        // adapter's power class. A requested **name** is resolved to its class
        // here, which needs the probe; `auto` and a class token do not, so an
        // `aa = Off` run creates no GPU device at all (the probe runs lazily
        // when the `Setup` dialog first needs the names).
        // `auto` (and an absent key) is not a request: it keeps SDL's default
        // class and needs no probe.
        let gpu_adapter = max_render::requested_adapter(gpu_adapter.as_deref()).map(str::to_string);
        let mut gpu_adapters = None;
        let resolution = match gpu_adapter.as_deref() {
            None => max_render::GpuAdapterResolution {
                class: max_render::GpuAdapterClass::HighPerformance,
                requested: None,
                fell_back: false,
            },
            Some(value) if max_render::GpuAdapterClass::parse(value).is_some() => {
                max_render::GpuAdapterResolution {
                    class: max_render::GpuAdapterClass::parse(value)
                        .unwrap_or(max_render::GpuAdapterClass::HighPerformance),
                    requested: Some(value.to_string()),
                    fell_back: false,
                }
            }
            Some(name) => {
                let adapters = probe_gpu_adapters(&mut window);
                let resolution = adapters.resolve(Some(name));
                gpu_adapters = Some(adapters);

                resolution
            }
        };
        window.set_gpu_adapter(resolution.class);

        if resolution.fell_back {
            eprintln!(
                "UI: GPU-адаптер {} недоступен — выбран адаптер по умолчанию ({})",
                gpu_adapter.as_deref().unwrap_or("auto"),
                gpu_adapters
                    .as_ref()
                    .and_then(|adapters| adapters.name_of(resolution.class))
                    .unwrap_or("SDL выбирает сам")
            );
        }

        match gpu_adapters.as_ref() {
            Some(adapters) => println!(
                "UI: GPU-адаптер AA-пути: {} ({}; запрошено {}; найдено: high-performance = {}, \
                 low-power = {})",
                adapters.name_of(resolution.class).unwrap_or("выбор SDL"),
                resolution.class.label(),
                gpu_adapter.as_deref().unwrap_or("auto"),
                adapters.high().unwrap_or("-"),
                adapters.low().unwrap_or("-")
            ),
            None => println!(
                "UI: GPU-адаптер AA-пути: {} (запрошено {})",
                resolution.class.label(),
                gpu_adapter.as_deref().unwrap_or("auto")
            ),
        }

        let hd = load_hd_presenter(assets, render_scale, &remaster_root);
        log_hd_mode(render_scale, &window, &remaster_root, hd.as_ref());
        log_aa_mode(render_scale, aa);
        log_bloom_mode(render_scale, bloom);

        let mut presentation = Self {
            window,
            render_scale,
            auto_scale,
            aa,
            bloom,
            hd,
            hd_buffer: max_render::buffer::RgbaBuffer::new(1, 1),
            base_size,
            remaster_root,
            ui_capture: None,
            gpu_adapters,
            gpu_adapter,
        };

        presentation.resize_buffers();

        Ok(presentation)
    }

    /// Whether the HD presentation is active (`S > 1`).
    fn is_hd(&self) -> bool {
        self.render_scale.is_hd()
    }

    /// (Re)allocates the HD frame buffer for the current `S`.
    ///
    /// A resolution change lands here; it reopens neither the OS window nor the
    /// GPU device (the latter only when the window is recreated). The buffer is
    /// at `S`: anti-aliasing does not change it.
    fn resize_buffers(&mut self) {
        let scale = self.render_scale.scale();

        self.hd_buffer =
            max_render::buffer::RgbaBuffer::new(self.base_size.0 * scale, self.base_size.1 * scale);
    }

    /// The video setting the window currently runs (rendered into the `Setup`
    /// dialog rows).
    ///
    /// The target is the one the window was opened at, or — after a legacy
    /// `--scale`/`--hd-scale` launch or a manual resize — the standard target of
    /// the current point size (else of the running `S`). The dialog therefore
    /// always shows a real standard target; a choice applies it fully.
    fn video_choice(&self) -> max_app::settings::VideoChoice {
        let target = match self.window.resolution() {
            Some(target) if target.size() == self.window.size() => Some(target),
            _ => TargetResolution::from_size(self.window.size().0, self.window.size().1)
                .or_else(|| self.window.resolution())
                .or_else(|| Some(TargetResolution::for_render_scale(self.render_scale))),
        }
        .unwrap_or(TargetResolution::R640x480);

        let mut choice = max_app::settings::VideoChoice::new_target(target, self.window.aa());
        // The glow is part of the video rows (`Glow*`), so the dialog shows the
        // one the window really runs (off at `S = 1` by construction).
        choice.bloom = self.window.bloom();

        choice
    }

    /// Requests the factory-light glow of the presentation
    /// (`Setup → Glow*`, `display.bloom`), without reopening the window.
    ///
    /// Presentation only: the [`App`]/session/screen state, the frame bytes and
    /// the snapshot/CRC are untouched — the glow is an output-layer pass of
    /// [`max_render::SdlWindow`], so it only changes what the window shows. At
    /// `S = 1` the effect is forced off (`bloom-design.md` §4.3): the
    /// pixel-perfect frame and its golden stay byte-for-byte.
    fn set_bloom(&mut self, requested: max_render::BloomSettings) {
        if !self.is_hd() {
            if requested.is_on() {
                println!(
                    "UI: свечение недоступно при разрешении 1:1 (S=1) — остаётся off \
                     (golden 1:1 байт-в-байт)"
                );
            }

            self.bloom = max_render::BloomSettings::off();
            self.window.set_bloom(self.bloom);

            return;
        }

        self.bloom = requested;
        self.window.set_bloom(requested);
        log_bloom_mode(self.render_scale, self.window.bloom());
    }

    /// Switches the anti-aliasing mode without reopening the window
    /// (`Setup → Antialiasing`).
    ///
    /// Presentation only: the [`App`]/session/screen state is untouched and no
    /// buffer is reallocated — `aa` is applied by the output layer, so the frame
    /// is the same bytes whatever the mode is. In pixel-perfect the mode is
    /// forced to [`AaMode::Off`] — `S = 1` has no HD frame to smooth.
    fn set_aa(&mut self, requested: AaMode) {
        if !self.is_hd() {
            if !requested.is_off() {
                println!("UI: сглаживание доступно только в HD-режиме (S > 1) — остаётся off");
            }

            self.aa = AaMode::Off;
            self.window.set_aa(AaMode::Off);

            return;
        }

        self.aa = requested;
        self.window.set_aa(requested);
        log_aa_mode(self.render_scale, self.window.aa());
    }

    /// The Vulkan adapters the `Setup` dialog offers, by name.
    ///
    /// Probes on the first call (two short device creations) and caches the
    /// result on the window and here: an `aa = Off` run never creates a GPU
    /// device before the dialog asks for the list.
    pub fn gpu_adapter_names(&mut self) -> Vec<String> {
        self.ensure_gpu_adapters().names()
    }

    /// Whether the adapter probe already ran (`Some`, possibly empty).
    pub fn gpu_adapters_known(&self) -> bool {
        self.gpu_adapters.is_some()
    }

    /// The probe result, running the probe on the first call.
    fn ensure_gpu_adapters(&mut self) -> &max_render::GpuAdapters {
        if self.gpu_adapters.is_none() {
            self.gpu_adapters = Some(probe_gpu_adapters(&mut self.window));
        }

        self.gpu_adapters
            .as_ref()
            .expect("the probe was just filled in")
    }

    /// The requested GPU adapter: a reported name, a class token, or `None` for
    /// `Auto` (SDL's default).
    pub fn gpu_adapter(&self) -> Option<String> {
        self.gpu_adapter.clone()
    }

    /// The name of the adapter the AA device really runs on, if a GPU device was
    /// created already (`None` while `aa = Off` or before the first GPU frame).
    pub fn gpu_adapter_name(&self) -> Option<String> {
        self.window.gpu_adapter_name().map(str::to_string)
    }

    /// Applies a GPU adapter choice and persists it in `settings.jsonc`
    /// (`Setup → GPU adapter`, `display.gpu_adapter`).
    ///
    /// Presentation only: the running frame, the session and the simulation are
    /// untouched. The device of the AA path is dropped now
    /// ([`max_render::SdlWindow::set_gpu_adapter`]) and recreated on the chosen
    /// adapter by the next frame. An unknown adapter falls back to SDL's default
    /// with a visible log line; the requested value is still written to the file,
    /// so a machine that temporarily lacks the adapter keeps the setting.
    fn apply_gpu_adapter(
        &mut self,
        requested: Option<String>,
        settings_path: Option<&std::path::Path>,
    ) -> Result<(), String> {
        let adapters = self.ensure_gpu_adapters().clone();
        let resolution = adapters.resolve(requested.as_deref());

        if resolution.fell_back {
            eprintln!(
                "UI: GPU-адаптер {} недоступен — выбран адаптер по умолчанию ({})",
                requested.as_deref().unwrap_or("auto"),
                adapters
                    .name_of(resolution.class)
                    .unwrap_or("SDL выбирает сам")
            );
        }

        self.window.set_gpu_adapter(resolution.class);
        self.gpu_adapter = requested.clone();

        if let Some(path) = settings_path {
            if let Err(error) = max_app::save_gpu_adapter(path, requested.as_deref()) {
                eprintln!(
                    "UI: не удалось сохранить display.gpu_adapter в {}: {error}",
                    path.display()
                );
            }
        }

        println!(
            "UI: GPU-адаптер {} — устройство AA будет создано на {} (S={})",
            requested.as_deref().unwrap_or("auto"),
            adapters
                .name_of(resolution.class)
                .unwrap_or("адаптере по умолчанию SDL"),
            self.render_scale.scale()
        );

        Ok(())
    }

    /// Re-evaluates the adaptive `S` after a resize or a fullscreen transition
    /// and switches the presentation **in place** when it differs.
    ///
    /// Presentation only (`adaptive-scale.md`): the OS window, the session and
    /// the screen state are untouched; the HD layers of the new scale are
    /// reloaded (the same path as [`Self::apply_video`]) and the
    /// `640·S × 480·S` frame buffer is reallocated. A no-op in explicit mode,
    /// while the rule keeps the current multiplier, and while the drawable is
    /// not measurable (see below).
    fn sync_auto_scale(&mut self, assets: Option<&max_app::Assets>) -> bool {
        if !self.auto_scale {
            return false;
        }

        let (output_w, output_h) = self.window.output_size();

        // A minimized/occluded window can report a zero drawable for a moment.
        // That is not a resize: measuring it would pick `S = 1` and reload the
        // HD layers, and the restore would reload them back — a visible stall
        // without any user resize. Keep the running multiplier instead.
        if output_w == 0 || output_h == 0 {
            return false;
        }

        let chosen = max_render::adaptive_scale_for_window(output_w, output_h);

        if chosen == self.render_scale {
            return false;
        }

        let previous = self.render_scale;
        self.window.set_render_scale(chosen);
        self.render_scale = chosen;
        // `S = 1` has no HD geometry to smooth; the requested mode comes back
        // with the HD frame. The glow follows the same rule (`bloom-design.md`
        // §4.3) — its requested strength and radius survive the detour.
        self.window
            .set_aa(if chosen.is_hd() { self.aa } else { AaMode::Off });
        self.window.set_bloom(self.bloom.for_scale(chosen));
        self.hd = load_hd_presenter(assets, chosen, &self.remaster_root);
        self.ui_capture = None;
        self.resize_buffers();

        let content = self.window.geometry().content_rect();

        println!(
            "UI: адаптивный масштаб {} -> {} на лету (окно {}x{} пикселей, кадр {}x{}, \
             контент {}x{})",
            previous.label(),
            chosen.label(),
            output_w,
            output_h,
            chosen.render_size().0,
            chosen.render_size().1,
            content.width,
            content.height
        );
        log_hd_mode(chosen, &self.window, &self.remaster_root, self.hd.as_ref());
        log_aa_mode(chosen, self.window.aa());
        log_bloom_mode(chosen, self.window.bloom());

        true
    }

    /// Starts recording the `MAX.RES` interface pictures of a 1:1 screen render
    /// (`S > 1` only; pixel-perfect records nothing).
    fn begin_ui_capture(&mut self) {
        self.ui_capture = None;

        let Some(hd) = self.hd.as_ref() else {
            return;
        };

        if let Some(registry) = hd.ui_registry() {
            max_render::hd_ui::capture_begin(registry);
        }
    }

    /// Ends the interface capture of a 1:1 screen render.
    fn end_ui_capture(&mut self) {
        self.ui_capture = max_render::hd_ui::capture_end();
    }

    /// Builds the HD frame of `screen` into [`Self::hd_buffer`] (no-op in the
    /// pixel-perfect mode).
    ///
    /// A match frame is rendered natively at `640·S × 480·S`
    /// ([`max_app::ui::render_session_hd`]); every other screen — the menu, a
    /// dialog, the "connecting" frame — is the nearest `×S` upscale of its 1:1
    /// picture, the per-asset fallback of `remaster-hd.md` §R5.
    ///
    /// The frame does not depend on the anti-aliasing mode: that is the output
    /// layer's job (`gpu-aa-design.md`).
    fn render_hd<D: Dispatcher>(
        &mut self,
        screen: &Screen,
        view: ScreenView<'_, D>,
        frame: &max_render::buffer::RgbaBuffer,
    ) where
        App<D>: SessionLocal,
    {
        let factor = self.render_scale.scale();
        let Some(presenter) = self.hd.as_mut() else {
            return;
        };

        if matches!(screen, Screen::InSession { .. }) && view.app.is_some() {
            max_app::ui::render_session_hd(&mut self.hd_buffer, view, presenter);
        } else if self.hd_buffer.width() == frame.width() * factor
            && self.hd_buffer.height() == frame.height() * factor
        {
            let upscaled =
                max_render::upscale_nearest(frame, self.hd_buffer.width(), self.hd_buffer.height());

            self.hd_buffer
                .pixels_mut()
                .copy_from_slice(upscaled.pixels());
        }

        // Non-session screens: replace the upscaled palette interface pictures of
        // the recorded 1:1 layer with their HD textures (per-asset fallback).
        if let Some(capture) = self.ui_capture.take() {
            if let Some(hd) = self.hd.as_mut() {
                hd.apply_ui_capture(&mut self.hd_buffer, frame, &capture, factor);
            }
        }
    }

    /// Presents the game frame.
    ///
    /// The frame (`frame`, 640×480 at `S = 1`, `640·S × 480·S` in HD) is handed
    /// to the window **unchanged**: there is no window chrome and no composition,
    /// so the presented bytes are the bytes the game drew. The anti-aliasing
    /// (`Setup → Antialiasing`) belongs to [`max_render::SdlWindow`] and is
    /// applied to exactly these bytes: `aa = Off` stays the historical upload.
    fn present(
        &mut self,
        frame: &max_render::buffer::RgbaBuffer,
        bloom_regions: max_render::BloomRegions,
    ) -> Result<()> {
        // The zone covers the whole output step: the HD/1:1 frame choice plus the
        // upload/GPU pass in `max_render::SdlWindow::present` (Canvas upload or
        // the FXAA pass + blit). Presentation only — never part of the simulation.
        tracy_zone!("present");

        // Which glow classes may seed this frame (`bloom-design.md` §2.6): the
        // map classes are off while a UI overlay covers the map, the fuel class
        // is on only in its dialogs.
        self.window.set_bloom_regions(bloom_regions);

        // The HD frame is built in `hd_buffer`; in pixel-perfect it is `frame`.
        let game_frame = match self.hd.as_ref() {
            Some(_) => &self.hd_buffer,
            None => frame,
        };

        self.window
            .present(game_frame)
            .map_err(|error| anyhow!("{error}"))
    }

    /// Rebuilds the window and the render target for a `Setup` video choice.
    ///
    /// A dialog choice is explicit, so it also stops the adaptive rule
    /// (`adaptive-scale.md`) for the rest of the run: the selected target and
    /// its `S` are what the window presents until the next launch.
    ///
    /// Presentation only: the logical 640×480 coordinates, the [`App`] state,
    /// the session and the screen machine are untouched. The standard target
    /// [`VideoChoice::resolution`] fixes the point size of the window and its
    /// render scale; the HD layers are reloaded for the new `S`, the
    /// anti-aliasing mode is dropped when the new scale is `S = 1` and the frame
    /// buffers are resized. A failure leaves the current window in place.
    ///
    /// The OS window is swapped through
    /// [`max_render::SdlWindow::reopen_with_resolution`] and **not** through the
    /// constructor: SDL3 allows only one `EventPump` alive at a time, so building
    /// a second `SdlWindow` next to the running one fails with "an `EventPump`
    /// instance is already alive" and leaves the old mode on screen.
    fn apply_video(
        &mut self,
        video: max_app::settings::VideoChoice,
        assets: Option<&max_app::Assets>,
    ) -> Result<()> {
        let target = video.resolution;
        let scale = target.render_scale();

        // A `Setup` choice is explicit: it fixes the target and its `S` and
        // stops the adaptive rule for the rest of the run (`adaptive-scale.md`).
        self.auto_scale = false;

        // The window already presents this target (same point size, same `S`):
        // only the anti-aliasing mode may differ, and the caller sets it.
        if self.window.size() == target.size() && self.render_scale == scale {
            return Ok(());
        }

        self.window
            .reopen_with_resolution(target)
            .map_err(|error| anyhow!("{error}"))?;

        self.render_scale = scale;
        // `S = 1` has no HD geometry to smooth and no HD frame to glow: the
        // pixel-perfect frame stays byte-for-byte, so both are dropped with the
        // HD layers (`bloom-design.md` §4.3).
        if !scale.is_hd() {
            self.window.set_aa(AaMode::Off);
            self.window.set_bloom(max_render::BloomSettings::off());
        }
        self.hd = load_hd_presenter(assets, scale, &self.remaster_root);
        self.ui_capture = None;
        self.resize_buffers();

        let (width, height) = self.base_size;
        let (window_width, window_height) = self.window.size();

        println!(
            "UI: разрешение переключено на {} (S={}) — кадр {width}x{height}, \
             окно {window_width}x{window_height} точек",
            target.label(),
            scale.label()
        );
        log_hd_mode(scale, &self.window, &self.remaster_root, self.hd.as_ref());
        log_aa_mode(scale, self.window.aa());
        log_bloom_mode(scale, self.window.bloom());

        Ok(())
    }
}

/// HD layers of `scale`; `None` in pixel-perfect (nothing is loaded then).
#[cfg(feature = "sdl")]
fn load_hd_presenter(
    assets: Option<&max_app::Assets>,
    scale: max_render::RenderScale,
    root: &std::path::Path,
) -> Option<max_app::HdPresenter> {
    if !scale.is_hd() {
        return None;
    }

    Some(match assets {
        Some(assets) => max_app::HdPresenter::load(assets, scale, root),
        None => max_app::HdPresenter::empty(scale),
    })
}

/// Adaptive `S` of the window's current drawable, applied in place.
///
/// The rule (`adaptive-scale.md`) measures the 4:3 content area of the drawable
/// and picks the largest multiplier that covers it 1:1 or as a downscale. The
/// OS window is kept exactly as it is (size, position, fullscreen state); only
/// the frame layout changes. Returns the multiplier the window now runs.
#[cfg(feature = "sdl")]
fn choose_auto_scale(
    window: &mut max_render::SdlWindow,
    current: max_render::RenderScale,
) -> max_render::RenderScale {
    let (output_w, output_h) = window.output_size();
    let chosen = max_render::adaptive_scale_for_window(output_w, output_h);

    if chosen == current {
        return current;
    }

    window.set_render_scale(chosen);

    let content = window.geometry().content_rect();

    println!(
        "UI: адаптивный масштаб {} -> {} (окно {}x{} пикселей, кадр {}x{}, контент {}x{})",
        current.label(),
        chosen.label(),
        output_w,
        output_h,
        chosen.render_size().0,
        chosen.render_size().1,
        content.width,
        content.height
    );

    chosen
}

/// One line with the resolved HD layer counts and VRAM (diagnostics).
#[cfg(feature = "sdl")]
fn log_hd_mode(
    scale: max_render::RenderScale,
    window: &max_render::SdlWindow,
    root: &std::path::Path,
    presenter: Option<&max_app::HdPresenter>,
) {
    let Some(presenter) = presenter else {
        return;
    };
    let stats = presenter.stats();

    println!(
        "UI: HD-режим {} (кадр {}x{}, окно {}x{} точек), remaster={} — \
         тайлы={} спрайты={} тени={} хром={} шрифты={}, VRAM {:.1} MiB",
        scale.label(),
        scale.render_size().0,
        scale.render_size().1,
        window.size().0,
        window.size().1,
        root.display(),
        stats.hd_tiles,
        stats.hd_sprites,
        stats.hd_shadows,
        stats.hd_chrome,
        stats.hd_fonts,
        stats.total_mib()
    );
}

/// One line with the resolved anti-aliasing mode of the output layer
/// (diagnostics, `gpu-aa-design.md`).
#[cfg(feature = "sdl")]
fn log_aa_mode(scale: max_render::RenderScale, aa: AaMode) {
    if !scale.is_hd() {
        return;
    }

    let (width, height) = scale.render_size();

    match aa {
        AaMode::Off => println!(
            "UI: сглаживание off — кадр {width}x{height} выводится через Canvas (1:1 по пикселям)"
        ),
        AaMode::Fxaa => println!(
            "UI: сглаживание fxaa — один проход FXAA на кадре {width}x{height}, затем blit в окно (GPU, Vulkan/SPIR-V)"
        ),
        AaMode::Smaa => println!(
            "UI: сглаживание smaa — три прохода SMAA (края → веса → смешивание) на кадре \
             {width}x{height}, затем blit в окно (GPU, Vulkan/SPIR-V)"
        ),
    }
}

/// One line with the resolved factory-light glow of the output layer
/// (diagnostics, `bloom-design.md`).
#[cfg(feature = "sdl")]
fn log_bloom_mode(scale: max_render::RenderScale, bloom: max_render::BloomSettings) {
    if !scale.is_hd() {
        return;
    }

    let (width, height) = scale.render_size();

    if bloom.is_on() {
        println!(
            "UI: свечение on — маски {w}x{h} (¼ кадра {width}x{height}), база {} лог. px/{}% и \
             {} тапов, вспышка {} лог. px/{}% и {} тапов, топливо {}% (GPU, Vulkan/SPIR-V; \
             bloom-design.md)",
            bloom.radius,
            bloom.intensity_percent,
            bloom.taps(scale.scale()),
            bloom.flash_radius,
            bloom.flash_intensity_percent,
            bloom.flash_taps(scale.scale()),
            bloom.fuel_intensity_percent,
            w = width / max_render::BLOOM_DOWNSCALE,
            h = height / max_render::BLOOM_DOWNSCALE,
        );
    } else {
        println!(
            "UI: свечение off — кадр {width}x{height} без пост-прохода блума \
             (гейт байт-в-байт)"
        );
    }
}

/// Probes the Vulkan adapters of the presentation device (`gpu-aa-design.md`).
///
/// One device creation per power class; a machine without a working Vulkan device
/// yields an empty list (the `Setup` dialog then offers `Auto` only) and one log
/// line — the launch itself never fails on it.
#[cfg(feature = "sdl")]
fn probe_gpu_adapters(window: &mut max_render::SdlWindow) -> max_render::GpuAdapters {
    match window.probe_gpu_adapters() {
        Ok(adapters) => adapters,
        Err(error) => {
            eprintln!(
                "UI: список GPU-адаптеров недоступен ({error}) — используется адаптер по умолчанию \
                 SDL"
            );

            max_render::GpuAdapters::default()
        }
    }
}

/// Loads the `Introduction` captions (C3).
///
/// The oracle reads the `INTROSUB` resource (an ASCIIZ file name) and opens the JSON
/// document next to the game data (`moviesubtitle.cpp:74-100`). Game directories without
/// the resource fall back to `<mve stem>.json` next to `MAX.RES` (the port's asset layout,
/// e.g. `maxint.json`). Every failure is a note for the status line/log — the movie simply
/// plays without captions.
#[cfg(feature = "sdl")]
fn load_intro_subtitles(
    assets: &max_app::Assets,
    data_dir: &std::path::Path,
    notes: &mut Vec<String>,
) -> Option<SubtitleTrack> {
    let mut failure = match SubtitleTrack::load(&assets.max_res, data_dir, DEFAULT_LANGUAGE) {
        Ok(track) => {
            println!(
                "UI: субтитры: {} — {} реплик из {}",
                track.language(),
                track.len(),
                track
                    .source()
                    .map(|path| path.display().to_string())
                    .unwrap_or_default()
            );

            return Some(track);
        }
        Err(error) => error,
    };

    // Sidecar next to the movie (the oracle's asset directory layout): `maxint.json`.
    let sidecar = assets.intro_mve.as_ref().and_then(|path| {
        let candidate = path.with_extension("json");

        candidate.is_file().then_some(candidate)
    });

    if let Some(path) = sidecar {
        match SubtitleTrack::load_file(&path, DEFAULT_LANGUAGE) {
            Ok(track) => {
                println!(
                    "UI: субтитры: {} — {} реплик из {} (файл рядом с MAX.RES)",
                    track.language(),
                    track.len(),
                    path.display()
                );

                return Some(track);
            }
            Err(error) => failure = error,
        }
    }

    notes.push(format!("субтитры: {failure} — без субтитров"));

    None
}

/// Plays the story-screen music (`StoryBlock::music`, `menu.cpp:803-805`) and
/// returns the visible status line (fallback diagnostics or empty).
#[cfg(feature = "sdl")]
fn start_story_music(
    music: &mut MusicDirector,
    audio: &mut AudioPlayer,
    story: &mut StoryScreen,
) -> String {
    if let Some(tag) = story.music().map(str::to_string) {
        if !music.play_story(&tag, audio) {
            let reason = music
                .last_error()
                .map(str::to_string)
                .unwrap_or_else(|| "the track is unavailable".to_string());
            story.note_music_error(&tag, &reason);
            eprintln!("UI: story music: {tag} — {reason}");
        }
    }

    story.status_line()
}

/// Queued UI sounds ([`max_app::sfx::Sfx`]) → the audio player.
///
/// Voices follow `disable_voice`, effects `disable_fx`/volume — the split C++
/// `SoundManager::PlaySfx` makes for the two sound families. Called per input
/// event and once per frame: a sound queued by frame-level code (the panel
/// animation of `MenuLandingSequence`) is played in its own frame, not on the next
/// key press.
#[cfg(feature = "sdl")]
fn play_ui_sounds(app: &mut App, audio: &mut AudioPlayer) {
    for sfx in app.take_sounds() {
        let enabled = if sfx.is_voice() {
            app.preferences().voice_enabled()
        } else {
            app.sound_enabled()
        };

        if enabled {
            let _ = audio.play_once(sfx.tag());
        }
    }
}

/// Resumes the driver action kept aside when the story screen opened
/// (`menu.cpp:514-545`, `2096-2098`).
#[cfg(feature = "sdl")]
fn finish_story_screen(
    screen: &mut Screen,
    story_next: &mut Option<StoryContinuation>,
    active_mission: &mut Option<max_assets::MissionDescriptor>,
    app: &mut App,
    ctx: &mut UiContext,
    music: &mut MusicDirector,
) {
    music.end_story();

    match story_next.take() {
        Some(StoryContinuation::EnterSession) => {
            *screen = Screen::InSession {
                request: SessionRequest {
                    game_id: "local".to_string(),
                    password: None,
                },
            };
            // The scenario intro movie runs before the match interface in C++
            // (`GameManager_PlayScenarioIntro` → `GameManager_LandingSequence.OpenPanel()`,
            // `game_manager.cpp:1888-1907`), so the panel opens when the story ends.
            app.open_panel();
            ctx.status.clear();
        }
        Some(StoryContinuation::LeaveSession) | None => {
            *screen = Screen::MainMenu;
            *active_mission = None;
            // `menu.cpp:518-545`: a won campaign mission advances the progression at
            // the point the oracle returns to the main menu (after the story).
            app.leave_local_game();
            ctx.preferences = app.preferences().clone();
            ctx.status = "Left the session".to_string();
        }
    }
}

/// Leaves the match screen: the victory/defeat story after a game over
/// (`menu.cpp:495-512`), otherwise straight back to the main menu.
///
/// The driver calls it either at once or — for a match whose panel is open — after
/// the `MenuLandingSequence::ClosePanel` animation
/// (`game_manager.cpp:2013`, `menulandingsequence.cpp:141`).
#[cfg(feature = "sdl")]
fn leave_session(
    app: &mut App,
    ctx: &mut UiContext,
    music: &mut MusicDirector,
    screen: &mut Screen,
    story_next: &mut Option<StoryContinuation>,
    active_mission: &mut Option<max_assets::MissionDescriptor>,
) {
    // `menu.cpp:495-512`: after the game-over screen the mission's
    // victory/defeat story is shown before the wrap-up returns to
    // the main menu. Any other `LeaveSession` stays immediate.
    let story = if matches!(screen, Screen::GameOver) {
        let descriptor = active_mission.clone().or_else(|| {
            let category = app.state_ref().mission_category();
            let index = usize::from(app.state_ref().mission_index()).checked_sub(1)?;
            ctx.missions
                .as_deref()?
                .missions(category)
                .get(index)
                .cloned()
        });
        let victory = app
            .local()
            .and_then(|local| local.outcome.as_ref())
            .is_some_and(|outcome| outcome.victory);
        let kind = if victory {
            StoryKind::Victory
        } else {
            StoryKind::Defeat
        };
        let data_dir = app
            .config()
            .max_res
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_default();

        StoryScreen::for_mission(
            descriptor.as_ref(),
            kind,
            usize::from(app.state_ref().mission_index()),
            app.assets().map(|assets| &assets.max_res),
            &data_dir,
        )
    } else {
        None
    };

    match story {
        Some(mut story_screen) => {
            ctx.status = start_story_music(music, &mut ctx.audio, &mut story_screen);
            *screen = Screen::MissionStory(Box::new(story_screen));
            *story_next = Some(StoryContinuation::LeaveSession);
        }
        None => {
            *story_next = None;
            *active_mission = None;
            *screen = Screen::MainMenu;
            // `menu.cpp:518-545`: the wrap-up of a won campaign mission
            // advances `last_campaign` in `App::preferences`; the menu reads
            // the mirror, so it must follow the application.
            app.leave_local_game();
            ctx.preferences = app.preferences().clone();
            ctx.status = "Left the session".to_string();
        }
    }
}

/// SDL UI loop: window events → [`InputEvent`] → [`Screen`] → frame.
#[cfg(feature = "sdl")]
fn run_ui(cli: &Cli) -> Result<()> {
    use max_render::buffer::RgbaBuffer;

    let config = &cli.config;
    let mut app = App::new(config.clone());

    match app.init_assets() {
        Ok(report) => {
            print_assets(Some(&report));
            println!("UI: ассеты загружены — карта рисуется настоящими цветами");
        }
        Err(error) => {
            tracing::warn!("UI: данные игры не загружены ({error:#}); карта будет упрощённой");
        }
    }
    // C++ `settings.json` (`FilePathGamePref`): the player settings survive
    // a restart. The QA driver does not read the file — there the values are default.
    if app.load_preferences_from_disk() {
        println!(
            "UI: настройки загружены из {}",
            app.preferences_path().display()
        );
    }
    // Debug observation of the AI (`--no-fow`): the fog of war is not drawn, so
    // the opponent plays "in peace" in front of the observer. Presentation only.
    if cli.no_fow {
        app.set_no_fow(true);
        println!("UI: режим отладки ИИ — туман войны отключён (--no-fow)");
    }

    // Port diagnostics on the screens (`--debug-text` / `MAXBRH_DEBUG_TEXT=1`):
    // the status line, the menu status rows and the HUD message log. Off by
    // default — the original screens carry none of them. Presentation only.
    max_app::debug_text::set_enabled(cli.debug_text || max_app::debug_text::env_enabled());
    if max_app::debug_text::enabled() {
        println!("UI: отладочный текст на экранах включён (--debug-text)");
    }

    // `settings.jsonc`: the window/display settings, `CLI > file > default`
    // (`max_app::settings`). It is read once at launch. The portable catalog's
    // file (next to the executable/game root) wins over the development
    // repository/CWD candidates; a missing file keeps the built-in defaults, while
    // an explicit `--settings` path or a malformed file must be visible instead of
    // silently ignored.
    let settings_path = match cli.settings.clone() {
        Some(path) => path,
        None => {
            let exe = std::env::current_exe().ok();
            let cwd = std::env::current_dir().ok();
            let exe_dir = exe.as_deref().and_then(std::path::Path::parent);
            let root = repository_root();

            max_app::settings::resolve_path(
                exe_dir,
                cli.config.game_root.as_deref(),
                cwd.as_deref(),
                root.as_deref(),
            )
        }
    };
    let settings = match Settings::load(&settings_path)? {
        Some(settings) => {
            println!(
                "UI: настройки окна загружены из {}",
                settings_path.display()
            );

            settings
        }
        None if cli.settings.is_some() => {
            bail!("--settings: файл {} не найден", settings_path.display())
        }
        None => Settings::default(),
    };
    // The `llm` section (`ai-plugin-design.md` §6.3, N11): the setup screen offers its
    // models and the match start resolves the `llm.*` slot id against it. It is match
    // configuration, not presentation: keep the same document in both places.
    app.set_slot_providers(settings.llm.clone());
    // Cycle 6: the training tree's settings (`drivers.bt_tree`). Match
    // configuration like the LLM document: the same profile in the menu and the match
    // (without an explicit strategy the slot derives it from its clan).
    app.set_bt_tree_settings(settings.drivers.bt_tree);
    if let Some(providers) = &settings.llm {
        let models = providers.models().join(", ");
        println!(
            "UI: LLM-провайдеры из {}: {models} (ключ — из api_key_env, TLS={})",
            settings_path.display(),
            max_ai_llm::config::tls_available()
        );
    }

    let resolved = cli.presentation_settings(&settings)?;
    let render_scale = resolved.render_scale;

    // Anti-aliasing is forced off at `S = 1` (`resolve`): a file/CLI value must
    // not silently look applied, so the reason is printed.
    if render_scale == max_render::RenderScale::PixelPerfect
        && (cli.aa.is_some_and(|aa| aa.is_on()) || settings.display.aa.is_some_and(|aa| aa.is_on()))
    {
        println!(
            "UI: сглаживание off — при разрешении 1:1 (S=1) GPU-сглаживание принудительно отключено"
        );
    }

    // The glow follows the same rule (`bloom-design.md` §4.3): it is off at
    // `S = 1`, whatever the CLI or the file asked for.
    if render_scale == max_render::RenderScale::PixelPerfect
        && (cli.bloom == Some(true) || settings.display.bloom == Some(true))
    {
        println!(
            "UI: свечение off — при разрешении 1:1 (S=1) свечение огней заводов принудительно \
             отключено (golden 1:1 байт-в-байт)"
        );
    }

    // Presentation switch (`remaster-hd.md` §R7). The window is sized on the
    // **render frame**: at HD the frame is `640·S × 480·S`, so the window opens
    // at least at the render frame size in points and the logical 640×480 frame
    // keeps its own coordinates. The constructor takes the **logical** frame
    // size and applies S itself, so S is never applied twice.
    //
    // The presentation owns the window and the HD layers: a video setting chosen
    // in the game's `Setup` dialog rebuilds only these resources and leaves the
    // `App`/session untouched.
    let mut presentation = WindowPresentation::new(
        &format!(
            "M.A.X. — Rust client (M4.2 HUD) v{}",
            max_app::version::DISPLAY_VERSION
        ),
        (config.screen_width, config.screen_height),
        resolved.resolution,
        render_scale,
        resolved.aa,
        resolved.bloom,
        resolved.gpu_adapter.clone(),
        resolved.window_scale,
        resolved.fullscreen,
        resolved.auto_scale,
        cli.remaster_dir.clone().unwrap_or_else(|| {
            let root = cli.config.game_root.clone().or_else(repository_root);
            max_app::default_remaster_root(root.as_deref())
        }),
        app.assets(),
    )?;
    let mut ctx = UiContext::new(
        Box::new(HorizonMenuClient::new(
            &config.horizon_host,
            config.horizon_port,
        )),
        config.screen_width,
        config.screen_height,
    );
    // `Introduction`: INTROFLC → maxint.mve next to MAX.RES (see Assets::load).
    ctx.intro_mve_path = app.assets().and_then(|assets| assets.intro_mve.clone());
    ctx.preferences = app.preferences().clone();
    // The `Players` driver cycle: `builtin` → `plugin` → `bt-tree` → `llm.<model>`
    // for every model of the `llm` section (N11). `None` keeps the pre-LLM cycle.
    ctx.llm_providers = settings.llm.clone();
    // Cycle 6: the training tree's settings (`drivers.bt_tree`); the form shows the
    // slot's profile (explicit or clan-derived) on the badge and the match start
    // plays it.
    ctx.bt_tree = settings.drivers.bt_tree;
    // The `Setup` dialog's video rows show the presentation the window runs:
    // `CLI > settings.jsonc > default` at launch, then the dialog's own choice.
    ctx.video = presentation.video_choice();
    // The GPU adapter row shows the adapters SDL reported and the running choice.
    // The probe itself is lazy (first `Setup` open), so a pixel-perfect/`aa = Off`
    // run creates no GPU device; here only the requested adapter is known.
    ctx.gpu_adapters = Vec::new();
    ctx.gpu_adapter = presentation.gpu_adapter();
    if let Some(name) = presentation.gpu_adapter_name() {
        println!("UI: GPU-адаптер активен: {name}");
    }
    // M6.2: menu sound. `with_default_backend` behind the `sound` feature brings up
    // rodio/cpal; without the feature (or without a device) — a silent no-op. The references to
    // files are taken from MAX.RES, the files themselves — next to MAX.RES.
    ctx.audio = AudioPlayer::with_default_backend();
    if let Some(assets) = app.assets() {
        let sound_dir = config
            .max_res
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_default();
        ctx.audio.load_from(&assets.max_res, sound_dir);
    }
    println!(
        "UI: звук: backend={} файлов={} ссылок={}",
        ctx.audio.backend_name(),
        ctx.audio.file_count(),
        ctx.audio.reference_count()
    );
    if let Some(error) = ctx.audio.errors().first() {
        eprintln!("UI: звук: {error}");
    }
    // C3/D2: the presentation media layers. Each one is optional — a missing movie,
    // soundtrack or subtitle file never blocks the game (owner's fallback condition),
    // but the reason is printed and kept for the menu status line (no silent fallback).
    let mut media_notes: Vec<String> = Vec::new();
    let data_dir = config
        .max_res
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_default();
    if let Some(assets) = app.assets() {
        ctx.intro_subtitles = load_intro_subtitles(assets, &data_dir, &mut media_notes);
    }
    if ctx.intro_mve_path.is_none() {
        media_notes.push("видео: maxint.mve нет рядом с MAX.RES — заглушка".to_string());
    }
    // Campaign stage 2 (`GameSetupMenu`): mission descriptors come from
    // `PATCHES.RES` (`MissionRegistry`), and the mission files (`SAVE1.CAM`, …) are
    // game data next to `MAX.RES` — not the save directory. A descriptor whose file
    // is absent stays visible in the list with a `[missing]` marker (owner
    // condition 5), so the menu never starts an empty world.
    let mut campaign_mission_count: Option<usize> = None;
    if let Some(assets) = app.assets() {
        let mission_dir = config
            .max_res
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_default();
        let registry = max_assets::MissionRegistry::from_archive(&assets.patches_res, &mission_dir);
        let missing: Vec<&String> = registry
            .warnings()
            .iter()
            .filter(|warning| warning.contains("not found") || warning.contains("cannot read"))
            .collect();

        for warning in &missing {
            eprintln!("UI: миссии: {warning}");
        }

        if !missing.is_empty() {
            let note = format!(
                "миссии: {} файл(ов) миссий не найдено — в списке помечены [missing]",
                missing.len()
            );
            // The mission list itself marks the rows `[missing]`; the note stays in
            // the client log and is not drawn over the menu (the status line is meant
            // for player-facing messages, not for launch diagnostics).
            eprintln!("UI: {note}");
        }

        // Campaign progression (stage 3a): the victory wrap-up needs the size of
        // the campaign mission list (`MissionManager::GetMissions(...).size()`).
        campaign_mission_count = Some(
            registry
                .missions(max_core::victory::MissionCategory::Campaign)
                .len(),
        );
        ctx.missions = Some(std::sync::Arc::new(registry));
    }
    if let Some(count) = campaign_mission_count {
        app.set_campaign_mission_count(count);
    }

    let mut music = MusicDirector::new();
    if ctx.audio.is_audible() {
        if ctx.audio.has_music(max_app::music::TRACK_MENU) {
            println!("UI: музыка: *.MSC найдены (disable_music учитывается)");
        } else {
            media_notes.push("музыка: файлы *.MSC не найдены — без музыки".to_string());
        }
    } else {
        media_notes.push(format!(
            "музыка: звуковой выход недоступен ({}) — без музыки",
            ctx.audio.backend_name()
        ));
    }
    if !media_notes.is_empty() {
        for note in &media_notes {
            eprintln!("UI: {note}");
        }

        // Launch diagnostics stay in the log: the GNW menu font has no Cyrillic and
        // draws `?`, and the original main screen has no technical status line.
    }
    let mut reported_music_errors = 0usize;
    // `main.cpp:39-46`: the intro movie is the first screen when the data is present.
    let mut screen =
        max_app::ui::startup_screen(ctx.intro_mve_path.clone(), ctx.intro_subtitles.clone());

    if let Screen::Introduction(intro) = &screen {
        println!(
            "UI: интро при старте — кадр {} (Esc — в меню)",
            intro.frame_index()
        );
    }
    let mut buffer = RgbaBuffer::new(config.screen_width, config.screen_height);
    let mut mouse: Option<(i32, i32)> = None;
    let mut runtime: Option<tokio::runtime::Runtime> = None;
    let mut pending: Option<SessionRequest> = None;
    // Campaign stage 3b: the descriptor of the loaded mission (presentation memory,
    // `MissionManager::GetMission`) and the driver action the story screen returns
    // to (`menu.cpp:497-512`, `2065-2071`).
    let mut active_mission: Option<max_assets::MissionDescriptor> = None;
    let mut story_next: Option<StoryContinuation> = None;
    // M-SP: the player name and the map directory for setup and planet minimaps.
    // `player_name` — from `settings` (`preferences.ini`), like C++ `OptionsMenu`
    // `SETUP`; the CLI `--player` remains the network client name (`config`).
    ctx.player_name = app.preferences().player_name.clone();
    ctx.world_dir = config
        .world_dir
        .clone()
        .or_else(|| config.max_res.parent().map(std::path::Path::to_path_buf))
        .unwrap_or_default();
    let mut last_frame = std::time::Instant::now();
    // 1.4.2: presentation clock. The simulation advances in fixed 60 Hz steps
    // (`FixedStepClock`), the loop draws one frame per `FramePacer` period. A
    // 144 Hz display therefore still ticks the simulation at exactly 60 Hz;
    // `snapshot_bytes` does not depend on the refresh rate.
    let mut step_clock = max_app::presentation::FixedStepClock::new();
    let mut pacer = max_app::presentation::FramePacer::at_60hz();
    // Hard ceiling of the drawn frame rate (200 fps): an independent render wait
    // **after** the pacer, so no loop path can present faster. Render-only — the
    // simulation steps still come from `FixedStepClock`.
    let mut limiter = max_app::presentation::FrameLimiter::at_max_fps();
    let mut frame_stats = max_app::presentation::FrameStats::default();
    // The first interval of a run and the one after a cadence resync have no
    // real period (`last_frame` is (re)set to `now`), so they are not ceiling
    // samples: the first frame starts `true`, a focus regain sets it again.
    let mut skip_interval = true;
    let mut was_focused = presentation.window.is_focused();
    let mut logged_frames = 0u64;
    // `Transition::LeaveSession` arrived while the panel cover halves are still
    // down: the driver plays `MenuLandingSequence::ClosePanel`
    // (`menulandingsequence.cpp:141-157`) and leaves when it is over.
    let mut leaving_after_panel_close = false;
    // The reconnect policy shared by `--connect` and `--ui`.
    let mut reconnect = ReconnectPolicy::default();
    if let Some(attempts) = cli.reconnect_attempts {
        reconnect.attempts = attempts;
    }
    if let Some(seconds) = cli.reconnect_timeout_secs {
        reconnect.timeout = Duration::from_secs(u64::from(seconds));
    }
    // Create game → InSession: the headless session warms up for 10–15 s, so the first
    // `SessionHandle::start` is repeated with backoff instead of failing into the menu.
    let join_retry = join_retry_policy(cli);

    println!(
        "UI: кадр {}x{}, окно {}x{} точек / {}x{} пикселей (DPI×{:.2}, масштаб {}, \
         дисплей {:.0} Гц, fullscreen={}); меню — мышь/стрелки, Enter; \
         в игре — LMB выбор/движение/меню, RMB выбор/контекст, клик по врагу — атака, End Turn; Esc — выход",
        render_scale.render_size().0,
        render_scale.render_size().1,
        presentation.window.size().0,
        presentation.window.size().1,
        presentation.window.output_size().0,
        presentation.window.output_size().1,
        presentation.window.dpi_scale(),
        presentation.window.frame_scale().scale(),
        presentation.window.display_refresh_rate(),
        presentation.window.is_fullscreen()
    );
    if let Some(target) = resolved.resolution {
        let content = presentation.window.geometry().content_rect();

        println!(
            "UI: целевое разрешение {} (S={}): контент {}x{}, поля {} px слева/справа",
            target.label(),
            render_scale.label(),
            content.width,
            content.height,
            (target.width() as i32 - content.width) / 2
        );
    }
    if resolved.auto_scale {
        let (frame_w, frame_h) = presentation.render_scale.render_size();

        println!(
            "UI: S адаптивный ({} — кадр {frame_w}x{frame_h}) — по контент-области окна; \
             пересчёт на ресайзе/полноэкранном режиме, HD-слои перезагружаются",
            presentation.render_scale.label()
        );
    }

    // QA layer 2.5: recording a manual game into a `.qa` script. We write the same
    // `InputEvent` (already in 640×480 frame pixels) that the screens receive;
    // the start — immediately, from the main menu, the finish — on exit.
    let mut recorder = match cli.record.as_ref() {
        Some(path) => {
            let recorder = Recorder::new(path.as_path())
                .with_context(|| format!("запись {}", path.display()))?;
            let actual = recorder
                .path()
                .map(|path| path.display().to_string())
                .unwrap_or_default();
            println!("RECORD: {actual} (кадр 640x480; ассерты/shot добавить вручную)");
            Some(recorder)
        }
        None => None,
    };

    loop {
        let frame_started = std::time::Instant::now();

        if let Some(recorder) = recorder.as_mut() {
            recorder.begin_frame();
        }

        let (running, events) = presentation.window.poll_input();

        if !running {
            break;
        }

        // A resize or a fullscreen transition may have changed the drawable:
        // in auto mode the render scale follows it before the frame is drawn
        // (`adaptive-scale.md`). Explicit mode is a no-op.
        presentation.sync_auto_scale(app.assets());

        // 1.4.2 alt-tab gate: focus is presentation only. On regain the step
        // clock and the frame cadence restart from "now", so the time spent
        // away neither resets the match nor turns into a burst of ticks.
        let focused = presentation.window.is_focused();

        if focused && !was_focused {
            step_clock.reset();
            last_frame = std::time::Instant::now();
            pacer.resync(last_frame);
            limiter.resync(last_frame);
            skip_interval = true;
        }

        was_focused = focused;

        for event in events {
            let input = input_event(event);

            // The window now shows the game frame itself: no menu bar is drawn
            // above it, and an event goes to the screen in the original 640×480
            // coordinates unchanged. The video settings live in the game's
            // `Setup` dialog (`Transition::SetVideo`).

            if std::env::var_os("MAX_DEBUG_INPUT").is_some() {
                let name = match &screen {
                    Screen::MainMenu => "MainMenu",
                    Screen::Preferences(_) => "Preferences",
                    Screen::LocalSetup(_) => "LocalSetup",
                    Screen::NewGameMenu { .. } => "NewGameMenu",
                    Screen::MissionSelect(_) => "MissionSelect",
                    Screen::InSession { .. } => "InSession",
                    Screen::GameOver => "GameOver",
                    Screen::MissionStory(_) => "MissionStory",
                    Screen::Introduction(_) => "Introduction",
                    Screen::Credits(_) => "Credits",
                    Screen::Help { .. } => "Help",
                    _ => "Other",
                };
                // Match modal windows: by these fields the live UI test
                // (`cicd/scripts/ui-test-allocate.ps1`) understands that the extraction
                // allocation dialog opened/closed.
                let alloc = if app.alloc_menu().is_some() {
                    "alloc=open"
                } else {
                    "alloc=closed"
                };
                // X-FER (`TransferMenu`, `XFERPIC`) — for the live UI test.
                let transfer = if app.transfer_menu().is_some() {
                    "xfer=open"
                } else {
                    "xfer=closed"
                };
                // `BuildMenu` (`buildmenu`): the live construction test uses it
                // (`cicd/scripts/ui-probe-build.ps1`) to see that the screen opened.
                let build = if app.build_menu().is_some() {
                    "build=open"
                } else {
                    "build=closed"
                };
                // Site selection mode (`ORDER_STATE_SELECT_SITE`): the live test
                // checks by this line that the ghost anchor always covers
                // the builder's cell (C++ `GameManager_GetBuilderUnitCursor`).
                let site = match app.build_site() {
                    Some(site) => format!(
                        "site=open@{},{} cursor={},{} valid={}",
                        site.anchor.x,
                        site.anchor.y,
                        site.cursor.x,
                        site.cursor.y,
                        u8::from(site.valid(app.state_ref()))
                    ),
                    None => "site=closed".to_string(),
                };
                // `Preferences`/`Setup` (`OptionsMenu`): the live test
                // (`cicd/scripts/ui-test-prefs.ps1`) checks opening/closing.
                let preferences = if app.preferences_dialog().is_some()
                    || matches!(screen, Screen::Preferences(_))
                {
                    "prefs=open"
                } else {
                    "prefs=closed"
                };
                eprintln!(
                    "[in] screen={name} event={input:?} {alloc} {transfer} {build} {site} {preferences} \
                     effects={} sound={}",
                    u8::from(app.effects_enabled()),
                    u8::from(app.sound_enabled())
                );
            }

            if let Some(recorder) = recorder.as_mut() {
                recorder.record(
                    input,
                    RecordContext {
                        in_session: matches!(screen, Screen::InSession { .. }),
                        text_open: app.hud().chat.is_active(),
                    },
                );
            }

            if let InputEvent::MouseMove(x, y) = input {
                mouse = Some((x, y));
                // The position is needed both for drawing (menu button and M-HS turn-transition
                // window highlighting) and not only for input.
                ctx.mouse = Some(max_render::ui::Point::new(x, y));
            }

            // Inside a session input goes to the HUD (`handle_session_input`): selection,
            // orders 38/08, End Turn/Menu buttons. In the menu — the screen machine.
            // The press feedback is armed for both paths (the menu screens draw the
            // same `*D` pictures through `menu::draw_image_button`).
            match input {
                InputEvent::MouseClick(x, y) => app.note_button_press(x, y),
                InputEvent::MouseMove(x, y) => app.track_button_pointer(x, y),
                InputEvent::MouseRelease(x, y) => app.release_button_press_at(x, y),
                _ => {}
            }

            let screen_before = std::mem::discriminant(&screen);
            let in_session = matches!(screen, Screen::InSession { .. });
            let transition = if in_session {
                handle_session_input(&mut app, input)
            } else {
                screen.handle_input(&mut ctx, input)
            };

            // A menu click that changed the screen: the pressed picture belonged to
            // the old screen, do not light up a same-position button of the new one.
            if std::mem::discriminant(&screen) != screen_before {
                app.clear_button_press();
            }

            // Campaign stage 3a: `GameSetupMenu_Menu` (`menu.cpp:1972-1977`) writes a
            // `last_campaign` above the mission list back to the settings. The menu
            // layer only reports the clamp, the driver applies it.
            if let Some(last_campaign) = ctx.campaign_clamp.take() {
                app.apply_campaign_clamp(last_campaign);
            }

            // UI sounds (`Sfx`): voices — by `disable_voice`, effects — by
            // `disable_fx`/volume (C++ `SoundManager::PlaySfx`).
            play_ui_sounds(&mut app, &mut ctx.audio);

            // Combat sounds are **not** drained here: they belong to the frame of
            // the shot, not to an input event — see the frame-level
            // `App::present_combat_audio` call after the simulation steps below.

            match transition {
                Transition::None => {}
                Transition::Quit => {
                    finish_recording(&mut recorder)?;
                    return Ok(());
                }
                Transition::LeaveSession => {
                    // `GameManager_GameLoopCleanup` (`game_manager.cpp:2013`) —
                    // `MenuLandingSequence::ClosePanel()`: the panel cover halves
                    // slide back over the interface (with `ICLOS0`) before the match
                    // screen is left, so the leave is deferred until they are down.
                    //
                    // Only a visible match frame animates: on `GameOver` the panel
                    // is not on screen any more, and a session whose panel never
                    // opened (a failed network start, an already covered panel)
                    // leaves at once — the oracle's
                    // `GameManager_DisplayControlsInitialized` guard
                    // (`menulandingsequence.cpp:142`). A repeated `LeaveSession`
                    // while the animation runs is the same request, not a new one.
                    if leaving_after_panel_close {
                        // The close is already running: the frame loop leaves when it
                        // is over.
                    } else if matches!(screen, Screen::InSession { .. }) && app.close_panel() {
                        leaving_after_panel_close = true;
                    } else {
                        leave_session(
                            &mut app,
                            &mut ctx,
                            &mut music,
                            &mut screen,
                            &mut story_next,
                            &mut active_mission,
                        );
                    }
                }
                Transition::StoryFinished => {
                    finish_story_screen(
                        &mut screen,
                        &mut story_next,
                        &mut active_mission,
                        &mut app,
                        &mut ctx,
                        &mut music,
                    );
                }
                Transition::ApplyPreferences(preferences) => {
                    // `OptionsMenu` `Done`: the values are already saved in
                    // `preferences.ini`; we apply them to the application and the audio layer.
                    ctx.player_name = preferences.player_name.clone();
                    app.set_preferences(*preferences);
                    app.persist_preferences();
                    ctx.preferences = app.preferences().clone();
                    ctx.audio.set_enabled(app.sound_enabled());
                    ctx.audio.set_volume(app.preferences().sound_volume());
                }
                Transition::SetVideo(video) => {
                    // The `Setup` dialog's video rows: presentation only. The
                    // chosen standard target reopens the window at its exact
                    // size (and its `S`); `App`, the session and `screen` are
                    // untouched.
                    if let Err(error) = presentation.apply_video(video, app.assets()) {
                        eprintln!("UI: смена разрешения: {error:#}");
                    }
                    presentation.set_aa(video.aa);
                    presentation.set_bloom(video.bloom);
                    // The dialog keeps showing what the window really runs: a
                    // refused reopen must not leave a lie on screen.
                    ctx.video = presentation.video_choice();
                    if let Screen::Preferences(dialog) = &mut screen {
                        dialog.set_video(ctx.video);
                    }
                }
                Transition::SetGpuAdapter(adapter) => {
                    // The `Setup` dialog's `GPU adapter` row: presentation only.
                    // The AA device is recreated on the chosen adapter
                    // (`display.gpu_adapter`) and the choice is written back to
                    // `settings.jsonc`, so it survives the restart.
                    if let Err(error) =
                        presentation.apply_gpu_adapter(adapter, Some(&settings_path))
                    {
                        eprintln!("UI: GPU-адаптер: {error}");
                    }
                    ctx.gpu_adapters = presentation.gpu_adapter_names();
                    ctx.gpu_adapter = presentation.gpu_adapter();
                    if let Screen::Preferences(dialog) = &mut screen {
                        dialog.set_adapters(ctx.gpu_adapters.clone(), ctx.gpu_adapter.clone());
                    }
                }
                Transition::StartLocal(setup) => {
                    // M-SP: start of a local match (Options → Planet → Players).
                    match app.start_local_game(&setup) {
                        Ok(()) => {
                            ctx.status = String::new();
                            screen = Screen::InSession {
                                request: SessionRequest {
                                    game_id: "local".to_string(),
                                    password: None,
                                },
                            };
                            // `GameManager_LandingSequence.OpenPanel()`
                            // (`game_manager.cpp:1907`): the first frame of the match
                            // uncovers the left panel with `IOPEN0`.
                            app.open_panel();
                        }
                        Err(error) => {
                            eprintln!("game-client: local game: {error}");
                            ctx.status = format!("Local game: {error}");
                            // The start failed (e.g., no planet data for the
                            // phases) — we return to the menu instead of staying on the
                            // empty PreGame screen.
                            screen = Screen::MainMenu;
                        }
                    }
                }
                Transition::StartMission(request) => {
                    // Campaign stage 2: the `GameSetupMenu` chose a mission; the start
                    // goes through the stage-1 flow (`start_mission_from_registry`),
                    // never by mutating the match in the UI.
                    let started = match ctx.missions.as_deref() {
                        None => Err(
                            "mission registry is unavailable (PATCHES.RES is not loaded)"
                                .to_string(),
                        ),
                        Some(registry) => {
                            let setup = LocalSetup {
                                player_name: ctx.player_name.clone(),
                                ..LocalSetup::default()
                            };

                            app.start_mission_from_registry(
                                registry,
                                request.category,
                                request.index,
                                &setup,
                            )
                        }
                    };

                    match started {
                        Ok(start) => {
                            ctx.status = String::new();
                            // `GameSetupMenu_Menu` (`menu.cpp:2058`): the chosen
                            // mission is the persistent `game_file_number`.
                            app.persist_preferences();
                            println!(
                                "UI: миссия {} — {} ({:?}), файл {}",
                                start.tag,
                                start.title,
                                start.category,
                                start.path.display()
                            );
                            // Campaign stage 3b: keep the descriptor of the loaded
                            // mission (`MissionManager::GetMission`) for the
                            // victory/defeat story after the match.
                            active_mission = ctx.missions.as_deref().and_then(|registry| {
                                registry
                                    .missions(request.category)
                                    .get(request.index)
                                    .cloned()
                            });

                            let data_dir = app
                                .config()
                                .max_res
                                .parent()
                                .map(std::path::Path::to_path_buf)
                                .unwrap_or_default();
                            let story = active_mission.as_ref().and_then(|descriptor| {
                                StoryScreen::for_mission(
                                    Some(descriptor),
                                    StoryKind::Intro,
                                    usize::from(start.mission_index),
                                    app.assets().map(|assets| &assets.max_res),
                                    &data_dir,
                                )
                            });

                            match story {
                                Some(mut story_screen) => {
                                    // The match is already loaded: the story is a
                                    // presentation screen before the session, so a
                                    // missing story file can never block the start.
                                    ctx.status = start_story_music(
                                        &mut music,
                                        &mut ctx.audio,
                                        &mut story_screen,
                                    );
                                    screen = Screen::MissionStory(Box::new(story_screen));
                                    story_next = Some(StoryContinuation::EnterSession);
                                }
                                None => {
                                    story_next = None;
                                    screen = Screen::InSession {
                                        request: SessionRequest {
                                            game_id: "local".to_string(),
                                            password: None,
                                        },
                                    };
                                    // `GameManager_LandingSequence.OpenPanel()`
                                    // (`game_manager.cpp:1907`): the first frame of
                                    // the loaded mission uncovers the left panel.
                                    app.open_panel();
                                }
                            }
                        }
                        Err(error) => {
                            // The list stays on screen with the reason (condition 5):
                            // a missing file is visible, not a silent menu reset.
                            eprintln!("game-client: mission: {error}");
                            ctx.status = format!("Mission: {error}");
                        }
                    }
                }
                Transition::StartSession(request) => {
                    pending = Some(request);
                    break;
                }
            }
        }

        // UI sounds queued by frame-level code — the panel animation of
        // `MenuLandingSequence` starts inside the transition handling above, and C++
        // plays `IOPEN0`/`ICLOS0` in the frame that starts the animation
        // (`menulandingsequence.cpp:114/148`), not on the next input event.
        play_ui_sounds(&mut app, &mut ctx.audio);

        // M-SP: local match tick, turn timer and AI turns.
        //
        // 1.4.2: `frame_dt` is presentation time (credits, camera, visible
        // movement); the simulation runs a whole number of fixed 60 Hz steps.
        // The same scenario therefore yields the same `snapshot_bytes` at 60 Hz,
        // 144 Hz or after a DPI change.
        let frame_seconds = last_frame.elapsed().as_secs_f64().clamp(0.0, 0.25);
        last_frame = std::time::Instant::now();
        // FPS evidence of the hard ceiling (`MAX_RENDER_FPS`): the wall-clock
        // period between two drawn frames, not the work time recorded below. The
        // first frame after a cadence resync has no real period and is skipped.
        if std::mem::take(&mut skip_interval) {
            // The synthetic period of a resync frame: not a ceiling sample.
        } else {
            frame_stats.record_interval(std::time::Duration::from_secs_f64(frame_seconds));
        }
        let frame_dt = frame_seconds as f32;
        let simulation_steps = step_clock.plan(frame_seconds);

        // The panel opening/closing animation (`MenuLandingSequence`) runs on the
        // presentation clock: `dt` is the real frame time, and `dt = 0` keeps its
        // frame, so no static 1:1 frame ever shows a half-open panel.
        app.advance_panel_animation(frame_dt);

        // `MenuLandingSequence::ClosePanel` is the last frame of a match: the leave
        // requested on the session screen (`Transition::LeaveSession`) happens here,
        // once the cover halves are back over the interface with no animation
        // running any more.
        if leaving_after_panel_close && !app.panel_closing() {
            leaving_after_panel_close = false;
            leave_session(
                &mut app,
                &mut ctx,
                &mut music,
                &mut screen,
                &mut story_next,
                &mut active_mission,
            );
        }

        // Menu/story screen animation (`Credits`, `Introduction`, campaign story
        // videos): `dt` is the real frame time, `dt = 0` keeps a freeze-frame.
        if matches!(screen, Screen::MissionStory(_)) {
            if screen.advance(frame_dt) {
                finish_story_screen(
                    &mut screen,
                    &mut story_next,
                    &mut active_mission,
                    &mut app,
                    &mut ctx,
                    &mut music,
                );
            }
        } else if screen.advance(frame_dt) {
            let was_intro = matches!(screen, Screen::Introduction(_));

            screen = Screen::MainMenu;
            // The original main menu has no status line; a technical line must not
            // remain after the movie (and the GNW font would draw `?` for Cyrillic).
            if was_intro {
                ctx.status.clear();
            } else {
                ctx.status = "Credits ended".to_string();
            }
        }

        // C3: the audio track of the `Introduction` movie and of the story video.
        // The chunks were decoded together with the frames; queue them in order (the
        // oracle's `sndAdd`), gated by `disable_movie`/`movie_level`.
        let movie_chunks = match &mut screen {
            Screen::Introduction(screen) => Some(screen.take_audio()),
            Screen::MissionStory(story) => Some(story.take_audio()),
            _ => {
                ctx.audio.stop_movie_audio();
                None
            }
        };

        if let Some(chunks) = movie_chunks {
            let enabled = app.preferences().movie_enabled() && ctx.audio.is_audible();
            let gain = app.preferences().movie_volume();

            for chunk in chunks {
                if enabled {
                    ctx.audio
                        .play_pcm(&chunk.samples, chunk.channels, chunk.sample_rate, gain);
                }
            }
        }

        // The match is frozen while the panel covers close: the oracle runs
        // `MenuLandingSequence::ClosePanel` from `GameManager_GameLoopCleanup`
        // (`game_manager.cpp:2013`) after the game loop has stopped, so the last
        // half second of the match shows the interface sliding shut, not a tick.
        if matches!(screen, Screen::InSession { .. })
            && app.local_active()
            && !leaving_after_panel_close
        {
            // Fixed-step simulation: a slow or fast render frame only decides
            // how many 60 Hz steps run, never how much time one tick covers.
            let mut update = max_app::local::LocalUpdate::default();

            for _ in 0..simulation_steps {
                let step = app.local_update(max_app::presentation::SIMULATION_DT);

                update.ticked |= step.ticked;
                update.turn_closed |= step.turn_closed;
                update.ai_started |= step.ai_started;
                update.finished |= step.finished;
            }

            if std::env::var_os("MAX_DEBUG_INPUT").is_some() {
                let tick = app.ticks();
                if tick % 10 == 0 || tick <= 60 {
                    let player = app.state_ref().player_team();
                    let mut units: Vec<String> = app
                        .state_ref()
                        .unit_ids_in_order()
                        .iter()
                        .filter_map(|id| app.state_ref().unit(*id))
                        .filter(|u| u.team == player)
                        .take(12)
                        .map(|u| {
                            // `vX.Y` — the visual position of the sprite: with `dt > 0`
                            // it catches up with `grid` along the actual route.
                            let (vx, vy) = app
                                .visual_position(u.id)
                                .unwrap_or((f32::from(u.grid.x), f32::from(u.grid.y)));
                            format!(
                                "{}@({},{})v{:.1},{:.1}",
                                u.unit_type as u8, u.grid.x, u.grid.y, vx, vy
                            )
                        })
                        .collect();
                    units.sort();
                    let phase = app
                        .local()
                        .map(|local| local.phase_caption())
                        .unwrap_or_default();
                    let selected = app
                        .hud()
                        .selected
                        .map(|id| format!("sel={}", id.0))
                        .unwrap_or_else(|| "sel=-".to_string());
                    let preview = app
                        .hud()
                        .preview
                        .as_ref()
                        .map(|preview| preview.len())
                        .unwrap_or(0);
                    eprintln!(
                        "[tick {tick}] turn={} phase={phase} {selected} preview={preview} units={}",
                        app.state_ref().turn_counter(),
                        units.join(" ")
                    );
                    // The minimap click mapping depends on the 2x toggle and on the
                    // map size: a live repro that centers the camera through the
                    // minimap needs both facts in the trace.
                    eprintln!(
                        "[map] size={}x{} minimap_2x={} viewport_origin=({},{})",
                        app.state_ref().map().size.width,
                        app.state_ref().map().size.height,
                        app.hud().panels.minimap_2x,
                        app.viewport().origin().0,
                        app.viewport().origin().1,
                    );

                    // The AI build-site repro needs the foreign builder and the
                    // tape cell of every team, not only the human's units: the
                    // driver issues 08/P4 with a map-wide site, so a site that is
                    // not under its builder must be visible in the trace
                    // (`[site T] builder=… tape=…`). Diagnostics only — without
                    // `MAX_DEBUG_INPUT` nothing is printed.
                    for team in 0..max_core::game::PLAYER_TEAM_COUNT {
                        let team_id = max_core::team::TeamId(team as u8);
                        let mut units: Vec<String> = Vec::new();
                        let mut site: Option<(
                            max_core::unit::UnitId,
                            max_core::geo::Point,
                            max_core::geo::Point,
                        )> = None;

                        for id in app.state_ref().unit_ids_in_order() {
                            let Some(unit) = app.state_ref().unit(id) else {
                                continue;
                            };
                            if unit.team != team_id {
                                continue;
                            }

                            units.push(format!(
                                "{}@({},{})",
                                unit.unit_type as u8, unit.grid.x, unit.grid.y
                            ));

                            if let Some(cell) = max_core::unit_order::active_build_site(unit) {
                                site = Some((id, unit.grid, cell));
                            }
                        }

                        if units.is_empty() {
                            continue;
                        }

                        eprintln!("[team {team}] units={}", units.join(" "));

                        if let Some((id, builder, cell)) = site {
                            eprintln!(
                                "[site {team}] builder={}@({},{}) tape=({},{}) distance={}",
                                id.0,
                                builder.x,
                                builder.y,
                                cell.x,
                                cell.y,
                                (i32::from(builder.x) - i32::from(cell.x))
                                    .abs()
                                    .max((i32::from(builder.y) - i32::from(cell.y)).abs())
                            );
                        }
                    }
                }
            }

            if let Some(local) = app.local() {
                ctx.status = local.status_line(app.state_ref().turn_counter());
            }

            if update.finished || app.local().is_some_and(|local| local.finished()) {
                screen = Screen::GameOver;
                ctx.status = "Game over — Enter/Esc returns to the menu".to_string();
            }
        }

        // Planet minimaps for the setup screen (`.WRL` is loaded once).
        // The help window can be open over the setup screen.
        let setup_screen = match &mut screen {
            Screen::Help { screen, .. } => screen.as_mut(),
            other => other,
        };

        if let Screen::LocalSetup(form) = setup_screen {
            let palette = app
                .assets()
                .and_then(|assets| assets.menu.as_ref())
                .map(|menu| menu.palette);
            form.ensure_minimaps(palette.as_ref());
        }

        // Mouse cursor: menu/panels — HANDPTR, map — MAP_PTR/orders/units
        // (`Cursor_SetCursor` + `GameManager_GetWindowCursor`). Without SDL cursors
        // (or without loaded resources) the system cursor remains.
        update_window_cursor(&mut presentation.window, &app, &screen, mouse);

        // C++ `settings["disable_fx"]`/`fx_sound_level`: the flag reaches
        // the audio layer in the same frame in which it was changed in Preferences.
        ctx.audio.set_enabled(app.sound_enabled());
        ctx.audio.set_volume(app.preferences().sound_volume());

        // Combat sounds of this frame (`UnitInfo::PrepareFire` → `SFX_TYPE_FIRE`,
        // `UnitsManager_StartExplosion` → `SFX_TYPE_HIT`/`SFX_TYPE_EXPLOAD`; the
        // tag and volume come from `SC_UNITS`, the switch from `disable_fx`).
        //
        // The drain is frame-level, right after the fixed-step ticks and before the
        // frame is drawn, because that is when C++ plays the shot: `PlaySfx` runs
        // synchronously inside `PrepareFire` (`unitinfo.cpp:4725`) just before the
        // firing frame is set, and `process_bk`/`ProcessJobs` started the job on the
        // same frame (`sound_manager.cpp:646`). Draining the queue from the
        // input-event loop above delayed every shot until the next mouse/key event
        // and turned everything queued meanwhile into one late volley.
        app.present_combat_audio(&mut ctx.audio);

        // D2: the background music follows the screen (`MAIN_MSC` in the menu, the planet
        // shuffle track in a match) and the facade event stream (win/lose). The director
        // only sees `GameEvent`s — it can neither read nor mutate the simulation state.
        let scene = match &screen {
            Screen::InSession { .. } | Screen::GameOver => MusicScene::InGame,
            // `Movie_PlayIntro` runs before `PlayMusic(MAIN_MSC)` (`main.cpp:39-43`):
            // no scene track over the movie audio.
            Screen::Introduction(_) => MusicScene::Intro,
            // The victory/defeat story belongs to the finished match; the intro one
            // still runs in the menu (the oracle keeps the menu track there).
            Screen::MissionStory(story) if story.kind() != StoryKind::Intro => MusicScene::InGame,
            _ => MusicScene::Menu,
        };
        music.set_enabled(app.preferences().music_enabled(), &mut ctx.audio);
        music.set_volume(app.preferences().music_volume(), &mut ctx.audio);

        let events = app.take_music_events();
        let planet = app.config().planet;
        let player_team = app.state_ref().player_team();
        music.sync(scene, &events, player_team, planet, &mut ctx.audio);
        music.advance_if_finished(&mut ctx.audio, planet);

        if music.messages().len() > reported_music_errors {
            for message in &music.messages()[reported_music_errors..] {
                eprintln!("UI: {message}");
            }

            reported_music_errors = music.messages().len();
        }

        if let Some(request) = pending.take() {
            if runtime.is_none() {
                runtime = Some(build_ui_runtime()?);
            }
            let runtime = runtime.as_mut().expect("runtime создан выше");

            // "Connecting" frame: while Horizon/the lobby run, the window is not empty.
            ctx.status = format!("Connecting to {}…", request.game_id);
            presentation.begin_ui_capture();
            screen.render(&mut buffer, ctx.view(Some(&app)));
            presentation.end_ui_capture();
            presentation.render_hd(&screen, ctx.view(Some(&app)), &buffer);
            presentation.present(&buffer, max_render::BloomRegions::none())?;

            let status = match run_ui_session(
                runtime,
                &mut app,
                &mut presentation,
                &screen,
                &request,
                cli.turns.unwrap_or(0),
                reconnect,
                join_retry,
                Duration::from_secs(u64::from(cli.turn_wait_secs.unwrap_or(0))),
                recorder.as_mut(),
            ) {
                Ok(report) => {
                    print_network(&report);
                    format!(
                        "Session {} finished: turns={} ticks={}",
                        report.game_id, report.turns_finished, report.ticks
                    )
                }
                Err(error) => {
                    eprintln!("game-client: UI session: {error:#}");
                    format!("Session failed: {error:#}")
                }
            };

            screen = Screen::MainMenu;
            ctx.status = status;
            continue;
        }

        // The `Setup` dialog lists the GPU adapters: probe them on its first
        // open (not at launch — an `aa = Off` run stays free of GPU devices until
        // the player asks for the list) and seed the open dialog in the same
        // frame, before it is drawn.
        if matches!(screen, Screen::Preferences(_))
            && ctx.gpu_adapters.is_empty()
            && !presentation.gpu_adapters_known()
        {
            ctx.gpu_adapters = presentation.gpu_adapter_names();
            ctx.gpu_adapter = presentation.gpu_adapter();
            if let Screen::Preferences(dialog) = &mut screen {
                dialog.set_adapters(ctx.gpu_adapters.clone(), ctx.gpu_adapter.clone());
            }
        }

        // In the HD mode the session frame is rendered at `640·S × 480·S` by
        // `render_session_hd`; the 1:1 frame would be discarded, so it is not
        // built (that halves the CPU cost of an HD frame). `Screen::render` has
        // exactly one side effect — it steps the button-press pulse
        // (`press::advance`) — which is kept here so the interface timing is
        // identical to the pixel-perfect path.
        let hd_session = presentation.is_hd() && matches!(screen, Screen::InSession { .. });

        if hd_session {
            max_app::press::advance();
        } else {
            presentation.begin_ui_capture();
            screen.render(&mut buffer, ctx.view(Some(&app)));
            presentation.end_ui_capture();
        }

        presentation.render_hd(&screen, ctx.view(Some(&app)), &buffer);
        presentation.present(&buffer, bloom_regions_for(&screen, &app))?;

        // Tracy frame graph (`--tracy` in a `profile-tracy` build): one
        // continuous frame per drawn iteration of the main loop. No-op otherwise.
        tracy_frame!();

        // 1.4.2: 60 Hz frame budget evidence. The pacer sleeps one period after
        // the frame; the stats count how many frames exceeded 16.67 ms, and
        // (via `record_interval`) how many were drawn faster than the 200 fps
        // hard ceiling.
        frame_stats.record(frame_started.elapsed());

        // `--fps` is the interactive 60 Hz probe: a line per second is useful for
        // a manual run; the profile environment keeps the 10-second cadence.
        let stats_interval = if cli.fps_stats { 60 } else { 600 };

        if (cli.fps_stats || max_app::profile::enabled())
            && frame_stats.frames - logged_frames >= stats_interval
        {
            logged_frames = frame_stats.frames;
            eprintln!(
                "UI: {} dropped_steps={} steps_now={}",
                frame_stats.summary(),
                step_clock.dropped_steps(),
                simulation_steps
            );
        }

        // Rendering waits (presentation only): the 60 Hz cadence, then the
        // independent 200 fps ceiling. Neither wait advances the simulation — the
        // steps of the next frame come from `FixedStepClock`.
        pacer.wait();
        limiter.wait();
    }

    finish_recording(&mut recorder)?;

    Ok(())
}

/// Appends to the `.qa` file on exit (trailing `type`/`wait`, final
/// comment) and prints the resulting path. Without `--record` — no-op.
#[cfg(feature = "sdl")]
fn finish_recording(recorder: &mut Option<Recorder>) -> Result<()> {
    let Some(recorder) = recorder.as_mut() else {
        return Ok(());
    };

    if let Some(path) = recorder.finish().context("финализация записи")? {
        println!("RECORD: сохранено {}", path.display());
    }

    Ok(())
}

/// GUI (launch without flags or `--ui`) without the `sdl` feature (a build with
/// `--no-default-features`): a clear error instead of "no window".
#[cfg(not(feature = "sdl"))]
fn run_ui(_cli: &Cli) -> Result<()> {
    bail!(
        "GUI-режим (запуск без флагов или --ui) требует сборки с feature sdl \
         (входит в default-features): cargo run -p max_app; \
         консольная сборка клиента — с --no-default-features"
    )
}

/// Sets the window cursor by context (`Cursor_SetCursor`).
///
/// Menu/form/game list — `HANDPTR`; in a match — [`max_app::cursor::session_cursor`]
/// (map/panel/unit/order). Cursor resources are loaded from `MAX.RES`
/// (`CursorSet`), the palette — the window system palette (`FRAMEPIC`).
#[cfg(feature = "sdl")]
fn update_window_cursor(
    window: &mut max_render::sdl_window::SdlWindow,
    app: &App,
    screen: &Screen,
    mouse: Option<(i32, i32)>,
) {
    let Some(assets) = app.assets() else {
        return;
    };
    let Some(cursors) = assets.cursors.as_ref() else {
        return;
    };

    let (cursor, frame) = if app.help_screen().is_some() {
        // `Cursor_SetCursor(CURSOR_HELP)` in `HelpMenu_Menu`.
        (max_app::CursorId::Help, 0)
    } else if app.research_menu().is_some() {
        // `ResearchMenu::ResearchMenu`: `Cursor_SetCursor(CURSOR_HAND)`.
        (max_app::CursorId::Hand, 0)
    } else if app.preferences_dialog().is_some() {
        // `OptionsMenu::OptionsMenu`: `Cursor_SetCursor(CURSOR_HAND)`.
        (max_app::CursorId::Hand, 0)
    } else {
        match screen {
            Screen::InSession { .. } => max_app::cursor::session_cursor(app, mouse),
            // `Cursor_SetCursor(CURSOR_HELP)` in `HelpMenu_Menu`.
            Screen::Help { .. } => (max_app::CursorId::Help, 0),
            // `GameManager_GetWindowCursor` on the landing screen: UNIT_GO over
            // a valid cell, UNIT_NO_GO over an invalid one, HANDPTR outside the map.
            Screen::PreGame(flow) => match &flow.stage {
                max_app::PreGameStage::Landing(landing) => match mouse {
                    Some((x, y)) => {
                        match max_app::landing::cursor_for_screen_point(landing, x, y) {
                            Some(cursor) => (cursor, 0),
                            None => (max_app::CursorId::Hand, 0),
                        }
                    }
                    None => (max_app::CursorId::Hand, 0),
                },
                _ => (max_app::CursorId::Hand, 0),
            },
            _ => (max_app::CursorId::Hand, 0),
        }
    };
    let palette = max_app::render::window_palette(assets);
    // `Cursor_DrawAttackPowerCursor` (`cursor.cpp:520-531`): the attack cursor
    // carries the expected damage bar of the shot at the unit under the cursor.
    // `GameManager_GetMilitaryCursor` (`game_manager.cpp:6216-6218`) draws it for
    // every `CURSOR_ENEMY`/`CURSOR_FAR_TARGET` result of `Access_GetAttackTarget`.
    let power = match cursor {
        max_app::CursorId::Enemy | max_app::CursorId::FarTarget => {
            max_app::cursor::cursor_grid(app, mouse)
                .and_then(|grid| max_app::cursor::attack_power_under_cursor(app, grid))
        }
        _ => None,
    };
    let Some(image) =
        max_app::cursor::cursor_image_with_attack_power(cursors, &palette, cursor, frame, power)
    else {
        return;
    };
    // The cache key carries the bar segments: the damage preview changes the image
    // even when the cursor id and its frame do not (`Cursor_RegenerateHardwareCursor`,
    // `cursor.cpp:486-518`, regenerates the SDL cursor after the indexed edit).
    let key = cursor.index() as u32
        | ((frame as u32) << 8)
        | power.map_or(0, |power| {
            1 << 16 | (power.remaining & 0x3F) << 17 | (power.damage & 0x3F) << 23
        });

    if let Err(error) = window.set_cursor_rgba(
        key,
        &image.rgba,
        image.width,
        image.height,
        image.hot_x,
        image.hot_y,
    ) {
        tracing::debug!("SDL-курсор: {error}");
    }
}

#[cfg(feature = "sdl")]
fn run_ui_session(
    runtime: &tokio::runtime::Runtime,
    app: &mut App,
    presentation: &mut WindowPresentation,
    screen: &Screen,
    request: &SessionRequest,
    max_turns: u32,
    reconnect: ReconnectPolicy,
    join_retry: JoinRetryPolicy,
    turn_wait: Duration,
    recorder: Option<&mut Recorder>,
) -> Result<NetworkReport> {
    let options = NetworkOptions {
        game_id: request.game_id.clone(),
        password: request.password.clone(),
        max_turns,
        reconnect,
        join_retry,
        turn_wait,
        ..NetworkOptions::default()
    };
    let (width, height) = (app.config().screen_width, app.config().screen_height);
    let mut sink = UiSessionSink {
        presentation,
        screen: screen.clone(),
        buffer: max_render::buffer::RgbaBuffer::new(width, height),
        status: String::new(),
        game_id: request.game_id.clone(),
        recorder,
        leaving: false,
        started: false,
    };

    runtime.block_on(run_network_with_sink(app, &options, Some(&mut sink)))
}

/// Session frames: input (mouse/keys) → HUD, map + HUD → window.
///
/// The two hooks are the phases of the shared session step (SDL/UI Stage C1):
/// [`max_app::net::FrameSink::poll_input`] and
/// [`max_app::net::FrameSink::render`], run by `net::run_game_loop` around the one
/// tick. Input is handled by [`handle_session_input`]: a click on an own unit —
/// selection (a repeated click opens its menu), LMB on a cell — a move order
/// (packet 38), a click on an enemy — attack (08), RMB — select/inspect or cancel
/// the order modes, the buttons End Turn/Menu. The session channel decides what
/// happens to the orders (SDL/UI Stage C2): the network loop collects them itself
/// (`net::flush_hud_orders`) — no `online` flag is passed.
///
/// The window shows the game frame itself: there is no in-window menu bar, and
/// the `Setup` dialog's video rows belong to the menu client, so a session only
/// forwards input to the HUD.
#[cfg(feature = "sdl")]
struct UiSessionSink<'a> {
    /// Window and HD layers; presentation only.
    presentation: &'a mut WindowPresentation,
    screen: Screen,
    buffer: max_render::buffer::RgbaBuffer,
    status: String,
    game_id: String,
    /// QA layer 2.5: the same event stream that goes to the HUD.
    recorder: Option<&'a mut Recorder>,
    /// `Transition::LeaveSession` is waiting for the panel cover halves to close
    /// (`MenuLandingSequence::ClosePanel`, `menulandingsequence.cpp:141`).
    leaving: bool,
    /// The match's first frame: `GameManager_LandingSequence.OpenPanel()`
    /// (`game_manager.cpp:1953`) runs once, on the frame that starts the session.
    started: bool,
}

#[cfg(feature = "sdl")]
impl max_app::net::FrameSink for UiSessionSink<'_> {
    fn poll_input(&mut self, app: &mut App<NetworkDispatcher>) -> bool {
        app.update_visual_units(1.0 / 60.0);

        if !self.started {
            self.started = true;
            // The panel covers of a started match slide apart (`OpenPanel`,
            // `menulandingsequence.cpp:112`).
            app.open_panel();
        }

        // The panel opening/closing animation (`MenuLandingSequence`) on the fixed
        // 1/60 s frame clock of the network session.
        app.advance_panel_animation(1.0 / 60.0);

        // 1. This frame's input → HUD (selection, orders, buttons).
        if let Some(recorder) = self.recorder.as_deref_mut() {
            recorder.begin_frame();
        }

        let (running, events) = self.presentation.window.poll_input();
        // Auto mode: a resize/fullscreen transition re-picks `S` before the
        // frame of this loop iteration is built (`adaptive-scale.md`).
        self.presentation.sync_auto_scale(app.assets());

        for event in events {
            let input = input_event(event);

            if let Some(recorder) = self.recorder.as_deref_mut() {
                recorder.record(
                    input,
                    RecordContext {
                        in_session: true,
                        text_open: app.hud().chat.is_active(),
                    },
                );
            }

            match handle_session_input(app, input) {
                Transition::None => {}
                Transition::LeaveSession => {
                    // `GameManager_GameLoopCleanup` (`game_manager.cpp:2013`):
                    // the panel covers go back over the interface (with `ICLOS0`)
                    // before the session window is left. A repeated request while the
                    // animation runs is the same leave, not a new one.
                    if !self.leaving && !app.close_panel() {
                        self.leaving = true;
                    }
                }
                Transition::Quit => self.leaving = true,
                Transition::ApplyPreferences(preferences) => {
                    app.set_preferences(*preferences);
                    app.persist_preferences();
                }
                // The video rows belong to the `Setup` dialog of the main menu;
                // an in-session `Preferences` window has no room for them.
                Transition::SetVideo(_) => {}
                // The GPU adapter row is likewise a main-menu `Setup` row.
                Transition::SetGpuAdapter(_) => {}
                Transition::StartSession(_)
                | Transition::StartLocal(_)
                | Transition::StartMission(_)
                | Transition::StoryFinished => {}
            }
        }

        if !running || (self.leaving && !app.panel_closing()) {
            return false;
        }

        // Preferences active in any match (including network):
        // edge scrolling (`click_scroll`/`quick_scroll`) and the camera following
        // the selection (`follow_unit`). Auto-selection (`auto_select`) is enabled
        // in `App::tick`, which the session step runs.
        app.update_scroll(1.0 / 60.0);
        app.follow_selected_unit();

        true
    }

    fn render(&mut self, app: &mut App<NetworkDispatcher>) -> bool {
        // 2. Frame: map + HUD over it.
        self.status = format!(
            "IN SESSION · {} · tick={} turn={} · LMB select/move · RMB select/cancel · Esc cancel",
            self.game_id,
            app.ticks(),
            app.state_ref().turn_counter()
        );

        let view = ScreenView {
            width: self.buffer.width(),
            height: self.buffer.height(),
            status: &self.status,
            mouse: None,
            focus: 0,
            app: Some(app),
            missions: None,
        };
        // The 1:1 frame is always built: `Screen::render` steps the
        // button-press pulse (its only side effect), which the HD path keeps.
        self.screen.render(&mut self.buffer, view.clone());

        // HD presentation: `640·S × 480·S` from the remaster layers, else the
        // nearest `×S` upscale of the 1:1 frame for the non-session screens.
        self.presentation
            .render_hd(&self.screen, view, &self.buffer);

        // 1.4.2 alt-tab gate: while the window is minimized/occluded the frame
        // is not uploaded, but the network loop keeps ticking — barrier
        // timeouts and turn timers are not affected by focus.
        if self.presentation.window.should_present() {
            let bloom_regions = bloom_regions_for(&self.screen, app);
            if let Err(error) = self.presentation.present(&self.buffer, bloom_regions) {
                eprintln!("SDL: {error}");
                return false;
            }
        }

        // One Tracy frame per drawn loop iteration of a session: in `--ui` this
        // loop replaces the menu loop above while the match runs
        // (no-op without `profile-tracy`).
        tracy_frame!();

        true
    }

    /// The "session is warming up… attempt N" line over the window: while
    /// `SessionHandle::start` is repeated, there are no match frames yet.
    fn join_status(&mut self, message: &str) -> bool {
        self.status = message.to_string();
        // No match yet — the menu application type (default dispatcher).
        let view: ScreenView<'_> = ScreenView {
            width: self.buffer.width(),
            height: self.buffer.height(),
            status: &self.status,
            mouse: None,
            focus: 0,
            app: None,
            missions: None,
        };
        self.presentation.begin_ui_capture();
        self.screen.render(&mut self.buffer, view.clone());
        self.presentation.end_ui_capture();
        self.presentation
            .render_hd(&self.screen, view, &self.buffer);

        if self.presentation.window.should_present() {
            if let Err(error) = self
                .presentation
                .present(&self.buffer, max_render::BloomRegions::none())
            {
                eprintln!("SDL: {error}");
                return false;
            }
        }

        true
    }
}

// ---------------------------------------------------------------------------
// Value parsing
// ---------------------------------------------------------------------------

/// `--scale`: `None`/`0` — fit to the desktop, otherwise 1..=8.
#[cfg(feature = "sdl")]
fn normalized_window_scale(scale: Option<u32>) -> Option<u32> {
    match scale {
        None | Some(0) => None,
        Some(value) => Some(value.clamp(1, max_render::frame_scale::MAX_SCALE)),
    }
}

fn parse_endpoint(value: &str) -> Result<(String, u16)> {
    match value.rsplit_once(':') {
        Some((host, port)) if !host.is_empty() => {
            let port: u16 = port
                .parse()
                .with_context(|| format!("некорректный порт в {value}"))?;
            Ok((host.to_string(), port))
        }
        _ => Ok((value.to_string(), DEFAULT_GRPC_PORT)),
    }
}

/// `--connect <host[:port]>` without `--join`: the direct P2P host endpoint.
///
/// The fallback port is the host's ENet port ([`DEFAULT_HOST_PORT`] = 31554),
/// not the Horizon gRPC port: no Horizon RPC is involved in the host mode.
fn parse_direct_endpoint(value: &str) -> Result<(String, u16)> {
    match value.rsplit_once(':') {
        Some((host, port)) if !host.is_empty() => {
            let port: u16 = port
                .parse()
                .with_context(|| format!("некорректный порт в {value}"))?;
            Ok((host.to_string(), port))
        }
        _ => Ok((value.to_string(), DEFAULT_HOST_PORT)),
    }
}

fn parse_u32(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<u32> {
    let value = args
        .next()
        .with_context(|| format!("{flag} требует число"))?;
    value
        .parse()
        .with_context(|| format!("{flag}: ожидалось число, получено {value}"))
}

fn parse_u8(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<u8> {
    let value = args
        .next()
        .with_context(|| format!("{flag} требует число"))?;
    value
        .parse()
        .with_context(|| format!("{flag}: ожидалось число 0..=255, получено {value}"))
}

fn parse_level(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<u8> {
    let value = parse_u8(args, flag)?;

    if ResourceLevel::new(value).is_none() {
        bail!("{flag}: уровень ресурсов должен быть 0..=2, получено {value}");
    }

    Ok(value)
}

/// Repository root, if `cargo run` is launched from `game-client/` or the root.
fn repository_root() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;

    for candidate in [cwd.clone(), cwd.join("..")] {
        let candidate = candidate.canonicalize().unwrap_or(candidate);
        if candidate.join("game-client").is_dir() && candidate.join("origins/max-original").is_dir()
        {
            return Some(candidate);
        }
    }

    None
}

fn print_help() {
    println!(
        "\
game-client — клиент M.A.X. (core + net + assets + render)

ИСПОЛЬЗОВАНИЕ:
    max-brh.exe [ОПЦИИ]                     # по умолчанию — GUI (окно SDL3)
    max-brh.exe --demo <save> [--turns N] [ОПЦИИ]
    max-brh.exe --new-game [ОПЦИИ]
    max-brh.exe --host [--listen <ip>] [--host-port <port>] [--min-players N] [--host-policy pause|eliminate] [--turns N] [ОПЦИИ]
    max-brh.exe --connect <host:port>                   # прямой гость P2P-хоста (режим хоста)
    max-brh.exe --connect <host[:port]> --join <game_id> [--sdl] [ОПЦИИ]

РЕЖИМЫ:
    (без флагов)         интерактивное меню: создать/выбрать игру и играть
                         (GUI по умолчанию, feature sdl в default-features;
                         то же, что --ui)
    --ui                 совместимый alias для запуска по умолчанию (GUI)
    --demo <save>        V70-сейв → N тиков → digest (headless)
    --new-game           локальная партия (setup::generate_map) + кадр
    --host               сервер P2P-режима: ENet + лобби 28…34 и свой
                         игровой цикл за команду хоста (headless)
    --listen <ip>        адрес ENet-сервера хоста (по умолчанию 0.0.0.0)
    --host-port <port>   UDP-порт ENet-сервера хоста (31554)
    --min-players N      READY-порог лобби, включая хоста (2; 1..=4)
    --host-policy P      политика сессии: pause (по умолчанию) | eliminate
    --connect <host>     Horizon gRPC (порт по умолчанию {}) + ENet-сессия;
                         без --join — прямой адрес ENet-сервера хоста
    --join <game_id>     игра для --connect (режим Horizon)
    --sdl                окно SDL3 для --connect --join (feature sdl — в default)
    --record <file.qa>   записать ручную игру в QA-сценарий (GUI; --ui не нужен;
                         существующий файл не перезаписывается — суффикс -1;
                         без SDL запись доступна как API max_app::qa::Recorder)

НАСТРОЙКИ ГРАФИКИ (диалог Setup главного меню, кнопка Setup):
    Resolution → циклическая ячейка по 9 стандартным разрешениям окна
                         (640x480, 800x600, 1024x768, 1280x960, 1280x720,
                         1366x768, 1600x900, 1920x1080, 1920x1440; клик/Space/
                         Left-Right): окно открывается точно WxH, кадр
                         640x480·S вписывается дробно, у 16:9 — поля
                         (letterbox). Смена на лету (презентация only: состояние
                         партии, симуляция и сессия не меняются)
    Antialiasing → Off / FXAA / SMAA
                         GPU-сглаживание кадра на лету (без переоткрытия окна;
                         при S=1 — Off; SMAA — три прохода: края → веса → смешивание)
    GPU adapter → Auto / <имена Vulkan-адаптеров>
                         адаптер, на котором создаётся устройство AA-пути
                         (SDL 3.5 даёт выбор класса high-performance/low-power;
                         имя сопоставляется с классом). Выбор пересоздаёт
                         устройство на следующем кадре и ПЕРЕЗАПИСЫВАЕТ
                         display.gpu_adapter в settings.jsonc (комментарии файла
                         сохраняются), поэтому переживает перезапуск
    Приоритет на запуске — CLI > settings.jsonc > дефолт; Resolution/Antialiasing
    действуют до выхода (файл не перезаписывают), GPU adapter — сохраняется.
    Выход из игры — Esc/главное меню (пункта Exit в окне больше нет).

ИГРА:
    --turns N            тиков в --demo (5) / лимит ходов в --connect и --host
                         (0 — без лимита)
    --reconnect-attempts N   попыток переподключения при разрыве ENet (3; 0 — выкл.)
    --reconnect-timeout S    таймаут одной попытки переподключения в секундах (10)
    --join-retry-attempts N  попыток первого подключения после Create game (6;
                             0 — одна попытка без ретраев)
    --join-retry-timeout S   таймаут одной попытки подключения в секундах (4);
                             backoff 1,2,3,5,8,11 с, окно ретраев ~30 с
    --turn-wait N        окно ввода в фазе PLAY сессии, секунды (0 — сразу)
    --scale N            устаревший путь окна: кадр 640x480 × N (pixel-perfect,
                         S=1; 0 — подобрать окно под рабочий стол при текущем S).
                         HD с множителем окна — --hd/--hd-scale вместе с --scale
    --fullscreen         окно в безрамочном полноэкранном режиме на весь монитор
                         (Alt+Enter переключает в игре; рендер тот же кадр)
    --hd                 HD-режим ремастера (`remaster-hd.md` §R7): кадр 640x480·S,
                         тайлы/спрайты/хром/шрифты из HD-слоёв (по умолчанию S=2;
                         HD ×2 — режим запуска без флагов); презентация only —
                         симуляция, snapshot/CRC и golden 1:1 не меняются, без
                         ассетов — по-ассетный fallback
    --hd-scale N         кратность HD: 2 или 4 (включает --hd; 1 — pixel-perfect)
    (без флагов)         S адаптивный: наибольший S из {{1,2}}, у которого
                         рендер-кадр 640x480·S покрывает контент-область окна —
                         1:1 или даунскейл; окно крупнее кадра x2 растягивает
                         его. Авто-S не поднимается до 4 (~15 fps): S=4 — только
                         явный --hd-scale 4/display.scale. Пересчёт на
                         ресайзе окна и входе/выходе из полного экрана
                         (Alt+Enter), HD-слои перезагружаются на лету.
                         --resolution/--hd/--hd-scale/--scale N/display.scale/
                         display.resolution/window.scale и выбор в Setup
                         отключают адаптив (до нового запуска без них)
    --resolution WxH     стандартное целевое разрешение ОКНА (9 значений:
                         640x480, 800x600, 1024x768, 1280x960, 1280x720,
                         1366x768, 1600x900, 1920x1080, 1920x1440; скрытый
                         legacy-alias 2560x1920): окно открывается точно WxH,
                         S выводится из цели (наибольший S с fit>=1), кадр
                         вписывается дробно; у 16:9 — чёрные поля по бокам
                         (letterbox). Не сочетается с --scale; с --hd-scale —
                         только при совпадении S. Презентация only
    --aa off|fxaa|smaa   GPU-сглаживание кадра (Vulkan/SPIR-V, затем blit):
                         off — без сглаживания (дефолт), fxaa — один проход,
                         smaa — три прохода (края → веса → смешивание, LUT
                         AreaTex/SearchTex); только GUI и только при S>1;
                         snapshot/CRC и golden 1:1 не меняются
    --bloom off|on       мягкое свечение (bloom-design.md): маски эмиссива из
                         кадра до AA (огни+бирюза заводов, вспышки взрывов/
                         выстрелов, зелёная полоска топлива), сепарабельный
                         blur ¼-разрешения, аддитивный композит после AA;
                         7 проходов GPU. Только GUI и только при S>1;
                         дефолт on (решение владельца 2026-12-05), при S=1 —
                         принудительно off (golden 1:1 байт-в-байт);
                         snapshot/CRC не меняются
    --bloom-intensity N  сила базового ореола, 0..=100 % (по умолчанию 50)
    --bloom-radius N     размер базового ореола в логических пикселях
                         640x480, 1..=4 (по умолчанию 2; одинаков на S=2 и S=4)
    --bloom-flash-intensity N
                         сила ореола взрывов/выстрелов, 0..=100 % (по
                         умолчанию 80 — интенсивнее базового)
    --bloom-flash-radius N
                         размер ореола взрывов/выстрелов, 1..=4 (по умолчанию
                         3 — больше базового радиуса)
    --bloom-fuel-intensity N
                         сила зелёного ореола полоски топлива, 0..=100 % (по
                         умолчанию 30 — умеренная)
    --remaster-dir DIR   каталог HD-ассетов и remaster-manifest.json
                         (по умолчанию game-client/target/remaster)
    --settings PATH      settings.jsonc с разрешением/сглаживанием/GPU-адаптером/
                         масштабом/полным экраном (приоритет CLI > settings.jsonc >
                         дефолт; по умолчанию settings.jsonc рядом с exe
                         (каталог игры), в dev-раскладке — рабочий каталог
                         или корень репозитория). JSONC: комментарии и
                         висячие запятые разрешены; неизвестный ключ — ошибка
    --fps                печатать статистику кадра (`PRESENT: …`) в stderr
                          раз в 60 кадров: бюджет 16.67 мс, измеренный fps,
                          max_fps и over_200fps — число кадров выше лимита
                          200 fps главного цикла (гейт: 0)
    --debug-text         рисовать отладочный текст порта (строки статуса меню и
                          экранов, `LOCAL · turn … · tick=…`, журнал HUD).
                          По умолчанию выключен — оригинальные экраны его не
                          имеют. То же — MAXBRH_DEBUG_TEXT=1. Презентация only:
                          snapshot/CRC не меняются
    --tracy              запустить Tracy-клиент для этого прогона (сборка с
                          feature profile-tracy; без фичи — сообщение и обычный
                          запуск). То же — MAXBRH_TRACY=1. Наблюдение only:
                          snapshot/CRC не меняются (development/profiling.md)
    --seed N             seed ГПСЧ для --new-game
    --raw/--fuel/--gold/--derelicts N   уровни ресурсов 0..=2 (по умолчанию 1/1/1/0)
    --world N            планета 0..=23 (по умолчанию 0 — Snowcrab)
    --player <name>      имя игрока в лобби
    --team N             слот команды 0..=3
    --clan N             клан 0..=8 (0 — случайный)
    --password <pw>      пароль игры
    --out <frame.ppm>    записать кадр --new-game в PPM

ДАННЫЕ:
    --data-dir <dir>     каталог MAX.RES/COLOR.PAL (по умолчанию origins/max-original)
    --assets-dir <dir>   каталог PATCHES.RES (по умолчанию assets)
    --world-dir <dir>    каталог .WRL-карт (по умолчанию рядом с MAX.RES)
    --max-res/--patches/--palette <path>   отдельные пути
    --handshake-patches <path>             PATCHES.RES только для data_hash
                                           (необязательно: без флага клиент сам
                                           пробует полный хэш, затем только
                                           MAX.RES — сервер без PATCHES.RES)
    --width/--height N   размер **кадра** (по умолчанию 640x480 — окно
                         оригинала); окно = кадр × --scale

ПРИМЕРЫ:
    max-brh.exe                                     # GUI: меню + партия
    max-brh.exe --demo origins\\max-original\\SAVE1.CAM --turns 5
    max-brh.exe --new-game --world 12 --seed 42 --out frame.ppm
    max-brh.exe --connect 127.0.0.1:8082 --join demo --sdl
    cargo run -p max_app                             # из game-client/: GUI (default)
    cargo run -p max_app --features sound            # GUI + звук
    cargo run -p max_app --no-default-features -- --demo ...   # headless

ОКРУЖЕНИЕ:
    MAX_LOG=debug|trace           уровень логов (RUST_LOG тоже читается;
                                  без env-filter — простой глобальный уровень)
",
        DEFAULT_GRPC_PORT
    );
}

#[cfg(test)]
#[path = "main_tests.rs"]
mod tests;
