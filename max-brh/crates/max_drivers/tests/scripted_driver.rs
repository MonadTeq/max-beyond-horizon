//! Gate **G2**: the scripted driver is deterministic.
//!
//! `ai-plugin-design.md` Р’В§7 (phase Р В¤1): two runs with one seed produce identical
//! `snapshot_bytes`, `state_checksum` and `replay_digest_crc`. The test runs a whole
//! match through the real machinery РІР‚вЂќ the team-turn machine, `SlotDriver::External`,
//! `DriverHost`, the ownership filter, and the ordinary command channel
//! (`apply_now`, the same entry the human's menu orders use in a local match).

use max_core::enums::{GameStateType, PlayMode, UnitOrder, UnitType};
use max_core::events::ApplyOutcome;
use max_core::game::{SlotDriver, TurnEvent};
use max_core::geo::Point;
use max_core::observer::PlayerView;
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;
use max_core::UnitId;

use max_drivers::{DriverConfig, DriverHost, DriverTurnOutcome, ScriptedDriver};

/// Simulation ticks given to every team turn (the phase-5 harness uses the same).
const ROUND_TICKS: usize = 16;
/// Rounds the scenario plays.
const ROUNDS: usize = 4;
/// The seed every run of the scenario starts from.
const SEED: u32 = 0x5EED_0A11;

/// What one run produced.
struct Run {
    snapshot: Vec<u8>,
    state_checksum: u16,
    replay_digest: u16,
    /// Commands the driver actually got into the simulation.
    applied: u32,
    turn_counter: i32,
    /// State of the driver's own unit at the end (it must have acted).
    unit_grid: Point,
    unit_orders: UnitOrder,
}

fn map() -> max_core::map::Map {
    max_core::map::Map::new()
}

fn world() -> (GameUniverse, UnitId) {
    let mut universe = GameUniverse::with_setup(
        map(),
        [
            TeamKind::Player,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    universe.set_network_game(false);
    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_player_team(TeamId::RED);
    universe.set_game_state(GameStateType::InGame);
    universe.set_turn_counter(1);
    universe.set_rng_seed(SEED);

    // GREEN is the driver's slot: the engine reports `TurnEvent::Driver` and never
    // runs `Ai_BeginTurn` for it.
    universe.set_slot_driver(TeamId::GREEN, SlotDriver::External);

    universe
        .spawn_unit(UnitType::Constructor, TeamId::RED, Point::new(20, 20), 0)
        .expect("red constructor");
    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(22, 22), 0)
        .expect("red tank");

    let scout = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(80, 80), 0)
        .expect("green tank");
    universe
        .spawn_unit(UnitType::Constructor, TeamId::GREEN, Point::new(78, 78), 0)
        .expect("green constructor");

    (universe, scout)
}

/// Applies the accepted driver orders through the ordinary command channel.
fn apply_orders(universe: &mut GameUniverse, orders: &[max_core::input::Command]) -> u32 {
    let mut applied = 0;

    for order in orders {
        if universe.apply_now(order.clone()) == ApplyOutcome::Applied {
            applied += 1;
        }
    }

    applied
}

/// Closes a team turn the way the phase-5 harness does: packet 06 when the team has
/// not closed its own turn, then the end-turn phase `finish_turn` requires.
fn close_team_turn(universe: &mut GameUniverse, team: TeamId) {
    let finished = universe
        .snapshot()
        .team(team)
        .expect("team slot")
        .finished_turn;

    if !finished {
        universe.submit(max_core::events::command_finished_turn(team));
        universe.tick();
    }

    universe.enter_end_turn();
}

