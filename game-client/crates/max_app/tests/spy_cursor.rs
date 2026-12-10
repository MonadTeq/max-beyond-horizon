//! Commando (Infiltrator) cursor and default action — `GameManager_GetMilitaryCursor`
//! and `GameManager_ProcessPlayerInput` for the saboteur.
//!
//! Oracle (`origins/max-cpp-port/src/game_manager.cpp`):
//!
//! * `GameManager_GetWindowCursor` (`:4366-4382`) reaches
//!   `GameManager_GetMilitaryCursor` (`:6150-6227`) for a valid attack target;
//! * the commando arm (`:6171-6187`) with `unit->cursor == CURSOR_HIDDEN` (the
//!   default, `UnitInfo::UnitInfo`, `unitinfo.cpp:141/229`) offers
//!   `CURSOR_DISABLE` first (`IsValidDisableTarget` — the target is not disabled
//!   yet) and `CURSOR_STEAL` second (`IsValidStealTarget` — a **mobile** target,
//!   so an already disabled mobile enemy is the steal case);
//! * the LMB is routed by `Cursor_GetCursor()` (`:6779-6960`):
//!   `CURSOR_STEAL` → `GameManager_StealUnit` (`:6952`), `CURSOR_DISABLE` →
//!   `GameManager_DisableUnit` (`:6956`), both giving
//!   `ORDER_AWAIT_STEAL_UNIT`/`ORDER_AWAIT_DISABLE_UNIT` + `INIT` with the target
//!   as `parent` and a `Randomizer_Generate(101)` roll.
//!
//! The port used to route an enemy click into an attack or an inspection while
//! the hover cursor already said disable/steal: the cursor promised one action
//! and the click did another. The tests drive the real input path
//! (`handle_session_input`) on a real map frame.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::cursor::{stealth_chance_under_cursor, window_cursor, CursorId};
use max_app::hud;
use max_app::{App, AppConfig};
use max_core::access;
use max_core::enums::{GameStateType, PlayMode, TeamClan, UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::unit::UnitId;
use max_core::unit_values::{ATTRIB_AMMO, ATTRIB_HITS, ATTRIB_RANGE, ATTRIB_ROUNDS, ATTRIB_TURNS};
use max_render::layout::MAIN_MAP;

/// Repository root of the checkout (`game-client/..`).
fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

/// A 640×480 `App` with the game assets and the 1:1 chrome (panel renderer), in a
/// Turn Based RED/GREEN match with both team-value tables initialized.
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
    universe.set_game_state(GameStateType::InGame);
    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_player_team(TeamId::RED);
    universe.set_active_turn_team(TeamId::RED);
    universe.teams_mut()[TeamId::RED.0 as usize].team_type = TeamKind::Player;
    universe.teams_mut()[TeamId::BLUE.0 as usize].team_type = TeamKind::Computer;
    universe.team_units_table_mut()[TeamId::RED.0 as usize] =
        TeamUnits::with_clan(TeamClan::Random);
    universe.team_units_table_mut()[TeamId::BLUE.0 as usize] =
        TeamUnits::with_clan(TeamClan::Random);

    Some(app)
}

/// Screen point of a cell center in the 640×480 frame with chrome.
fn screen_point(app: &App, grid: Point) -> (i32, i32) {
    let (x, y) = hud::tile_center(&app.map_viewport(), grid);

    (x + MAIN_MAP.ulx, y + MAIN_MAP.uly)
}

/// A ready unit: alive, with one action left and a stealth-comparable target.
fn stage(app: &mut App, id: UnitId, order: UnitOrder, state: UnitOrderState) {
    let mut unit = app.state_ref().unit(id).expect("unit").clone();

    unit.hits = 10;
    unit.ammo = 1;
    unit.shots = 1;
    unit.weapon = 0;
    unit.orders = order;
    unit.state = state;
    unit.base_values.set_attribute(ATTRIB_HITS, 10);
    unit.base_values.set_attribute(ATTRIB_ROUNDS, 1);
    unit.base_values.set_attribute(ATTRIB_AMMO, 1);
    unit.base_values.set_attribute(ATTRIB_RANGE, 1);

    app.universe_mut().write_unit(id, unit);
}

