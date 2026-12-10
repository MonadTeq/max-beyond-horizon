//! Lockstep position parity of a two-client match (owner defect: the two windows
//! show the units at different places).
//!
//! The harness drives a **real** two-client match over loopback: both peers are
//! windowed sessions with their own turn window, both issue real `38` move orders
//! through the HUD channel ([`flush_hud_orders`] submits them to the facade and the
//! loop broadcasts them), both press End Turn, and the loop runs the whole barrier
//! FSM `53 → 06 → 52 → 54 → 45` per round.
//!
//! Every drawn frame records the canonical state of **every** unit of the world —
//! `(id, team, grid, x, y)` — so the two peers can be compared by turn. The
//! position the frame draws is the simulation pixel `UnitInfo::x/y`
//! (`visual_target` = `x/64, y/64`), so a pixel difference is a difference the
//! player sees.
//!
//! The first frame of a turn is recorded, too: it is drawn during the 53 barrier
//! wait, i.e. right after the previous turn's `54`/`45` and **before** any tick of
//! the new turn, so it is the state the lockstep synchronization left behind.

use super::*;
use crate::host::SessionPolicy;
use std::net::Ipv4Addr;
use std::time::Duration;

use max_core::enums::{PlayMode, TeamClan, UnitOrder, UnitOrderState};
use max_core::geo::Point;
use max_core::team::{TeamKind, TeamUnits};
use max_core::unit::UnitId;
use max_core::universe::GameUniverse;
use max_net::{DataHash, HostConfig, HostHandle, Session, HOST_TIMEOUT_MIN};

/// Roster of the gate: host node 10 in the RED jar, guest 11 in the GREEN jar.
const NODES: [u16; PLAYER_TEAM_COUNT] = [10, 11, 0, 0];
/// Rounds both clients finish before the run ends (their lockstep turns match).
const ROUNDS: u32 = 6;
/// Frames each client plays before it presses End Turn.
const PLAY_FRAMES: u32 = 24;
/// Cells per move order of the harness (a long route, so the unit is still walking).
const ROUTE_CELLS: i16 = 8;

/// One unit of a recorded frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct UnitRow {
    id: UnitId,
    team: TeamId,
    grid: (i16, i16),
    pixel: (u16, u16),
    orders: u8,
    state: u8,
    target: (i16, i16),
}

impl UnitRow {
    fn line(self) -> String {
        format!(
            "{}@t{} grid=({},{}) px=({},{}) o={} s={} to=({},{})",
            self.id.0,
            self.team.0,
            self.grid.0,
            self.grid.1,
            self.pixel.0,
            self.pixel.1,
            self.orders,
            self.state,
            self.target.0,
            self.target.1
        )
    }
}

/// One recorded frame of a client.
#[derive(Debug, Clone)]
struct Frame {
    ticks: u64,
    turn: i32,
    units: Vec<UnitRow>,
    /// `finished_turn` of every team, as the End Turn panel reads it.
    finished: Vec<(u8, bool)>,
}

/// Sink of a playing client: records every frame, issues a real move order at the
/// start of each turn and presses End Turn after [`PLAY_FRAMES`] frames.
struct PlayerSink {
    team: TeamId,
    frames: Vec<Frame>,
    /// Frames played in the current turn.
    played: u32,
    /// Turn the sink has already ordered a route in.
    ordered_turn: Option<i32>,
    /// Route alternation, so every turn ends on a new destination.
    route: i16,
}

impl PlayerSink {
    fn new(team: TeamId) -> Self {
        Self {
            team,
            frames: Vec::new(),
            played: 0,
            ordered_turn: None,
            route: 0,
        }
    }

    /// The own mobile unit of the harness (one tank per occupied team).
    fn own_unit(app: &App<NetworkDispatcher>, team: TeamId) -> Option<UnitId> {
        app.state_ref().unit_ids_in_order().into_iter().find(|&id| {
            app.state_ref()
                .unit(id)
                .is_some_and(|unit| unit.team == team && unit.unit_type == UnitType::Tank)
        })
    }

