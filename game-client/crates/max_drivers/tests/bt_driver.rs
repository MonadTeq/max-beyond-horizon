//! The reference behavior-tree driver (`ai-plugin-design.md` §4.6.8): the demo strategy
//! reacts to the phase and to the visible facts of the blackboard, and produces only the
//! packets a human's menus produce.
//!
//! The tree is exercised through the public engine (`BtDriver::tick` over
//! `AiBlackboard`), i.e. the same value the adapter moves into its thread.

use max_core::enums::{GameStateType, PlayMode, UnitOrder, UnitType};
use max_core::geo::Point;
use max_core::input::{Command, OrderPayload};
use max_core::map::{team_visibility_bit, ResourceKind, ResourceMapEntry};
use max_core::observer::{AiVisibleEvent, PlayerView, ViewPhaseKind};
use max_core::team::{TeamId, TeamKind};
use max_core::unit::UnitId;
use max_core::universe::GameUniverse;

use max_drivers::bt::{
    reference_tree, AiBlackboard, BtDriver, StrategyProfile, ValueWeights, JOURNAL_CAPACITY,
};
use max_drivers::event::{DriverEngine, ThreadMode};
use max_drivers::{
    fair_training_driver, fair_training_driver_with_mode, DriverConfig, DriverRng, DriverSignal,
    PlayerDriver,
};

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

fn blackboard_of(universe: &GameUniverse) -> AiBlackboard {
    let view = PlayerView::fog_of_war(universe.snapshot(), TeamId::RED).expect("the slot");

    let mut blackboard = AiBlackboard::new(TeamId::RED, DriverRng::from_seed(42), 32);
    blackboard.observe(view, false, 0, 1);

    blackboard
}

/// The `(order, destination)` of every packet-08 command the tree produced.
fn orders(commands: &[Command]) -> Vec<(UnitOrder, Point)> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Order(packet) => match &packet.payload {
                OrderPayload::P3(p3) => Some((p3.p2.p1.order, p3.move_to)),
                _ => Some((UnitOrder::Idle, Point::new(0, 0))),
            },
            _ => None,
        })
        .collect()
}

/// The demo strategy pulls a unit out of a close enemy's reach (§4.6.8 "отход при угрозе").
#[test]
fn the_reference_tree_retreats_from_a_close_enemy() {
    let mut universe = world();

    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("red tank");

    let enemy = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(21, 20), 0)
        .expect("green tank");

    {
        let unit = universe.unit_mut(enemy).expect("green tank");
        unit.visible_to_team[TeamId::RED.0 as usize] = true;
        unit.spotted_by_team[TeamId::RED.0 as usize] = true;
    }

    let mut blackboard = blackboard_of(&universe);
    let output = BtDriver::new().tick(&mut blackboard);

    let issued = orders(&output.orders);

    assert_eq!(
        issued.len(),
        1,
        "one threatened unit, one order: {issued:?}"
    );
    assert_eq!(
        issued[0].0,
        UnitOrder::Move,
        "the branch orders a withdrawal"
    );

    let destination = issued[0].1;

    assert_eq!(destination.x, 17, "three cells away from the enemy");
    assert_eq!(destination.y, 20);
    assert!(
        destination.x < 20,
        "the withdrawal must increase the distance from the enemy"
    );
    assert_eq!(
        output.signal, None,
        "the tree is not done for this turn yet"
    );
}

/// A visible enemy in range is engaged with the same packet a click produces.
#[test]
fn the_reference_tree_attacks_a_visible_enemy_in_range() {
    let mut universe = world();

    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("red tank");

    let enemy = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(26, 20), 0)
        .expect("green tank");

    {
        let unit = universe.unit_mut(enemy).expect("green tank");
        unit.visible_to_team[TeamId::RED.0 as usize] = true;
        unit.spotted_by_team[TeamId::RED.0 as usize] = true;
    }

    let mut blackboard = blackboard_of(&universe);
    let output = BtDriver::new().tick(&mut blackboard);

    let issued = orders(&output.orders);

    assert_eq!(issued.len(), 1, "one armed unit, one attack: {issued:?}");
    assert_eq!(
        issued[0].0,
        UnitOrder::MoveToAttack,
        "the engagement rides ORDER_MOVE_TO_ATTACK"
    );
    assert_eq!(issued[0].1, Point::new(26, 20));
}

