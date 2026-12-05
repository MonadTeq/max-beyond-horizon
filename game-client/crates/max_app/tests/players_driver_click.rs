//! Players screen (`CHOSPLYR`): the driver of a `Computer` slot is switched by a
//! real right click on the slot's `Computer` type button, and the choice is visible
//! on the screen itself.
//!
//! `docs/architecture/ai-plugin-design.md` §6.3: the setup screen keeps the
//! three original type buttons for the left click; the driver (`builtin` ⇄
//! `plugin`) is a port-only role on top of "Computer", chosen with the right button
//! and shown by the badge under the slot's `Computer` button. These tests drive the
//! same `Screen::handle_input`/`Screen::render` path as `main.rs`, i.e. the input and
//! the frame the SDL window delivers, not the form method directly.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::qa::QaMenuClient;
use max_app::setup::{
    player_driver_badge_rect, player_driver_label_rect, player_type_button_rect, GameSetupForm,
    SetupScreen,
};

use max_app::ui::{InputEvent, Screen, Transition, UiContext};
use max_app::{App, AppConfig};
use max_core::team::TeamKind;
use max_render::buffer::{PixelRect, RgbaBuffer};

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

fn context() -> UiContext {
    UiContext::new(Box::new(QaMenuClient), 640, 480)
}

fn center(rect: PixelRect) -> (i32, i32) {
    (rect.ulx + rect.width / 2, rect.uly + rect.height / 2)
}

/// The `Players` screen of a single game: RED — human, GREEN — computer.
fn players() -> (Screen, UiContext) {
    let mut form = GameSetupForm::default();

    form.setup.player_name = "Tester".to_string();
    form.screen = SetupScreen::Players;

    (Screen::LocalSetup(form), context())
}

/// Left click on a screen control: the GNW press arms the picture, the release over
/// the same button activates it (`button.c:670-760`).
fn click(screen: &mut Screen, ctx: &mut UiContext, x: i32, y: i32) -> Transition {
    screen.handle_input(ctx, InputEvent::MouseClick(x, y));
    screen.handle_input(ctx, InputEvent::MouseRelease(x, y))
}

fn right_click(screen: &mut Screen, ctx: &mut UiContext, row: usize) -> Transition {
    let button = player_type_button_rect(row, 1);
    let (x, y) = center(button);
    screen.handle_input(ctx, InputEvent::RightClick(x, y))
}

fn driver_of(screen: &Screen, row: usize) -> Option<String> {
    let Screen::LocalSetup(form) = screen else {
        panic!("the Players screen must stay the setup form");
    };

    form.setup.team_drivers[row]
        .as_ref()
        .map(|driver| driver.as_str().to_string())
}

fn team_type(screen: &Screen, row: usize) -> TeamKind {
    let Screen::LocalSetup(form) = screen else {
        panic!("the Players screen must stay the setup form");
    };

    form.setup.team_types[row]
}

/// The right click on the `Computer` button of the GREEN slot cycles its driver:
/// `builtin` → `plugin` → `bt-tree` → `builtin` (cycle 6 adds the training tree). The
/// team types and the other slots are untouched, and the screen does not change.
#[test]
fn right_click_on_the_computer_slot_cycles_the_driver() {
    let (mut screen, mut ctx) = players();

    // The default computer slot is led by the port's own AI (`builtin`).
    assert_eq!(driver_of(&screen, 1), None);

    assert_eq!(right_click(&mut screen, &mut ctx, 1), Transition::None);
    assert_eq!(
        driver_of(&screen, 1).as_deref(),
        Some(max_drivers::SCRIPTED_DRIVER_ID),
        "the right click must switch the slot to the plugin driver"
    );
    assert_eq!(team_type(&screen, 1), TeamKind::Computer);
    assert_eq!(team_type(&screen, 0), TeamKind::Player);

    assert_eq!(right_click(&mut screen, &mut ctx, 1), Transition::None);
    assert_eq!(
        driver_of(&screen, 1).as_deref(),
        Some(max_drivers::BT_DRIVER_ID),
        "the training tree follows the plugin in the cycle"
    );

    assert_eq!(right_click(&mut screen, &mut ctx, 1), Transition::None);
    assert_eq!(
        driver_of(&screen, 1),
        None,
        "the third right click returns the slot to the built-in AI"
    );

    // The badge under the button is the visible half of the choice: a right click on
    // the label itself does the same.
    let badge = player_driver_badge_rect(1);
    screen.handle_input(
        &mut ctx,
        InputEvent::RightClick(badge.ulx + badge.width / 2, badge.uly + badge.height / 2),
    );
    assert_eq!(
        driver_of(&screen, 1).as_deref(),
        Some(max_drivers::SCRIPTED_DRIVER_ID),
        "a right click on the driver badge cycles the slot too"
    );
}

