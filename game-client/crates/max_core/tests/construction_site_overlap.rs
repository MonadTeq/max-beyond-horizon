//! Construction-site overlap — a new site must not be laid over an existing site
//! or a building.
//!
//! Owner behavioural fix 2026-12-19 (`docs/analysis/site-placement-classification.md`
//! §4.2.1): `deploy_construction_site` is the only placement tail for the site
//! decals (`LRGTAPE`/`SMLTAPE`/`LRGCONES`/`SMLCONES`/`LRGSLAB`/`SMLSLAB`) and is
//! reached from `ORDER_BUILD`/`Init` with the movement goal `unit.target_grid`
//! (`build.rs:54`). It must check the whole footprint before spawning the decals,
//! so an offset site cannot be laid over an existing one or a building.

use max_core::enums::{Surface, UnitType};
use max_core::geo::{Point, MAP_HEIGHT, MAP_WIDTH};
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;
use max_core::{TeamClan, TeamUnits};

/// A land map with the RED economy in place (the deploy needs the team table).
fn land_world() -> GameUniverse {
    let mut state = GameUniverse::default();

    for y in 0..MAP_HEIGHT {
        for x in 0..MAP_WIDTH {
            *state
                .map_mut()
                .surface
                .tiles_mut()
                .get_mut(y as usize * MAP_WIDTH as usize + x as usize)
                .expect("cell inside the map") = Surface::LAND;
        }
    }

    state.team_mut(TeamId::RED).expect("RED slot").team_type = TeamKind::Player;
    *state.team_units_mut(TeamId::RED).expect("RED economy") =
        TeamUnits::with_clan(TeamClan::Random);

    state
}

fn spawn_constructor(state: &mut GameUniverse, cell: Point) -> max_core::UnitId {
    state
        .spawn_unit(UnitType::Constructor, TeamId::RED, cell, 0)
        .expect("constructor")
}

fn count_type(state: &GameUniverse, unit_type: UnitType) -> usize {
    let snapshot = state.snapshot();

    snapshot
        .unit_ids_in_order()
        .into_iter()
        .filter(|id| {
            snapshot
                .unit(*id)
                .is_some_and(|unit| unit.unit_type == unit_type)
        })
        .count()
}

/// A second site whose 2×2 footprint overlaps a laid site (shifted by one cell)
/// is refused; the refused deployment spawns no tape, cones or slab. A
/// non-overlapping site is still laid.
#[test]
fn a_new_site_does_not_overlap_an_existing_site() {
    let mut state = land_world();
    let first_builder = spawn_constructor(&mut state, Point::new(10, 10));
    let second_builder = spawn_constructor(&mut state, Point::new(30, 30));
    let site = Point::new(20, 20);

    assert!(
        state
            .deploy_construction_site(first_builder, UnitType::GoldRefinery, site)
            .is_some(),
        "the first site is laid"
    );

    let overlapping = Point::new(site.x + 1, site.y);
    assert!(
        state
            .deploy_construction_site(second_builder, UnitType::GoldRefinery, overlapping)
            .is_none(),
        "a site whose footprint overlaps the existing site must be refused"
    );
    assert_eq!(
        count_type(&state, UnitType::LargeTape),
        1,
        "the refused deployment spawns no second tape"
    );
    assert_eq!(
        count_type(&state, UnitType::LargeCones),
        1,
        "the refused deployment spawns no second cone set"
    );
    assert_eq!(
        count_type(&state, UnitType::LargeSlab),
        1,
        "the refused deployment spawns no second slab"
    );

    let free = Point::new(site.x + 6, site.y + 6);
    assert!(
        state
            .deploy_construction_site(second_builder, UnitType::GoldRefinery, free)
            .is_some(),
        "a non-overlapping site is still laid"
    );
}

/// A site whose footprint overlaps a standing building is refused as well.
#[test]
fn a_new_site_does_not_overlap_an_existing_building() {
    let mut state = land_world();
    let building = Point::new(20, 20);
    state
        .spawn_unit(UnitType::GoldRefinery, TeamId::RED, building, 0)
        .expect("building");
    let builder = spawn_constructor(&mut state, Point::new(10, 10));

    let overlapping = Point::new(building.x - 1, building.y);
    assert!(
        state
            .deploy_construction_site(builder, UnitType::TrainingHall, overlapping)
            .is_none(),
        "a site overlapping a building must be refused"
    );
    assert_eq!(
        count_type(&state, UnitType::LargeTape),
        0,
        "no site decal is spawned over the building"
    );
}

/// Mobile units are not obstacles for the deploy tail: C++ `StartBuilding` lays
/// the utilities at `move_to` and `Access_IsAccessible` does not block a
/// stationary type by a mobile unit; only the hidden types are displaced.
#[test]
fn a_mobile_unit_does_not_block_the_site() {
    let mut state = land_world();
    let builder = spawn_constructor(&mut state, Point::new(10, 10));
    let site = Point::new(20, 20);
    state
        .spawn_unit(UnitType::Tank, TeamId::RED, site, 0)
        .expect("tank");

    assert!(
        state
            .deploy_construction_site(builder, UnitType::TrainingHall, site)
            .is_some(),
        "a mobile unit on the footprint does not refuse the site"
    );
}