/// Enemy rubble is not a unit: the tree never targets it with `ORDER_MOVE_TO_ATTACK`
/// (the oracle's AI never spots `GROUND_COVER` objects, `AiPlayer::UnitSpotted`).
#[test]
fn the_reference_tree_does_not_attack_a_visible_rubble() {
    let mut universe = world();

    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("red tank");

    let rubble = universe
        .spawn_unit(UnitType::SmallRubble, TeamId::GREEN, Point::new(26, 20), 0)
        .expect("green rubble");

    {
        let unit = universe.unit_mut(rubble).expect("green rubble");
        unit.visible_to_team[TeamId::RED.0 as usize] = true;
        unit.spotted_by_team[TeamId::RED.0 as usize] = true;
    }

    let mut blackboard = blackboard_of(&universe);
    let output = BtDriver::new().tick(&mut blackboard);
    let issued = orders(&output.orders);

    assert!(
        issued
            .iter()
            .all(|(order, _)| *order != UnitOrder::MoveToAttack),
        "rubble must not be attacked: {issued:?}"
    );
    assert!(
        issued
            .iter()
            .all(|(_, target)| *target != Point::new(26, 20)),
        "rubble must not be a movement target either: {issued:?}"
    );
}

/// A ground unit is not a target for the anti-air battery: the reference tree filters the
/// nearest enemy by `Access_IsValidAttackTarget` (`can_attack_target`), so a visible
/// ground tank inside the battery's range draws no `ORDER_MOVE_TO_ATTACK`.
#[test]
fn the_reference_tree_does_not_attack_a_ground_tank_with_an_anti_air_battery() {
    let mut universe = world();

    universe
        .spawn_unit(UnitType::MobileAntiAir, TeamId::RED, Point::new(20, 20), 0)
        .expect("red flak");

    let enemy = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(26, 20), 0)
        .expect("green tank");

    {
        let unit = universe.unit_mut(enemy).expect("green tank");
        unit.visible_to_team[TeamId::RED.0 as usize] = true;
        unit.spotted_by_team[TeamId::RED.0 as usize] = true;
    }

    let mut blackboard = blackboard_of(&universe);
    let output = BtDriver::new().tick(&mut blackboard);
    let issued = orders(&output.orders);

    assert!(
        issued
            .iter()
            .all(|(order, _)| *order != UnitOrder::MoveToAttack),
        "a ground tank is not a target for the anti-air battery: {issued:?}"
    );
}

/// The scout walks to the nearest **visible** resource (§4.6.8): an unsurveyed resource
/// cell is not in the view at all, so it cannot be chosen.
#[test]
fn the_reference_tree_scouts_the_nearest_visible_resource() {
    let mut universe = world();

    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("red tank");

    universe.map_mut().resources.set(
        26,
        20,
        ResourceMapEntry::new(
            5,
            Some(ResourceKind::Raw),
            team_visibility_bit(TeamId::RED.0),
        ),
    );

    let mut blackboard = blackboard_of(&universe);
    let output = BtDriver::new().tick(&mut blackboard);

    let issued = orders(&output.orders);

    assert_eq!(issued.len(), 1, "one idle unit, one scout: {issued:?}");
    assert_eq!(issued[0].0, UnitOrder::Move);
    assert_eq!(
        issued[0].1,
        Point::new(26, 20),
        "the nearest visible resource"
    );
}

/// An unsurveyed resource is invisible: the scout must not be sent to it (the original
/// AI's `ResourceManager_CargoMap` peek is exactly what the projection closes, §9.6).
#[test]
fn an_unsurveyed_resource_is_not_scouted() {
    let mut universe = world();

    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("red tank");

    // Visible to GREEN only.
    universe.map_mut().resources.set(
        26,
        20,
        ResourceMapEntry::new(
            5,
            Some(ResourceKind::Raw),
            team_visibility_bit(TeamId::GREEN.0),
        ),
    );

    let mut blackboard = blackboard_of(&universe);
    let output = BtDriver::new().tick(&mut blackboard);

    assert!(
        orders(&output.orders).is_empty(),
        "a resource the slot has not seen cannot be a destination"
    );
    assert_eq!(output.signal, Some(DriverSignal::EndTurn));
}

/// Nothing to do: the tree asks the host to close the turn.
#[test]
fn the_reference_tree_closes_the_turn_when_there_is_nothing_to_do() {
    let universe = world();
    let mut blackboard = blackboard_of(&universe);

    let output = BtDriver::new().tick(&mut blackboard);

    assert!(output.orders.is_empty());
    assert_eq!(output.signal, Some(DriverSignal::EndTurn));
}

