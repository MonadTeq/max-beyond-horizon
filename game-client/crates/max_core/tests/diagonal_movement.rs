//! A diagonal step must not be cancelled by a unit standing on the cell corner.
//!
//! Oracle: `UnitInfo::Move` (`origins/max-cpp-port/src/unitinfo.cpp:1730-1892`) detects the
//! cell change on the last pixel of the step biased one pixel back along the
//! direction of travel (`(x + distance_x - step_x) / GFX_MAP_TILE_SIZE - grid_x`) and
//! then sets `grid_x = x / GFX_MAP_TILE_SIZE`; the step destination is validated by
//! `GroundPath::Execute` (`groundpath.cpp:264-319`) **before** the transition starts.
//!
//! # The defect these scenarios cover
//!
//! The port re-checks the entered cell at the moment the hull crosses the border
//! (`Access_IsAccessible` + `SameClassBlocks`, so two units cannot share a cell).
//! On a **diagonal** step the raster pixel lands exactly on the shared corner of four
//! cells at `moved == GFX_MAP_TILE_SIZE / 2` with the 4-pixel movement budget, and
//! `x >> 6`/`y >> 6` then names a *side* cell — not the cell the hull is entering.
//! With a unit standing on that side cell the re-check returned `0`, the port called
//! `BlockedOnPathRequest` (route dropped, pixel snapped back to the cell center) and
//! the unit never moved: the reported "engineer does not move in Turn Based, the unit
//! jerks and stays on the same cell" (the drive sound played, because the route was
//! pending until the halt). The engineer and the infiltrator were the reported units
//! because they start boxed in between friendly units, so a diagonal route almost
//! always has an occupied corner-side cell.
//!
//! The entered cell is the **step destination** (`grid + DIRECTION_OFFSETS[angle]`),
//! which is exactly what `ground_path_execute` validated.

mod support;

use max_core::enums::{UnitOrder, UnitOrderState, UnitType};
use max_core::geo::{PathStep, Point};
use max_core::input::Command;
use max_core::input::{MovePathData, Packet38Move};
use max_core::team::TeamId;
use max_core::unit::{GroundPath, UnitId, UnitPath};
use max_core::universe::GameUniverse;

/// Gives `id` a ready route with `steps` from its current cell (the state the path
/// manager leaves after `PathRequest::Finish`) — `InProgress`, so the receiver walks
/// it on the following ticks without asking for a path again.
fn give_path(universe: &mut GameUniverse, id: UnitId, steps: &[PathStep]) -> Point {
    let (start, end) = {
        let unit = universe.unit_mut(id).expect("unit");
        let start = unit.grid;
        let mut end = start;

        for step in steps {
            end.x += i16::from(step.x);
            end.y += i16::from(step.y);
        }

        unit.orders = UnitOrder::Move;
        unit.state = UnitOrderState::InProgress;
        unit.path = Some(UnitPath::Ground(GroundPath {
            end_x: end.x,
            end_y: end.y,
            step_index: 0,
            steps: steps.to_vec(),
        }));

        (start, end)
    };

    universe.set_order_data(
        id,
        max_core::game::OrderData {
            move_to: end,
            fire_on: Point::ZERO,
        },
    );

    let _ = start;
    end
}