/// The right click is a no-op outside the `Computer` button: an empty slot stays
/// empty, a human slot stays human, and the other screens are not affected.
#[test]
fn right_click_outside_the_computer_button_changes_nothing() {
    let (mut screen, mut ctx) = players();

    // The "None" column of the GREEN slot.
    let none_button = player_type_button_rect(1, 2);
    assert_eq!(
        screen.handle_input(
            &mut ctx,
            InputEvent::RightClick(none_button.ulx + 4, none_button.uly + 4)
        ),
        Transition::None
    );
    assert_eq!(team_type(&screen, 1), TeamKind::Computer);
    assert_eq!(driver_of(&screen, 1), None);

    // The human slot: a right click has no driver choice there.
    let human_button = player_type_button_rect(0, 1);
    screen.handle_input(
        &mut ctx,
        InputEvent::RightClick(human_button.ulx + 4, human_button.uly + 4),
    );
    assert_eq!(team_type(&screen, 0), TeamKind::Player);
    assert_eq!(driver_of(&screen, 0), None);

    // The `Options` screen ignores the right click as well.
    {
        let Screen::LocalSetup(form) = &mut screen else {
            panic!("the screen is the setup form");
        };
        form.screen = SetupScreen::Options;

        screen.handle_input(
            &mut ctx,
            InputEvent::RightClick(human_button.ulx + 4, human_button.uly + 4),
        );
    }
    assert_eq!(team_type(&screen, 1), TeamKind::Computer);
    assert_eq!(driver_of(&screen, 1), None);
}

/// The left click keeps the original 1:1 behavior: choosing "None" on a computer
/// slot clears its driver (the choice belongs to the computer role), choosing
/// "Computer" again starts from `builtin`.
#[test]
fn left_click_keeps_the_original_type_selection_and_clears_the_driver() {
    let (mut screen, mut ctx) = players();

    right_click(&mut screen, &mut ctx, 1);
    assert!(driver_of(&screen, 1).is_some());

    let none_button = player_type_button_rect(1, 2);
    let (x, y) = center(none_button);
    click(&mut screen, &mut ctx, x, y);
    assert_eq!(team_type(&screen, 1), TeamKind::None);
    assert_eq!(
        driver_of(&screen, 1),
        None,
        "a slot that stopped being a computer slot has no driver"
    );

    let computer_button = player_type_button_rect(1, 1);
    let (x, y) = center(computer_button);
    click(&mut screen, &mut ctx, x, y);
    assert_eq!(team_type(&screen, 1), TeamKind::Computer);
    assert_eq!(
        driver_of(&screen, 1),
        None,
        "making the slot a computer again starts from the built-in AI"
    );
}

/// Application with real assets (the `Players` frame cannot be drawn without them).
fn local_app() -> Option<App> {
    let data = repo_path("origins/max-original");

    if !data.join("MAX.RES").is_file() {
        return None;
    }

    let config = AppConfig::default()
        .with_data_dir(&data)
        .with_assets_dir(repo_path("tests/fixtures/assets"))
        .with_mode(max_app::AppMode::Ui);

    let mut app = App::new(config);
    app.init_assets().ok()?;

    Some(app)
}

/// Pixels of `buffer` inside `rect` that have the exact `color` of the GNW palette
/// (the font is drawn without anti-aliasing).
fn color_pixels(buffer: &RgbaBuffer, rect: PixelRect, color: max_render::buffer::Rgba) -> usize {
    (rect.ulx..rect.ulx + rect.width)
        .flat_map(|x| (rect.uly..rect.uly + rect.height).map(move |y| (x, y)))
        .filter(|(x, y)| buffer.get(*x, *y) == Some(color))
        .count()
}

/// The driver badge under the `Computer` button is drawn on the screen itself: it
/// says `builtin` for the port's own AI and `plugin` after the right click, so the
/// owner sees the choice without `--debug-text` and without logs.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_driver_choice_is_visible_on_the_players_screen() {
    if original_data::original_data_missing() {
        return;
    }

    let app = local_app().expect("local app");
    let (mut screen, mut ctx) = players();
    let mut buffer = RgbaBuffer::new(640, 480);

    screen.render(&mut buffer, ctx.view(Some(&app)));

    let menu = app
        .assets()
        .and_then(|assets| assets.menu.as_ref())
        .expect("menu assets");
    let rect = player_driver_badge_rect(1);
    let builtin = menu.palette.rgba(max_app::setup::GREEN);
    let plugin = menu.palette.rgba(max_app::setup::YELLOW.0);

    let builtin_before = color_pixels(&buffer, rect, builtin);
    let plugin_before = color_pixels(&buffer, rect, plugin);
    assert!(
        builtin_before > 20,
        "the `builtin` badge: {builtin_before} px"
    );
    assert_eq!(plugin_before, 0, "no plugin badge before the right click");

    assert_eq!(right_click(&mut screen, &mut ctx, 1), Transition::None);
    screen.render(&mut buffer, ctx.view(Some(&app)));

    let builtin_after = color_pixels(&buffer, rect, builtin);
    let plugin_after = color_pixels(&buffer, rect, plugin);
    assert!(
        plugin_after > 20,
        "the `plugin` badge must appear on the right click: {plugin_after} px"
    );
    assert_eq!(
        builtin_after, 0,
        "the badge no longer says `builtin`: {builtin_after} px"
    );

    // Cycle 6: the training tree follows the plugin; its `bt-tree combined_arms` label
    // uses the wider strip and is drawn in the highlighted colour too.
    assert_eq!(right_click(&mut screen, &mut ctx, 1), Transition::None);
    screen.render(&mut buffer, ctx.view(Some(&app)));

    let training_rect = player_driver_label_rect(1, true);
    let training_pixels = color_pixels(&buffer, training_rect, plugin);
    assert!(
        training_pixels > 20,
        "the `bt-tree` badge must be drawn and highlighted: {training_pixels} px"
    );
    assert_eq!(
        color_pixels(&buffer, rect, builtin),
        0,
        "no builtin badge on the training-tree slot"
    );
}
