//! Cell occupancy of naval units: two ships never share a cell, while a bridge a
//! ship passes under and a mine it runs onto stay enterable.
//!
//! Oracle: `Access_IsAccessible` (`origins/max-cpp-port/src/access.cpp:107-257`) with
//! `AccessModifier_SameClassBlocks` — a visible mobile sea/land unit in the cell
//! returns `0` (`:139-148`); the exception is the runtime state, not the class:
//! a bridge leaves the cell enterable (`:169-192`), `LANDMINE`/`SEAMINE` block only
//! for an enemy that has detected them (`:194-199`), and `ROAD`/slabs are ground
//! cover (`:160-167`, `:206-214`). `UnitInfo::Move`
//! (`origins/max-cpp-port/src/unitinfo.cpp:1730-1852`) commits the entered cell only when
//! the hull crosses the middle of the transition, so the occupancy check has to
//! follow the crossing, not only the step start — otherwise two ships ordered into
//! one cell in the same tick both pass and end up stacked.

mod support;

use max_core::access::{is_bridge_elevated, ACCESS_MODIFIER_SAME_CLASS_BLOCKS};
use max_core::enums::{Surface, UnitType};
use max_core::geo::{Point, MAP_WIDTH};
use max_core::team::TeamId;
use max_core::universe::GameUniverse;

use support::{game, order_move, spawn, start_turn};

/// A single water row: only naval units can move along it.
fn water_row(state: &mut GameUniverse) {
    for x in 0..MAP_WIDTH {
        state.map_mut().surface.set(x, 5, Surface::WATER);
    }
}

/// Ticks `count` times; panics as soon as two of `ids` share a cell.
fn tick_without_stacking(state: &mut GameUniverse, ids: &[max_core::UnitId], count: usize) {
    for tick in 0..count {
        state.tick();

        let mut seen: Vec<Point> = Vec::new();

        for id in ids {
            let Some(unit) = state.snapshot().unit(*id) else {
                continue;
            };

            assert!(
                !seen.contains(&unit.grid),
                "tick {tick}: {id:?} shares the cell {:?}",
                unit.grid
            );
            seen.push(unit.grid);
        }
    }
}

/// Two ships ordered into the same cell in the same tick: the second one is
/// stopped on a neighbouring cell (`BlockedOnPathRequest`), never stacked.
///
/// Regression for the crossing race: both units passed the step check while the
/// cell was still empty (each hull stood on its own source cell) and then both
/// entered it — the port used to end with two ships on one cell.
#[test]
fn two_ships_ordered_into_one_cell_do_not_share_it() {
    let mut state = game();
    water_row(&mut state);

    let west = spawn(
        &mut state,
        UnitType::Corvette,
        TeamId::RED,
        Point::new(5, 5),
    );
    let east = spawn(
        &mut state,
        UnitType::Corvette,
        TeamId::RED,
        Point::new(9, 5),
    );
    let goal = Point::new(7, 5);

    // The same tick for both orders — the race the oracle's step check alone
    // cannot see.
    order_move(&mut state, west, goal);
    order_move(&mut state, east, goal);

    for _ in 0..4 {
        start_turn(&mut state, TeamId::RED);
        tick_without_stacking(&mut state, &[west, east], 120);
        order_move(&mut state, west, goal);
        order_move(&mut state, east, goal);
    }

    let west_grid = state.snapshot().unit(west).expect("west ship").grid;
    let east_grid = state.snapshot().unit(east).expect("east ship").grid;

    assert_ne!(west_grid, east_grid, "two ships ended on one cell");
    // Exactly one of them reached the goal; the other waits next to it.
    assert_eq!(
        [west_grid, east_grid]
            .iter()
            .filter(|grid| **grid == goal)
            .count(),
        1,
        "exactly one ship takes the cell: {west_grid:?} / {east_grid:?}"
    );
    assert!(
        west_grid.x.abs_diff(goal.x) <= 2 && east_grid.x.abs_diff(goal.x) <= 2,
        "both ships are next to the goal: {west_grid:?} / {east_grid:?}"
    );
}

/// A ship drives **under** a bridge: the bridge does not block a naval mover
/// (`access.cpp:183-191` — an elevated bridge keeps `SURFACE_TYPE_WATER` for a
/// non-land unit).
#[test]
fn ship_may_enter_a_bridge_cell() {
    let mut state = game();
    water_row(&mut state);

    let bridge = spawn(
        &mut state,
        UnitType::Bridge,
        TeamId::GREEN,
        Point::new(7, 5),
    );
    {
        // `IsBridgeElevated` (`unitinfo.cpp:3030`): the bridge is raised, so the
        // ship has clearance below it.
        let unit = state.unit_mut(bridge).expect("bridge");
        unit.image_index = unit.image_base.wrapping_add(1);
    }
    assert!(is_bridge_elevated(state.snapshot().unit(bridge).unwrap()));
    assert_ne!(
        state.snapshot().is_accessible(
            UnitType::Corvette,
            TeamId::RED,
            Point::new(7, 5),
            ACCESS_MODIFIER_SAME_CLASS_BLOCKS
        ),
        0,
        "an elevated bridge leaves the water cell enterable for a ship"
    );

    let ship = spawn(
        &mut state,
        UnitType::Corvette,
        TeamId::RED,
        Point::new(5, 5),
    );
    order_move(&mut state, ship, Point::new(7, 5));

    for _ in 0..4 {
        start_turn(&mut state, TeamId::RED);
        // A bridge is ground cover, not a unit of the mover's class: the shared
        // cell is the legal "under the bridge" case.
        for _ in 0..120 {
            state.tick();
        }

        if state.snapshot().unit(ship).expect("ship").grid == Point::new(7, 5) {
            break;
        }
        order_move(&mut state, ship, Point::new(7, 5));
    }

    assert_eq!(
        state.snapshot().unit(ship).expect("ship").grid,
        Point::new(7, 5),
        "the ship passes under the raised bridge"
    );
}

/// A ship runs **onto a mine**: an own (or friendly) mine is not an obstacle
/// (`access.cpp:194-199` blocks only a detected enemy mine). The mine and the
/// ship then share the cell — one of the two legal stacks.
#[test]
fn ship_may_enter_its_own_mine_cell() {
    let mut state = game();
    water_row(&mut state);

    let mine = spawn(&mut state, UnitType::SeaMine, TeamId::RED, Point::new(7, 5));
    assert_ne!(
        state.snapshot().is_accessible(
            UnitType::Corvette,
            TeamId::RED,
            Point::new(7, 5),
            ACCESS_MODIFIER_SAME_CLASS_BLOCKS
        ),
        0,
        "an own mine does not block the cell"
    );

    let ship = spawn(
        &mut state,
        UnitType::Corvette,
        TeamId::RED,
        Point::new(5, 5),
    );
    order_move(&mut state, ship, Point::new(7, 5));

    for _ in 0..4 {
        start_turn(&mut state, TeamId::RED);
        // The stack with the mine is the legal one, so the shared-cell guard of
        // the other cases does not apply here.
        for _ in 0..120 {
            state.tick();
        }

        if state.snapshot().unit(ship).expect("ship").grid == Point::new(7, 5) {
            break;
        }
        order_move(&mut state, ship, Point::new(7, 5));
    }

    assert_eq!(
        state.snapshot().unit(ship).expect("ship").grid,
        Point::new(7, 5),
        "the ship drives onto its own mine"
    );
    assert_eq!(
        state.snapshot().unit(mine).expect("mine").grid,
        Point::new(7, 5),
        "the mine stays in its cell"
    );
}
