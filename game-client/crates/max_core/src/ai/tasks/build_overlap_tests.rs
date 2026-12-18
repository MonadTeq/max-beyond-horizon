//! Load-time re-validation of a saved construction site.
//!
//! Oracle: `TaskManageBuildings::IsSafeSite` (`taskmanagebuildings.cpp:753-759`)
//! refuses a site unless every footprint cell is `<= AREA_FREE`, and
//! `ClearBuildingAreas` (`:308-317`) marks every stationary building. The port's
//! load-time re-pin (`resume_builder_construction`) must not resume a builder on a
//! site that now overlaps an existing building — the `save3.dta`
//! EcoSphere-over-GoldRefinery class.
//!
//! Split from `build_tests.rs` under HR-2.2/Ar8 (the base file stays below the
//! 800-line test lock).

use super::tests::{computer_state, manager_task, with_manager};
use super::*;
use crate::enums::UnitOrderState;

/// A saved construction site that now overlaps an existing building must not be
/// resumed: the oracle's `IsSafeSite` requires every footprint cell to be free
/// (`taskmanagebuildings.cpp:753-759`), and the load-time re-pin must not build on
/// the overlapped site.
#[test]
fn a_resumed_site_over_an_existing_building_is_aborted() {
    let mut state = computer_state();
    let site = Point::new(12, 12);
    let builder = state
        .spawn_unit(UnitType::Constructor, TeamId::RED, site, 0)
        .expect("constructor");
    let mut info = state.unit(builder).expect("constructor").clone();
    info.orders = UnitOrder::Build;
    info.state = UnitOrderState::BuildInProgress;
    info.build_list = vec![UnitType::GoldRefinery];
    info.build_time = 3;
    state.write_unit(builder, info);

    // An existing 2x2 building overlapping the 2x2 site by one column.
    let blocker = state
        .spawn_unit(
            UnitType::EcoSphere,
            TeamId::RED,
            Point::new(site.x + 1, site.y),
            0,
        )
        .expect("ecosphere");
    let mut blocker_info = state.unit(blocker).expect("ecosphere").clone();
    blocker_info.orders = UnitOrder::Idle;
    blocker_info.state = UnitOrderState::BuildingReady;
    state.write_unit(blocker, blocker_info);

    let manager = manager_task(&mut state, site);
    with_manager(&mut state, manager, |kind, ctx, header| {
        manage_buildings_add_unit(kind, ctx, header, builder);
    });

    assert!(
        !state
            .ai
            .task_manager
            .tasks()
            .iter()
            .any(|task| matches!(task.kind, TaskKind::CreateBuilding { .. })),
        "an overlapped saved site must not get a construction task"
    );

    let builder_info = state.unit(builder).expect("constructor").clone();
    assert!(
        builder_info.build_list.is_empty(),
        "the overlapped construction is aborted: the builder's queue is cleared"
    );
    assert_eq!(
        (builder_info.orders, builder_info.state),
        (UnitOrder::Await, UnitOrderState::ExecutingOrder),
        "the aborted builder is free again"
    );
}
