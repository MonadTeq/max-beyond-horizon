//! Status line of the corner portrait — `GameManager_GetUnitStatusMessage`
//! (`origins/max-cpp-port/src/game_manager.cpp:7610-7649`), drawn by
//! `GameManager_UpdateInfoDisplay` (`:7677-7678`) into `WINDOW_CORNER_FLIC`
//! (128×128 at (10,29)) one text line under the unit's display name.
//!
//! The port drew a hard-coded "Awaiting"/"Destroyed" in that line, so the current
//! order (`Moving`, `Building`, `Disabled`, `Reaction Fire Off`, …) was never
//! visible. The tests pin the oracle's table, its player-team overrides and the
//! disabled-turn counter, and check that the frame really redraws the line when
//! the order changes.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::hud;
use max_app::panels::unit_status_message;
use max_app::{App, AppConfig, InputEvent};
use max_core::enums::{PlayMode, TeamClan, UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::unit::{UnitId, UnitInfo};
use max_render::buffer::{PixelRect, RgbaBuffer};
use max_render::layout;
use max_render::text::GnwFontId;
use rstest::rstest;

/// A bare unit in the given order (`UnitInfo::new`: `AWAIT`/`EXECUTING_ORDER` by
/// default, no flags).
fn status_unit(order: UnitOrder) -> UnitInfo {
    let mut unit = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(1));

    unit.orders = order;

    unit
}

/// `GameManager_OrderStatusMessages` (`game_manager.cpp:7612-7615`): the table is
/// indexed by `unit->GetOrder()`, so every order value maps to its `language.json`
/// `en-US` string — including the oracle's odd pairs (`ORDER_UPGRADE` shows
/// "Repairing", `ORDER_LAY_MINE` shows "Transferring").
#[rstest]
#[case(UnitOrder::Await, "Awaiting")]
#[case(UnitOrder::Transform, "Transforming")]
#[case(UnitOrder::Move, "Moving")]
#[case(UnitOrder::Fire, "Firing")]
#[case(UnitOrder::Build, "Building")]
#[case(UnitOrder::Activate, "Activate Order")]
#[case(UnitOrder::NewAllocate, "New Allocate Order")]
#[case(UnitOrder::PowerOn, "Power On")]
#[case(UnitOrder::PowerOff, "Power Off")]
#[case(UnitOrder::Explode, "Exploding")]
#[case(UnitOrder::Unload, "Unloading")]
#[case(UnitOrder::Clear, "Clearing")]
#[case(UnitOrder::Sentry, "Sentry")]
#[case(UnitOrder::Land, "Landing")]
#[case(UnitOrder::TakeOff, "Taking Off")]
#[case(UnitOrder::Load, "Loading")]
#[case(UnitOrder::Idle, "Idle")]
#[case(UnitOrder::Repair, "Repairing")]
#[case(UnitOrder::Order17, "Refueling")]
#[case(UnitOrder::Reload, "Reloading")]
#[case(UnitOrder::Transfer, "Transferring")]
#[case(UnitOrder::HaltBuilding, "Awaiting")]
#[case(UnitOrder::AwaitScaling, "Awaiting")]
#[case(UnitOrder::AwaitTapePositioning, "Awaiting")]
#[case(UnitOrder::AwaitStealUnit, "Awaiting")]
#[case(UnitOrder::AwaitDisableUnit, "Awaiting")]
#[case(UnitOrder::Disable, "Disabled")]
#[case(UnitOrder::MoveToUnit, "Moving")]
#[case(UnitOrder::Upgrade, "Repairing")]
#[case(UnitOrder::LayMine, "Transferring")]
#[case(UnitOrder::MoveToAttack, "Attacking")]
#[case(UnitOrder::HaltBuilding2, "Building Halted")]
fn every_order_has_the_oracle_status_text(#[case] order: UnitOrder, #[case] expected: &str) {
    let mut unit = status_unit(order);

    if order == UnitOrder::Disable {
        // The table entry (`7508` "Disabled") is reached only by the aliens; every
        // other team gets the remaining-turns line (`:7617-7623`, see the next test).
        unit.team = TeamId::ALIEN;
    }

    assert_eq!(
        unit_status_message(&unit, TeamId::RED),
        expected,
        "ORDER status line for {order:?} is the oracle table entry"
    );
}

/// `ORDER_DISABLE` (`game_manager.cpp:7617-7623`): the remaining turns for every
/// team except the aliens (`PLAYER_TEAM_ALIEN` = 4).
#[test]
fn disabled_units_show_the_remaining_turns() {
    let mut unit = status_unit(UnitOrder::Disable);

    unit.disabled_turns_remaining = 1;
    assert_eq!(unit_status_message(&unit, TeamId::RED), "Disabled 1 turn.");

    unit.disabled_turns_remaining = 3;
    assert_eq!(unit_status_message(&unit, TeamId::RED), "Disabled 3 turns.");

    // The aliens fall through to the table (`7508` "Disabled").
    unit.team = TeamId::ALIEN;
    assert_eq!(unit_status_message(&unit, TeamId::RED), "Disabled");
}