/// Entity that walks a diagonal route whose corner-side cell is occupied.
///
/// Scene (all `RED`, Turn Based, active turn):
///
/// ```text
///        (9,9)  free       (10,9)  free
///        (9,10) free       (10,10) ENGINEER/INFILTRATOR
///        (9,11) free       (10,11) BLOCKER (another own unit)
/// ```
///
/// The route `(10,10) -> (11,9) -> (12,10)` (NE then SE) has the blocker on the
/// corner-side cell `(11,10)` of its first step: the pixel cell at the crossing.
fn a_diagonal_step_runs_past_an_occupied_corner(unit_type: UnitType) {
    let mut universe = support::game();
    universe.begin_local_round();

    let id = support::spawn(&mut universe, unit_type, TeamId::RED, Point::new(10, 10));
    let blocker = support::spawn(
        &mut universe,
        UnitType::Surveyor,
        TeamId::RED,
        Point::new(10, 11),
    );

    // The blocker really stands on the corner-side cell of the first step: the
    // cell `(11,10)` is the pixel cell a NE step from `(10,10)` is drawn in at the
    // corner, so it must be the *other* diagonal cell that is free.
    assert!(
        universe.snapshot().is_accessible(
            unit_type,
            TeamId::RED,
            Point::new(10, 11),
            max_core::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
        ) == 0,
        "the blocker must make its cell unreachable for the walker"
    );

    // A second own unit exactly on the corner-side cell `(11,10)`: this is the cell
    // the *raw* `x >> 6`/`y >> 6` check would look at at the crossing.
    support::spawn(
        &mut universe,
        UnitType::Surveyor,
        TeamId::RED,
        Point::new(11, 10),
    );

    let destination = give_path(
        &mut universe,
        id,
        &[PathStep::new(1, -1), PathStep::new(1, 1)],
    );
    assert_eq!(
        destination,
        Point::new(12, 10),
        "NE then SE ends one cell east"
    );

    let source = universe.snapshot().unit(id).expect("unit").grid;
    let source_center = (i32::from(source.x) * 64 + 32, i32::from(source.y) * 64 + 32);
    let mut previous = universe.snapshot().unit(id).expect("unit").clone();
    let mut tick_of_arrival = None;

    for tick in 1..=120 {
        universe.tick();

        let unit = universe.snapshot().unit(id).expect("unit").clone();

        // No jerk: while the route is pending the hull never jumps back to the
        // center of the cell it started from, and `moved` only resets when a cell
        // completes (the grid changed on that tick).
        if unit.grid == source
            && unit.path.is_some()
            && (i32::from(unit.x), i32::from(unit.y)) == source_center
            && tick > 2
            && previous.grid != source
        {
            panic!(
                "{unit_type:?}: the hull snapped back to the source cell center at tick \
                 {tick} (grid {:?}, x/y {:?}); the route was dropped by the corner check",
                unit.grid,
                (unit.x, unit.y)
            );
        }

        assert!(
            unit.orders != UnitOrder::Await || unit.grid == destination,
            "{unit_type:?}: the move order was cancelled at tick {tick} on cell {:?}, \
             the route never reached {destination:?}",
            unit.grid
        );

        previous = unit.clone();

        // The route is over when the order drops the path on the destination cell
        // (`Paths_FinishMove`): the cell is entered a few ticks before that.
        if unit.grid == destination {
            tick_of_arrival.get_or_insert(tick);
        }

        if unit.grid == destination && unit.path.is_none() {
            break;
        }
    }

    let unit = universe.snapshot().unit(id).expect("unit").clone();
    assert_eq!(
        unit.grid, destination,
        "{unit_type:?}: the diagonal route must be walked to {destination:?} \
         (arrived at tick {tick_of_arrival:?})",
    );
    assert!(
        unit.path.is_none(),
        "{unit_type:?}: the finished route must be dropped"
    );
    assert_eq!(
        unit.orders,
        UnitOrder::Await,
        "{unit_type:?}: a finished move order returns to `Await`"
    );
    // `Paths_CalculateStep` (`paths.cpp:292`): a diagonal step is `cost * 3 / 2` in
    // quarter points with the `move_fraction` remainder carried over, so two diagonal
    // steps spend 3 points — 6 -> 3 for the engineer (speed 6), 5 -> 2 for the
    // infiltrator (speed 5), exactly as the oracle's integer arithmetic.
    let expected_speed = match unit_type {
        UnitType::Engineer => 3,
        UnitType::Infiltrator => 2,
        other => panic!("unexpected unit type {other:?}"),
    };
    assert_eq!(
        unit.speed, expected_speed,
        "{unit_type:?}: two diagonal steps spend 3 movement points"
    );
    assert!(
        universe.snapshot().unit(blocker).is_some(),
        "the blocker unit is unaffected"
    );
}

/// The engineer walks a diagonal route whose corner-side cell is occupied — the
/// reported "engineer does not move in Turn Based" defect.
#[test]
fn engineer_walks_a_diagonal_route_past_an_occupied_corner() {
    a_diagonal_step_runs_past_an_occupied_corner(UnitType::Engineer);
}

/// The same for the infiltrator (`COMMANDO`), the second reported unit.
#[test]
fn infiltrator_walks_a_diagonal_route_past_an_occupied_corner() {
    a_diagonal_step_runs_past_an_occupied_corner(UnitType::Infiltrator);
}

/// The plain `Packet 38` path of the player's click (`build_move_order`): the route
/// arrives with the steps and `InProgress`, exactly like the scenario above.
#[test]
fn a_click_style_diagonal_order_walks_through_the_game_universe() {
    let mut universe = support::game();
    universe.begin_local_round();

    let id = support::spawn(
        &mut universe,
        UnitType::Engineer,
        TeamId::RED,
        Point::new(10, 10),
    );
    support::spawn(
        &mut universe,
        UnitType::Surveyor,
        TeamId::RED,
        Point::new(11, 10),
    );

    let command = Command::Move(Packet38Move {
        unit: id,
        order: UnitOrder::Move,
        state: UnitOrderState::InProgress,
        grid: Point::new(10, 10),
        move_to: Point::new(12, 10),
        group_speed: 0,
        path: Some(MovePathData::Ground(vec![
            PathStep::new(1, -1),
            PathStep::new(1, 1),
        ])),
    });
    universe.submit(command);

    for _ in 0..120 {
        universe.tick();
        if universe.snapshot().unit(id).map(|unit| unit.grid) == Some(Point::new(12, 10)) {
            return;
        }
    }

    panic!(
        "the packet-38 diagonal order did not arrive: grid {:?}",
        universe.snapshot().unit(id).map(|unit| unit.grid)
    );
}
