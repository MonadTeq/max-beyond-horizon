//! Coast (`SURFACE_TYPE_COAST`) — end-to-end movement through the `ORDER_MOVE`
//! pipeline over a map with coastal cells.
//!
//! Oracle: `origins/max-cpp-port/src/access.cpp:107-257` (`Access_IsAccessible` — the
//! final filter is `land_type & surface_type`), `access.cpp:950-984`
//! (`Access_GetModifiedSurfaceType`), `accessmap.cpp:152-166` (the AI cost map:
//! land 4, coast 4, water 8/12), `groundpath.cpp:486-492` (the movement budget),
//! `paths.cpp:318-328` (diagonal cost). The coast is a **separate surface**
//! (`wrl.md` §1.6: pass byte 2), not "water + land": only types whose `land_type`
//! contains the `COAST` bit may enter it — amphibians, infantry/infiltrator, sea
//! transports, bridges/platforms and aircraft. A tank (`land_type = LAND`) cannot
//! enter a coastal cell at all.
//!
//! Regression for the report "tanks drive on the coast": the scenario drives the
//! full player pipeline (order data → `ORDER_MOVE`/`INIT` → path request → step
//! execution → the cell-boundary re-check), not only `Access_IsAccessible`.

mod support;

use max_core::access;
use max_core::enums::{Surface, UnitOrder};
use max_core::geo::Point;
use max_core::team::TeamId;
use max_core::universe::GameUniverse;

use support::{game, order_move, spawn, start_turn, ticks};

/// A north-south coastal strip at `x`, from `from_y` to `to_y`.
fn coast_wall(state: &mut GameUniverse, x: i16, from_y: i16, to_y: i16) {
    for y in from_y..=to_y {
        state.map_mut().surface.set(x, y, Surface::COAST);
    }
}

/// The reported symptom, end-to-end: a tank ordered across a coastal strip must
/// route around it through land and never enter a `COAST` cell. Every observed
/// cell is checked, and the route must detour (more steps than the straight line).
#[test]
fn a_tank_routes_around_a_coast_strip_and_never_enters_it() {
    let mut state = game();
    coast_wall(&mut state, 10, 0, 8);
    let tank = spawn(
        &mut state,
        max_core::enums::UnitType::Tank,
        TeamId::RED,
        Point::new(5, 5),
    );
    let goal = Point::new(15, 5);
    order_move(&mut state, tank, goal);

    let mut previous = Point::new(5, 5);
    let mut steps = 0usize;
    let mut deepest_y = 5i16;
    let mut arrived = false;

    'turn: for _ in 0..8 {
        start_turn(&mut state, TeamId::RED);
        order_move(&mut state, tank, goal);
        for _ in 0..240 {
            state.tick();
            let unit = state.snapshot().unit(tank).expect("tank");
            if unit.grid != previous {
                let surface = state.snapshot().map().surface_at(unit.grid.x, unit.grid.y);
                assert_ne!(
                    surface,
                    Surface::COAST,
                    "a tank entered the coast at {:?} (surface {surface:?})",
                    unit.grid
                );
                previous = unit.grid;
                deepest_y = deepest_y.max(unit.grid.y);
                steps += 1;
            }
            if previous == goal && !unit.has_move_order() {
                arrived = true;
                break 'turn;
            }
        }
    }

    let unit = state.snapshot().unit(tank).expect("tank");
    assert!(arrived, "the tank did not reach the goal: {:?}", unit.grid);
    assert_eq!(unit.orders, UnitOrder::Await);
    assert!(unit.path.is_none(), "the route is dropped on arrival");
    assert!(
        deepest_y > 8,
        "the tank did not go around the south end of the coast strip (max y = {deepest_y})"
    );
    // The strip forces a detour; one cell per step, so the route cannot be
    // shorter than the 10-cell Chebyshev distance.
    assert!(steps >= 10, "the tank covered only {steps} steps");
}

/// `ORDER_MOVE` straight onto a coastal cell: the request is blocked for a tank
/// (the destination is not accessible), the unit stays in its cell with
/// `ORDER_AWAIT`, and no route is attached. An amphibious `CONSTRCT` gets the
/// same order and does move onto the coast.
#[test]
fn a_tank_cannot_order_move_onto_a_coast_cell_but_an_amphibian_can() {
    let mut state = game();
    state.map_mut().surface.set(10, 5, Surface::COAST);

    let tank = spawn(
        &mut state,
        max_core::enums::UnitType::Tank,
        TeamId::RED,
        Point::new(5, 5),
    );
    order_move(&mut state, tank, Point::new(10, 5));
    ticks(&mut state, 8);

    let tank_unit = state.snapshot().unit(tank).expect("tank");
    assert_eq!(
        tank_unit.grid,
        Point::new(5, 5),
        "a tank must not move towards an unreachable coastal cell"
    );
    assert_eq!(tank_unit.orders, UnitOrder::Await, "the request is blocked");
    assert!(tank_unit.path.is_none(), "no coastal route is attached");
    assert!(
        state.snapshot().path_requests().is_empty(),
        "the blocked request is drained"
    );

    // The amphibian (`CONSTRCT`, `land_type = LAND|WATER|COAST`) accepts the
    // same order and walks onto the coast.
    let builder = spawn(
        &mut state,
        max_core::enums::UnitType::Constructor,
        TeamId::RED,
        Point::new(5, 6),
    );
    order_move(&mut state, builder, Point::new(10, 5));

    let mut reached = false;
    for _ in 0..900 {
        state.tick();
        let unit = state.snapshot().unit(builder).expect("builder");
        if unit.grid == Point::new(10, 5) {
            reached = true;
            break;
        }
    }

    let unit = state.snapshot().unit(builder).expect("builder");
    assert!(
        reached,
        "the amphibian did not reach the coastal cell: {:?}",
        unit.grid
    );
    assert_eq!(
        state.snapshot().map().surface_at(unit.grid.x, unit.grid.y),
        Surface::COAST,
        "the amphibian stands on the coastal cell"
    );

    // The direct rule behind the scenario (one entry point, `is_accessible`):
    // land-like cost 4 (1 movement point) on the coast, 0 for the tank, and the
    // water surcharge is not applied on the coast.
    let flags = access::ACCESS_MODIFIER_NONE;
    assert_eq!(
        state.snapshot().is_accessible(
            max_core::enums::UnitType::Constructor,
            TeamId::RED,
            Point::new(10, 5),
            flags
        ),
        4,
        "coast costs the same 1 point as land"
    );
    assert_eq!(
        state.snapshot().is_accessible(
            max_core::enums::UnitType::Tank,
            TeamId::RED,
            Point::new(10, 5),
            flags
        ),
        0,
        "TANK has no COAST bit in land_type"
    );
    let mut water_state = game();
    water_state.map_mut().surface.set(10, 5, Surface::WATER);
    assert_eq!(
        water_state.snapshot().is_accessible(
            max_core::enums::UnitType::Constructor,
            TeamId::RED,
            Point::new(10, 5),
            flags
        ),
        12,
        "water keeps the 3-point surcharge for amphibians"
    );
}