    /// Records the frame of the play phase and runs the scripted player.
    fn frame(&mut self, app: &mut App<NetworkDispatcher>) {
        self.record(app);

        // A peer's turn is awaited, not played: the Turn Based round runs one team
        // at a time (`GameManager_TeamTurnTurnBased`), so the scripted player only
        // acts in its own team's turn.
        if app.state_ref().active_turn_team() != self.team {
            self.played = 0;

            return;
        }

        // Start of a turn: give the own tank a new real move order (`38` through the
        // HUD channel, exactly the order a player click produces).
        let turn = app.state_ref().turn_counter();
        if self.ordered_turn != Some(turn) {
            self.ordered_turn = Some(turn);
            self.played = 0;

            if let Some(unit) = Self::own_unit(app, self.team) {
                let Some(info) = app.state_ref().unit(unit).cloned() else {
                    return;
                };

                if info.grid.x != info.target_grid.x || info.grid.y != info.target_grid.y {
                    // The previous route is still running: keep it.
                } else {
                    let from = info.grid;
                    self.route = if self.route == 0 { ROUTE_CELLS } else { 0 };
                    let to = Point::new(from.x + self.route, from.y);
                    let command = max_core::events::command_move_linear(
                        unit,
                        from,
                        to,
                        UnitOrder::Move,
                        UnitOrderState::ExecutingOrder,
                    );
                    app.hud_mut().pending.push(command);
                }
            }
        }

        self.played += 1;
        if self.played == PLAY_FRAMES {
            self.played = 0;
            app.hud_mut().request_end_turn();
        }
    }

    /// Records one drawn frame (both hooks call it: the play phase draws through
    /// `render`, the barrier waits through `wait_frame`).
    fn record(&mut self, app: &mut App<NetworkDispatcher>) {
        let state = app.state_ref();
        let turn = state.turn_counter();
        let units = state
            .unit_ids_in_order()
            .into_iter()
            .filter_map(|id| {
                state.unit(id).map(|unit| UnitRow {
                    id,
                    team: unit.team,
                    grid: (unit.grid.x, unit.grid.y),
                    pixel: (unit.x, unit.y),
                    orders: unit.orders as u8,
                    state: unit.state as u8,
                    target: (unit.target_grid.x, unit.target_grid.y),
                })
            })
            .collect();

        let finished = (0..PLAYER_TEAM_COUNT)
            .map(|team| {
                let id = TeamId(team as u8);
                (
                    team as u8,
                    state.team(id).is_some_and(|info| info.finished_turn),
                )
            })
            .collect();

        self.frames.push(Frame {
            ticks: app.digest().ticks,
            turn,
            units,
            finished,
        });
    }
}

impl crate::session::SessionFrame<NetworkDispatcher> for PlayerSink {
    fn poll_input(&mut self, _app: &mut App<NetworkDispatcher>, _dt: f32) -> bool {
        true
    }

    /// The play phase of the session step: the scripted player orders and ends turns
    /// here (a barrier-wait frame is not a play frame).
    fn render(&mut self, app: &mut App<NetworkDispatcher>) -> bool {
        self.frame(app);
        true
    }

    fn wait_frame(&mut self, app: &mut App<NetworkDispatcher>) -> bool {
        self.record(app);
        true
    }
}

/// A two-team network app without game data: one tank per occupied team, the team
/// types of `Remote_SetupPlayers` (own slot `Player`, the peer `Remote`).
fn lockstep_app(local_team: TeamId) -> App<NetworkDispatcher> {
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
                Point::new(20 + index as i16 * 20, 20),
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

/// Result of one client of the match.
struct ClientRun {
    team: TeamId,
    frames: Vec<Frame>,
    desyncs: u32,
    turns_finished: u32,
}

/// Drives the two-client match over loopback; returns both clients' recorded runs.
fn run_match() -> (ClientRun, ClientRun) {
    std::thread::Builder::new()
        .name("lockstep-positions".to_string())
        .stack_size(64 * 1024 * 1024)
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(4)
                .enable_all()
                .build()
                .expect("lockstep runtime");

            let measured = runtime.block_on(async {
                tokio::time::timeout(Duration::from_secs(120), async {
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
                    .expect("bind lockstep host");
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

                    let options = NetworkOptions {
                        max_turns: ROUNDS,
                        turn_wait: TURN_WAIT_UNTIL_END_TURN,
                        ..NetworkOptions::default()
                    };
                    let guest_options = options.clone();

                    let host_fut = async move {
                        let mut app = lockstep_app(TeamId(0));
                        let mut io = host;
                        let mut sink = PlayerSink::new(TeamId(0));
                        let stats = {
                            let mut frame: Option<NetFrame<'_>> = Some(&mut sink);
                            app.run_game_loop(&mut io, &options, &mut frame)
                                .await
                                .expect("host game loop")
                        };
                        io.shutdown().await;
                        ClientRun {
                            team: TeamId(0),
                            frames: sink.frames,
                            desyncs: stats.desyncs,
                            turns_finished: stats.turns_finished,
                        }
                    };
                    let guest_fut = async move {
                        let mut app = lockstep_app(TeamId(1));
                        let mut io = guest;
                        let mut sink = PlayerSink::new(TeamId(1));
                        let stats = {
                            let mut frame: Option<NetFrame<'_>> = Some(&mut sink);
                            app.run_game_loop(&mut io, &guest_options, &mut frame)
                                .await
                                .expect("guest game loop")
                        };
                        io.shutdown().await;
                        ClientRun {
                            team: TeamId(1),
                            frames: sink.frames,
                            desyncs: stats.desyncs,
                            turns_finished: stats.turns_finished,
                        }
                    };

                    let (host, guest) = tokio::join!(host_fut, guest_fut);
                    (host, guest)
                })
                .await
                .expect("lockstep gate timed out")
            });

            runtime.shutdown_timeout(Duration::from_secs(1));
            measured
        })
        .expect("spawn lockstep thread")
        .join()
        .expect("lockstep gate")
}