/// The same tick over the same blackboard does not produce the batch twice (a repeated
/// packet would reset the unit's route in the simulation).
#[test]
fn the_tree_is_idempotent_inside_one_turn() {
    let mut universe = world();

    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("red tank");
    universe.map_mut().resources.set(
        26,
        20,
        ResourceMapEntry::new(
            5,
            Some(ResourceKind::Raw),
            team_visibility_bit(TeamId::RED.0),
        ),
    );

    let mut blackboard = blackboard_of(&universe);
    let driver = BtDriver::new();
    let mut driver = driver;

    let first = driver.tick(&mut blackboard);

    assert_eq!(orders(&first.orders).len(), 1);

    let second = driver.tick(&mut blackboard);

    assert!(
        second.orders.is_empty(),
        "the same intent must not be re-issued: {:?}",
        second.orders
    );
    assert_eq!(
        second.signal,
        Some(DriverSignal::EndTurn),
        "the second tick settles and closes the turn"
    );
}

/// The operation budget stops a tree that would spin (§4.6.7).
#[test]
fn the_operation_budget_stops_the_tick() {
    let universe = world();
    let mut blackboard = blackboard_of(&universe);

    // A reactive sequence longer than the budget: every action leaf spends one step, so
    // a budget of three cannot run ten leaves.
    let leaves: Vec<playact::BoxedNode<AiBlackboard>> =
        (0..10).map(|_| max_drivers::bt::end_turn_leaf()).collect();
    let tree = playact::BehaviorTree::new(Box::new(playact::ReactiveSequence::new(leaves)));

    let mut driver = BtDriver::with_tree(tree, 3);

    let _ = driver.tick(&mut blackboard);

    assert!(
        blackboard.budget_exhausted(),
        "a tick that runs out of operations must report it"
    );
}

/// The journal is bounded and keeps the newest events (the aggregates cover the window
/// that falls out, §4.6.4 item 3).
#[test]
fn the_journal_is_bounded() {
    let universe = world();
    let mut blackboard = blackboard_of(&universe);

    for seq in 0..u64::try_from(JOURNAL_CAPACITY + 10).expect("fits") {
        blackboard.push_event(AiVisibleEvent::Phase {
            seq,
            phase: ViewPhaseKind::TurnStart,
            turn_counter: 1,
            active_turn_team: TeamId::RED,
        });
    }

    assert_eq!(blackboard.journal().len(), JOURNAL_CAPACITY);
    assert_eq!(
        blackboard.journal().back().map(|event| event.seq()),
        Some(u64::try_from(JOURNAL_CAPACITY + 9).expect("fits")),
        "the newest event must be kept"
    );
    assert_eq!(
        blackboard.journal().front().map(|event| event.seq()),
        Some(10),
        "the oldest events fall out first"
    );
}

/// The tree is data: a different tree over the same blackboard behaves differently.
#[test]
fn the_strategy_is_data() {
    let mut universe = world();

    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("red tank");
    universe.map_mut().resources.set(
        26,
        20,
        ResourceMapEntry::new(
            5,
            Some(ResourceKind::Raw),
            team_visibility_bit(TeamId::RED.0),
        ),
    );

    let hold_only = playact::BehaviorTree::new(max_drivers::bt::end_turn_leaf());
    let mut blackboard = blackboard_of(&universe);
    let mut driver = BtDriver::with_tree(hold_only, 64);

    let output = driver.tick(&mut blackboard);

    assert!(
        output.orders.is_empty(),
        "the hold-only strategy never orders a unit"
    );
    assert_eq!(output.signal, Some(DriverSignal::EndTurn));

    // The reference tree does order the scout.
    let mut reference = BtDriver::with_tree(reference_tree(), 64);
    let mut blackboard = blackboard_of(&universe);
    let output = reference.tick(&mut blackboard);

    assert_eq!(orders(&output.orders).len(), 1);
}

/// The reference driver's manifest declares the fair observation mode (§4.6.8: the
/// original's cheating is not ported).
#[test]
fn the_reference_driver_declares_fair_play() {
    let manifest = max_drivers::bt_manifest();

    assert_eq!(manifest.id, max_drivers::BT_DRIVER_ID);
    assert_eq!(manifest.fairness, max_drivers::Fairness::Fair);
    assert_eq!(manifest.api_min, max_drivers::DRIVER_API_VERSION);
    assert_eq!(manifest.api_max, max_drivers::DRIVER_API_VERSION);
}

