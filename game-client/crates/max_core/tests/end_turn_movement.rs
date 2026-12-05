//! End-of-turn auto-movement along an assigned route.
//!
//! Oracle: `origins/max-cpp-port/src/game_manager.cpp` — `GameManager_TeamTurnTurnBased`
//! and `GameManager_TeamTurnConcurrent` close a team turn with
//!
//! ```c
//! while (Access_AreTaskEventsPending()) {
//!     GameManager_ProgressTurn();
//! }
//! ```
//!
//! (`:488-490`, `:549-558`, "Waiting for units to finish moving"). A unit whose
//! `ORDER_MOVE`/`MOVE_TO_UNIT`/`MOVE_TO_ATTACK` order is not in
//! `ORDER_STATE_EXECUTING_ORDER` still has a pending route step
//! (`Access_AreTaskEventsPending`, `access.cpp:2270`); each pass is one
//! `ProcessTick` → `UnitsManager_ProcessOrders` → `UnitInfo::ExecuteMove` →
//! `GroundPath::Execute` (`groundpath.cpp:210`), which spends the cell cost from
//! `speed` (`Paths_CalculateStep`, `paths.cpp:292`).
//!
//! # The movement is paced (visual tempo)
//!
//! The port runs that loop **in the tick**: `GameUniverse::end_local_turn` marks
//! the closing team (`GameState::begin_end_turn_movement` → `ClosingTurn`) and
//! returns; every following tick advances the movement by one visual budget window
//! (`max_core::MOVEMENT_CELLS_PER_SECOND` cells per second of a 60 Hz step), with
//! reaction fire resolved between the cells. The same budget paces a route in the
//! **active** turn as well, not only at the turn close
//! (`the_movement_budget_paces_routes_in_the_active_turn` in `game_tests.rs`). The
//! simulation therefore walks a cell exactly when the frame draws it, and the next
//! team starts on the tick the walk ends — the original's tempo, where
//! `UnitInfo::Move` moves the unit a few pixels per tick and the drawing follows the
//! state.
//!
//! These scenarios drive the drain through [`support::close_turn`] (a headless
//! frame loop) unless a test is *about* the pacing itself.
//!
//! # A pending move order (manual defect "units do not walk the assigned route at
//! the turn end")
//!
//! `Access_AreTaskEventsPending` lists **every** movement order whose state is not
//! `ORDER_STATE_EXECUTING_ORDER` (`access.cpp:2277-2279`), not only the route that is
//! being walked. A move order that was just given is `ORDER_MOVE`/`ORDER_STATE_INIT`
//! and has **no path yet** (the oracle's map click `GameManager_SetUnitOrder`,
//! `game_manager.cpp:4152-4194`; the port's `ORDER_MOVE`/`INIT` packet 08 for a group
//! leader or an aircraft), and a path request is `NEW_ORDER`/`MOVE_GETTING_PATH`.
//! The drain therefore requests the path, applies it and walks the route with the
//! remaining `speed` **inside the turn close** — the turn must not advance before
//! that, otherwise the order executes during the next team's turn.
//!
//! `a_pending_move_order_is_executed_at_the_turn_end`,
//! `a_pending_move_order_without_speed_does_not_advance` and
//! `a_pending_move_order_of_a_combined_turn_is_executed_at_the_turn_end` pin this;
//! the order is issued through the **public order constructor** a group/air click and
//! a driver use (`order_build::move_order_from_source`, packet 08/P3) and applied
//! immediately (`GameUniverse::apply_now`, the local command channel), exactly as the
//! application's `flush_orders` does.

mod support;

use max_core::enums::{PlayMode, UnitOrder, UnitOrderState, UnitType};
use max_core::geo::{PathStep, Point};
use max_core::order_build::OrderSource;
use max_core::team::TeamId;
use max_core::unit::{GroundPath, UnitPath};
use max_core::universe::GameUniverse;
use max_core::UnitId;

