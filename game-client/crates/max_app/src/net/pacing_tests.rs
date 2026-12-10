//! Frame pacing of a windowed lockstep session (owner defect: the match stutters).
//!
//! The driver used to sleep `tick_interval` (20 ms) after every drawn frame and to
//! poll the transport on a 2 ms timer while a barrier waited, so the frame cost
//! `render + 20 ms`, the cadence followed the rendering time and it changed at
//! every phase (play loop ~40 fps, barrier wait ~50 fps). The gate below drives a
//! real two-client match over loopback with a **windowed** sink and measures the
//! wall-clock interval between the drawn frames: one frame per 60 Hz period, no
//! 20 ms step, no timer-driven burst at a phase boundary.
//!
//! The measured client is a real lockstep peer: it plays its turn, presses End
//! Turn, waits at 52/54/45 and receives the next round — exactly the phases whose
//! change used to reset the cadence.

use super::*;
use crate::host::SessionPolicy;
use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use max_core::enums::{PlayMode, TeamClan};
use max_core::geo::Point;
use max_core::team::{TeamKind, TeamUnits};
use max_core::universe::GameUniverse;
use max_net::{DataHash, HostConfig, HostHandle, Session, HOST_TIMEOUT_MIN};

/// Roster of the gate: host node 10 in the RED jar, guest 11 in the GREEN jar.
const NODES: [u16; PLAYER_TEAM_COUNT] = [10, 11, 0, 0];
/// Rounds both clients finish before the run ends (their lockstep turns match).
const ROUNDS: u32 = 6;
/// Frames the measured client plays before it presses End Turn.
const PLAY_FRAMES: u32 = 10;

/// A two-team network app without game data: one tank per occupied team, the team
/// types of `Remote_SetupPlayers` (own slot `Player`, the peer `Remote`).
fn pacing_app(local_team: TeamId) -> App<NetworkDispatcher> {
    let mut app = App::<NetworkDispatcher>::new_network(
        AppConfig::default(),
        local_team,
        PlayMode::TurnBased,
    );
    let mut universe =
        GameUniverse::with_dispatcher(NetworkDispatcher::new(local_team, PlayMode::TurnBased));
    for team in 0..PLAYER_TEAM_COUNT {
        universe
            .team_mut(TeamId(team as u8))
            .expect("team slot")
            .team_type = TeamKind::None;
    }
    *universe.team_units_table_mut() =
        std::array::from_fn(|_| TeamUnits::with_clan(TeamClan::Random));

    for (index, &node) in NODES.iter().enumerate() {
        if node == 0 {
            continue;
        }
        let team = TeamId(index as u8);
        universe.team_mut(team).expect("team slot").team_type = if team == local_team {
            TeamKind::Player
        } else {
            TeamKind::Remote
        };
        if let Some(units) = universe.team_units_mut(team) {
            units.gold = 1_000;
        }
        universe
            .spawn_unit(
                UnitType::Tank,
                team,
                Point::new(20 + index as i16 * 5, 20),
                0,
            )
            .expect("tank spawns");
    }
    universe.set_player_team(local_team);
    universe.set_play_mode(PlayMode::TurnBased);
    // The round entry of the real install (`App::initialize_game`): the Turn Based
    // loop plays the teams the round cursor points at, one per iteration.
    universe.begin_round();
    let _ = universe.start_next_team();
    app.universe = universe;
    app
}

/// Sink of the measured client: records every presented frame and presses End Turn
/// after [`PLAY_FRAMES`] frames, so the rounds advance without a human.
struct PacingSink {
    /// Instant of the last presented frame.
    last: Option<Instant>,
    /// Intervals between consecutive presented frames.
    intervals: Vec<Duration>,
    /// Frames played in the current round.
    played: u32,
    /// Rounds the local End Turn closed.
    rounds: u32,
}

impl PacingSink {
    fn new() -> Self {
        Self {
            last: None,
            intervals: Vec::new(),
            played: 0,
            rounds: 0,
        }
    }

    /// Registers one presented frame; presses End Turn when the local turn played
    /// its [`PLAY_FRAMES`].
    fn note_frame(&mut self, app: &mut App<NetworkDispatcher>) {
        let now = Instant::now();

        if let Some(last) = self.last.replace(now) {
            self.intervals.push(now - last);
        }

        // A Turn Based round runs one team at a time; only the local team's own
        // turn accumulates play frames and can be closed by the scripted player.
        if app.state_ref().active_turn_team() != app.state_ref().player_team() {
            self.played = 0;

            return;
        }

        self.played += 1;
        if self.played == PLAY_FRAMES {
            self.played = 0;
            self.rounds += 1;
            app.hud_mut().request_end_turn();
        }
    }
}

impl crate::session::SessionFrame<NetworkDispatcher> for PacingSink {
    fn poll_input(&mut self, _app: &mut App<NetworkDispatcher>, _dt: f32) -> bool {
        true
    }

    fn render(&mut self, app: &mut App<NetworkDispatcher>) -> bool {
        self.note_frame(app);

        true
    }

    fn wait_frame(&mut self, app: &mut App<NetworkDispatcher>) -> bool {
        self.note_frame(app);

        true
    }
}

/// Median and 90th percentile of `samples` (milliseconds).
fn percentiles(mut samples: Vec<Duration>) -> (f64, f64) {
    samples.sort_unstable();
    let nth = |fraction: f64| {
        let index = (fraction * (samples.len() - 1) as f64).round() as usize;
        samples[index].as_secs_f64() * 1_000.0
    };

    (nth(0.5), nth(0.9))
}

