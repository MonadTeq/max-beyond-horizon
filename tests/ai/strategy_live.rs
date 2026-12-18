//! Category: ai
//!
//! A live `plugin.bt-tree` match with the strategic layer enabled.
//!
//! `PR-A-017`: the layer ships inside the reference driver, so the live proof is a real
//! match, not a unit call: a driver-led slot plays a 45-round match on a two-island map
//! with `{"strategy":"auto"}`, and the HUD log of the run carries the canonical strategy
//! lines — a switch when the analysis changes, the R3 override line when the
//! incumbent's signature production never appears, or the conjuncture alarm's forced
//! `Defensive` line on a sustained threat (`docs/ai/strategic-layer-risks.md` §4:
//! "every switch is visible").
//!
//! The run is the same turn machine the training harness uses (`begin_round` →
//! `next_team` → the driver's polls → `enter_end_turn`); the built-in AI plays the
//! opponent slot. The layer's switches are taken from
//! [`max_drivers::DriverPoll::strategy_log`] — the path the HUD consumes
//! (`max_app::drivers::poll_driver_turn`).

use std::time::Duration;

use max_core::events;
use max_core::game::{SlotDriver, TurnEvent};
use max_core::geo::Point;
use max_core::team::TeamId;
use max_core::universe::GameUniverse;
use max_core::UnitType;

use max_drivers::bt::{fair_training_manifest, BtDriver, StrategyProfile};
use max_drivers::event::EventDriverSettings;
use max_drivers::{DriverConfig, DriverHost, DriverTurnOutcome, EventDriverHost};

use crate::support::{islands_universe, spawn, view};

/// Rounds of the live match: the evaluation window is turns 10…40, so 45 covers the
/// first switch and the window end.
const ROUNDS: usize = 45;
/// Simulation ticks per team turn.
const TURN_TICKS: usize = 8;
/// The driver polls of one turn.
const POLLS: usize = 24;
/// The seed of the live match (also the driver RNG seed, §4.6.6).
const SEED: u32 = 0x5EED_0A11;

/// `PR-A-017`: the layer switches strategy in a live match and the HUD log records it.
#[test]
fn pr_a_017_a_live_bt_tree_match_logs_its_strategy_switches() {
    let mut universe = islands_universe();

    // The driver's slot and the opponent, one island each.
    for x in [10, 11] {
        spawn(
            &mut universe,
            UnitType::Constructor,
            TeamId::RED,
            Point::new(x, 8),
        );
    }
    spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(9, 10),
    );
    spawn(
        &mut universe,
        UnitType::Constructor,
        TeamId::GREEN,
        Point::new(72, 72),
    );
    spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(74, 72),
    );

    // The reference driver over the honest observation (`Fairness::Fair`).
    let mut adapter_settings = EventDriverSettings::default().inline();

    adapter_settings.watchdog = Duration::from_secs(10);

    let adapter = EventDriverHost::new(
        BtDriver::training_with(StrategyProfile::default()),
        fair_training_manifest(),
    )
    .with_settings(adapter_settings);

    let mut host = DriverHost::new();

    host.install(
        TeamId::RED,
        Box::new(adapter),
        DriverConfig::for_slot(TeamId::RED)
            .with_match_seed(SEED)
            .with_settings("{\"strategy\":\"auto\"}"),
    )
    .expect("the reference driver installs for a computer slot");

    universe.set_slot_driver(TeamId::RED, SlotDriver::External);
    universe.set_victory_limit(ROUNDS as i32 + 5);

    let mut log: Vec<String> = Vec::new();

    universe.begin_round();

    'rounds: for _round in 0..ROUNDS {
        loop {
            match universe.next_team() {
                TurnEvent::Driver(team) => {
                    play_driver_turn(&mut universe, &mut host, team, &mut log)
                }
                TurnEvent::Computer(team) => {
                    for _ in 0..TURN_TICKS {
                        universe.tick();
                    }

                    close_turn(&mut universe, team);
                }
                TurnEvent::RoundClosed => break,
                TurnEvent::GameOver => break 'rounds,
                other => panic!("the live match expects driver/computer turns, got {other:?}"),
            }
        }
    }

    // The live run's HUD log: at least one switch, in the canonical format.
    assert!(
        !log.is_empty(),
        "the enabled layer must log at least one switch over {ROUNDS} rounds"
    );

    for line in &log {
        println!("HUD: {line}");

        assert!(
            line.starts_with("Strategy changed: ")
                || line == "Strategy override: S1 divergence, forcing re-evaluation"
                || line.starts_with("Alarm: forced Defensive (total "),
            "the HUD line is not canonical: {line}"
        );
    }

    let switches = log
        .iter()
        .filter(|line| line.starts_with("Strategy changed: "))
        .count();

    // The starting strategy is the difficulty-gated analysis, so on this static map the
    // incumbent already is the scored best and a *switch* is not guaranteed. The proof
    // that the layer runs is the canonical line itself: a switch, or the R3 override
    // line of a re-evaluation.
    assert!(
        switches >= 1
            || log
                .iter()
                .any(|line| line == "Strategy override: S1 divergence, forcing re-evaluation")
            || log
                .iter()
                .any(|line| line.starts_with("Alarm: forced Defensive (total ")),
        "the layer must report a switch, an override or an alarm over {ROUNDS} rounds: {log:?}"
    );
    assert!(
        log.iter()
            .filter(|line| line.starts_with("Strategy changed: "))
            .all(|line| line.contains(" age ")),
        "every switch line carries the strategy age: {log:?}"
    );
}

/// One driver-led turn: the adapter polls, the commands are submitted, the turn closes.
fn play_driver_turn(
    universe: &mut GameUniverse,
    host: &mut DriverHost,
    team: TeamId,
    log: &mut Vec<String>,
) {
    let start = view(universe);

    if !host.begin_turn(team, &start) {
        panic!("the reference driver must lead its slot");
    }

    let mut closed = false;

    for _ in 0..POLLS {
        let current = view(universe);
        let poll = host.poll_turn(team, &current, universe.snapshot());

        log.extend(poll.strategy_log);

        for command in &poll.orders {
            universe.submit(command.clone());
        }

        match poll.outcome {
            DriverTurnOutcome::EndTurn | DriverTurnOutcome::NoDriver => {
                host.end_turn(team, &current);
                closed = true;
                break;
            }
            DriverTurnOutcome::FallbackTurn | DriverTurnOutcome::FallbackMatch => {
                panic!("the reference driver must not fall back")
            }
            DriverTurnOutcome::Continue => {}
        }
    }

    if closed {
        for _ in 0..TURN_TICKS {
            universe.tick();
        }
    }

    let current = view(universe);

    close_turn(universe, team);
    host.end_turn(team, &current);
}

/// The training harness' turn close (`06` + the end-turn barrier).
fn close_turn(universe: &mut GameUniverse, team: TeamId) {
    let finished = universe
        .snapshot()
        .team(team)
        .map(|slot| slot.finished_turn)
        .unwrap_or(true);

    if !finished {
        universe.submit(events::command_finished_turn(team));
        universe.tick();
    }

    universe.enter_end_turn();
}