/// Gives the unit a ready route east `steps` cells long and `speed` movement
/// points, as the path manager leaves it after `PathRequest::Finish`
/// (`pathrequest.cpp:145`: `state = ORDER_STATE_IN_PROGRESS`).
fn give_route(universe: &mut GameUniverse, id: UnitId, steps: usize, speed: u16) {
    let end = {
        let unit = universe.unit_mut(id).expect("unit");
        let mut end = unit.grid;

        for _ in 0..steps {
            end.x += 1;
        }

        unit.orders = UnitOrder::Move;
        unit.state = UnitOrderState::InProgress;
        unit.speed = speed;
        unit.path = Some(UnitPath::Ground(GroundPath {
            end_x: end.x,
            end_y: end.y,
            step_index: 0,
            steps: vec![PathStep::new(1, 0); steps],
        }));

        end
    };

    universe.set_order_data(
        id,
        max_core::game::OrderData {
            move_to: end,
            fire_on: Point::ZERO,
        },
    );
}

/// A unit of the closing team with a path and `speed > 0` walks its route at the
/// turn end, spending one movement point per cell, and stops with the rest of the
/// route kept for the next turn (`GroundPath::Execute`, `speed == 0` branch).
#[test]
fn unit_with_path_and_speed_advances_at_the_turn_end() {
    let mut universe = support::game();
    // Enter the round, so the turn cursor is past RED and the close starts GREEN:
    // RED's economy has already run, its speed is not reset again for this turn.
    universe.begin_local_round();
    assert_eq!(universe.snapshot().active_turn_team(), TeamId::RED);

    let id = support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(10, 10),
    );
    give_route(&mut universe, id, 4, 2);

    let start = universe.snapshot().unit(id).cloned().expect("unit").grid;
    assert_eq!(start, Point::new(10, 10));

    let over = support::close_turn(&mut universe, TeamId::RED);
    assert!(!over, "the match is not over");

    let unit = universe.snapshot().unit(id).cloned();
    // The facade borrows the state; take the snapshot into a local binding first.
    let unit = unit.expect("unit survives the turn close");
    assert_eq!(
        unit.grid,
        Point::new(12, 10),
        "two cells walked at the turn close: the route step costs one movement point"
    );
    assert_eq!(unit.speed, 0, "the remaining speed is spent");
    assert_eq!(unit.orders, UnitOrder::Move);
    assert_eq!(
        unit.state,
        UnitOrderState::ExecutingOrder,
        "out of speed: `GroundPath::Execute` stops the order state"
    );
    assert!(
        unit.path.is_some(),
        "the rest of the route is kept until the speed is restored"
    );
    assert_eq!(
        unit.path.as_ref().map(UnitPath::remaining_steps),
        Some(2),
        "two of the four route cells are left"
    );

    assert_eq!(
        universe.snapshot().active_turn_team(),
        TeamId::GREEN,
        "the next team starts only after the closing team finished walking"
    );
}