/// The commando of RED at (30,22) and one visible BLUE target at (31,22).
fn world(app: &mut App, target_type: UnitType) -> (UnitId, UnitId) {
    let spy = app
        .universe_mut()
        .spawn_unit(
            UnitType::Infiltrator,
            TeamId::RED,
            Point::new(30, 22),
            access::unit_type_flags(UnitType::Infiltrator),
        )
        .expect("Infiltrator");
    let target = app
        .universe_mut()
        .spawn_unit(
            target_type,
            TeamId::BLUE,
            Point::new(31, 22),
            access::unit_type_flags(target_type),
        )
        .expect("target");

    stage(app, spy, UnitOrder::Await, UnitOrderState::ExecutingOrder);
    stage(
        app,
        target,
        UnitOrder::Await,
        UnitOrderState::ExecutingOrder,
    );
    app.universe_mut()
        .unit_mut(target)
        .expect("target")
        .set_visible_to_team(TeamId::RED, true);
    app.viewport_mut().center_on_grid(30, 22);

    (spy, target)
}

fn click(app: &mut App, grid: Point) {
    let (x, y) = screen_point(app, grid);

    lmb(app, x, y);
}

fn set_target_state(app: &mut App, target: UnitId, order: UnitOrder) {
    let mut unit = app.state_ref().unit(target).expect("target").clone();

    unit.orders = order;
    unit.state = UnitOrderState::ExecutingOrder;
    if order == UnitOrder::Disable {
        unit.disabled_turns_remaining = 2;
    }

    app.universe_mut().write_unit(target, unit);
}

/// Hovering an adjacent enemy with the commando is `CURSOR_DISABLE` by default —
/// the commando arm of `GameManager_GetMilitaryCursor` (`:6171-6178`) is reached
/// through `GameManager_GetWindowCursor` (`:4366-4382`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn hovering_an_adjacent_enemy_is_the_disable_cursor() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = app().expect("test fixture is missing: app()");
    let (spy, _enemy) = world(&mut app, UnitType::Tank);

    click(&mut app, Point::new(30, 22));
    assert_eq!(app.hud().selected, Some(spy), "the commando is selected");

    assert_eq!(
        window_cursor(&app, Point::new(31, 22)),
        CursorId::Disable,
        "an adjacent enemy under a commando is CURSOR_DISABLE, not an attack"
    );
    // The far enemy is out of the commando's reach: the military arm yields no
    // stealth action at all (no adjacent target), so no disable/steal cursor.
    assert_ne!(
        window_cursor(&app, Point::new(40, 22)),
        CursorId::Disable,
        "the disable cursor is limited to the adjacent cell"
    );
}

/// An **already disabled mobile** enemy: the disable target is rejected
/// (`UnitsManager_IsValidStealthTarget`, `:1392` — `ORDER_DISABLE`), while steal
/// accepts a mobile unit (`:1385-1389`), so the default cursor is
/// `CURSOR_STEAL` (`:6180-6185`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn hovering_an_already_disabled_mobile_enemy_is_the_steal_cursor() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = app().expect("test fixture is missing: app()");
    let (spy, enemy) = world(&mut app, UnitType::Tank);
    set_target_state(&mut app, enemy, UnitOrder::Disable);

    click(&mut app, Point::new(30, 22));
    assert_eq!(app.hud().selected, Some(spy));

    assert_eq!(
        window_cursor(&app, Point::new(31, 22)),
        CursorId::Steal,
        "a disabled mobile enemy is the steal case"
    );
}

