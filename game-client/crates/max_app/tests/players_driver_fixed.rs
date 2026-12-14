//! The `Players` screen (`CHOSPLYR`) no longer offers a driver choice.
//!
//! Owner decision: only the `bt-tree` driver remains. `Scripted` and `LLM` are not
//! selectable, the right click is a no-op, and every `Computer` slot is assigned
//! `plugin.bt-tree` whenever its type is set
//! (`docs/analysis/bt-tree-difficulty-strategy-oracle.md` §3). The test drives the same
//! `Screen::handle_input` path the SDL window uses, not the form method directly.

use max_app::qa::QaMenuClient;
use max_app::setup::{player_type_button_rect, GameSetupForm, SetupScreen};
use max_app::ui::{InputEvent, Screen, Transition, UiContext};
use max_core::team::TeamKind;

fn context() -> UiContext {
    UiContext::new(Box::new(QaMenuClient), 640, 480)
}

/// The `Players` screen of a single game: RED — human, GREEN — computer.
fn players() -> (Screen, UiContext) {
    let mut form = GameSetupForm::default();

    form.setup.player_name = "Tester".to_string();
    form.screen = SetupScreen::Players;

    (Screen::LocalSetup(form), context())
}

fn click(screen: &mut Screen, ctx: &mut UiContext, x: i32, y: i32) -> Transition {
    screen.handle_input(ctx, InputEvent::MouseClick(x, y));
    screen.handle_input(ctx, InputEvent::MouseRelease(x, y))
}

fn right_click(screen: &mut Screen, ctx: &mut UiContext, row: usize) -> Transition {
    let button = player_type_button_rect(row, 1);

    screen.handle_input(
        ctx,
        InputEvent::RightClick(
            button.ulx + button.width / 2,
            button.uly + button.height / 2,
        ),
    )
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

/// The AI slot is always `bt-tree`: neither the right click nor a type re-selection can
/// produce `plugin.scripted-demo` or an `llm.*` driver.
#[test]
fn the_computer_slot_has_no_driver_choice() {
    let (mut screen, mut ctx) = players();

    assert_eq!(
        driver_of(&screen, 1).as_deref(),
        Some(max_drivers::BT_DRIVER_ID)
    );

    assert_eq!(right_click(&mut screen, &mut ctx, 1), Transition::None);
    assert_eq!(
        driver_of(&screen, 1).as_deref(),
        Some(max_drivers::BT_DRIVER_ID),
        "the right click must not cycle the driver"
    );

    let none_button = player_type_button_rect(1, 2);
    click(
        &mut screen,
        &mut ctx,
        none_button.ulx + none_button.width / 2,
        none_button.uly + none_button.height / 2,
    );
    assert_eq!(team_type(&screen, 1), TeamKind::None);
    assert_eq!(driver_of(&screen, 1), None);

    let computer_button = player_type_button_rect(1, 1);
    click(
        &mut screen,
        &mut ctx,
        computer_button.ulx + computer_button.width / 2,
        computer_button.uly + computer_button.height / 2,
    );
    assert_eq!(team_type(&screen, 1), TeamKind::Computer);
    assert_eq!(
        driver_of(&screen, 1).as_deref(),
        Some(max_drivers::BT_DRIVER_ID),
        "a Computer slot is assigned the training tree again"
    );
}