/// The owner-only overrides of `ORDER_AWAIT`/`ORDER_MOVE`
/// (`game_manager.cpp:7628-7645`), in the oracle's `if` order so the last
/// applicable one wins.
#[test]
fn player_overrides_follow_the_oracle_priority() {
    let mut unit = status_unit(UnitOrder::Await);

    unit.auto_survey = true;
    assert_eq!(unit_status_message(&unit, TeamId::RED), "Surveying");

    unit.disabled_reaction_fire = true;
    assert_eq!(
        unit_status_message(&unit, TeamId::RED),
        "Reaction Fire Off",
        "Manual is shown over auto-survey"
    );

    unit.laying_state = 2;
    assert_eq!(
        unit_status_message(&unit, TeamId::RED),
        "Placing mines",
        "mine laying is shown over Manual"
    );

    unit.laying_state = 1;
    assert_eq!(unit_status_message(&unit, TeamId::RED), "Removing mines");

    // The same flags on a foreign unit: the overrides are player-team only.
    unit.team = TeamId::BLUE;
    unit.laying_state = 0;
    assert_eq!(unit_status_message(&unit, TeamId::RED), "Awaiting");

    // `ORDER_MOVE` has the same overrides as `ORDER_AWAIT`.
    let mut moving = status_unit(UnitOrder::Move);
    moving.auto_survey = true;
    assert_eq!(unit_status_message(&moving, TeamId::RED), "Surveying");
}

/// Repository root of the checkout (`game-client/..`).
fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

/// A 640×480 `App` with the game assets and the 1:1 chrome (the corner panel is
/// drawn by `panels::draw_portrait`).
fn app() -> Option<App> {
    let max_res = repo_path("origins/max-original/MAX.RES");
    let color_pal = repo_path("origins/max-original/COLOR.PAL");
    let patches = repo_path("tests/fixtures/assets/PATCHES.RES");

    if !max_res.is_file() || !color_pal.is_file() || !patches.is_file() {
        return None;
    }

    let mut app = App::new(
        AppConfig::default()
            .with_data_dir(repo_path("origins/max-original"))
            .with_assets_dir(patches.parent().expect("PATCHES.RES directory")),
    );

    app.init_assets().ok()?;

    let universe = app.universe_mut();
    universe.set_game_state(max_core::enums::GameStateType::InGame);
    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_player_team(TeamId::RED);
    universe.set_active_turn_team(TeamId::RED);
    universe.teams_mut()[TeamId::RED.0 as usize].team_type = TeamKind::Player;
    universe.team_units_table_mut()[TeamId::RED.0 as usize] =
        TeamUnits::with_clan(TeamClan::Random);

    Some(app)
}

fn screen_point(app: &App, grid: Point) -> (i32, i32) {
    let (x, y) = hud::tile_center(&app.map_viewport(), grid);

    (
        x + max_render::layout::MAIN_MAP.ulx,
        y + max_render::layout::MAIN_MAP.uly,
    )
}

/// The second text line of `WINDOW_CORNER_FLIC` — `uly + Text_GetHeight()`
/// (`game_manager.cpp:7677-7678`).
fn status_line_rect() -> PixelRect {
    let height = GnwFontId::Font2.font().height();

    PixelRect::new(
        layout::CORNER_FLIC.ulx,
        layout::CORNER_FLIC.uly + height,
        layout::CORNER_FLIC.width,
        height,
    )
}

fn changed_pixels(before: &RgbaBuffer, after: &RgbaBuffer, rect: PixelRect) -> usize {
    let mut count = 0;

    for y in rect.uly..rect.lry() {
        for x in rect.ulx..rect.lrx() {
            if before.get(x, y) != after.get(x, y) {
                count += 1;
            }
        }
    }

    count
}

/// The frame really carries the order status: with the unit in `ORDER_BUILD`
/// the portrait line differs from the `ORDER_AWAIT` frame. A hard-coded
/// "Awaiting" (the old behavior) keeps both frames identical in that line.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_corner_portrait_draws_the_current_order_status() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = app().expect("test fixture is missing: app()");
    let tank = app
        .universe_mut()
        .spawn_unit(
            UnitType::Tank,
            TeamId::RED,
            Point::new(30, 22),
            max_core::access::unit_type_flags(UnitType::Tank),
        )
        .expect("Tank");

    {
        let mut unit = app.state_ref().unit(tank).expect("Tank").clone();
        unit.hits = 10;
        unit.orders = UnitOrder::Await;
        unit.state = UnitOrderState::ExecutingOrder;
        unit.base_values
            .set_attribute(max_core::unit_values::ATTRIB_HITS, 10);
        app.universe_mut().write_unit(tank, unit);
    }
    app.viewport_mut().center_on_grid(30, 22);

    let (x, y) = screen_point(&app, Point::new(30, 22));
    let _ = lmb(&mut app, x, y);
    assert_eq!(app.hud().selected, Some(tank), "the tank is selected");

    let awaiting = app.render_frame();

    {
        let mut unit = app.state_ref().unit(tank).expect("Tank").clone();
        unit.orders = UnitOrder::Build;
        unit.state = UnitOrderState::BuildInProgress;
        unit.build_list = vec![UnitType::Barracks];
        unit.build_time = 3;
        app.universe_mut().write_unit(tank, unit);
    }

    let building = app.render_frame();

    assert!(
        changed_pixels(&awaiting, &building, status_line_rect()) > 0,
        "the status line shows the order: `Awaiting` and `Building` differ"
    );
}

/// A complete left click — `GameManager_ProcessInput` (`game_manager.cpp:6473-6493`
/// and `:6705-6964`): the press only arms the rectangle selection, the release in the
/// same cell runs the map action (select / attack / move / activate).
fn lmb(app: &mut App, x: i32, y: i32) {
    let _ = max_app::handle_session_input(app, max_app::InputEvent::MouseClick(x, y));
    let _ = max_app::handle_session_input(app, max_app::InputEvent::MouseRelease(x, y));
}