/// `COMMANDO` (`INFILTRATOR`, `land_type = LAND|COAST`) may enter the coast but
/// not water; `CORVETTE` (WATER) may not enter the coast. This locks the
/// classification table of the analysis (§1.2) at the movement entry point.
#[test]
fn only_types_with_the_coast_bit_enter_the_coast() {
    let cases = [
        (max_core::enums::UnitType::Infiltrator, true),
        (max_core::enums::UnitType::Infantry, true),
        (max_core::enums::UnitType::Tank, false),
        (max_core::enums::UnitType::AssaultGun, false),
        (max_core::enums::UnitType::RocketLauncher, false),
        (max_core::enums::UnitType::MissileCrawler, false),
        (max_core::enums::UnitType::Corvette, false),
    ];

    for (unit_type, allowed) in cases {
        let mut state = game();
        state.map_mut().surface.set(10, 5, Surface::COAST);
        let expected = if allowed { 4 } else { 0 };

        assert_eq!(
            state
                .snapshot()
                .is_accessible(unit_type, TeamId::RED, Point::new(10, 5), 0),
            expected,
            "{unit_type:?} on coast"
        );
    }

    // Positive end-to-end case for the infantry class: it walks onto the coast.
    let mut state = game();
    state.map_mut().surface.set(10, 5, Surface::COAST);
    let commando = spawn(
        &mut state,
        max_core::enums::UnitType::Infiltrator,
        TeamId::RED,
        Point::new(8, 5),
    );
    order_move(&mut state, commando, Point::new(10, 5));

    let mut reached = false;
    for _ in 0..600 {
        state.tick();
        if state.snapshot().unit(commando).expect("commando").grid == Point::new(10, 5) {
            reached = true;
            break;
        }
    }

    assert!(
        reached,
        "COMMANDO did not reach the coast: {:?}",
        state.snapshot().unit(commando).expect("commando").grid
    );
}

/// The movement budget pays the same 1 point for a coastal cell as for land:
/// entering `COAST` costs exactly one speed unit (`Access_IsAccessible` returns
/// 4 quarter-points, `paths.cpp:318-328` normalises 4 → 1).
///
/// The scenario proves it end-to-end: a `CONSTRCT` with speed 6 walks a straight
/// six-cell route (one land cell, then five coastal ones) **inside one turn** and
/// arrives with exactly 0 speed. A water-priced coast (3 points per cell, as on
/// water) would stop it after two cells; a free coast would leave speed behind.
#[test]
fn entering_a_coast_cell_costs_one_movement_point() {
    let mut state = game();
    for x in 7..=11 {
        state.map_mut().surface.set(x, 5, Surface::COAST);
    }
    let builder = spawn(
        &mut state,
        max_core::enums::UnitType::Constructor,
        TeamId::RED,
        Point::new(5, 5),
    );
    start_turn(&mut state, TeamId::RED);

    let speed_before = state.snapshot().unit(builder).expect("builder").speed;
    assert_eq!(speed_before, 6, "CONSTRCT base speed");
    let goal = Point::new(11, 5);

    // No `start_turn` in this loop: the whole route must fit into one turn.
    order_move(&mut state, builder, goal);
    let mut coast_cells = 0;
    let mut previous = Point::new(5, 5);
    let mut reached = false;

    for _ in 0..600 {
        state.tick();
        let unit = state.snapshot().unit(builder).expect("builder").clone();
        if unit.grid != previous {
            if state.snapshot().map().surface_at(unit.grid.x, unit.grid.y) == Surface::COAST {
                coast_cells += 1;
            }
            previous = unit.grid;
        }
        if unit.grid == goal {
            reached = true;
            break;
        }
    }

    let unit = state.snapshot().unit(builder).expect("builder");
    assert!(
        reached,
        "the builder did not cross the coast lane: {:?}",
        unit.grid
    );
    assert_eq!(
        coast_cells, 5,
        "the straight lane crosses exactly five coastal cells"
    );
    assert_eq!(
        unit.speed, 0,
        "six one-point cells spend exactly the 6-speed budget; \
         a water-priced coast would not reach the goal"
    );
}
