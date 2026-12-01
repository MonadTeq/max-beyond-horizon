//! Unit tests of the private planning helpers of [`crate::scripted`].
//!
//! The determinism gate **G2** (two runs from one seed ⇒ identical digests) is
//! asserted end to end in `max_drivers/tests/scripted_driver.rs`; here the plan rule
//! itself is pinned: which own unit gets an order and where it goes.

use max_core::enums::{unit_flags, UnitOrder, UnitType};
use max_core::geo::Point;
use max_core::observer::{PlayerView, Visibility};
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;
use max_core::UnitId;

use crate::scripted::ScriptedDriver;

fn world_with(units: &[(UnitType, Point)]) -> GameUniverse {
    let mut universe = GameUniverse::with_setup(
        max_core::map::Map::new(),
        [
            TeamKind::Computer,
            TeamKind::Player,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    for (unit_type, site) in units {
        universe
            .spawn_unit(*unit_type, TeamId::RED, *site, 0)
            .expect("unit");
    }

    universe
}

fn view_of(universe: &GameUniverse) -> PlayerView {
    PlayerView::observe(universe.snapshot(), TeamId::RED, Visibility::FogOfWar).expect("view")
}

fn unit_of(view: &PlayerView, id: UnitId) -> max_core::observer::ViewUnit {
    view.own_unit(id).expect("own unit").clone()
}

#[test]
fn a_mobile_unit_walks_one_cell_towards_the_centre() {
    let universe = world_with(&[(UnitType::Tank, Point::new(10, 10))]);
    let view = view_of(&universe);
    let unit = view.own_units[0].clone();

    assert_eq!(
        ScriptedDriver::destination(&unit),
        Some(Point::new(11, 11)),
        "the demo driver steps one cell towards the map centre"
    );
}

#[test]
fn a_stationary_or_destroyed_unit_gets_no_order() {
    let universe = world_with(&[(UnitType::MiningStation, Point::new(10, 10))]);
    let view = view_of(&universe);
    let mut unit = view.own_units[0].clone();

    unit.flags |= unit_flags::STATIONARY;
    assert_eq!(ScriptedDriver::destination(&unit), None);

    unit.flags &= !unit_flags::STATIONARY;
    unit.hits = 0;
    assert_eq!(
        ScriptedDriver::destination(&unit),
        None,
        "a wreck does not move"
    );
}

#[test]
fn a_unit_already_walking_is_not_reordered() {
    let universe = world_with(&[(UnitType::Tank, Point::new(10, 10))]);
    let view = view_of(&universe);
    let mut unit = view.own_units[0].clone();

    for order in [
        UnitOrder::Move,
        UnitOrder::MoveToUnit,
        UnitOrder::MoveToAttack,
    ] {
        unit.orders = order;
        assert_eq!(
            ScriptedDriver::destination(&unit),
            None,
            "{order:?} is already a movement order"
        );
    }
}

#[test]
fn a_unit_on_the_centre_cell_stays() {
    let centre = Point::new(max_core::MAP_WIDTH / 2, max_core::MAP_HEIGHT / 2);
    let universe = world_with(&[(UnitType::Tank, centre)]);
    let view = view_of(&universe);
    let unit = unit_of(&view, UnitId(view.own_units[0].id));

    assert_eq!(ScriptedDriver::destination(&unit), None);
}
