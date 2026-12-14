//! Construction site selection through the real player input — the oracle
//! contract of `MobileBuildMenu::Build`/`GameManager_GetBuilderUnitCursor`/
//! `GameManager_PathBuild`.
//!
//! Oracle:
//! * `buildmenu.cpp:872/921` — pressing `Done` issues `ORDER_BUILD`/
//!   `ORDER_STATE_SELECT_SITE` **immediately** and clears the builder's route
//!   (`:915`): the constructor stops where it stands while the place is chosen.
//! * `game_manager.cpp:5829` — the temporary tape is one of the four 2×2 anchors
//!   covering the builder's cell; the mouse picks the quadrant.
//! * `game_manager.cpp:4566` — LMB sets `move_to = TempTape->grid`, so the site
//!   covers the builder and it works from its own cell inside the footprint.
//! * `game_manager.cpp:3529` — a cancel (Esc/RMB/invalid cell) restores the orders
//!   the builder had before `Build`.
//!
//! The tests need no game data: a land map, one human team and a spawned
//! constructor are enough for the simulation-level contract.

use max_app::local::SessionChannel;
use max_app::{App, AppConfig};
use max_core::enums::unit_flags;
use max_core::enums::{Surface, UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::geo::MAP_TILES;
use max_core::geo::MAP_WIDTH;
use max_core::team::TeamKind;
use max_core::universe::GameUniverse;
use max_core::{TeamClan, TeamId};

/// A match-less world: land everywhere, one human team with a constructor.
fn app_with_constructor() -> (App, max_core::unit::UnitId) {
    let mut app = App::new(AppConfig::default().with_screen(512, 384));
    let mut universe = GameUniverse::default();

    let tiles = universe.map_mut().surface.tiles_mut();
    for index in 0..MAP_TILES {
        tiles[index] = Surface::LAND;
    }

    universe.team_mut(TeamId::RED).expect("RED slot").team_type = TeamKind::Player;
    *universe.team_units_mut(TeamId::RED).expect("RED economy") =
        max_core::TeamUnits::with_clan(TeamClan::Random);

    let builder = universe
        .spawn_unit(
            UnitType::Constructor,
            TeamId::RED,
            Point::new(30, 20),
            unit_flags::MOBILE_LAND_UNIT,
        )
        .expect("constructor");

    // A real landing gives the constructor raw material (`DEFAULT_MISSION_LOADOUT`,
    // 40): at 1× `MobileBuildMenu::Build` refuses the site without the whole cost on
    // hand (`buildmenu.cpp:903-906`).
    universe.unit_mut(builder).expect("constructor").storage = 40;

    // The match is running and it is the human's turn: `GameState::tick` processes
    // orders only outside `GAME_STATE_11_TURN_ACTIVE` (`game_manager.cpp:5181`).
    universe.set_play_mode(max_core::enums::PlayMode::TurnBased);
    universe.set_game_state(max_core::enums::GameStateType::InGame);
    universe.set_active_turn_team(TeamId::RED);

    app.adopt_universe(universe);

    (app, builder)
}

fn builder_grid(app: &App, builder: max_core::unit::UnitId) -> Point {
    app.state_ref().unit(builder).expect("builder").grid
}

/// `GameManager_SetUnitOrder` `ORDER_MOVE` (packet 38): a straight route to `target`.
fn order_move(app: &mut App, builder: max_core::unit::UnitId, target: Point) {
    let command = max_core::order_build::move_order(app.state_ref(), builder, target)
        .expect("the route to the target cell");

    app.universe_mut().apply_now(command);
}

/// Ticks until the constructor's cell satisfies `done`.
fn walk_until(
    app: &mut App,
    builder: max_core::unit::UnitId,
    done: impl Fn(Point) -> bool,
) -> Point {
    for _ in 0..600 {
        app.tick();

        let grid = builder_grid(app, builder);

        if done(grid) {
            return grid;
        }
    }

    panic!(
        "the constructor did not reach the target cell, stands at {:?}",
        builder_grid(app, builder)
    );
}

/// Screen point of a cell's centre in the 1:1 window (no chrome without assets).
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

/// A left click at the centre of `cell` through the real input path.
fn click_cell(app: &mut App, cell: Point) {
    app.viewport_mut().center_on_grid(cell.x, cell.y);
    let (x, y) = cell_screen(app, cell);

    let _ = max_app::handle_session_input(app, max_app::InputEvent::MouseMove(x, y));
    let _ = max_app::handle_session_input(app, max_app::InputEvent::MouseClick(x, y));
}

/// Hover the mouse over the centre of `cell` (no click).
fn move_cursor(app: &mut App, cell: Point) {
    app.viewport_mut().center_on_grid(cell.x, cell.y);
    let (x, y) = cell_screen(app, cell);

    let _ = max_app::handle_session_input(app, max_app::InputEvent::MouseMove(x, y));
}

/// The tape of the construction site (`LRGTAPE`/`SMLTAPE`).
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

/// Opens the build menu on the constructor and picks the training hall — the same
/// path as the player: `B` → the list → `Done` (`MobileBuildMenu::Build`).
fn choose_training_hall(app: &mut App, builder: max_core::unit::UnitId) {
    app.hud_mut().select(Some(builder));

    assert!(app.open_build_menu(), "BuildMenu opens for the constructor");

    let index = app
        .build_menu()
        .expect("menu")
        .unit_types
        .iter()
        .position(|unit_type| *unit_type == UnitType::TrainingHall)
        .expect("TRAINHAL is in the constructor's list");
    app.build_menu_mut().expect("menu").select(index);

    app.commit_build_menu(SessionChannel::Local)
        .expect("the building order opens the site selection");
}

#[test]
fn build_freezes_the_constructor_where_it_stands() {
    let (mut app, builder) = app_with_constructor();
    app.universe_mut().set_player_team(TeamId::RED);

    // The constructor is walking when the player presses Build.
    let opened_at = builder_grid(&app, builder);
    order_move(&mut app, builder, Point::new(opened_at.x + 6, opened_at.y));
    let walked = walk_until(&mut app, builder, |grid| grid.x >= opened_at.x + 2);

    assert!(
        app.state_ref()
            .unit(builder)
            .expect("builder")
            .path
            .is_some(),
        "the constructor is walking before Build"
    );

    choose_training_hall(&mut app, builder);

    let unit = app.state_ref().unit(builder).expect("builder").clone();
    assert_eq!(
        unit.orders,
        UnitOrder::Build,
        "Done issues ORDER_BUILD immediately (buildmenu.cpp:921)"
    );
    assert_eq!(
        unit.state,
        UnitOrderState::SelectSite,
        "the constructor is in ORDER_STATE_SELECT_SITE"
    );
    assert!(
        unit.path.is_none(),
        "the route is dropped (buildmenu.cpp:915) — no walking during the choice"
    );
    assert_eq!(unit.grid, walked, "the freeze keeps the cell it was on");

    // The selection mode itself must not move the builder: `SELECT_SITE` only
    // animates (`units_manager.cpp:2881`).
    for _ in 0..60 {
        app.tick();
    }

    assert_eq!(
        builder_grid(&app, builder),
        walked,
        "the constructor must not continue walking while the site is chosen"
    );
    assert!(
        app.build_site().is_some(),
        "the mode stays open until the player confirms or cancels"
    );
}

#[test]
fn the_mouse_picks_one_of_the_four_anchors_around_the_constructor() {
    let (mut app, builder) = app_with_constructor();
    app.universe_mut().set_player_team(TeamId::RED);

    choose_training_hall(&mut app, builder);
    let grid = builder_grid(&app, builder);

    // Cursor in the bottom-right quadrant of the builder cell — anchor = its cell.
    move_cursor(&mut app, Point::new(grid.x + 1, grid.y + 1));
    let site = app.build_site().expect("selection");
    assert_eq!(site.anchor, grid, "the 2×2 starts on the builder's cell");
    assert!(site.valid(app.state_ref()));

    // Cursor left/above — the anchor moves one cell left/up and still covers the builder.
    // The cursor has to stay inside the chosen 2×2 (the hit test in C++).
    move_cursor(&mut app, Point::new(grid.x - 1, grid.y - 1));
    let site = app.build_site().expect("selection");
    assert_eq!(site.anchor, Point::new(grid.x - 1, grid.y - 1));
    assert!(
        max_core::production::site_covers(UnitType::TrainingHall, site.anchor, grid),
        "every anchor must cover the constructor's cell"
    );
    assert!(site.valid(app.state_ref()), "free land under the 2×2");
    assert_eq!(
        site.cursor_id(app.state_ref()),
        max_app::cursor::CursorId::Map2
    );

    // Cursor right of the builder, exactly on its row — the column is re-derived
    // (the builder's x), while the row keeps the previous value of the `gy - 1`
    // anchor (`target_grid_y` stays on an axis equality, `game_manager.cpp:5871`).
    move_cursor(&mut app, Point::new(grid.x + 1, grid.y));
    let site = app.build_site().expect("selection");
    assert_eq!(site.anchor, Point::new(grid.x, grid.y - 1));
    assert!(max_core::production::site_covers(
        UnitType::TrainingHall,
        site.anchor,
        grid
    ));
}

#[test]
fn confirmation_places_the_site_over_the_constructor_and_it_builds_from_it() {
    let (mut app, builder) = app_with_constructor();
    app.universe_mut().set_player_team(TeamId::RED);

    choose_training_hall(&mut app, builder);
    let grid = builder_grid(&app, builder);
    let chosen = Point::new(grid.x - 1, grid.y - 1);

    move_cursor(&mut app, chosen);
    assert_eq!(
        app.build_site().expect("selection").anchor,
        chosen,
        "the ghost follows the mouse to the chosen 2×2 anchor"
    );

    click_cell(&mut app, chosen);

    assert!(app.build_site().is_none(), "LMB confirms the cell");
    assert_eq!(
        app.state_ref().unit(builder).expect("builder").orders,
        UnitOrder::Build,
        "ORDER_BUILD with the site cell (GameManager_PathBuild)"
    );

    app.tick();
    let tape = site_tape(&app).expect("the site is placed on the confirmation frame");
    assert_eq!(
        tape.grid, chosen,
        "move_to = the tape anchor the player chose"
    );
    assert_eq!(
        tape.parent_unit,
        Some(builder),
        "the tape belongs to the constructor"
    );

    // The constructor works from its own cell inside the 2×2: the grid never moves,
    // only the sprite (`PositionInTape`).
    let mut settled = false;

    for _ in 0..90 {
        app.tick();

        let unit = app.state_ref().unit(builder).expect("builder").clone();
        let tape = site_tape(&app).expect("site stands");

        assert_eq!(unit.grid, grid, "the constructor's grid does not change");
        assert!(
            max_core::production::site_covers(UnitType::TrainingHall, tape.grid, unit.grid),
            "the constructor builds from inside the 2×2 footprint: builder {:?}, site {:?}",
            unit.grid,
            tape.grid
        );

        if unit.orders == UnitOrder::Build && unit.state == UnitOrderState::BuildInProgress {
            settled = true;
            break;
        }
    }

    assert!(
        settled,
        "the constructor reached BUILD_IN_PROGRESS on the site"
    );
}

#[test]
fn an_invalid_cell_is_refused_and_the_orders_are_restored() {
    let (mut app, builder) = app_with_constructor();
    app.universe_mut().set_player_team(TeamId::RED);

    choose_training_hall(&mut app, builder);
    let grid = builder_grid(&app, builder);
    let chosen = Point::new(grid.x - 1, grid.y - 1);

    // Water under the 2×2 the cursor would pick — `Access_IsAccessible` refuses it.
    for dy in 0..2 {
        for dx in 0..2 {
            *app.universe_mut()
                .map_mut()
                .surface
                .tiles_mut()
                .get_mut(
                    (i32::from(chosen.y) + dy) as usize * MAP_WIDTH as usize
                        + (i32::from(chosen.x) + dx) as usize,
                )
                .expect("cell inside the map") = Surface::WATER;
        }
    }

    move_cursor(&mut app, chosen);

    let site = app.build_site().expect("selection");
    assert_eq!(
        site.anchor, grid,
        "the ghost keeps the last valid anchor instead of moving onto water"
    );
    assert!(
        !site.valid(app.state_ref()),
        "a site on water is not a valid cell"
    );
    assert_eq!(
        site.cursor_id(app.state_ref()),
        max_app::cursor::CursorId::UnitNoGo,
        "CURSOR_UNIT_NO_GO over an invalid cell"
    );

    click_cell(&mut app, chosen);

    // C++ `ManagePlayerAction`: the click on an invalid cell cancels the selection.
    assert!(app.build_site().is_none(), "the selection is cancelled");
    let unit = app.state_ref().unit(builder).expect("builder").clone();
    assert_eq!(
        unit.orders,
        UnitOrder::Await,
        "the prior order is restored on cancel (GameManager_SelectBuildSite)"
    );
    assert_eq!(unit.state, UnitOrderState::ExecutingOrder);
    assert_eq!(unit.grid, grid, "no order moved the constructor");
    assert!(site_tape(&app).is_none(), "no construction site is placed");
}

/// `GameManager_GetBuilderUnitCursor` (`game_manager.cpp:5904-5912`): the temporary
/// tape is moved only when `UnitsManager_MoveUnitAndParent` accepts the anchor, so
/// over an unbuildable cell it stays on the **last valid** one and the ghost is never
/// shown there. The click still cancels the selection (no site is placed).
#[test]
fn the_ghost_stays_on_the_last_valid_anchor_over_an_unbuildable_cell() {
    let (mut app, builder) = app_with_constructor();
    app.universe_mut().set_player_team(TeamId::RED);

    choose_training_hall(&mut app, builder);
    let grid = builder_grid(&app, builder);

    // The free bottom-right quadrant moves the ghost onto the builder's own cell.
    move_cursor(&mut app, Point::new(grid.x + 1, grid.y + 1));
    let site = app.build_site().expect("selection");
    assert_eq!(
        site.anchor, grid,
        "the ghost follows the cursor to a free 2×2"
    );
    assert!(site.valid(app.state_ref()));

    // Water under the top-left quadrant only (the builder's cell stays land).
    let target = Point::new(grid.x - 1, grid.y - 1);
    *app.universe_mut()
        .map_mut()
        .surface
        .tiles_mut()
        .get_mut(i32::from(target.y) as usize * MAP_WIDTH as usize + i32::from(target.x) as usize)
        .expect("cell inside the map") = Surface::WATER;

    move_cursor(&mut app, target);

    let site = app.build_site().expect("selection");
    assert_eq!(
        site.anchor, grid,
        "the tape must not move onto the water cell — it keeps the last valid anchor"
    );
    assert!(
        !site.valid(app.state_ref()),
        "the hovered cell is not a valid site (CURSOR_UNIT_NO_GO)"
    );
    assert_eq!(
        site.cursor_id(app.state_ref()),
        max_app::cursor::CursorId::UnitNoGo
    );

    click_cell(&mut app, target);

    assert!(
        app.build_site().is_none(),
        "a click on an invalid cell cancels the selection"
    );
    assert!(site_tape(&app).is_none(), "no construction site is placed");
}

/// `MobileBuildMenu::Build` (`buildmenu.cpp:903-906`): at 1× a mobile builder that
/// cannot pay for the whole construction issues no order and spawns no temporary
/// tape, so neither the ghost nor the site appears. With the cost on hand the very
/// same order opens the selection.
#[test]
fn a_short_on_hand_raw_refuses_the_site_and_spawns_no_tape() {
    let (mut app, builder) = app_with_constructor();
    app.universe_mut().set_player_team(TeamId::RED);

    let cost = {
        let state = app.state_ref();
        let turns = state.turns_to_build(TeamId::RED, UnitType::TrainingHall);
        max_core::production::cost_per_turn(UnitType::Constructor, 1) * turns
    };
    assert!(cost > 0, "the Training Hall costs raw material");

    app.universe_mut()
        .unit_mut(builder)
        .expect("constructor")
        .storage = (cost - 1) as i16;

    app.hud_mut().select(Some(builder));
    assert!(app.open_build_menu(), "BuildMenu opens for the constructor");
    let index = app
        .build_menu()
        .expect("menu")
        .unit_types
        .iter()
        .position(|unit_type| *unit_type == UnitType::TrainingHall)
        .expect("TRAINHAL is in the constructor's list");
    app.build_menu_mut().expect("menu").select(index);

    let line = app
        .commit_build_menu(SessionChannel::Local)
        .expect("Done is reported");
    assert!(
        app.build_site().is_none(),
        "no site selection (and no ghost) without the whole cost: {line}"
    );
    let menu = app
        .build_menu()
        .expect("the screen stays open with the refusal");
    assert!(
        menu.status.contains("not enough raw materials on hand"),
        "the `_(c529)` refusal is shown: {:?}",
        menu.status
    );
    let unit = app.state_ref().unit(builder).expect("builder").clone();
    assert_eq!(
        unit.orders,
        UnitOrder::Await,
        "no ORDER_BUILD/SELECT_SITE is issued"
    );
    assert!(site_tape(&app).is_none(), "no temporary tape is spawned");

    // The same order with the whole cost on hand opens the ghost.
    app.universe_mut()
        .unit_mut(builder)
        .expect("constructor")
        .storage = cost as i16;
    let line = app
        .commit_build_menu(SessionChannel::Local)
        .expect("Done is reported");
    assert!(
        app.build_site().is_some(),
        "the selection opens with enough raw material: {line}"
    );
}