/// The QA/golden lane selects the inline adapter: the same engine and manifest,
/// ticking synchronously instead of on a driver thread.
#[test]
fn the_fair_training_driver_honours_the_requested_thread_mode() {
    let threaded = fair_training_driver();
    assert_eq!(
        threaded.settings().thread_mode,
        ThreadMode::Threaded,
        "the shipped default keeps one thread per slot"
    );

    let inline = fair_training_driver_with_mode(ThreadMode::Inline);
    assert_eq!(inline.settings().thread_mode, ThreadMode::Inline);
    assert_eq!(inline.manifest().id.as_str(), max_drivers::BT_DRIVER_ID);
    assert_eq!(inline.manifest().fairness, max_drivers::Fairness::Fair);
}

/// The tree's dice come from the driver's own generator: two blackboards with different
/// seeds choose differently among equally near resources.
#[test]
fn the_dice_come_from_the_drivers_own_generator() {
    let mut picks = std::collections::BTreeSet::new();

    for seed in 0..16u64 {
        let mut universe = world();
        universe
            .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
            .expect("red tank");

        // Four equally near cells: the nearest ring, resolved by the die.
        for (x, y) in [(26, 20), (20, 26), (14, 20), (20, 14)] {
            universe.map_mut().resources.set(
                x,
                y,
                ResourceMapEntry::new(
                    5,
                    Some(ResourceKind::Raw),
                    team_visibility_bit(TeamId::RED.0),
                ),
            );
        }

        let view = PlayerView::fog_of_war(universe.snapshot(), TeamId::RED).expect("the slot");
        let mut blackboard = AiBlackboard::new(TeamId::RED, DriverRng::from_seed(seed), 32);
        blackboard.observe(view, false, 0, 1);

        let output = BtDriver::new().tick(&mut blackboard);
        let issued = orders(&output.orders);

        assert_eq!(issued.len(), 1);
        picks.insert((issued[0].1.x, issued[0].1.y));
    }

    assert!(
        picks.len() > 1,
        "the seed must influence the tie-break, got {picks:?}"
    );
}

/// The blackboard keeps the unit ids it was told about: the tree orders units of its own
/// slot only (the ownership filter is the second line of defence, §4.4).
#[test]
fn the_tree_only_orders_own_units() {
    let mut universe = world();

    let own = universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("red tank");
    let enemy = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(30, 20), 0)
        .expect("green tank");

    universe.map_mut().resources.set(
        26,
        20,
        ResourceMapEntry::new(
            5,
            Some(ResourceKind::Raw),
            team_visibility_bit(TeamId::RED.0),
        ),
    );

    let mut blackboard = blackboard_of(&universe);
    let output = BtDriver::new().tick(&mut blackboard);

    let units: Vec<UnitId> = output
        .orders
        .iter()
        .filter_map(|command| match command {
            Command::Order(packet) => Some(packet.unit),
            _ => None,
        })
        .collect();

    assert_eq!(units, vec![own]);
    assert!(!units.contains(&enemy));
}

/// `playact-adoption.md` §5: the value weights are static profile data and reach the
/// tree's blackboard before the tick; the same block is used on every tick.
#[test]
fn the_profile_value_weights_reach_the_tree_blackboard() {
    let mut universe = world();
    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("red tank");

    let value = ValueWeights {
        threat: -7,
        connectivity: 3,
        ..ValueWeights::DEFAULT
    };
    let profile = StrategyProfile {
        value,
        ..StrategyProfile::default()
    };
    let mut blackboard = blackboard_of(&universe);
    let mut driver = BtDriver::training_with(profile);

    let _ = driver.tick(&mut blackboard);
    assert_eq!(blackboard.value_weights(), value);

    let _ = driver.tick(&mut blackboard);
    assert_eq!(
        blackboard.value_weights(),
        value,
        "the static profile block is the same on every tick"
    );
}

/// `playact-adoption.md` §5: a slot settings override of the value weights reaches the
/// standing profile before the tree tick (even with the strategic layer off).
#[test]
fn the_settings_value_override_reaches_the_tree_blackboard() {
    let mut universe = world();
    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(20, 20), 0)
        .expect("red tank");

    let mut blackboard = blackboard_of(&universe);
    let mut driver = BtDriver::training();
    let config = DriverConfig::for_slot(TeamId::RED)
        .with_settings("{\"value_threat\":-9,\"target_priority\":7}");

    DriverEngine::configure(&mut driver, &config);
    let _ = driver.tick(&mut blackboard);

    let weights = blackboard.value_weights();

    assert_eq!(weights.threat, -9);
    assert_eq!(weights.target_priority, 7);
    assert_eq!(weights.resource, ValueWeights::DEFAULT.resource);
    assert_eq!(
        weights.target_distance,
        ValueWeights::DEFAULT.target_distance
    );
}
