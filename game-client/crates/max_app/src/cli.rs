//! Command-line modes and the argument parser.
//!
//! Split from `main` under HR-2.2; behaviour-neutral.

use super::*;

/// What to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Demo,
    NewGame,
    Connect,
    /// P2P host: ENet server + server-side lobby (`PLAN-host-mode.md` §5 H2)
    /// and the host's own lockstep match (H3).
    Host,
    Ui,
}

impl Cli {
    /// The presentation mode and render scale of `--hd` / `--hd-scale`
    /// (`remaster-hd.md` §R7), **flags only**: an empty flag set normalizes to
    /// `S = 1`. The launch default is the same 1:1 through
    /// [`Self::presentation_settings`] and `settings::DEFAULT_RENDER_SCALE`; HD
    /// is an explicit presentation choice, and the pixel-perfect `640×480`
    /// pipeline never loads a remaster asset.
    ///
    /// This is the CLI-only normalization used by the tests of the flags;
    /// [`Self::presentation_settings`] adds the `settings.jsonc` layer.
    #[cfg(test)]
    pub(crate) fn presentation(
        &self,
    ) -> Result<(max_render::PresentationMode, max_render::RenderScale)> {
        max_render::PresentationMode::from_flags(self.hd, self.hd_scale)
            .map_err(|error| anyhow!("{error}"))
    }

    /// The effective presentation: `CLI > settings.jsonc > default`
    /// (`max_app::settings`). The CLI flags are the same parameters
    /// [`Self::presentation`] normalizes; the file supplies the values the
    /// command line did not name.
    #[cfg_attr(not(feature = "sdl"), allow(dead_code))]
    pub(crate) fn presentation_settings(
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

    pub(crate) fn parse() -> Result<Self> {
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
    pub(crate) fn start_tracy(&self) {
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

    /// The telemetry request of this run (Ar9): `None` without `--debug-trace`.
    ///
    /// [`max_app::telemetry::init`] receives this config; `None` means the run
    /// installs only the file `fmt` subscriber and starts no OTLP exporter.
    pub(crate) fn trace_exporter(&self) -> Option<max_app::telemetry::TelemetryConfig> {
        if !self.debug_trace {
            return None;
        }

        Some(max_app::telemetry::TelemetryConfig::otlp(
            self.metrics_endpoint,
            log_level(),
        ))
    }

    /// Argument parsing without checking for the SDL feature (it is checked by
    /// [`Cli::parse`]): this way CLI tests do not depend on the build's feature set.
    pub(crate) fn parse_from(args: impl IntoIterator<Item = String>) -> Result<Self> {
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
            uat: false,
            autosave_every_turn: false,
            uat_save_dir: None,
            tracy: false,
            debug_trace: false,
            metrics_endpoint: max_app::telemetry::DEFAULT_METRICS_PORT,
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
                // Telemetry for this run (Ar9, test-infrastructure-design §11):
                // DEBUG spans + the four catalog metrics. The flag is accepted by
                // every build; a build without `telemetry` reports it and
                // continues (no OTLP). Observation only — the CRC is unchanged.
                "--debug-trace" => {
                    cli.debug_trace = true;
                }
                // `--metrics-endpoint <port>`: OTLP HTTP port (default 7070).
                "--metrics-endpoint" => {
                    let value = parse_u32(&mut args, "--metrics-endpoint")?;
                    let port = u16::try_from(value).map_err(|_| {
                        anyhow!("--metrics-endpoint должен быть 1..=65535, получено {value}")
                    })?;

                    if port == 0 {
                        bail!("--metrics-endpoint должен быть 1..=65535, получено 0");
                    }

                    cli.metrics_endpoint = port;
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
                // UAT/debug run (`docs/development/uat-debugging.md`): per-turn
                // V70 saves plus a panic backtrace in `logs/maxgame.log`.
                "--uat" => cli.uat = true,
                "--autosave-every-turn" => cli.autosave_every_turn = true,
                "--uat-save-dir" => {
                    cli.uat_save_dir = Some(PathBuf::from(
                        args.next().context("--uat-save-dir требует каталог")?,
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

        // `--debug-trace` / `MAXBRH_DEBUG_TRACE=1` (the `--tracy` precedent).
        cli.debug_trace |= debug_trace_env_enabled();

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

        // UAT (`--uat`/`--autosave-every-turn`): `--uat` is the whole debug run,
        // the second flag only the per-turn saves. The directory is resolved once,
        // after the portable catalog is known.
        if cli.uat {
            cli.autosave_every_turn = true;
        }
        if cli.uat_save_dir.is_some() && !cli.autosave_every_turn {
            bail!("--uat-save-dir требует --uat или --autosave-every-turn");
        }
        if cli.autosave_every_turn {
            let root = repository_root();
            cli.config.uat_saves_dir = Some(resolve_uat_saves_dir(
                cli.uat_save_dir.as_deref(),
                cli.config.game_root.as_deref(),
                root.as_deref(),
            ));
            cli.config.autosave_every_turn = true;
        }

        Ok(cli)
    }

    /// GUI (default mode, also `--ui`) requires the `sdl` feature — it is in
    /// default (`sdl-from-source`), so we get here only with a build using
    /// `--no-default-features`. Headless modes (`--demo`/`--new-game`/
    /// `--connect` without `--sdl`) do not require SDL.
    #[cfg(not(feature = "sdl"))]
    pub(crate) fn ensure_gui_available(&self) -> Result<()> {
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
    pub(crate) fn ensure_gui_available(&self) -> Result<()> {
        Ok(())
    }

    pub(crate) fn new_game_config(&self) -> NewGameConfig {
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
