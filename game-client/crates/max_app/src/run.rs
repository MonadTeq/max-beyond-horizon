//! Mode dispatch: demo, new game, connect and host runs.
//!
//! Split from `main` under HR-2.2; behaviour-neutral.

use std::path::Path;

use max_app::local::LocalPhase;

use super::*;

pub(crate) fn run(cli: Cli) -> Result<()> {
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
pub(crate) fn run_demo(cli: &Cli) -> Result<()> {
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

    // UAT (`--uat`/`--autosave-every-turn`): `--turns` counts **completed
    // rounds**, and every round leaves its own `save<turn>.dta` on disk.
    if cli.config.autosave_every_turn {
        return run_uat_demo(&mut app, &save, turns);
    }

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

/// `--demo --uat`: play `turns` completed rounds headlessly.
///
/// The UAT run redefines `--turns` for the demo: the save is loaded as a local
/// match, the human turn is closed and the AI turns run, so the ordinary
/// end-of-round hook writes one `save<turn>.dta` per round
/// ([`max_app::App::uat_autosave`]). This is the headless check of the UAT gate;
/// the interactive run reaches the same hook through the local clock.
fn run_uat_demo(app: &mut App, save: &Path, turns: u32) -> Result<()> {
    app.load_v70_path(save)
        .map_err(|error| anyhow!("uat-demo: {error}"))?;

    let first_turn = app.state_ref().turn_counter();
    let mut played = 0u32;
    let mut frames = 0u64;
    let mut spins = 0u64;
    // One AI turn is ~121 ticks; the fuse leaves orders of magnitude of headroom
    // and turns a wedged round into an error instead of a hung CI job.
    let frame_limit = 20_000 * u64::from(turns.max(1));

    while played < turns {
        if app.local().is_some_and(|local| local.finished()) {
            break;
        }

        let Some(phase) = app.local().map(|local| local.phase) else {
            break;
        };

        match phase {
            LocalPhase::Finished => break,
            LocalPhase::PlayerTurn => {
                // The hot-seat «Begin turn» window blocks End Turn.
                if app.local().is_some_and(|local| local.notice.is_some()) {
                    app.local_acknowledge_turn();
                }
                // The UAT run has no player to reallocate a deficit: its close uses
                // the forced `RefreshOrders(team, true)` rule of the turn timer.
                app.local_end_turn_forced();
                spins += 1;
            }
            _ => {
                app.local_update(max_app::presentation::SIMULATION_DT);
                frames += 1;
            }
        }

        // A round may close during the human End Turn or during a later AI turn,
        // so the completed count is the distance the counter travelled.
        played = (app.state_ref().turn_counter() - first_turn).max(0) as u32;

        if frames + spins > frame_limit {
            bail!(
                "uat-demo: предохранитель сработал (frames={frames}, spins={spins}, limit={frame_limit})"
            );
        }
    }

    println!(
        "uat-demo: save={} turns={} played={} first_turn={} last_turn={} frames={} dir={}",
        save.display(),
        turns,
        played,
        first_turn,
        app.state_ref().turn_counter(),
        frames,
        app.uat_saves_dir().display()
    );
    println!("{}", app.digest());

    Ok(())
}

/// `--new-game`: local map generation, frame in PPM (`--out`).
pub(crate) fn run_new_game(cli: &Cli) -> Result<()> {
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
pub(crate) async fn run_connect(cli: &Cli) -> Result<()> {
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
pub(crate) async fn run_host(cli: &Cli) -> Result<()> {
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
            // A fresh host seed unless the operator pinned one with `--seed` —
            // mirrors `networkmenu.cpp:188` (`Remote_RngSeed = time(nullptr)`).
            // Guests receive it in packet 30 (`LobbyGameSettings::rng_seed`).
            seed: cli.seed.unwrap_or_else(max_app::fresh_match_seed),
            raw: game.raw.value(),
            fuel: game.fuel.value(),
            gold: game.gold.value(),
            derelicts: game.derelicts.value(),
            start_gold: game.start_gold,
            victory_type: game.victory_type,
            victory_limit: game.victory_limit,
        },
        lobby_timeout: DEFAULT_HOST_LOBBY_TIMEOUT,
        max_turns: cli.turns.unwrap_or(0),
        // Headless: no sink, so the turn closes after one frame as before;
        // `--turn-wait` is the interactive window path only.
        turn_wait: Duration::from_secs(u64::from(cli.turn_wait_secs.unwrap_or(0))),
        host_timeout: cli.host_timeout.unwrap_or(max_net::DEFAULT_HOST_TIMEOUT),
        heartbeat: Duration::from_millis(u64::from(
            cli.host_heartbeat_ms
                .unwrap_or(DEFAULT_HEARTBEAT_PERIOD.as_millis() as u32),
        )),
        no_fow: cli.no_fow,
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
pub(crate) fn join_retry_policy(cli: &Cli) -> JoinRetryPolicy {
    let mut policy = JoinRetryPolicy::default();
    if let Some(attempts) = cli.join_retry_attempts {
        policy.attempts = attempts;
    }
    if let Some(seconds) = cli.join_retry_timeout_secs {
        policy.timeout = Duration::from_secs(u64::from(seconds));
    }
    policy
}