/// The turn close is **incremental**: `end_local_turn` no longer walks the route,
/// it marks the closing team, and the movement advances one cell per visual budget
/// window (four cells per second of a 60 Hz simulation step).
///
/// This is the property that keeps the simulation and the drawing together: when
/// the drain ran the whole route inside one call, reaction fire was resolved
/// several cells ahead of the sprite. The same route, walked cell by cell, keeps
/// the attack on the cell the player sees.
#[test]
fn the_turn_close_walks_one_cell_per_visual_budget_window() {
    let mut universe = support::game();
    universe.begin_local_round();

    let id = support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(10, 10),
    );
    // Eight cells and enough speed for all of them.
    give_route(&mut universe, id, 8, 8);

    universe.end_local_turn(TeamId::RED);

    // The turn is not closed yet, and no cell was entered inside the call.
    assert!(
        universe.turn_close_pending(),
        "the turn close must wait for the route"
    );
    assert_eq!(
        universe.snapshot().active_turn_team(),
        TeamId::RED,
        "the next team must not start before the movement is finished"
    );
    assert_eq!(
        universe.snapshot().unit(id).expect("unit").grid,
        Point::new(10, 10),
        "`end_local_turn` must not walk the route by itself"
    );

    // Drive the drain and remember the tick every cell was entered on. The hull
    // first turns toward the first route step (`Paths_UpdateAngle`, `paths.cpp:258`):
    // a turning pass moves no pixel, so it costs no budget and keeps the normal pace.
    let mut entries: Vec<usize> = Vec::new();
    let mut last = universe.snapshot().unit(id).expect("unit").grid.x;

    for tick in 1..=400 {
        universe.tick();

        let grid = universe.snapshot().unit(id).expect("unit").grid;
        if grid.x != last {
            entries.push(tick);
            last = grid.x;
        }

        if !universe.turn_close_pending() {
            break;
        }
    }

    assert_eq!(
        entries.len(),
        8,
        "eight movement points walk eight cells: {entries:?}"
    );
    assert!(
        entries[0] <= 9,
        "the hull turns within a few passes, then the first border is crossed: {entries:?}"
    );

    // Steady state: one cell per 15 ticks — four cells per second at 60 Hz.
    for pair in entries.windows(2).skip(1) {
        assert_eq!(
            pair[1] - pair[0],
            15,
            "a cell takes exactly one visual budget window: {entries:?}"
        );
    }

    assert_eq!(
        universe.snapshot().active_turn_team(),
        TeamId::GREEN,
        "the next team starts on the tick the walk ends"
    );
    assert_eq!(
        universe.snapshot().unit(id).expect("unit").grid,
        Point::new(18, 10),
        "the whole route is walked, one cell per window"
    );
}

/// `fast_movement` ("Double Unit Steps") halves the budget window, as
/// `GameManager_FastMovement` doubles the movement velocity in the original
/// (`unitinfo.cpp:1742`).
#[test]
fn fast_movement_halves_the_budget_window() {
    /// Tick numbers of the cell entries of the closing tank.
    fn entries(fast_movement: bool) -> Vec<usize> {
        let mut universe = support::game();
        universe.begin_local_round();
        universe.set_fast_movement(fast_movement);

        let id = support::spawn(
            &mut universe,
            UnitType::Tank,
            TeamId::RED,
            Point::new(10, 10),
        );
        give_route(&mut universe, id, 8, 8);
        universe.end_local_turn(TeamId::RED);

        let mut entries = Vec::new();
        let mut last = universe.snapshot().unit(id).expect("unit").grid.x;

        for tick in 1..=400 {
            universe.tick();

            let grid = universe.snapshot().unit(id).expect("unit").grid;
            if grid.x != last {
                entries.push(tick);
                last = grid.x;
            }

            if !universe.turn_close_pending() {
                break;
            }
        }

        entries
    }

    let normal = entries(false);
    let fast = entries(true);

    assert_eq!(normal.len(), 8);
    assert_eq!(fast.len(), 8, "the setting changes the pace, not the route");

    // The same eight cells: the normal pace needs 4 x 15 ticks for the last four
    // cells, the doubled pace 4 x 7.5 ticks — 8 whole pixels per tick, so the cell
    // border falls every 8 ticks.
    fn span_of_last_four(entries: &[usize]) -> usize {
        entries[entries.len() - 1] - entries[entries.len() - 5]
    }

    assert_eq!(
        span_of_last_four(&normal),
        60,
        "four cells take 4 x 15 ticks at the normal pace: {normal:?}"
    );
    assert_eq!(
        span_of_last_four(&fast),
        32,
        "`fast_movement` doubles the pace: four cells in 32 ticks (8-pixel steps): {fast:?}"
    );
}

