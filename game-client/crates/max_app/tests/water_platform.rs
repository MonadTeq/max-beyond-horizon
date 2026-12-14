//! Building over water through the player's input path: the constructor's site
//! selection on a platform block and on open water, and the engineer's 1×1 builds.
//!
//! Oracle:
//! * `GameManager_GetBuilderUnitCursor` (`game_manager.cpp:5829-5935`) moves the
//!   temporary tape only onto a placeable anchor; a platform cell is `LAND` for
//!   placement (`Access_GetModifiedSurfaceType`, `access.cpp:950-984`);
//! * `GameManager_PathBuild` (`game_manager.cpp:4566-4598`) places the site on the
//!   confirmed anchor;
//! * `MobileBuildMenu::Build` (`buildmenu.cpp:872-968`) runs
//!   `UnitsManager_IssueBuildOrder` first: a 1×1 order stands on the builder's own
//!   cell and is refused with the `Invalid square` status when that cell is not
//!   passable for the type (a land building over raw water, a platform over land).
//!
//! No game data is needed: a map, one human team and a spawned builder are enough.

use max_app::local::SessionChannel;
use max_app::{App, AppConfig};
use max_core::enums::{Surface, UnitOrder, UnitType};
use max_core::geo::{Point, MAP_HEIGHT, MAP_WIDTH};
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;
use max_core::{TeamClan, TeamUnits};

/// A land map with the RED team as the human player.
fn land_world() -> GameUniverse {
    let mut universe = GameUniverse::default();

    for y in 0..MAP_HEIGHT {
        for x in 0..MAP_WIDTH {
            *universe
                .map_mut()
                .surface
                .tiles_mut()
                .get_mut(y as usize * MAP_WIDTH as usize + x as usize)
                .expect("cell inside the map") = Surface::LAND;
        }
    }

    universe.team_mut(TeamId::RED).expect("RED slot").team_type = TeamKind::Player;
    *universe.team_units_mut(TeamId::RED).expect("RED economy") =
        TeamUnits::with_clan(TeamClan::Random);

    universe
}

fn set_surface(universe: &mut GameUniverse, cell: Point, surface: Surface) {
    *universe
        .map_mut()
        .surface
        .tiles_mut()
        .get_mut(cell.y as usize * MAP_WIDTH as usize + cell.x as usize)
        .expect("cell inside the map") = surface;
}

fn app_with(
    builder_type: UnitType,
    builder_at: Point,
    water: &[Point],
    platforms: &[Point],
) -> (App, max_core::unit::UnitId) {
    let mut app = App::new(AppConfig::default().with_screen(512, 384));
    let mut universe = land_world();

    for cell in water {
        set_surface(&mut universe, *cell, Surface::WATER);
    }

    for cell in platforms {
        set_surface(&mut universe, *cell, Surface::WATER);
        universe
            .spawn_unit(
                UnitType::WaterPlatform,
                TeamId::RED,
                *cell,
                max_core::access::unit_type_flags(UnitType::WaterPlatform),
            )
            .expect("water platform");
    }

    let builder = universe
        .spawn_unit(
            builder_type,
            TeamId::RED,
            builder_at,
            max_core::access::unit_type_flags(builder_type),
        )
        .expect("builder");
    // A real landing gives a mobile builder raw material; the 1x on-hand gate
    // (`buildmenu.cpp:903-906`) refuses a short builder before the site opens.
    universe.unit_mut(builder).expect("builder").storage = 2000;

    universe.set_play_mode(max_core::enums::PlayMode::TurnBased);
    universe.set_game_state(max_core::enums::GameStateType::InGame);
    universe.set_active_turn_team(TeamId::RED);

    app.adopt_universe(universe);
    app.universe_mut().set_player_team(TeamId::RED);

    (app, builder)
}

fn select_type(app: &mut App, builder: max_core::unit::UnitId, unit_type: UnitType) {
    app.hud_mut().select(Some(builder));
    assert!(app.open_build_menu(), "BuildMenu opens for the builder");

    let index = app
        .build_menu()
        .expect("menu")
        .unit_types
        .iter()
        .position(|candidate| *candidate == unit_type)
        .unwrap_or_else(|| panic!("{unit_type:?} is not in the builder's list"));
    app.build_menu_mut().expect("menu").select(index);
}