/// LMB on the adjacent enemy follows the cursor: the order is
/// `ORDER_AWAIT_DISABLE_UNIT` with the target as `parent` — not
/// `ORDER_MOVE_TO_ATTACK` and not an inspection (`GameManager_ProcessPlayerInput`,
/// `:6956`; `GameManager_DisableUnit`, `:4696-4709`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn clicking_an_adjacent_enemy_issues_disable() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = app().expect("test fixture is missing: app()");
    let (spy, enemy) = world(&mut app, UnitType::Tank);

    click(&mut app, Point::new(30, 22));
    assert_eq!(app.hud().selected, Some(spy));
    assert_eq!(window_cursor(&app, Point::new(31, 22)), CursorId::Disable);

    click(&mut app, Point::new(31, 22));

    let unit = app.state_ref().unit(spy).expect("commando");
    assert_eq!(
        unit.orders,
        UnitOrder::AwaitDisableUnit,
        "the hover cursor promised disable and the click issued it"
    );
    assert_eq!(unit.state, UnitOrderState::Init);
    assert_eq!(unit.parent_unit, Some(enemy), "parent = the target");
    assert_eq!(
        app.hud().selected,
        Some(spy),
        "the commando stays selected (no inspection of the target)"
    );
    assert_eq!(
        app.state_ref().unit(enemy).expect("target").orders,
        UnitOrder::Await,
        "the target is resolved by the order processor, not by the click"
    );
}

/// LMB on the already disabled mobile enemy steals it — the action the steal
/// cursor promised (`GameManager_StealUnit`, `:4680-4693`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn clicking_an_already_disabled_mobile_enemy_issues_steal() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = app().expect("test fixture is missing: app()");
    let (spy, enemy) = world(&mut app, UnitType::Tank);
    set_target_state(&mut app, enemy, UnitOrder::Disable);

    click(&mut app, Point::new(30, 22));
    assert_eq!(window_cursor(&app, Point::new(31, 22)), CursorId::Steal);

    click(&mut app, Point::new(31, 22));

    let unit = app.state_ref().unit(spy).expect("commando");
    assert_eq!(unit.orders, UnitOrder::AwaitStealUnit);
    assert_eq!(unit.state, UnitOrderState::Init);
    assert_eq!(unit.parent_unit, Some(enemy));
}

/// The stealth arm of `GameManager_GetMilitaryCursor` is skipped in targeting
/// mode (`:6171` — `targeting_mode == 0`): the commando then uses the normal
/// attack cursor/order path, so no disable/steal action may be issued.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn targeting_mode_turns_the_stealth_default_off() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = app().expect("test fixture is missing: app()");
    let (spy, _enemy) = world(&mut app, UnitType::Tank);

    click(&mut app, Point::new(30, 22));
    assert_eq!(app.hud().selected, Some(spy));

    app.hud_mut().targeting_mode = true;

    let cursor = window_cursor(&app, Point::new(31, 22));
    assert!(
        !matches!(cursor, CursorId::Disable | CursorId::Steal),
        "targeting mode has no stealth cursor, got {cursor:?}"
    );

    click(&mut app, Point::new(31, 22));

    let orders = app.state_ref().unit(spy).expect("commando").orders;
    assert!(
        !matches!(
            orders,
            UnitOrder::AwaitDisableUnit | UnitOrder::AwaitStealUnit
        ),
        "targeting mode must not issue a stealth order, got {orders:?}"
    );
}

/// A disabled **stationary** enemy is neither a disable (it is already disabled)
/// nor a steal target (steal requires a mobile unit, `:1385-1389`): the commando
/// keeps no stealth action, so the cursor is not disable/steal and the click
/// falls back to the normal path — the visible enemy is inspected
/// (`CURSOR_UNIT_NO_GO` → `GameManager_UnitSelectOther`, `:6903-6930`).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn a_disabled_stationary_enemy_is_not_a_steal_target() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = app().expect("test fixture is missing: app()");
    let (spy, enemy) = world(&mut app, UnitType::Radar);
    set_target_state(&mut app, enemy, UnitOrder::Disable);

    click(&mut app, Point::new(30, 22));
    assert_eq!(app.hud().selected, Some(spy));

    let cursor = window_cursor(&app, Point::new(31, 22));
    assert!(
        !matches!(cursor, CursorId::Disable | CursorId::Steal),
        "a disabled building is not a disable/steal target, got {cursor:?}"
    );

    click(&mut app, Point::new(31, 22));

    assert_eq!(
        app.state_ref().unit(spy).expect("commando").orders,
        UnitOrder::Await,
        "no stealth order was issued"
    );
    assert_eq!(
        app.hud().selected,
        Some(enemy),
        "the normal path selects the visible enemy for inspection"
    );
}