/// The pacing does not change the simulation result: the same closing turn walked
/// at either pace ends in byte-identical canonical state (the drain only spaces the
/// passes, exactly like a different frame rate spaces the oracle's `ProgressTurn`).
#[test]
fn the_drain_pace_does_not_change_the_state_bytes() {
    fn close(fast_movement: bool) -> (Vec<u8>, Point, u16, u32) {
        let mut universe = support::game();
        universe.begin_local_round();
        universe.set_fast_movement(fast_movement);

        let id = support::spawn(
            &mut universe,
            UnitType::Tank,
            TeamId::RED,
            Point::new(10, 10),
        );
        give_route(&mut universe, id, 6, 3);
        let over = support::close_turn(&mut universe, TeamId::RED);
        assert!(!over, "the match is not over");

        let state = universe.snapshot();
        let unit = state.unit(id).expect("unit");

        (
            state.snapshot_bytes(),
            unit.grid,
            unit.speed,
            universe.closing_turn_passes(),
        )
    }

    let slow = close(false);
    let fast = close(true);

    assert_eq!(
        slow.0, fast.0,
        "the visual pace must not change the canonical state bytes"
    );
    assert_eq!(slow.1, fast.1, "the same cells are walked");
    assert_eq!(slow.1, Point::new(13, 10), "three cells for three points");
    assert_eq!(slow.2, 0, "the remaining speed is spent");
    assert_eq!(
        slow.3, 0,
        "the drain state is gone once the turn close is over"
    );
}

/// Without movement points the route is not walked: the drain is bounded by
/// `speed`, as in `GroundPath::Execute` (`speed == 0` → `MoveFinished`, the path
/// stays for the next turn).
#[test]
fn a_route_without_speed_does_not_advance_at_the_turn_end() {
    let mut universe = support::game();
    universe.begin_local_round();

    let id = support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(10, 10),
    );
    give_route(&mut universe, id, 4, 0);

    let before = universe.snapshot().unit(id).cloned().expect("unit").grid;
    support::close_turn(&mut universe, TeamId::RED);

    let unit = universe.snapshot().unit(id).cloned().expect("unit");
    assert_eq!(unit.grid, before, "no speed — no cell is entered");
    assert_eq!(unit.path.as_ref().map(UnitPath::remaining_steps), Some(4));
}

/// The drain is deterministic: the same closing turn produces the same canonical
/// state bytes, including the walked cells and the spent speed.
#[test]
fn the_end_of_turn_walk_is_deterministic() {
    fn close_turn() -> (Vec<u8>, Point, u16) {
        let mut universe = support::game();
        universe.begin_local_round();
        let id = support::spawn(
            &mut universe,
            UnitType::Tank,
            TeamId::RED,
            Point::new(10, 10),
        );
        give_route(&mut universe, id, 6, 3);
        support::close_turn(&mut universe, TeamId::RED);
        let state = universe.snapshot();
        let unit = state.unit(id).expect("unit");
        (state.snapshot_bytes(), unit.grid, unit.speed)
    }

    let first = close_turn();
    let second = close_turn();

    assert_eq!(first, second, "the turn close is byte-identical");
    assert_eq!(first.1, Point::new(13, 10), "three cells for three points");
    assert_eq!(first.2, 0);
}

/// The drain state itself is **not** part of the snapshot: a state captured while
/// the turn close is waiting for the route carries no extra field, and the bytes
/// move only when the simulation does.
#[test]
fn the_closing_turn_is_not_part_of_the_snapshot() {
    let mut universe = support::game();
    universe.begin_local_round();
    let id = support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(10, 10),
    );
    give_route(&mut universe, id, 4, 4);
    universe.end_local_turn(TeamId::RED);

    assert!(universe.turn_close_pending(), "the route is still pending");
    let pending = universe.snapshot().snapshot_bytes();

    // The first pass is a real state change (one cell entered)...
    universe.tick();
    assert_ne!(
        pending,
        universe.snapshot().snapshot_bytes(),
        "a walked cell changes the canonical bytes"
    );
    assert!(
        universe.turn_close_pending(),
        "the route is not finished after one cell"
    );

    // ...and the byte length is the same before and after: the drain adds no field
    // to the digest, it only spaces the passes.
    assert_eq!(
        pending.len(),
        universe.snapshot().snapshot_bytes().len(),
        "the closing drain must not extend the snapshot"
    );
}

