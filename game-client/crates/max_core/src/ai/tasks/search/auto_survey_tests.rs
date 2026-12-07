//! `TaskAutoSurvey` reachability and turn-close regression tests.
//!
//! The task used to select a cell that `Access_IsAccessible` accepted but the
//! following `ORDER_MOVE` path request could not reach: the request failed,
//! `UnitsManager_PerformAutoSurvey` re-created the task on the next tick, and the
//! surveyor stayed in `ORDER_MOVE`/`ORDER_STATE_INIT` forever. The turn-close
//! predicate (`GameState::task_events_pending`) counts that state as pending
//! (`access.cpp:2281-2300`), so the close never settled
//! (`QA-UAT-SAVE5-CLOSE-HANG`).

use super::*;
use crate::enums::unit_flags::{MOBILE_LAND_UNIT, SELECTABLE};
use crate::enums::{PlayMode, TeamClan, UnitOrder, UnitOrderState, UnitType};
use crate::game::GameState;
use crate::map::{team_visibility_bit, ResourceKind, ResourceMapEntry};
use crate::team::{TeamId, TeamKind, TeamUnits};

/// A Turn Based match with two played teams and a LAND surface
/// (`GameState::new` fills the map with land, as the pathfinding tests rely on).
fn player_state() -> GameState {
    let mut state = GameState::new();
    state.teams[0].team_type = TeamKind::Player;
    state.teams[1].team_type = TeamKind::Player;
    state.team_units[0] = TeamUnits::with_clan(TeamClan::Random);
    state.team_units[1] = TeamUnits::with_clan(TeamClan::Random);
    state.play_mode = PlayMode::TurnBased;
    state.active_turn_team = TeamId::RED;
    state
}

fn spawn_red(state: &mut GameState, unit_type: UnitType, grid: Point) -> UnitId {
    state
        .spawn_unit(unit_type, TeamId::RED, grid, MOBILE_LAND_UNIT | SELECTABLE)
        .expect("unit")
}

/// The cells around the deposit `(8, 5)`; the surveyor stays at `(5, 5)`, far
/// enough for the path search to take the non-adjacent branch.
const ENCLOSURE: [(i16, i16); 8] = [
    (7, 4),
    (8, 4),
    (9, 4),
    (7, 5),
    (9, 5),
    (7, 6),
    (8, 6),
    (9, 6),
];

/// A free cell is not a candidate when every `AccessModifier_SameClassBlocks`
/// route to it is blocked: the move path request would fail and the task would
/// re-issue the same order forever. `EnemySameClassBlocks` (the old check) let
/// the friendly blockers through.
#[test]
fn auto_survey_rejects_a_destination_the_move_path_cannot_reach() {
    let mut state = player_state();
    let surveyor = spawn_red(&mut state, UnitType::Surveyor, Point::new(5, 5));

    for (x, y) in ENCLOSURE {
        spawn_red(&mut state, UnitType::Tank, Point::new(x, y));
    }

    let unit = state.unit(surveyor).expect("surveyor").clone();
    let reachable = crate::pathfinding::ReachableMap::new(
        &state,
        &unit,
        crate::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
    );
    let mut manager = crate::ai::TaskManager::new();
    let ctx = TaskCtx::new(&mut manager, &mut state);

    assert!(
        !auto_survey_can_reach(&ctx, &unit, None, &reachable, Point::new(8, 5)),
        "the enclosed cell is enterable, but no same-class route reaches it"
    );
    assert!(
        auto_survey_can_reach(&ctx, &unit, None, &reachable, Point::new(5, 8)),
        "a route around the enclosure still exists"
    );
    assert!(
        !auto_survey_can_reach(&ctx, &unit, None, &reachable, unit.grid),
        "the unit's own cell is not a move target"
    );
}

/// The class regression: a surveyor whose only known deposit is unreachable
/// does not issue `ORDER_MOVE`/`ORDER_STATE_INIT`, so
/// [`GameState::task_events_pending`] settles and the turn close can finish.
///
/// Before the fix the task picked the enclosed deposit cell, the path request
/// failed, and the next tick re-issued the same pending move — tens of
/// thousands of closing passes in `qa-uat/save5.dta`.
#[test]
fn an_unreachable_deposit_does_not_hold_the_turn_close() {
    let mut state = player_state();
    let surveyor = spawn_red(&mut state, UnitType::Surveyor, Point::new(5, 5));

    for (x, y) in ENCLOSURE {
        spawn_red(&mut state, UnitType::Tank, Point::new(x, y));
    }

    // A surveyed raw deposit in the enclosed cell — the "known deposit" pass
    // would otherwise drive the surveyor onto it.
    state.map.resources.set(
        8,
        5,
        ResourceMapEntry::new(
            8,
            Some(ResourceKind::Raw),
            team_visibility_bit(TeamId::RED.0),
        ),
    );

    let task = state.ai_append_task(
        TeamId::RED,
        None,
        TASK_PRIORITY_AUTO_SURVEY,
        TaskKind::AutoSurvey {
            central_site: Point::new(5, 5),
            unit: Some(surveyor),
            radius: 0,
            direction: 0,
            position: Point::new(5, 5),
            destination: Point::new(5, 5),
            direction2: 0,
            continue_search: false,
            location_found: false,
            current_radius: 0,
        },
    );

    assert_eq!(
        state.ai.task_manager.unit_task(surveyor),
        Some(task),
        "the task is attached to the surveyor"
    );
    assert_eq!(
        state.unit(surveyor).expect("surveyor").orders,
        UnitOrder::Await,
        "the surveyor accepts the task"
    );

    let executed = state.with_task_manager(|manager, world| {
        let header = manager.task(task).expect("auto survey task").header();
        let mut kind = manager.task(task).expect("auto survey task").kind.clone();

        let result = {
            let mut ctx = TaskCtx::new(manager, world);
            auto_survey_execute(&mut kind, &mut ctx, header, surveyor)
        };

        manager.task_mut(task).expect("auto survey task").kind = kind;
        result
    });

    assert!(executed, "the task ran");

    let unit = state.unit(surveyor).expect("surveyor");
    assert_eq!(
        unit.orders,
        UnitOrder::Await,
        "the task must not issue an unreachable ORDER_MOVE"
    );
    assert_eq!(unit.state, UnitOrderState::ExecutingOrder);
    assert!(unit.path.is_none());
    assert!(
        !state.task_events_pending(TeamId::RED),
        "the task no longer holds the turn close"
    );
}