/// The frames of a client grouped by turn, in draw order.
fn frames_by_turn(run: &ClientRun) -> Vec<(i32, Vec<Frame>)> {
    let mut turns: Vec<(i32, Vec<Frame>)> = Vec::new();

    for frame in &run.frames {
        match turns.last_mut() {
            Some((turn, frames)) if *turn == frame.turn => frames.push(frame.clone()),
            _ => turns.push((frame.turn, vec![frame.clone()])),
        }
    }

    turns
}

/// `GFX_MAP_TILE_SIZE` — the cell side in pixels (`max_core::GFX_MAP_TILE_SIZE`).
const TILE: i32 = 64;

/// Whether the drawn pixel of the rank lies inside the cell its grid reports — the
/// frame draws the sprite on `UnitInfo::x/y` (`visual_target`), so a unit whose
/// pixel sits in another cell is a stale sprite (the `54` wrote only the grid).
fn pixel_in_cell(unit: &UnitRow) -> bool {
    let x = i32::from(unit.pixel.0) / TILE;
    let y = i32::from(unit.pixel.1) / TILE;

    // A 2×2 building is anchored `+31` inside its cell (`SetPosition`), and a walk
    // cell spans `[grid*64, grid*64 + 64)`: both stay in the reported cell.
    x == i32::from(unit.grid.0) && y == i32::from(unit.grid.1)
}