// ---------------------------------------------------------------------------
// The pending move order (no path yet): the defect of the manual playtest
// ---------------------------------------------------------------------------

/// Issues `ORDER_MOVE`/`ORDER_STATE_INIT` — packet **08/P3**, the order of the
/// oracle's map click and of the port's group/air click and driver — through the
/// public constructor and applies it immediately (the local command channel of
/// `App::flush_orders`).
///
/// The unit has **no path** at this point: the simulation's
/// `UnitsManager_InitUnitPath` (`units_manager.cpp:3605`) requests it. This is the
/// state the turn close used to ignore (`route_pending` requires a path), so the
/// order was executed during the next team's turn instead of at the turn end.
fn order_move_pending(universe: &mut GameUniverse, id: UnitId, target: Point) {
    let source = OrderSource::from_state(universe.snapshot(), id).expect("unit source");
    let command =
        max_core::order_build::move_order_from_source(&source, id, target).expect("move order");

    assert_eq!(
        universe.apply_now(command),
        max_core::events::ApplyOutcome::Applied,
        "the order is accepted"
    );

    let unit = universe.snapshot().unit(id).cloned().expect("unit");
    assert_eq!(unit.orders, UnitOrder::Move, "order issued");
    assert_eq!(
        unit.state,
        UnitOrderState::Init,
        "a fresh order waits in `ORDER_STATE_INIT` for its path"
    );
    assert!(unit.path.is_none(), "the path is requested, not built yet");
}

/// The headline regression of the manual defect: a unit that received a move order
/// (the route is plotted, the simulation has not started it yet) and still has
/// movement points **walks the route at the turn end**, by the ordinary movement
/// rules — one movement point per cell, `GroundPath::Execute`.
///
/// Regression signature without the fix: `end_local_turn` returned immediately (no
/// path → `route_pending` false), the next team started, and the unit began to walk
/// during the **next team's** turn.
#[test]
fn a_pending_move_order_is_executed_at_the_turn_end() {
    let mut universe = support::game();
    universe.begin_local_round();
    // Keep GREEN in play: a unit of it makes the scenario about the order, not about
    // the victory check of a round close.
    support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(60, 60),
    );

    let id = support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(10, 10),
    );
    order_move_pending(&mut universe, id, Point::new(14, 10));

    // The turn close must stay open for the pending order (`Access_AreTaskEventsPending`,
    // `access.cpp:2277`: `ORDER_MOVE && state != ORDER_STATE_EXECUTING_ORDER`).
    assert!(!universe.end_local_turn(TeamId::RED));
    assert!(
        universe.turn_close_pending(),
        "the turn close must wait for the pending move order"
    );
    assert_eq!(
        universe.snapshot().unit(id).expect("unit").grid,
        Point::new(10, 10),
        "`end_local_turn` itself does not walk the route"
    );

    support::drain_turn_close(&mut universe);

    let unit = universe.snapshot().unit(id).cloned().expect("unit");
    assert_eq!(
        unit.grid,
        Point::new(14, 10),
        "four cells east at the turn end: the route costs one point per cell"
    );
    assert_eq!(
        unit.speed, 2,
        "the tank speed is 6 and four cells were walked"
    );
    assert_eq!(
        unit.orders,
        UnitOrder::Await,
        "the route ended: the order returns to AWAIT"
    );
    assert!(unit.path.is_none(), "the finished route is dropped");
    assert_eq!(
        universe.snapshot().active_turn_team(),
        TeamId::GREEN,
        "the next team starts only after the pending route was walked"
    );
}

