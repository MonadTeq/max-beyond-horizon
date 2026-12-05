//! Unit tests of the private assembly helpers of [`crate::order_build`].
//!
//! The acceptance-level properties of the shared `Command` constructors live in
//! `max_core/tests/order_build.rs` (public API); here the internals are pinned:
//! which payload level each order selects and how the field bundle of an
//! observation maps onto the state one (the hybrid's "one semantics" guarantee,
//! `ai-plugin-design.md` §9.5 variant (c)).

use crate::enums::{UnitOrder, UnitOrderState, UnitType};
use crate::geo::Point;
use crate::input::{Command, OrderPayload, Packet08Order, PayloadLevel};
use crate::order_build::{
    move_order_from_source, order_for_unit, order_from_source, p1_order, p2_order, p3_order,
    OrderSource,
};
use crate::team::TeamId;
use crate::unit::UnitId;
use crate::universe::GameUniverse;

fn world_with_tank() -> (GameUniverse, UnitId) {
    let mut universe = GameUniverse::with_setup(
        crate::map::Map::new(),
        [
            crate::team::TeamKind::Player,
            crate::team::TeamKind::Computer,
            crate::team::TeamKind::None,
            crate::team::TeamKind::None,
        ],
    );
    let id = universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("tank");
    (universe, id)
}

/// The level of the payload a constructor produced.
fn level(command: &Command) -> PayloadLevel {
    match command {
        Command::Order(Packet08Order { payload, .. }) => payload.level(),
        other => panic!("expected packet 08, got {other:?}"),
    }
}

#[test]
fn a_level_is_selected_by_the_new_order() {
    let (universe, id) = world_with_tank();
    let state = universe.snapshot();

    // P1 orders (`Remote_Init`).
    for order in [UnitOrder::Sentry, UnitOrder::Explode, UnitOrder::PowerOn] {
        let command =
            order_for_unit(state, id, order, UnitOrderState::Init).expect("payload exists");
        assert_eq!(level(&command), PayloadLevel::P1, "{order:?} must be P1");
    }

    // P2: repair/reload/upgrade.
    let command = order_for_unit(state, id, UnitOrder::Upgrade, UnitOrderState::Init)
        .expect("payload exists");
    assert_eq!(level(&command), PayloadLevel::P2);

    // P3: an order with a destination cell.
    let command =
        order_for_unit(state, id, UnitOrder::Await, UnitOrderState::Init).expect("payload exists");
    assert_eq!(level(&command), PayloadLevel::P3);

    // P4: construction.
    let command =
        order_for_unit(state, id, UnitOrder::Build, UnitOrderState::Init).expect("payload exists");
    assert_eq!(level(&command), PayloadLevel::P4);

    // P5: mining allocation.
    let command = order_for_unit(state, id, UnitOrder::NewAllocate, UnitOrderState::Init)
        .expect("payload exists");
    assert_eq!(level(&command), PayloadLevel::P5);

    // `ORDER_17` has no payload at all.
    assert!(order_for_unit(state, id, UnitOrder::Order17, UnitOrderState::Init).is_none());
}

#[test]
fn the_explicit_constructors_keep_their_processor() {
    let (universe, id) = world_with_tank();
    let state = universe.snapshot();

    let p1 =
        p1_order(state, id, UnitOrder::Sentry, UnitOrderState::ExecutingOrder).expect("P1 packet");
    assert_eq!(level(&p1), PayloadLevel::P1);

    let p2 =
        p2_order(state, id, UnitOrder::Repair, UnitOrderState::Init, Some(id)).expect("P2 packet");
    assert_eq!(level(&p2), PayloadLevel::P2);

    let p3 = p3_order(
        state,
        id,
        UnitOrder::Await,
        UnitOrderState::ClearPath,
        Point::new(12, 12),
        None,
    )
    .expect("P3 packet");
    assert_eq!(level(&p3), PayloadLevel::P3);

    match p3 {
        Command::Order(Packet08Order {
            payload: OrderPayload::P3(payload),
            ..
        }) => assert_eq!(payload.move_to, Point::new(12, 12)),
        other => panic!("expected a P3 payload, got {other:?}"),
    }
}

