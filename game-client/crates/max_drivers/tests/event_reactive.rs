//! Phase 4 of `playact-adoption.md`: the AiVisibleEvent journal feeds the typed
//! playact `EventKey<AiVisibleEvent>` queues, the tree reacts through
//! `WaitForEvent`/`OnEvent`, and the fold over `(seed, view, events)` stays
//! deterministic.
//!
//! The tests drive the public engine (`BtDriver::tick` over `AiBlackboard`), the same
//! value the adapter moves into its thread.

use max_core::enums::{GameStateType, PlayMode, UnitType};
use max_core::geo::Point;
use max_core::observer::{AiVisibleEvent, PlayerView, ViewPhaseKind};
use max_core::team::{TeamId, TeamKind};
use max_core::unit::UnitId;
use max_core::universe::GameUniverse;
use playact::{Action, BehaviorTree, ReactiveSelector, Status};

use max_drivers::bt::{
    end_turn_leaf, event_reaction_leaf, hold_position_leaf, AiBlackboard, BtDriver, PHASE_EVENTS,
};
use max_drivers::event::DriverEngine;
use max_drivers::{DriverRng, DriverSignal};

fn world() -> GameUniverse {
    let mut universe = GameUniverse::with_setup(
        max_core::map::Map::new(),
        [
            TeamKind::Player,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_player_team(TeamId::RED);
    universe.set_game_state(GameStateType::InGame);
    universe.set_turn_counter(1);
    universe.set_active_turn_team(TeamId::RED);
    universe.set_rng_seed(0x5EED_0A11);

    universe
}

fn view_of(universe: &GameUniverse) -> PlayerView {
    PlayerView::fog_of_war(universe.snapshot(), TeamId::RED).expect("the slot is playable")
}

fn phase_event(seq: u64) -> AiVisibleEvent {
    AiVisibleEvent::Phase {
        seq,
        phase: ViewPhaseKind::TurnStart,
        turn_counter: 1,
        active_turn_team: TeamId::RED,
    }
}

fn blackboard(universe: &GameUniverse) -> AiBlackboard {
    let mut blackboard = AiBlackboard::new(TeamId::RED, DriverRng::from_seed(7), 32);
    blackboard.observe(view_of(universe), false, 0, 1);

    blackboard
}

fn event_branch_driver() -> BtDriver {
    let root = ReactiveSelector::new(vec![
        event_reaction_leaf(PHASE_EVENTS, end_turn_leaf()),
        hold_position_leaf(),
    ]);

    BtDriver::with_tree(BehaviorTree::new(Box::new(root)), 64)
}

/// One event wakes the branch for one tick: `WaitForEvent` consumes the FIFO head and
/// the queue is empty afterwards, so the fallback leaf decides again.
#[test]
fn an_event_wakes_the_reactive_branch_once_per_event() {
    let universe = world();
    let mut blackboard = blackboard(&universe);
    let mut driver = event_branch_driver();

    blackboard.push_event(phase_event(1));
    blackboard.push_event(phase_event(2));

    assert_eq!(
        driver.tick(&mut blackboard).signal,
        Some(DriverSignal::EndTurn),
        "the first event switches the selector to the event branch"
    );
    assert_eq!(
        driver.tick(&mut blackboard).signal,
        Some(DriverSignal::EndTurn),
        "the second event is the next FIFO item"
    );
    assert_eq!(
        driver.tick(&mut blackboard).signal,
        None,
        "no event is pending: the branch is skipped"
    );
}

/// The resync clears the unread event tail together with the journal; events observed
/// after the resync enter the queue again.
#[test]
fn a_resync_clears_the_unread_event_tail() {
    let universe = world();
    let mut blackboard = blackboard(&universe);
    let mut driver = event_branch_driver();

    blackboard.push_event(phase_event(1));
    blackboard.push_event(phase_event(2));
    assert_eq!(
        driver.tick(&mut blackboard).signal,
        Some(DriverSignal::EndTurn)
    );

    blackboard.observe(view_of(&universe), true, 2, 2);
    assert_eq!(
        driver.tick(&mut blackboard).signal,
        None,
        "the unread second event must not survive the resync"
    );

    blackboard.push_event(phase_event(3));
    assert_eq!(
        driver.tick(&mut blackboard).signal,
        Some(DriverSignal::EndTurn),
        "events observed after the resync reach the tree again"
    );
}

/// The driver publishes the journal events in order (FIFO per kind).
#[test]
fn the_event_queues_preserve_the_journal_order() {
    static EVENT_ORDER: playact::Key<Vec<u64>> = playact::key!("event_order");

    let universe = world();
    let mut blackboard = blackboard(&universe);
    let tree =
        BehaviorTree::new(Box::new(Action::<AiBlackboard>::new(
            "drain",
            |context| match PHASE_EVENTS.pop(context) {
                Some(event) => {
                    let seq = event.seq();
                    context.with_blackboard_mut(|board| {
                        board.get_or_insert_with(&EVENT_ORDER, Vec::new).push(seq);
                    });

                    Status::Success
                }
                None => Status::Failure,
            },
        )));
    let mut driver = BtDriver::with_tree(tree, 64);

    for seq in [10, 11, 12] {
        blackboard.push_event(phase_event(seq));
    }

    for _ in 0..3 {
        let _ = driver.tick(&mut blackboard);
    }

    assert_eq!(
        driver.tree().blackboard().get(&EVENT_ORDER),
        Some(&vec![10, 11, 12]),
        "the typed queue keeps the journal order"
    );
}

fn event_fold(seed: u64) -> Vec<String> {
    let mut universe = world();
    let tank = universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("red tank");
    let enemy = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(30, 20), 0)
        .expect("green tank");
    {
        let unit = universe.unit_mut(enemy).expect("green tank");
        unit.visible_to_team[TeamId::RED.0 as usize] = true;
        unit.spotted_by_team[TeamId::RED.0 as usize] = true;
    }

    let view = view_of(&universe);
    let own = view.own_unit(UnitId(tank.0)).expect("own tank").clone();
    let spotted = view.visible_units.first().expect("visible enemy").clone();

    let mut blackboard = AiBlackboard::new(TeamId::RED, DriverRng::from_seed(seed), 32);
    let mut driver = BtDriver::training();
    let mut log = Vec::new();

    blackboard.observe(view.clone(), false, 0, 1);
    blackboard.push_event(fs_event(2, &spotted));
    blackboard.push_event(AiVisibleEvent::UnitAttacked {
        seq: 2,
        unit: UnitId(own.id),
        unit_type: own.unit_type,
        grid: own.grid,
        hits: own.hits,
        damage: 1,
    });

    for seq in 2..8 {
        blackboard.observe(view.clone(), false, 0, seq);
        if seq == 4 {
            blackboard.push_event(phase_event(seq));
        }
        let output = driver.tick(&mut blackboard);

        log.push(format!(
            "{:?}|{:?}|{}",
            output.orders, output.signal, output.operations
        ));
    }

    log
}

fn fs_event(seq: u64, enemy: &max_core::observer::ViewEnemyUnit) -> AiVisibleEvent {
    AiVisibleEvent::EnemySpotted {
        seq,
        unit: UnitId(enemy.id),
        unit_type: enemy.unit_type,
        team: enemy.team,
        grid: enemy.grid,
        hits: enemy.hits,
        order: enemy.orders,
    }
}

/// The event fold is deterministic: one seed, one view sequence and one event sequence
/// produce the same decisions on two runs.
#[test]
fn the_event_fold_is_deterministic_for_one_seed() {
    let first = event_fold(0xA5A5_1234);
    let second = event_fold(0xA5A5_1234);

    assert!(!first.is_empty(), "the fold must produce decisions");
    assert_eq!(
        first, second,
        "gate: the event-driven decisions must be byte-identical on two runs"
    );
}