/// `GroundPath::Execute` on a unit without movement points: the order is processed
/// (the path is built) but no cell is entered — `Paths_CalculateStep` returns false
/// with `speed == 0`, the state becomes `EXECUTING_ORDER` and the path is kept
/// (`groundpath.cpp:329-396`). The turn close must not hang on it.
#[test]
fn a_pending_move_order_without_speed_does_not_advance() {
    let mut universe = support::game();
    universe.begin_local_round();
    support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(60, 60),
    );

    let id = support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(10, 10),
    );
    order_move_pending(&mut universe, id, Point::new(14, 10));
    universe.unit_mut(id).expect("unit").speed = 0;

    support::close_turn(&mut universe, TeamId::RED);

    let unit = universe.snapshot().unit(id).cloned().expect("unit");
    assert_eq!(
        unit.grid,
        Point::new(10, 10),
        "no speed — no cell is entered"
    );
    assert_eq!(unit.speed, 0, "the speed is not refilled by the drain");
    assert_eq!(unit.orders, UnitOrder::Move, "the move order is kept");
    assert_eq!(
        unit.state,
        UnitOrderState::ExecutingOrder,
        "the stopped route keeps the order"
    );
    assert!(
        unit.path.is_some(),
        "the requested path is kept for the next turn"
    );
}

/// The order must be executed **by the turn close**, not later: a route longer than
/// the movement points leaves the rest `EXECUTING_ORDER`, and the following ticks of
/// the next team's turn do not move the unit (the oracle resumes a stopped route only
/// through a new order / the `Done` action, `UnitsManager_PerformAction`,
/// `units_manager.cpp:779-796`).
#[test]
fn a_pending_move_order_is_not_executed_during_the_next_team_turn() {
    let mut universe = support::game();
    universe.begin_local_round();
    support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(60, 60),
    );

    let id = support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(10, 10),
    );
    order_move_pending(&mut universe, id, Point::new(18, 10));
    universe.unit_mut(id).expect("unit").speed = 2;

    support::close_turn(&mut universe, TeamId::RED);

    let unit = universe.snapshot().unit(id).cloned().expect("unit");
    assert_eq!(
        unit.grid,
        Point::new(12, 10),
        "two cells for two movement points"
    );
    assert_eq!(unit.speed, 0, "the movement points are spent");
    assert_eq!(unit.state, UnitOrderState::ExecutingOrder);
    assert_eq!(
        unit.path.as_ref().map(UnitPath::remaining_steps),
        Some(6),
        "the rest of the route is kept"
    );

    // The next team's turn: the frozen route of the previous team must not walk.
    for _ in 0..120 {
        universe.tick();
    }

    let unit = universe.snapshot().unit(id).cloned().expect("unit");
    assert_eq!(
        unit.grid,
        Point::new(12, 10),
        "the order executed at the turn end, not during the next team's turn"
    );
}

/// The same property in the **combined** (real-time) mode: the local match closes its
/// turn through the same `GameUniverse::end_local_turn` machine, and the pending move
/// order is walked by the same drain
/// (`GameManager_TeamTurnConcurrent` "waiting for units to finish moving",
/// `game_manager.cpp:549-558`).
#[test]
fn a_pending_move_order_of_a_combined_turn_is_executed_at_the_turn_end() {
    let mut universe = support::game();
    universe.set_play_mode(PlayMode::SimultaneousMoves);
    universe.begin_local_round();
    support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(60, 60),
    );

    let id = support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(10, 10),
    );
    order_move_pending(&mut universe, id, Point::new(13, 10));

    assert!(!universe.end_local_turn(TeamId::RED));
    assert!(
        universe.turn_close_pending(),
        "the combined turn close also waits for the pending order"
    );
    support::drain_turn_close(&mut universe);

    let unit = universe.snapshot().unit(id).cloned().expect("unit");
    assert_eq!(
        unit.grid,
        Point::new(13, 10),
        "three cells walked at the combined turn close"
    );
    assert_eq!(unit.speed, 3, "three movement points remain");
    assert_eq!(unit.orders, UnitOrder::Await);
}

// ---------------------------------------------------------------------------
// The route must be walked, not dropped (regression after 32a233ce)
// ---------------------------------------------------------------------------