/// Drives a real two-client match over loopback; returns the guest's frame
/// intervals and its stats.
fn measure_match() -> (Vec<Duration>, GameLoopStats, u32) {
    std::thread::Builder::new()
        .name("pacing-gate".to_string())
        .stack_size(64 * 1024 * 1024)
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(4)
                .enable_all()
                .build()
                .expect("pacing runtime");

            let measured = runtime.block_on(async {
                tokio::time::timeout(Duration::from_secs(60), async {
                    let socket =
                        std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).expect("probe socket");
                    let port = socket.local_addr().expect("probe addr").port();
                    drop(socket);

                    let hash = DataHash::from_bytes(b"max", b"patches");
                    let handle = HostHandle::bind(HostConfig {
                        bind_ip: Ipv4Addr::LOCALHOST,
                        port,
                        heartbeat: Duration::ZERO,
                        host_timeout: HOST_TIMEOUT_MIN,
                        ..HostConfig::new(Ipv4Addr::LOCALHOST, port, hash)
                    })
                    .expect("bind pacing host");
                    let config = SessionConfig::new("127.0.0.1", port, "", hash);
                    let session = Session::connect(config.clone()).await.expect("guest TP 00");

                    let host = p2p::P2pTransport::host(
                        handle,
                        p2p::P2pRoster::new(10, 10, NODES),
                        TeamId(0),
                        SessionPolicy::Pause,
                        HOST_TIMEOUT_MIN,
                        Duration::from_millis(50),
                    );
                    let guest = p2p::P2pTransport::guest(
                        SessionIo::new(session.start(), config.clone(), ReconnectPolicy::default()),
                        config,
                        DirectEndpoint {
                            host: "127.0.0.1".to_string(),
                            port,
                        },
                        p2p::P2pRoster::new(11, 10, NODES),
                        TeamId(1),
                        SessionPolicy::Pause,
                        HOST_TIMEOUT_MIN,
                        ReconnectPolicy::default(),
                    );

                    // The host is headless: it closes its turn at once, so the guest
                    // owns the whole play phase of every round.
                    let host_options = NetworkOptions {
                        max_turns: ROUNDS,
                        ..NetworkOptions::default()
                    };
                    // The measured client: a windowed, interactive session.
                    let guest_options = NetworkOptions {
                        max_turns: ROUNDS,
                        turn_wait: TURN_WAIT_UNTIL_END_TURN,
                        ..NetworkOptions::default()
                    };

                    let host_fut = async move {
                        let mut app = pacing_app(TeamId(0));
                        let mut io = host;
                        let mut sink: Option<NetFrame<'_>> = None;
                        let stats = app
                            .run_game_loop(&mut io, &host_options, &mut sink)
                            .await
                            .expect("host game loop");
                        io.shutdown().await;
                        stats
                    };
                    let guest_fut = async move {
                        let mut app = pacing_app(TeamId(1));
                        let mut io = guest;
                        let mut sink = PacingSink::new();
                        let stats = {
                            let mut frame: Option<NetFrame<'_>> = Some(&mut sink);
                            app.run_game_loop(&mut io, &guest_options, &mut frame)
                                .await
                                .expect("guest game loop")
                        };
                        io.shutdown().await;
                        (sink.intervals, stats, sink.rounds)
                    };

                    let (host_stats, guest) = tokio::join!(host_fut, guest_fut);

                    assert_eq!(
                        host_stats.turns_finished, ROUNDS,
                        "the host finished the rounds"
                    );
                    assert_eq!(
                        guest.1.turns_finished, ROUNDS,
                        "the guest finished the rounds"
                    );
                    assert_eq!(host_stats.desyncs, 0, "no desyncs (host)");
                    assert_eq!(guest.1.desyncs, 0, "no desyncs (guest)");

                    guest
                })
                .await
                .expect("pacing gate timed out")
            });

            runtime.shutdown_timeout(Duration::from_secs(1));
            measured
        })
        .expect("spawn pacing thread")
        .join()
        .expect("pacing gate")
}

/// The drawn frames of a windowed session keep the 60 Hz cadence: the frame is not
/// `render + 20 ms` anymore, and a phase boundary (End Turn, 52/54/45) does not
/// change the period.
#[test]
fn a_windowed_session_draws_on_the_sixty_hertz_deadline() {
    let (intervals, stats, rounds) = measure_match();

    assert_eq!(rounds, ROUNDS, "the guest pressed End Turn once per round");
    assert!(
        stats.turns_finished == ROUNDS,
        "the measured client finished {ROUNDS} lockstep turns"
    );
    assert!(
        intervals.len() >= 60,
        "the gate measured {} frame intervals, expected at least 60",
        intervals.len()
    );

    let (median, p90) = percentiles(intervals.clone());
    eprintln!(
        "PRESENT pacing: frames={} median={median:.2}ms p90={p90:.2}ms",
        intervals.len()
    );

    // The frame deadline is 16.67 ms. A 20 ms tick sleep on top of the rendering
    // made the median ~23-25 ms; the tolerance below catches that regression with
    // room for scheduler noise on a loaded CI runner.
    assert!(
        median <= 20.0,
        "median frame interval {median:.2} ms misses the 60 Hz cadence \
         (a fixed tick sleep after the render is back?)"
    );
    assert!(
        p90 <= 30.0,
        "p90 frame interval {p90:.2} ms: the cadence is not stable"
    );
}