/// Screen point of a cell's centre (no chrome without assets).
fn cell_screen(app: &App, cell: Point) -> (i32, i32) {
    let (x, y) = max_app::hud::tile_center(&app.map_viewport(), cell);

    if app.chrome_active() {
        (
            x + max_render::layout::MAIN_MAP.ulx,
            y + max_render::layout::MAIN_MAP.uly,
        )
    } else {
        (x, y)
    }
}

fn move_cursor(app: &mut App, cell: Point) {
    app.viewport_mut().center_on_grid(cell.x, cell.y);
    let (x, y) = cell_screen(app, cell);
    let _ = max_app::handle_session_input(app, max_app::InputEvent::MouseMove(x, y));
}

fn click_cell(app: &mut App, cell: Point) {
    app.viewport_mut().center_on_grid(cell.x, cell.y);
    let (x, y) = cell_screen(app, cell);
    let _ = max_app::handle_session_input(app, max_app::InputEvent::MouseMove(x, y));
    let _ = max_app::handle_session_input(app, max_app::InputEvent::MouseClick(x, y));
    let _ = max_app::handle_session_input(app, max_app::InputEvent::MouseRelease(x, y));
}

/// The construction tape of the player's team (`LRGTAPE`/`SMLTAPE`).
fn site_tape(app: &App) -> Option<max_core::unit::UnitInfo> {
    let team = app.player_team();

    app.state_ref()
        .unit_ids_in_order()
        .into_iter()
        .filter_map(|id| app.state_ref().unit(id))
        .find(|unit| {
            unit.team == team && matches!(unit.unit_type, UnitType::LargeTape | UnitType::SmallTape)
        })
        .cloned()
}

/// A completed platform block under `anchor` makes the site selection valid: the
/// 2×2 footprint is land for the building, so the ghost moves onto it and the click
/// places the tape there.
#[test]
fn the_constructor_places_a_site_on_a_platform_block() {
    let anchor = Point::new(29, 19);
    let mut platforms = Vec::new();
    for dy in 0..2 {
        for dx in 0..2 {
            platforms.push(Point::new(anchor.x + dx, anchor.y + dy));
        }
    }

    // The constructor stands on the south-east platform cell of the block.
    let (mut app, builder) = app_with(UnitType::Constructor, Point::new(30, 20), &[], &platforms);

    select_type(&mut app, builder, UnitType::TrainingHall);
    let line = app
        .commit_build_menu(SessionChannel::Local)
        .expect("Done is reported");
    assert!(
        app.build_site().is_some(),
        "the site selection opens on the platform block ({line})"
    );

    move_cursor(&mut app, anchor);
    let site = app.build_site().expect("selection");
    assert_eq!(site.anchor, anchor, "the ghost follows the cursor");
    assert!(
        site.valid(app.state_ref()),
        "the platform 2x2 is a valid site"
    );

    click_cell(&mut app, anchor);

    assert!(app.build_site().is_none(), "LMB confirms the cell");
    assert_eq!(
        app.state_ref().unit(builder).expect("builder").orders,
        UnitOrder::Build,
        "ORDER_BUILD with the platform site"
    );

    app.tick();
    let tape = site_tape(&app).expect("the site tape is placed on the platform block");
    assert_eq!(tape.grid, anchor);
    assert_eq!(tape.parent_unit, Some(builder));
}

/// A dock is water-only, so a constructor standing on open water places it directly,
/// with no platform underneath.
#[test]
fn the_constructor_places_a_dock_on_open_water() {
    let anchor = Point::new(30, 20);
    let mut water = Vec::new();
    for dy in 0..2 {
        for dx in 0..2 {
            water.push(Point::new(anchor.x + dx, anchor.y + dy));
        }
    }

    let (mut app, builder) = app_with(UnitType::Constructor, anchor, &water, &[]);

    select_type(&mut app, builder, UnitType::Dock);
    let line = app
        .commit_build_menu(SessionChannel::Local)
        .expect("Done is reported");
    assert!(
        app.build_site().is_some(),
        "the dock site selection opens ({line})"
    );

    move_cursor(&mut app, anchor);
    let site = app.build_site().expect("selection");
    assert_eq!(
        site.anchor, anchor,
        "the 2x2 starts on the builder's water cell"
    );
    assert!(
        site.valid(app.state_ref()),
        "open water is a valid dock site"
    );

    click_cell(&mut app, anchor);

    assert!(app.build_site().is_none(), "LMB confirms the cell");
    app.tick();
    let tape = site_tape(&app).expect("the dock site is placed on open water");
    assert_eq!(tape.grid, anchor);
}

