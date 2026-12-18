//! Terrain placement — a ground building must not stand on water or coast.
//!
//! Oracle: `TaskCreateBuilding::DetermineMapSurfaceRequirements`
//! (`taskcreatebuilding.cpp:1554-1615`) plus `Access_IsAccessible`
//! (`access.cpp:107-249`) reject a land building on `WATER`/`COAST` unless a
//! finished platform or bridge has turned the cell into land
//! (`Access_GetModifiedSurfaceType`, `access.cpp:950-984`). The site search already
//! enforces that; these tests pin the surface gate at the engine placement tail
//! (`deploy_construction_site` and the `spawn_new_unit` placement gate) so a path
//! that skips the search cannot lay a land building's tape or place it on raw
//! water.

use max_core::enums::{Surface, UnitOrder, UnitType};
use max_core::geo::{Point, MAP_HEIGHT, MAP_WIDTH};
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;
use max_core::{TeamClan, TeamUnits};

/// A land map with the RED economy in place (the build cost needs the team table).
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

fn set_surface(state: &mut GameUniverse, cell: Point, surface: Surface) {
    *state
        .map_mut()
        .surface
        .tiles_mut()
        .get_mut(cell.y as usize * MAP_WIDTH as usize + cell.x as usize)
        .expect("cell inside the map") = surface;
}

fn lake(state: &mut GameUniverse, anchor: Point) {
    for dy in 0..2 {
        for dx in 0..2 {
            set_surface(
                state,
                Point::new(anchor.x + dx, anchor.y + dy),
                Surface::WATER,
            );
        }
    }
}

fn spawn_builder(state: &mut GameUniverse, unit_type: UnitType, cell: Point) -> max_core::UnitId {
    let id = state
        .spawn_unit(
            unit_type,
            TeamId::RED,
            cell,
            max_core::access::unit_type_flags(unit_type),
        )
        .expect("builder");

    state.unit_mut(id).expect("builder").storage = 2000;

    id
}

fn units_of(state: &GameUniverse, unit_type: UnitType) -> usize {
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

/// Stand a mobile builder on its site cell — the position `PositionInTape`
/// leaves it in before `SpawnNewUnit`'s cell-only construction-utility lookup.
fn stand_on_site(state: &mut GameUniverse, builder: max_core::UnitId, site: Point) {
    if let Some(mut unit) = state.snapshot().unit(builder).cloned() {
        unit.grid = site;
        unit.target_grid = site;
        state.write_unit(builder, unit);
    }
}

/// The surface predicate follows the type's `land_type`:
/// `Access_GetModifiedSurfaceType` makes a platform cell land for a ground
/// building, while a water-only `Dock` keeps needing open water.
#[test]
fn the_site_surface_follows_the_land_type() {
    let state = land_world();
    let water = Point::new(20, 20);
    let land = Point::new(24, 24);

    assert!(
        state
            .snapshot()
            .site_surface_allowed(UnitType::LightVehiclePlant, land),
        "a ground building is allowed on land"
    );
    let mut water_state = land_world();
    lake(&mut water_state, water);
    assert!(
        !water_state
            .snapshot()
            .site_surface_allowed(UnitType::LightVehiclePlant, water),
        "a ground building is refused on a water footprint"
    );
    assert!(
        water_state
            .snapshot()
            .site_surface_allowed(UnitType::Dock, water),
        "a water-only building is allowed on a water footprint"
    );

    // A finished platform turns the water footprint into land for a ground building
    // (`Access_GetModifiedSurfaceType`), but a water-only Dock keeps its land-type
    // requirement and is refused there.
    for dy in 0..2 {
        for dx in 0..2 {
            let cell = Point::new(water.x + dx, water.y + dy);
            water_state
                .spawn_unit(
                    UnitType::WaterPlatform,
                    TeamId::RED,
                    cell,
                    max_core::access::unit_type_flags(UnitType::WaterPlatform),
                )
                .expect("water platform");
        }
    }

    assert!(
        water_state
            .snapshot()
            .site_surface_allowed(UnitType::LightVehiclePlant, water),
        "a platform footprint is land for a ground building"
    );
    assert!(
        !water_state
            .snapshot()
            .site_surface_allowed(UnitType::Dock, water),
        "a water-only building is still refused on a platform footprint"
    );

    let mut coast_state = land_world();
    for dy in 0..2 {
        for dx in 0..2 {
            set_surface(
                &mut coast_state,
                Point::new(water.x + dx, water.y + dy),
                Surface::COAST,
            );
        }
    }
    assert!(
        !coast_state
            .snapshot()
            .site_surface_allowed(UnitType::LightVehiclePlant, water),
        "a ground building is refused on a coast footprint"
    );
}

/// The placement tail lays no tape for a land building whose footprint is raw
/// water: `deploy_construction_site` refuses before `DeployConstructionSiteUtilities`.
#[test]
fn a_land_building_lays_no_site_on_raw_water() {
    let mut state = land_world();
    let builder = spawn_builder(&mut state, UnitType::Constructor, Point::new(30, 30));
    let water = Point::new(20, 20);
    lake(&mut state, water);

    assert!(
        state
            .deploy_construction_site(builder, UnitType::LightVehiclePlant, water)
            .is_none(),
        "the site of a ground building on raw water is refused"
    );
    assert!(
        state
            .snapshot()
            .construction_utility(TeamId::RED, water)
            .is_none(),
        "no tape, cones or slab may be laid on raw water"
    );

    let land = Point::new(24, 24);
    assert!(
        state
            .deploy_construction_site(builder, UnitType::LightVehiclePlant, land)
            .is_some(),
        "the same site on land is accepted"
    );
    assert!(
        state
            .snapshot()
            .construction_utility(TeamId::RED, land)
            .is_some(),
        "the accepted site lays its tape"
    );
}

/// The completion gate refuses a ground building whose footprint became water after
/// the site was committed (a placement path that skipped the site search): the
/// builder is freed and no building is placed.
#[test]
fn a_land_building_is_not_placed_on_water() {
    let mut state = land_world();
    let builder = spawn_builder(&mut state, UnitType::Constructor, Point::new(10, 10));

    state
        .enqueue_build(TeamId::RED, builder, UnitType::LightVehiclePlant)
        .expect("queue");
    let report = state.commit_build(TeamId::RED, builder).expect("site");
    let site = report.site;
    stand_on_site(&mut state, builder, site);

    lake(&mut state, site);

    for _ in 0..12 {
        let _ = state.progress_build_state(TeamId::RED);
    }

    assert_eq!(
        units_of(&state, UnitType::LightVehiclePlant),
        0,
        "the ground building must not be placed on the water footprint"
    );
    let builder_info = state.snapshot().unit(builder).cloned().expect("builder");
    assert!(
        builder_info.build_list.is_empty(),
        "the stale order is dropped"
    );
    assert_eq!(
        builder_info.orders,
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