/// A complete left click — `GameManager_ProcessInput` (`game_manager.cpp:6473-6493`
/// and `:6705-6964`): the press only arms the rectangle selection, the release in the
/// same cell runs the map action (select / attack / move / activate).
fn lmb(app: &mut App, x: i32, y: i32) {
    let _ = max_app::handle_session_input(app, max_app::InputEvent::MouseClick(x, y));
    let _ = max_app::handle_session_input(app, max_app::InputEvent::MouseRelease(x, y));
}

/// The capture/disable chance the cursor preview shows —
/// `GameManager_IsValidStealTarget`/`GameManager_IsValidDisableTarget`
/// (`game_manager.cpp:6125-6142`) through
/// `UnitsManager_GetStealthChancePercentage` (`units_manager.cpp:1354-1368`).
///
/// The operand is the **derived** rank (`UnitInfo::GetExperience`,
/// `max(0, isqrt(10 * raw) - 2)`), the capture cursor is one quarter of the
/// disable chance and both are capped at 90.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_stealth_chance_under_the_cursor_uses_the_derived_rank() {
    if original_data::original_data_missing() {
        return;
    }
    let mut app = app().expect("test fixture is missing: app()");
    let (spy, enemy) = world(&mut app, UnitType::Tank);

    click(&mut app, Point::new(30, 22));
    assert_eq!(app.hud().selected, Some(spy));

    // The app fixture only zeroes the team table: a zero `ATTRIB_TURNS` hits the
    // `0` guard and returns a constant 90, which would hide the operand. Set a
    // realistic value for the values `UnitsManager_GetStealthChancePercentage`
    // reads (`current_unit_values` of the **target's** team).
    app.universe_mut().team_units_table_mut()[TeamId::BLUE.0 as usize]
        .current_unit_values_mut(UnitType::Tank as u16)
        .set_attribute(ATTRIB_TURNS, 20);

    // Raw 16 → derived rank 10 (`isqrt(160) - 2`): the raw field and the rank give
    // different operands, so the assertions below cannot pass on the raw formula.
    let mut unit = app.state_ref().unit(spy).expect("commando").clone();
    unit.experience = 16;
    app.universe_mut().write_unit(spy, unit);
    assert_eq!(app.state_ref().unit(spy).expect("commando").rank(), 10);

    let turns = app.state_ref().team_units()[TeamId::BLUE.0 as usize]
        .current_unit_values(UnitType::Tank as u16)
        .get_attribute(ATTRIB_TURNS);
    assert_eq!(turns, 20);
    let expected = |rank: i32, steal: bool| {
        let mut chance = (rank * 12 * 8 + 640) / turns;
        if steal {
            chance /= 4;
        }
        chance.min(90)
    };
    assert_ne!(
        expected(16, false),
        expected(10, false),
        "the fixture separates the raw count from the derived rank"
    );

    assert_eq!(
        stealth_chance_under_cursor(&app, Point::new(31, 22), CursorId::Disable),
        Some(expected(10, false) as u32),
        "the disable cursor shows the derived-rank chance"
    );

    // The steal cursor exists for an already disabled mobile target; the chance
    // formula itself does not depend on the target order.
    assert_eq!(
        stealth_chance_under_cursor(&app, Point::new(31, 22), CursorId::Steal),
        Some(expected(10, true) as u32),
        "the capture cursor is the quarter chance"
    );
    set_target_state(&mut app, enemy, UnitOrder::Disable);
    assert_eq!(
        stealth_chance_under_cursor(&app, Point::new(31, 22), CursorId::Steal),
        Some(expected(10, true) as u32),
        "a disabled mobile target keeps the same quarter chance"
    );

    // Any other cursor carries no stealth chance.
    assert_eq!(
        stealth_chance_under_cursor(&app, Point::new(31, 22), CursorId::Enemy),
        None
    );
}