/// `GroundPath::Execute` blocked cell (`groundpath.cpp:398-427`):
///
/// ```c
/// if (unit->GetOrder() == ORDER_BUILD ||
///     UnitsManager_TeamInfo[unit->team].team_type == TEAM_TYPE_ELIMINATED ||
///     (GameManager_GameState == GAME_STATE_9_END_TURN && GameManager_TurnTimerValue == 0)) {
///     unit->BlockedOnPathRequest();            // route dropped
/// } else if (... || Paths_RequestPath(unit, AccessModifier_SameClassBlocks)) {
///     unit->SetOrderState(ORDER_STATE_NEW_ORDER);   // re-route, keep walking
/// }
/// ```
///
/// The turn clock conjunct was missing in the port, so **every** blocked route cell
/// during the turn close dropped the route (`path = None`, order `AWAIT`) instead of
/// asking for a new path — the manual regression "the plotted route is dropped at
/// the end of the turn, the unit does not walk it". The turn clock is not zero while
/// the player's own turn is closed by hand (`settings["timer"]` = 180 s by default),
/// so the oracle re-routes; that is what this test pins.
///
/// Regression signature without the fix: the tank walks one cell, the friendly unit
/// on the second route cell is treated as an impassable end of the turn, the rest of
/// the route is dropped (`path = None`) with 3 movement points left, and the turn
/// close ends after one cell.
#[test]
fn a_blocked_route_cell_at_the_turn_end_is_re_routed_not_dropped() {
    let mut universe = support::game();
    universe.begin_local_round();
    support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(60, 60),
    );

    let id = support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(10, 10),
    );
    // A friendly unit stands on the **second** route cell; the first one is free, so
    // the blocked cell is reached inside the turn close.
    support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(12, 10),
    );
    // Four cells east with four movement points: the whole route fits one turn.
    give_route(&mut universe, id, 4, 4);

    let over = support::close_turn(&mut universe, TeamId::RED);
    assert!(!over, "the match is not over");

    let unit = universe.snapshot().unit(id).cloned().expect("unit");
    assert_eq!(
        unit.speed, 0,
        "the remaining speed is spent on the detour: {:?}",
        unit.grid
    );
    assert!(
        i32::from(unit.grid.x) + i32::from(unit.grid.y) >= 22,
        "the unit walks around the blocker instead of stopping before it: {:?}",
        unit.grid
    );
    assert_eq!(
        unit.path.as_ref().map(UnitPath::remaining_steps),
        Some(1),
        "the rest of the detour is kept, not dropped"
    );
    assert_eq!(
        universe.snapshot().active_turn_team(),
        TeamId::GREEN,
        "the next team starts only after the re-routed walk"
    );
}

/// The same blocked cell with `GameManager_TurnTimerValue == 0` (the turn limit is
/// off, or the clock ran out): the oracle **does** stop the order and drop the route
/// (`groundpath.cpp:417-418`), and so must the port — the re-route above is the
/// timed case, not a blanket "never drop a route" rule.
#[test]
fn a_blocked_route_cell_of_a_timed_out_close_drops_the_route() {
    let mut universe = support::game();
    universe.begin_local_round();
    support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(60, 60),
    );

    let id = support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(10, 10),
    );
    support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(12, 10),
    );
    give_route(&mut universe, id, 4, 4);

    assert!(
        !universe.end_local_turn_timed_out(TeamId::RED),
        "the match is not over"
    );
    support::drain_turn_close(&mut universe);

    let unit = universe.snapshot().unit(id).cloned().expect("unit");
    assert_eq!(
        unit.grid,
        Point::new(11, 10),
        "the unit stops on the cell before the blocked one"
    );
    assert_eq!(
        unit.speed, 3,
        "the clock is zero: the order stops instead of re-routing"
    );
    assert_eq!(
        unit.orders,
        UnitOrder::Await,
        "`BlockedOnPathRequest` order"
    );
    assert!(
        unit.path.is_none(),
        "`BlockedOnPathRequest` drops the route (`unitinfo.cpp:3628`)"
    );
}

