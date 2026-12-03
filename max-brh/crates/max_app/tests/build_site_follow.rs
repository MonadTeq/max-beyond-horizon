//! The construction site never leaves the constructor.
//!
//! Owner report (live match): «при строительстве конструктор отдельно от площадки
//! строительства» — the constructor stood away from the site it was building.
//!
//! # Oracle
//!
//! * `MobileBuildMenu::Build` (`buildmenu.cpp:872`) → `UnitsManager_IssueBuildOrder`
//!   (`buildmenu.cpp:921`) sets `ORDER_BUILD`/`ORDER_STATE_SELECT_SITE` **at menu
//!   confirmation**, and the tape (`GameManager_TempTape`) is bound to the builder
//!   (`GameManager_GetBuilderUnitCursor`, `game_manager.cpp:5829`): the site can only
//!   be one of the four 2×2 anchors covering the builder's current cell.
//! * `GameManager_PathBuild` (`game_manager.cpp:4566`) sets `move_to = TempTape->grid`,
//!   so `UnitInfo::StartBuilding` (`unitinfo.cpp:2751`) lays the site on the cell
//!   the tape stood on — still covering the builder.
//!
//! # Port divergence this test locks
//!
//! The port does not touch the match state while the place is chosen
//! (`buildsite.rs`, "Deliberate differences": no temporary tape in the world), so
//! the constructor **keeps walking** during the selection — unlike C++, which
//! freezes it with `ORDER_BUILD`/`SELECT_SITE`. A site confirmed from a stale anchor
//! would therefore be laid down away from the constructor, and the builder would
//! build from its own cell while the slab stands elsewhere. The anchor must be
//! re-derived from the builder's **current** cell
//! (`buildsite::BuildSiteSelect::anchor_at`).

use max_app::local::SessionChannel;
use max_app::{App, AppConfig};
use max_core::enums::unit_flags;
use max_core::enums::{Surface, UnitType};
use max_core::geo::Point;
use max_core::geo::MAP_TILES;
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

/// Ticks until the constructor's cell satisfies `done` (the movement budget grants
/// one cell per fifteen frames at `MOVEMENT_CELLS_PER_SECOND`).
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

/// Screen point of a cell's centre in the 1:1 window.
///
/// Without the game data the match runs *chromeless* (`App::chrome_active` is false
/// without `chrome` assets), so the map viewport is the whole window and no panel
/// offset applies — exactly the projection `session_build_site_input` uses.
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
fn a_site_confirmed_while_the_constructor_walks_stays_on_it() {
    let (mut app, builder) = app_with_constructor();
    app.universe_mut().set_player_team(TeamId::RED);

    choose_training_hall(&mut app, builder);

    let site = app.build_site().expect("site selection is open");
    let opened_at = builder_grid(&app, builder);
    assert_eq!(
        site.builder, builder,
        "the ghost is bound to the constructor"
    );

    // `UnitsManager_IssueBuildOrder` in C++ freezes the builder with
    // `ORDER_BUILD`/`SELECT_SITE`; the port keeps the match running, so the
    // constructor can walk away while the player is still choosing the place.
    // Three cells are enough to leave the 2×2 the place was opened on: a stale
    // anchor can no longer cover the builder, and the order would be refused.
    order_move(&mut app, builder, Point::new(opened_at.x + 6, opened_at.y));
    let walked_to = walk_until(&mut app, builder, |grid| grid.x >= opened_at.x + 3);

    assert_ne!(walked_to, opened_at, "the constructor left the opened cell");

    // The player clicks the constructor — the only place the tape may land
    // (`GameManager_GetBuilderUnitCursor`: the 2×2 is bound to the builder).
    click_cell(&mut app, walked_to);

    assert!(
        app.build_site().is_none(),
        "the click confirms the place; it must not cancel the order"
    );

    let tape = site_tape(&app).expect("the site is placed on the confirmation frame");
    assert!(
        max_core::production::site_covers(UnitType::TrainingHall, tape.grid, walked_to),
        "the site {:?} must cover the constructor's current cell {walked_to:?} \
         (opened at {opened_at:?}): the builder never builds away from itself",
        tape.grid
    );
}

#[test]
fn the_builder_keeps_working_from_inside_the_site() {
    let (mut app, builder) = app_with_constructor();
    app.universe_mut().set_player_team(TeamId::RED);

    choose_training_hall(&mut app, builder);

    let opened_at = builder_grid(&app, builder);
    order_move(&mut app, builder, Point::new(opened_at.x + 6, opened_at.y));
    let walked_to = walk_until(&mut app, builder, |grid| grid.x >= opened_at.x + 3);
    click_cell(&mut app, walked_to);

    // `ORDER_BUILD`/`INIT` → `StartBuilding` → `PositionInTape` (four ticks plus the
    // turn toward the tape centre).
    let mut settled = false;

    for _ in 0..90 {
        app.tick();

        let unit = app
            .state_ref()
            .unit(builder)
            .expect("builder alive")
            .clone();
        let tape = site_tape(&app).expect("site stands");

        assert!(
            max_core::production::site_covers(UnitType::TrainingHall, tape.grid, unit.grid),
            "the constructor left the site while building: builder {:?}, site {:?}, \
             order {:?}/{:?}",
            unit.grid,
            tape.grid,
            unit.orders,
            unit.state
        );

        if unit.orders == max_core::enums::UnitOrder::Build
            && unit.state == max_core::enums::UnitOrderState::BuildInProgress
        {
            settled = true;
            break;
        }
    }

    assert!(
        settled,
        "the constructor reached BUILD_IN_PROGRESS on the site"
    );
}
