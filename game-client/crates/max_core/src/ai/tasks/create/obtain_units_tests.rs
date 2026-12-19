//! `TaskObtainUnits` regression tests: a committed builder is not stolen and the
//! builder search is one-shot (`taskobtainunits.cpp:234-288`).

use super::*;

use crate::enums::{Surface, TeamClan, UnitOrder, UnitOrderState};
use crate::game::GameState;
use crate::map::Map;
use crate::team::{TeamId, TeamKind};

fn land_map() -> Map {
    let mut map = Map::new();

    for y in 0..crate::geo::MAP_HEIGHT {
        for x in 0..crate::geo::MAP_WIDTH {
            map.surface.set(x, y, Surface::LAND);
        }
    }

    map
}

fn computer_state() -> GameState {
    let mut state = GameState::with_setup(
        land_map(),
        [
            TeamKind::Computer,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    for team in 0..2 {
        state.teams[team].team_type = TeamKind::Computer;
        state.teams[team].team_clan = TeamClan::Musashi;
    }

    crate::ai::ai_init(&mut state);

    state
}

fn spawn_engineer(state: &mut GameState, site: Point) -> UnitId {
    let engineer = state
        .spawn_unit(UnitType::Engineer, TeamId::RED, site, 0)
        .expect("engineer");
    let mut info = state.unit(engineer).expect("engineer").clone();
    info.orders = UnitOrder::Await;
    info.state = UnitOrderState::ExecutingOrder;
    state.write_unit(engineer, info);
    engineer
}

fn committed_plan(state: &mut GameState, engineer: UnitId, priority: u16) -> u32 {
    let plan = state.ai_append_task(
        TeamId::RED,
        None,
        priority,
        TaskKind::create_building(UnitType::GunTurret, Point::new(20, 20), None),
    );

    state.with_task_manager(|tm, world| {
        tm.task_add_unit(world, plan, engineer);
    });

    plan
}

fn run_end_turn(state: &mut GameState, request: u32) {
    state.with_task_manager(|tm, world| {
        let task = tm.task(request).expect("request").clone();
        let header = task.header();
        let mut kind = task.kind.clone();

        {
            let mut ctx = TaskCtx::new(tm, world);
            obtain_units_end_turn(&mut kind, &mut ctx, header);
        }

        if let Some(task) = tm.task_mut(request) {
            task.kind = kind;
        }
    });
}

fn request_types(state: &TaskKind) -> Vec<UnitType> {
    match state {
        TaskKind::ObtainUnits { units, .. } => units.clone(),
        _ => panic!("not an ObtainUnits task"),
    }
}

/// A `CreateBuilding` plan with its `builder` slot set is not transferable: a
/// higher-priority `TaskObtainUnits` must not take the builder
/// (`taskcreatebuilding.cpp:588-602`).
#[test]
fn a_committed_builder_is_not_reassigned_to_a_higher_priority_request() {
    let mut state = computer_state();
    let engineer = spawn_engineer(&mut state, Point::new(10, 10));
    let holder = committed_plan(
        &mut state,
        engineer,
        crate::ai::task::TASK_PRIORITY_BUILDING_LOW,
    );

    // The request outranks the holder, so `ComparePriority` alone would allow
    // the steal — the guard is the committed builder slot.
    assert!(
        state
            .ai
            .task_manager
            .task(holder)
            .expect("holder")
            .compare_priority(&state, 0x0400)
            > 0
    );
    assert_eq!(state.ai.task_manager.unit_task(engineer), Some(holder));
    assert!(
        !is_valid_candidate(
            &state.ai.task_manager,
            &state,
            TeamId::RED,
            engineer,
            false,
            0x0400,
        ),
        "a builder committed to a CreateBuilding plan is not a valid candidate"
    );

    // The same unit is a valid candidate again when its plan releases it.
    state.ai_task_remove_self(holder);
    assert!(
        is_valid_candidate(
            &state.ai.task_manager,
            &state,
            TeamId::RED,
            engineer,
            false,
            0x0400,
        ),
        "an uncommitted engineer is still a valid candidate"
    );
}

/// The builder search runs only while `init` is set: after the failed initial
/// search the request waits for a factory-built engineer and does not re-run
/// `FindUnit` on later end turns.
#[test]
fn the_builder_search_is_one_shot() {
    let mut state = computer_state();
    let engineer = spawn_engineer(&mut state, Point::new(10, 10));
    let holder = committed_plan(
        &mut state,
        engineer,
        crate::ai::task::TASK_PRIORITY_BUILDING_LOW,
    );

    let requester = state.ai_append_task(
        TeamId::RED,
        None,
        0x0400,
        TaskKind::create_building(UnitType::GunTurret, Point::new(24, 24), None),
    );
    let mut request_kind = TaskKind::obtain_units(Point::new(24, 24));
    obtain_units_add_type(&mut request_kind, UnitType::Engineer);
    let request = state.ai_append_task(TeamId::RED, Some(requester), 0x0400, request_kind);

    run_end_turn(&mut state, request);

    assert_eq!(
        state.ai.task_manager.unit_task(engineer),
        Some(holder),
        "the initial search must not steal the committed builder"
    );
    assert!(
        request_types(&state.ai.task_manager.task(request).expect("request").kind)
            .contains(&UnitType::Engineer),
        "the unsatisfied requirement must stay on the request"
    );
    assert!(
        matches!(
            &state.ai.task_manager.task(request).expect("request").kind,
            TaskKind::ObtainUnits { init: false, .. }
        ),
        "the one-shot search must clear init"
    );

    // Release the builder and close another end turn. The search must not run
    // again: the request stays open for the factory-built engineer instead.
    state.ai_task_remove_self(holder);
    run_end_turn(&mut state, request);

    assert_eq!(
        state.ai.task_manager.unit_task(engineer),
        None,
        "a later end turn must not re-search and grab the freed builder"
    );
    assert!(
        request_types(&state.ai.task_manager.task(request).expect("request").kind)
            .contains(&UnitType::Engineer),
        "the requirement remains for TaskCreateUnit / AddUnit"
    );
    assert!(
        matches!(
            &state
                .ai
                .task_manager
                .task(requester)
                .expect("requester")
                .kind,
            TaskKind::CreateBuilding { builder: None, .. }
        ),
        "the requesting plan still has no builder"
    );
}