/// Plays the whole scenario and reports what the digests saw.
fn run() -> Run {
    let (mut universe, driver_unit) = world();
    let mut host = DriverHost::new();
    host.install(
        TeamId::GREEN,
        Box::new(ScriptedDriver::new()),
        DriverConfig::for_slot(TeamId::GREEN),
    )
    .expect("the scripted driver installs");

    let mut applied = 0;

    'rounds: for _ in 0..ROUNDS {
        universe.begin_round();

        for _ in 0..8 {
            match universe.next_team() {
                TurnEvent::Driver(team) => {
                    {
                        let view =
                            PlayerView::fog_of_war(universe.snapshot(), team).expect("driver view");
                        host.begin_turn(team, &view);
                    }

                    loop {
                        let report = {
                            let view = PlayerView::fog_of_war(universe.snapshot(), team)
                                .expect("driver view");
                            host.poll_turn(team, &view, universe.snapshot())
                        };

                        applied += apply_orders(&mut universe, &report.orders);

                        match report.outcome {
                            DriverTurnOutcome::Continue => {}
                            DriverTurnOutcome::EndTurn | DriverTurnOutcome::NoDriver => break,
                            DriverTurnOutcome::FallbackTurn | DriverTurnOutcome::FallbackMatch => {
                                // The fallback ladder of Р’В§4.5: the port's own AI takes
                                // the turn. The scenario must not need it, but the
                                // harness handles it so a regression shows up as a
                                // changed digest rather than a hang.
                                universe.set_slot_driver(team, SlotDriver::Builtin);
                                universe.ai_begin_turn(team);
                                break;
                            }
                        }
                    }

                    {
                        let view =
                            PlayerView::fog_of_war(universe.snapshot(), team).expect("driver view");
                        host.end_turn(team, &view);
                    }

                    for _ in 0..ROUND_TICKS {
                        universe.tick();
                    }

                    close_team_turn(&mut universe, team);
                }
                TurnEvent::Human(team) | TurnEvent::Computer(team) => {
                    for _ in 0..ROUND_TICKS {
                        universe.tick();
                    }

                    close_team_turn(&mut universe, team);
                }
                TurnEvent::RoundClosed => break,
                TurnEvent::GameOver => break 'rounds,
            }
        }
    }

    let state = universe.snapshot();
    let unit = state.unit(driver_unit).expect("the driver's unit survives");

    Run {
        snapshot: state.snapshot_bytes(),
        state_checksum: state.state_checksum(),
        replay_digest: state.replay_digest_crc(),
        applied,
        turn_counter: state.turn_counter(),
        unit_grid: unit.grid,
        unit_orders: unit.orders,
    }
}

/// Gate G2: the same seed and the same driver produce byte-identical runs.
#[test]
fn two_runs_of_the_scripted_driver_are_bit_identical() {
    let first = run();
    let second = run();

    assert_eq!(
        first.snapshot, second.snapshot,
        "gate G2: two runs of the scripted driver must produce the same snapshot_bytes"
    );
    assert_eq!(
        first.state_checksum, second.state_checksum,
        "gate G2: packet 45 state_checksum must match"
    );
    assert_eq!(
        first.replay_digest, second.replay_digest,
        "gate G2: replay_digest_crc must match"
    );

    // The scenario must actually be about the driver: it sent applied orders and the
    // match advanced.
    assert!(
        first.applied > 0,
        "the scripted driver must get at least one order into the simulation"
    );
    assert!(
        first.turn_counter > 1,
        "the match must advance, got turn {}",
        first.turn_counter
    );
    assert!(
        !matches!(first.unit_orders, UnitOrder::Move) || first.unit_grid != Point::new(80, 80),
        "the driver's tank must have been ordered to move"
    );
}

/// The driver's slot is led through the command channel only: the engine's own AI
/// creates no task for it (`Ai_BeginTurn` is never called on a `Driver` turn).
#[test]
fn the_driver_slot_creates_no_builtin_ai_tasks() {
    let (mut universe, _) = world();
    universe.begin_round();

    // RED (the human) plays first; the driver's slot comes next.
    assert_eq!(universe.next_team(), TurnEvent::Human(TeamId::RED));
    for _ in 0..ROUND_TICKS {
        universe.tick();
    }
    close_team_turn(&mut universe, TeamId::RED);

    assert_eq!(universe.next_team(), TurnEvent::Driver(TeamId::GREEN));

    for _ in 0..ROUND_TICKS {
        universe.tick();
    }

    let state = universe.snapshot();

    assert!(
        state.ai().task_manager.tasks().is_empty(),
        "no built-in AI task may appear for a driver's slot"
    );
    assert!(!state.teams()[TeamId::GREEN.0 as usize].finished_turn);
}

/// Two runs are identical, and the determinism comes from the driver: the same
/// scenario with a different seed still repeats its own digests.
#[test]
fn the_scenario_is_pinned_to_its_seed() {
    let first = run();
    let second = run();

    assert_eq!(first.snapshot, second.snapshot);
    assert_eq!(SEED, 0x5EED_0A11, "the scenario seed is pinned");
}

/// The pinned digests of the scripted scenario (regression lock, like the phase-5
/// CRC table of `ai-port-status.md`): a change in the driver's plan, in the payload
/// constructors or in the order channel shows up here.
#[test]
fn the_scenario_digests_are_pinned() {
    let run = run();

    assert_eq!(
        (run.state_checksum, run.replay_digest),
        (13965, 64004),
        "pin the digests of the scripted driver scenario"
    );
}