/// The engineer's `WTRPLTFM` is a 1×1 non-building: `Done` issues the order straight
/// away (`buildmenu.cpp:933-957`), the site stands on the engineer's own water cell,
/// and the production turn produces the platform there.
#[test]
fn the_engineer_lays_a_water_platform_on_open_water() {
    let cell = Point::new(30, 20);
    let (mut app, engineer) = app_with(UnitType::Engineer, cell, &[cell], &[]);

    select_type(&mut app, engineer, UnitType::WaterPlatform);
    let line = app
        .commit_build_menu(SessionChannel::Local)
        .expect("the order is reported");
    assert!(
        app.build_site().is_none(),
        "1x1 builds go straight ({line})"
    );

    let unit = app.state_ref().unit(engineer).expect("engineer").clone();
    assert_eq!(unit.orders, UnitOrder::Build);
    assert_eq!(unit.state, max_core::enums::UnitOrderState::Init);
    assert_eq!(
        unit.target_grid, cell,
        "the site stands on the engineer's cell"
    );

    for _ in 0..20 {
        let _ = app.universe_mut().progress_build_state(TeamId::RED);

        if app.state_ref().unit_ids_in_order().into_iter().any(|id| {
            app.state_ref()
                .unit(id)
                .is_some_and(|unit| unit.unit_type == UnitType::WaterPlatform)
        }) {
            break;
        }
    }

    let platform = app
        .state_ref()
        .unit_ids_in_order()
        .into_iter()
        .filter_map(|id| app.state_ref().unit(id))
        .find(|unit| unit.unit_type == UnitType::WaterPlatform)
        .cloned()
        .expect("the platform is built on the water cell");
    assert_eq!(platform.grid, cell);
    assert_eq!(platform.team, TeamId::RED);
}

/// `MobileBuildMenu::Build` (`buildmenu.cpp:960-968`): when
/// `UnitsManager_IssueBuildOrder` refuses, the menu stays open with the status and no
/// order is issued. A land building may not stand on raw water.
#[test]
fn the_engineer_cannot_start_a_land_building_on_raw_water() {
    let cell = Point::new(30, 20);
    let (mut app, engineer) = app_with(UnitType::Engineer, cell, &[cell], &[]);

    select_type(&mut app, engineer, UnitType::Radar);
    let line = app
        .commit_build_menu(SessionChannel::Local)
        .expect("the refusal is reported");

    assert!(
        app.build_menu().is_some(),
        "the screen stays open on the refusal: {line}"
    );
    assert!(app.build_site().is_none(), "no site selection opens");
    assert_eq!(
        app.state_ref().unit(engineer).expect("engineer").orders,
        UnitOrder::Await,
        "no ORDER_BUILD is issued"
    );
}

/// A land building's 2×2 site cannot open on raw water: `UnitsManager_IssueBuildOrder`
/// finds no passable anchor and `MobileBuildMenu::Build` keeps the screen open.
#[test]
fn the_constructor_cannot_open_a_building_site_on_raw_water() {
    let cell = Point::new(30, 20);
    let (mut app, builder) = app_with(UnitType::Constructor, cell, &[cell], &[]);

    select_type(&mut app, builder, UnitType::TrainingHall);
    let line = app
        .commit_build_menu(SessionChannel::Local)
        .expect("the refusal is reported");

    assert!(
        app.build_menu().is_some(),
        "the screen stays open on the refusal: {line}"
    );
    assert!(
        app.build_site().is_none(),
        "no site selection (and no ghost) without a platform"
    );
    assert_eq!(
        app.state_ref().unit(builder).expect("builder").orders,
        UnitOrder::Await,
        "no ORDER_BUILD is issued"
    );
}