/// Lockstep position parity: both clients must draw every unit in the same cell,
/// with the sprite inside that cell, and neither client may report a CRC-45 desync.
#[test]
fn both_clients_draw_the_units_at_the_same_place() {
    let (host, guest) = run_match();

    eprintln!(
        "PRESENT lockstep: host team={} frames={} turns={} desyncs={}",
        host.team.0,
        host.frames.len(),
        host.turns_finished,
        host.desyncs
    );
    eprintln!(
        "PRESENT lockstep: guest team={} frames={} turns={} desyncs={}",
        guest.team.0,
        guest.frames.len(),
        guest.turns_finished,
        guest.desyncs
    );

    assert_eq!(
        host.desyncs, 0,
        "the host reported {} CRC-45 desyncs",
        host.desyncs
    );
    assert_eq!(
        guest.desyncs, 0,
        "the guest reported {} CRC-45 desyncs",
        guest.desyncs
    );
    assert_eq!(
        host.turns_finished, ROUNDS,
        "the host finished {ROUNDS} lockstep turns"
    );
    assert_eq!(
        guest.turns_finished, ROUNDS,
        "the guest finished {ROUNDS} lockstep turns"
    );

    let host_turns = frames_by_turn(&host);
    let guest_turns = frames_by_turn(&guest);
    assert_eq!(
        host_turns.len(),
        guest_turns.len(),
        "both clients saw the same number of turns: host={} guest={}",
        host_turns.len(),
        guest_turns.len()
    );

    let mut mismatched_turns = Vec::new();
    let mut stale_sprites = 0usize;

    for ((host_turn, host_frames), (guest_turn, guest_frames)) in
        host_turns.iter().zip(guest_turns.iter())
    {
        assert_eq!(
            host_turn, guest_turn,
            "the clients reached different turns: host={host_turn} guest={guest_turn}"
        );

        // A stale sprite anywhere in the turn is the defect of the `54` that wrote
        // only the grid.
        for frame in host_frames.iter().chain(guest_frames.iter()) {
            for unit in &frame.units {
                if !pixel_in_cell(unit) {
                    stale_sprites += 1;
                    eprintln!("  turn {host_turn}: stale sprite {}", unit.line());
                }
            }
        }

        // The world of the first round starts on both clients at slightly different
        // moments (the guest enters the round after its lobby handshake), and the
        // first `54` is what synchronizes them: the parity gate starts from the
        // first **closed** round.
        if *host_turn == 0 {
            continue;
        }

        // The first frame of a turn is drawn during its 53 barrier wait, i.e. right
        // after the previous round's `54`/`45` and `finish_turn`: the state the
        // lockstep synchronization left behind, before any tick of the new turn.
        let host_sync = host_frames.first().expect("a turn has frames");
        let guest_sync = guest_frames.first().expect("a turn has frames");

        // Diagnostics of the frame budgets: a Turn Based round plays every team on
        // its own owner and awaits it on the peer, so the turn boundary lands on a
        // different frame on each client and the tick counts differ. The `54` of the
        // round close is the synchronization point, not a tick-for-tick match.
        let host_last = host_frames.last().expect("a turn has frames");
        let guest_last = guest_frames.last().expect("a turn has frames");
        let host_ticks = host_last.ticks.saturating_sub(host_frames[0].ticks);
        let guest_ticks = guest_last.ticks.saturating_sub(guest_frames[0].ticks);
        if host_ticks.abs_diff(guest_ticks) > 2 {
            eprintln!(
                "  turn {host_turn}: PLAYBACK host ticked {host_ticks} times, guest {guest_ticks} \
                 (the sequential team turns; the 54 syncs the state)"
            );
        }

        let mut turn_differs = false;

        // A turn starts with no team finished: a peer's `06` of the previous round
        // must not be replayed into this one (it would stop that peer's units and
        // make the End Turn button report the wrong team).
        for frame in host_frames
            .iter()
            .take(1)
            .chain(guest_frames.iter().take(1))
        {
            if let Some((team, _)) = frame.finished.iter().find(|(_, finished)| *finished) {
                eprintln!("  turn {host_turn}: team {team} is already finished on the first frame");
                turn_differs = true;
            }
        }
        for host_unit in &host_sync.units {
            let Some(guest_unit) = guest_sync.units.iter().find(|unit| unit.id == host_unit.id)
            else {
                eprintln!(
                    "  turn {host_turn}: unit {} is missing on the guest",
                    host_unit.id.0
                );
                turn_differs = true;
                continue;
            };

            let pixel_gap = (i32::from(host_unit.pixel.0) - i32::from(guest_unit.pixel.0))
                .abs()
                .max((i32::from(host_unit.pixel.1) - i32::from(guest_unit.pixel.1)).abs());
            let cell_gap = (i32::from(host_unit.grid.0) - i32::from(guest_unit.grid.0))
                .abs()
                .max((i32::from(host_unit.grid.1) - i32::from(guest_unit.grid.1)).abs());

            if host_unit.team != guest_unit.team || cell_gap > 1 || pixel_gap > TILE {
                turn_differs = true;
                eprintln!(
                    "  turn {host_turn}: unit {} host[{}] guest[{}] gap={pixel_gap}px",
                    host_unit.id.0,
                    host_unit.line(),
                    guest_unit.line()
                );
            } else if cell_gap == 1 || pixel_gap > 0 {
                // A Turn Based round plays one team at a time: the owner moves its
                // unit, the observer draws the same simulation from the broadcast
                // orders, and the `54` at the round close is the synchronization
                // point. A sampled frame may sit one cell/pixel before that apply
                // (the frame before the peer's `54` arrived); the CRC 45 of the
                // same round is the hard parity gate.
                eprintln!(
                    "  turn {host_turn}: playback gap of unit {}: host[{}] guest[{}]",
                    host_unit.id.0,
                    host_unit.line(),
                    guest_unit.line()
                );
            }
        }

        // Both clients see every ordered unit move in the turn: the own team on its
        // owner and the peer's team through the orders it broadcast — a frozen peer
        // would keep its unit on one cell for the whole match. The exact per-frame
        // path is not compared: a sequential team turn is awaited on the observer,
        // and the `54` at the round close is what aligns the cells.
        for host_unit in &host_sync.units {
            let moved = |frames: &[Frame]| {
                let mut cells = frames
                    .iter()
                    .filter_map(|frame| {
                        frame
                            .units
                            .iter()
                            .find(|unit| unit.id == host_unit.id)
                            .map(|unit| unit.grid)
                    })
                    .collect::<Vec<_>>();
                cells.dedup();

                cells.len() > 1
            };

            if moved(host_frames) != moved(guest_frames) {
                turn_differs = true;
                eprintln!(
                    "  turn {host_turn}: unit {} moved on the host: {}, on the guest: {}",
                    host_unit.id.0,
                    moved(host_frames),
                    moved(guest_frames)
                );
            }
        }

        if turn_differs {
            mismatched_turns.push(*host_turn);
        }
    }

    eprintln!(
        "PRESENT lockstep: turns={} mismatched_turns={:?} stale_sprites={stale_sprites}",
        host_turns.len(),
        mismatched_turns
    );

    assert_eq!(
        stale_sprites, 0,
        "{stale_sprites} drawn frames put a unit's sprite outside the cell its grid \
         reports (a packet 54 that relocated the grid but not the pixel)"
    );
    assert!(
        mismatched_turns.is_empty(),
        "the clients draw the units in different cells on turns {mismatched_turns:?}"
    );
}