/// The hybrid's core guarantee: a payload assembled from an **observation** is the
/// payload assembled from the **state** (`OrderSource::from_view` ⇄ `from_state`).
#[test]
fn the_state_and_the_observation_build_the_same_order() {
    let (mut universe, id) = world_with_tank();
    let enemy = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(16, 16), 0)
        .expect("enemy tank");

    {
        let unit = universe.unit_mut(id).expect("tank");
        unit.orders = UnitOrder::Sentry;
        unit.state = UnitOrderState::ExecutingOrder;
        unit.prior_orders = UnitOrder::Await;
        unit.prior_state = UnitOrderState::Init;
        unit.experience = 7;
        unit.transfer_cargo = 3;
        unit.stealth_dice_roll = 2;
        unit.disabled_reaction_fire = true;
        unit.repeat_build = true;
        unit.build_time = 4;
        unit.build_rate = 2;
        unit.build_list = vec![UnitType::Tank, UnitType::Scout];
        unit.total_mining = 1;
        unit.raw_mining = 2;
        unit.fuel_mining = 3;
        unit.gold_mining = 4;
        unit.enemy_unit = Some(enemy);
    }
    universe.set_order_data(
        id,
        crate::game::OrderData {
            move_to: Point::new(11, 12),
            fire_on: Point::new(13, 14),
        },
    );

    let view =
        crate::observer::PlayerView::fog_of_war(universe.snapshot(), TeamId::RED).expect("view");
    let view_unit = view.own_unit(id).expect("own unit in the view").clone();
    let source = OrderSource::from_view(&view_unit);

    let state = universe.snapshot();
    let from_state = OrderSource::from_state(state, id).expect("source from state");

    assert_eq!(
        source, from_state,
        "the observation must carry every field the payload needs"
    );

    for order in [
        UnitOrder::Sentry,
        UnitOrder::Repair,
        UnitOrder::Await,
        UnitOrder::Build,
        UnitOrder::NewAllocate,
    ] {
        let from_view = order_from_source(&source, id, order, UnitOrderState::Init, true)
            .expect("order from the view");
        let from_world =
            order_for_unit(state, id, order, UnitOrderState::Init).expect("order from the state");

        let from_view = match from_view {
            Command::Order(Packet08Order { payload, .. }) => {
                Command::Order(Packet08Order { unit: id, payload })
            }
            other => other,
        };
        let from_world = match from_world {
            Command::Order(Packet08Order { payload, .. }) => {
                Command::Order(Packet08Order { unit: id, payload })
            }
            other => other,
        };

        assert_eq!(
            from_view, from_world,
            "{order:?}: payloads must be identical"
        );
    }
}

#[test]
fn a_move_from_an_observation_asks_the_simulation_for_the_path() {
    let (universe, id) = world_with_tank();
    let view =
        crate::observer::PlayerView::fog_of_war(universe.snapshot(), TeamId::RED).expect("view");
    let source = OrderSource::from_view(view.own_unit(id).expect("own unit"));

    let command = move_order_from_source(&source, id, Point::new(14, 11)).expect("move command");

    match command {
        Command::Order(Packet08Order {
            payload: OrderPayload::P3(payload),
            unit,
        }) => {
            assert_eq!(unit, id);
            assert_eq!(payload.p2.p1.order, UnitOrder::Move);
            assert_eq!(payload.p2.p1.state, UnitOrderState::Init);
            assert_eq!(payload.move_to, Point::new(14, 11));
        }
        other => panic!("expected packet 08/P3, got {other:?}"),
    }

    assert!(
        move_order_from_source(&source, id, Point::new(-1, 0)).is_none(),
        "a cell outside the map cannot be ordered"
    );
}
