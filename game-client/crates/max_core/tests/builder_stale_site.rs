//! A builder carries one live site. A stale tape parented to the builder must
//! not block the next fresh construction (the save5 Engineer: its old tape at
//! `(65,12)` blocked the site at `(65,15)` and was reused as the build anchor).

use max_core::enums::{Surface, UnitType};
use max_core::geo::{Point, MAP_HEIGHT, MAP_WIDTH};
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;
use max_core::{TeamClan, TeamUnits};

fn state_with_gold(gold: u32) -> GameUniverse {
    let mut state = GameUniverse::default();
    state.teams_mut()[0].team_type = TeamKind::Player;
    state.team_units_table_mut()[0] = TeamUnits::with_clan(TeamClan::Random);
    state.team_units_table_mut()[0].set_gold(gold);

    for y in 0..MAP_HEIGHT {
        for x in 0..MAP_WIDTH {
            let _ = state.map_mut().surface.set(x, y, Surface::LAND);
        }
    }

    state
}

#[test]
fn a_fresh_build_replaces_a_stale_parented_site() {
    let mut state = state_with_gold(100);
    let engineer = state
        .spawn_unit(UnitType::Engineer, TeamId::RED, Point::new(10, 10), 0)
        .expect("engineer");
    state.unit_mut(engineer).expect("engineer").storage = 40;

    // The abandoned site of an earlier order: a live tape still parented to this
    // builder, far from its current cell.
    let stale_grid = Point::new(30, 30);
    let stale = state
        .spawn_unit(UnitType::SmallTape, TeamId::RED, stale_grid, 0)
        .expect("stale tape");
    state.unit_mut(stale).expect("tape").parent_unit = Some(engineer);

    let mut manager = state.production_manager(TeamId::RED);
    manager
        .enqueue(engineer, UnitType::AntiAir)
        .expect("engineer builds anti-air");
    let report = manager.commit(engineer).expect("fresh site");
    drop(manager);

    let snapshot = state.snapshot();
    assert!(
        snapshot
            .construction_utility(TeamId::RED, report.site)
            .is_some(),
        "the fresh site must be deployed at the builder's chosen cell {:?}",
        report.site
    );
    assert!(
        !snapshot.units_at(stale_grid).iter().any(|id| {
            snapshot.unit(*id).is_some_and(|unit| {
                matches!(unit.unit_type, UnitType::SmallTape | UnitType::LargeTape)
            })
        }),
        "the stale parented tape at {stale_grid:?} must be removed"
    );
    assert_eq!(
        snapshot.unit(engineer).expect("engineer").target_grid,
        report.site,
        "the fresh order keeps its own site, not the stale tape's cell"
    );
}
