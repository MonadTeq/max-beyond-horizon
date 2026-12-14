//! Construction over water: the engineer lays a water platform on water, the
//! constructor places a dock on open water, and a land building can be raised on a
//! finished platform block.
//!
//! Oracle:
//! * `Access_GetModifiedSurfaceType` (`access.cpp:950-984`) reports a `WTRPLTFM`
//!   cell as `SURFACE_TYPE_LAND`, so a land building is passable on it;
//! * `TaskManageBuildings::ClearPlannedBuildings` (`taskmanagebuildings.cpp:435-453`)
//!   un-blocks a platform cell for a non-water building (the team's own platform is a
//!   building surface) and keeps it blocked for a water-only one (`DOCK`/`SHIPYARD`);
//! * `TaskCreateBuilding::RequestWaterPlatform` (`taskcreatebuilding.cpp:982-1022`)
//!   is the AI's platform-first plan: the port locks its observable effect here —
//!   once the platform exists, the site search accepts it.
//!
//! The tests run the public `GameUniverse` API (build queue → order → production
//! turn), so a regression in the site search fails them without any UI.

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

fn lake(state: &mut GameUniverse, ulx: i16, uly: i16, lrx: i16, lry: i16) {
    for y in uly..=lry {
        for x in ulx..=lrx {
            set_surface(state, Point::new(x, y), Surface::WATER);
        }
    }
}

/// A 2×2 block of finished RED water platforms around `anchor`.
fn platform_block(state: &mut GameUniverse, anchor: Point) {
    for dy in 0..2 {
        for dx in 0..2 {
            let cell = Point::new(anchor.x + dx, anchor.y + dy);
            set_surface(state, cell, Surface::WATER);
            state
                .spawn_unit(
                    UnitType::WaterPlatform,
                    TeamId::RED,
                    cell,
                    max_core::access::unit_type_flags(UnitType::WaterPlatform),
                )
                .expect("water platform");
        }
    }
}