/// The turn close walks the queued route to the end of the movement points and
/// **keeps the remainder** — the property the defect report is about ("the route is
/// dropped instead of being walked"). A six-cell route with two points: two cells
/// are entered, the other four steps stay in `GroundPath` for the next turn.
#[test]
fn the_turn_close_keeps_the_remainder_of_the_route() {
    let mut universe = support::game();
    universe.begin_local_round();
    support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(60, 60),
    );

    let id = support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(10, 10),
    );
    give_route(&mut universe, id, 6, 2);

    support::close_turn(&mut universe, TeamId::RED);

    let unit = universe.snapshot().unit(id).cloned().expect("unit");
    assert_eq!(unit.grid, Point::new(12, 10), "two points — two cells");
    assert_eq!(unit.speed, 0, "the movement points are spent");
    assert_eq!(unit.orders, UnitOrder::Move, "the move order is kept");
    assert_eq!(
        unit.state,
        UnitOrderState::ExecutingOrder,
        "out of points: `GroundPath::Execute` stops the order state"
    );
    assert_eq!(
        unit.path.as_ref().map(UnitPath::remaining_steps),
        Some(4),
        "the rest of the route is kept for the next turn"
    );
}

/// A movement order waiting in `NEW_ORDER` when the team closes its turn must not
/// stall the drain: `Access_AreTaskEventsPending` re-requests the path for a
/// `NEW_ORDER` unit (`access.cpp:2281-2300`), the walk happens at the turn end and
/// the next team starts.
///
/// Regression signature without the re-request: the unit kept `ORDER_MOVE` in
/// `NEW_ORDER` forever, the predicate counted it as pending, and the turn close of a
/// match with such a unit never settled (a live hang).
#[test]
fn a_new_order_route_at_the_turn_end_requests_its_path_and_walks() {
    let mut universe = support::game();
    universe.begin_local_round();
    support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(60, 60),
    );

    let id = support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(10, 10),
    );
    universe.set_order_data(
        id,
        max_core::game::OrderData {
            move_to: Point::new(14, 10),
            fire_on: Point::ZERO,
        },
    );
    // The state a lost path request leaves behind: `NEW_ORDER`, no path, no queue.
    universe.set_order(id, UnitOrder::Move, UnitOrderState::NewOrder);

    assert!(
        !universe.end_local_turn(TeamId::RED),
        "the match is not over"
    );
    assert!(
        universe.turn_close_pending(),
        "the NEW_ORDER route holds the turn boundary"
    );

    support::drain_turn_close(&mut universe);

    let unit = universe.snapshot().unit(id).cloned().expect("unit");
    assert!(
        unit.grid.x > 10,
        "the re-requested route must be walked at the turn end, got {:?}",
        unit.grid
    );
    assert_eq!(
        universe.snapshot().active_turn_team(),
        TeamId::GREEN,
        "the next team starts only after the route settled"
    );
}

/// The same stall with a **stale path** attached to a `NEW_ORDER` unit: the order
/// never walks in `NEW_ORDER`, so the drain must replace the path with a fresh
/// request (`Access_AreTaskEventsPending`, `access.cpp:2281-2300`).
#[test]
fn a_new_order_route_with_a_stale_path_at_the_turn_end_settles() {
    let mut universe = support::game();
    universe.begin_local_round();
    support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(60, 60),
    );

    let id = support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(10, 10),
    );
    give_route(&mut universe, id, 4, 4);
    // `give_route` leaves `IN_PROGRESS`; the reported state was `NEW_ORDER` with the
    // path still attached.
    universe.unit_mut(id).expect("unit").state = UnitOrderState::NewOrder;

    assert!(
        !universe.end_local_turn(TeamId::RED),
        "the match is not over"
    );
    support::drain_turn_close(&mut universe);

    let unit = universe.snapshot().unit(id).cloned().expect("unit");
    assert!(
        unit.grid.x > 10,
        "the stale path must be replaced by a fresh request, got {:?}",
        unit.grid
    );
    assert_eq!(
        universe.snapshot().active_turn_team(),
        TeamId::GREEN,
        "the next team starts only after the route settled"
    );
}
