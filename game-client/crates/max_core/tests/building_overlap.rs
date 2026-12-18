//! Building overlap — the placement gate must refuse a footprint that is not
//! wholly free.
//!
//! Oracle: `TaskManageBuildings::IsSafeSite` (`taskmanagebuildings.cpp:753-759`)
//! refuses a site unless every cell of the footprint is `<= AREA_FREE`, over a
//! construction map whose `ClearBuildingAreas` (`:308-317`) marks every stationary
//! building — including a completed building that still waits for its builder's
//! exit. `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3529-3534`) places the finished
//! building on the site decal with no footprint check of its own, so the original
//! relies on that whole-footprint gate.
//!
//! Regression (`save3.dta`): a GREEN EcoSphere (2×2) completed over a GREEN
//! GoldRefinery (2×2) that had already been committed and completed. The port's
//! placement gate (`ProductionManager::spawn_new_unit`) performed no footprint
//! check at all, so a stale, re-pinned or concurrently-overlapped plan was laid
//! over the existing building. `spawn_new_unit` now refuses the placement and
//! frees the builder.

use max_core::enums::{Surface, UnitOrder, UnitOrderState, UnitType};
use max_core::geo::{Point, MAP_HEIGHT, MAP_WIDTH};
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;
use max_core::UnitId;

fn state_with_gold(gold: u32) -> GameUniverse {
    let mut state = GameUniverse::default();
    state.teams_mut()[0].team_type = TeamKind::Player;
    state.team_units_table_mut()[0] = max_core::TeamUnits::with_clan(max_core::TeamClan::Random);
    state.team_units_table_mut()[0].set_gold(gold);

    for y in 0..MAP_HEIGHT {
        for x in 0..MAP_WIDTH {
            let _ = state.map_mut().surface.set(x, y, Surface::LAND);
        }
    }

    state
}

/// One production turn of the player team (`ManageEconomy` then
/// `ProgressBuildState`).
fn production_turn(state: &mut GameUniverse) {
    state.manage_economy(TeamId::RED);
    state.progress_build_state(TeamId::RED);
}

fn count_type(state: &GameUniverse, unit_type: UnitType) -> usize {
    state
        .snapshot()
        .unit_ids_in_order()
        .into_iter()
        .filter(|id| {
            state
                .snapshot()
                .unit(*id)
                .is_some_and(|unit| unit.unit_type == unit_type)
        })
        .count()
}

/// Builds a `GoldRefinery` whose site is overlapped by an existing 2×2 building
/// one column to the east (the `save3.dta` geometry), with the existing building
/// in the given order/state. Returns the state, the builder and the site.
fn overlapped_placement(
    blocker_order: UnitOrder,
    blocker_state: UnitOrderState,
) -> (GameUniverse, UnitId, Point) {
    let mut state = state_with_gold(100);
    let constructor = state
        .spawn_unit(UnitType::Constructor, TeamId::RED, Point::new(10, 10), 0)
        .expect("constructor");
    state.unit_mut(constructor).expect("constructor").storage = 100;

    let mut manager = state.production_manager(TeamId::RED);
    manager
        .enqueue(constructor, UnitType::GoldRefinery)
        .expect("queue");
    let report = manager.commit(constructor).expect("site");
    drop(manager);

    let site = report.site;

    // The already-committed neighbour: a 2×2 building whose footprint overlaps
    // the site by one column. It may be a settled building or one that just
    // completed and still waits for its builder's exit.
    let blocker = state
        .spawn_unit(
            UnitType::GoldRefinery,
            TeamId::RED,
            Point::new(site.x + 1, site.y),
            0,
        )
        .expect("blocking building");
    {
        let unit = state.unit_mut(blocker).expect("blocking building");
        unit.orders = blocker_order;
        unit.state = blocker_state;
    }

    // `PositionInTape`: the constructor stands on its tape when `SpawnNewUnit`
    // anchors the building.
    {
        let mut builder = state
            .snapshot()
            .unit(constructor)
            .expect("constructor")
            .clone();
        builder.grid = site;
        builder.target_grid = site;
        state.write_unit(constructor, builder);
    }

    for _ in 0..12 {
        production_turn(&mut state);
    }

    (state, constructor, site)
}

/// A placement over a settled building must not happen; the builder's stale
/// order is dropped and its own site decals are removed.
#[test]
fn a_building_is_not_placed_over_a_settled_building() {
    let (state, constructor, site) =
        overlapped_placement(UnitOrder::Await, UnitOrderState::ExecutingOrder);

    assert_eq!(
        count_type(&state, UnitType::GoldRefinery),
        1,
        "the refinery must not be placed over the existing one"
    );
    let builder = state.snapshot().unit(constructor).expect("constructor");
    assert!(builder.build_list.is_empty(), "the stale order is dropped");
    assert_eq!(
        builder.orders,
        UnitOrder::Await,
        "the builder is available again"
    );
    assert!(
        state
            .snapshot()
            .construction_utility(TeamId::RED, site)
            .is_none(),
        "the refused site's tape must be removed"
    );
}

/// The same placement over a building in `ORDER_IDLE`/`ORDER_STATE_BUILDING_READY`
/// must be refused: it is exactly the window in which the selection map used to
/// miss the building.
#[test]
fn a_building_is_not_placed_over_a_building_waiting_for_its_builder_exit() {
    let (state, constructor, site) =
        overlapped_placement(UnitOrder::Idle, UnitOrderState::BuildingReady);

    assert_eq!(
        count_type(&state, UnitType::GoldRefinery),
        1,
        "the waiting building still occupies its footprint at placement"
    );
    let builder = state.snapshot().unit(constructor).expect("constructor");
    assert!(builder.build_list.is_empty(), "the stale order is dropped");
    assert!(
        state
            .snapshot()
            .construction_utility(TeamId::RED, site)
            .is_none(),
        "the refused site's tape must be removed"
    );
}