fn spawn_builder(
    state: &mut GameUniverse,
    unit_type: UnitType,
    cell: Point,
) -> max_core::unit::UnitId {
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

fn units_of(state: &GameUniverse, unit_type: UnitType) -> Vec<max_core::unit::UnitInfo> {
    let snapshot = state.snapshot();

    snapshot
        .unit_ids_in_order()
        .into_iter()
        .filter_map(|id| snapshot.unit(id))
        .filter(|unit| unit.unit_type == unit_type)
        .cloned()
        .collect()
}

/// `ProgressBuildState` until the construction finishes: the mobile builder places
/// the building after `ATTRIB_TURNS` production turns.
fn run_production(state: &mut GameUniverse, until: impl Fn(&GameUniverse) -> bool) {
    for _ in 0..40 {
        let _ = state.progress_build_state(TeamId::RED);

        if until(state) {
            return;
        }
    }

    panic!("the construction did not finish in 40 production turns");
}

/// Stand a mobile builder on its site cell — the position `PositionInTape`
/// leaves it in before `SpawnNewUnit`'s cell-only construction-utility lookup.
fn stand_on_site(state: &mut GameUniverse, builder: max_core::unit::UnitId, site: Point) {
    if let Some(mut unit) = state.snapshot().unit(builder).cloned() {
        unit.grid = site;
        unit.target_grid = site;
        state.write_unit(builder, unit);
    }
}

/// The constructor finds the platform block as a build site and completes a land
/// building on it: `ClearPlannedBuildings` makes the own platform a build surface
/// (`taskmanagebuildings.cpp:435-453`), so `find_build_site` must not treat it as an
/// occupied cell.
#[test]
fn a_constructor_completes_a_building_on_a_platform_block() {
    let mut state = land_world();
    let anchor = Point::new(29, 19);

    // Only the platform block is land-like: every other cell is open water, so the
    // site search has exactly one candidate footprint.
    lake(&mut state, 0, 0, MAP_WIDTH - 1, MAP_HEIGHT - 1);
    platform_block(&mut state, anchor);

    // The builder waits outside the 2×2 site, as the AI does before `BeginBuilding`.
    let builder = spawn_builder(&mut state, UnitType::Constructor, Point::new(33, 21));

    state
        .enqueue_build(TeamId::RED, builder, UnitType::TrainingHall)
        .expect("queue");
    let report = state
        .commit_build(TeamId::RED, builder)
        .expect("the platform block is a build site");
    assert_eq!(
        report.site, anchor,
        "the only land-like footprint is the 2x2 platform block"
    );
    stand_on_site(&mut state, builder, report.site);

    run_production(&mut state, |state| {
        units_of(state, UnitType::TrainingHall)
            .iter()
            .any(|unit| unit.grid == anchor)
    });

    let building = units_of(&state, UnitType::TrainingHall)
        .into_iter()
        .find(|unit| unit.grid == anchor)
        .expect("the building stands on the platform block");
    assert_eq!(building.team, TeamId::RED);

    assert_eq!(
        units_of(&state, UnitType::WaterPlatform).len(),
        4,
        "the platforms under the building are not consumed"
    );
}

/// `DOCK` is water-only (`land_type == SURFACE_TYPE_WATER`): the constructor places it
/// directly on open water, with no platform underneath.
#[test]
fn a_constructor_builds_a_dock_on_open_water() {
    let mut state = land_world();

    lake(&mut state, 26, 16, 34, 24);
    let builder = spawn_builder(&mut state, UnitType::Constructor, Point::new(33, 21));

    state
        .enqueue_build(TeamId::RED, builder, UnitType::Dock)
        .expect("queue");
    let report = state
        .commit_build(TeamId::RED, builder)
        .expect("a dock site on open water");
    assert_eq!(
        state
            .snapshot()
            .map()
            .surface_at(report.site.x, report.site.y),
        Surface::WATER,
        "the dock 2x2 sits on open water, got {:?}",
        report.site
    );
    assert!(
        units_of(&state, UnitType::WaterPlatform).is_empty(),
        "no platform is required for a dock"
    );
    stand_on_site(&mut state, builder, report.site);

    run_production(&mut state, |state| {
        !units_of(state, UnitType::Dock).is_empty()
    });

    let dock = units_of(&state, UnitType::Dock)
        .first()
        .expect("dock")
        .clone();
    assert_eq!(dock.team, TeamId::RED);
    assert_eq!(
        state.snapshot().map().surface_at(dock.grid.x, dock.grid.y),
        Surface::WATER,
        "the dock stands on open water"
    );
}

/// The engineer lays a `WTRPLTFM` on open water: the site search accepts the water
/// cell (`land_type == WATER|COAST`) and the finished platform is a map unit.
#[test]
fn an_engineer_lays_a_water_platform_on_open_water() {
    let mut state = land_world();

    lake(&mut state, 8, 8, 14, 14);
    let engineer = spawn_builder(&mut state, UnitType::Engineer, Point::new(10, 12));

    state
        .enqueue_build(TeamId::RED, engineer, UnitType::WaterPlatform)
        .expect("queue");
    let report = state
        .commit_build(TeamId::RED, engineer)
        .expect("a platform site on water");

    assert_eq!(
        state
            .snapshot()
            .map()
            .surface_at(report.site.x, report.site.y),
        Surface::WATER,
        "the platform is laid on a water cell, got {:?}",
        report.site
    );

    stand_on_site(&mut state, engineer, report.site);

    run_production(&mut state, |state| {
        units_of(state, UnitType::WaterPlatform)
            .iter()
            .any(|unit| unit.grid == report.site)
    });

    let platform = units_of(&state, UnitType::WaterPlatform)
        .into_iter()
        .find(|unit| unit.grid == report.site)
        .expect("the platform is built");
    assert_eq!(platform.team, TeamId::RED);
    assert_eq!(
        (platform.parent_unit, platform.orders),
        (None, UnitOrder::Await),
        "a finished connector-type unit is a map unit, not a construction site"
    );
}

/// The oracle refuses a land building on raw water (`access.cpp:247-249`): no
/// platform, no `LAND` surface, no site. The search must not weaken that refusal.
#[test]
fn a_land_building_has_no_site_on_raw_water() {
    let mut state = land_world();

    // Every cell of the search area is water.
    lake(&mut state, 0, 0, MAP_WIDTH - 1, MAP_HEIGHT - 1);
    let builder = spawn_builder(&mut state, UnitType::Constructor, Point::new(30, 20));

    state
        .enqueue_build(TeamId::RED, builder, UnitType::TrainingHall)
        .expect("queue");

    assert_eq!(
        state.commit_build(TeamId::RED, builder),
        Err(max_core::production::BuildError::NoSite),
        "raw water is not a land-building site"
    );
}

/// A water-only building keeps the platform as an obstacle (`is_water` in C++):
/// the site search never returns the platform block for a dock.
#[test]
fn a_dock_does_not_use_a_platform_footprint() {
    let mut state = land_world();
    let anchor = Point::new(30, 20);

    lake(&mut state, 26, 16, 34, 24);
    platform_block(&mut state, anchor);

    let site = state
        .snapshot()
        .find_build_site(TeamId::RED, UnitType::Dock, anchor)
        .expect("there is open water around");
    let on_platform = (0..2).any(|dy| {
        (0..2).any(|dx| {
            !state
                .snapshot()
                .units_at(Point::new(site.x + dx, site.y + dy))
                .is_empty()
        })
    });

    assert!(
        !on_platform,
        "a dock site {site:?} must not overlap a water platform"
    );
}
