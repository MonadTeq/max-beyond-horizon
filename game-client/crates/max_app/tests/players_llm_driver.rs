//! `Players` screen (`CHOSPLYR`): the LLM models of `settings.jsonc` are offered
//! after the scripted plugin and the badge names the model.
//!
//! `docs/architecture/ai-plugin-design.md` §6.3, N11: the provider/model
//! configuration is the `llm` section of `settings.jsonc` (`SlotProviders`); the
//! right click on a `Computer` slot cycles `builtin` → `plugin` → `llm.<model>` for
//! every configured model → `builtin`, the choice is written into
//! `LocalSetup::team_drivers`, and the badge under the button shows the model name.
//! These tests drive the same `Screen::handle_input`/`Screen::render` path as
//! `main.rs`.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_ai_llm::SlotProviders;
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

fn providers() -> SlotProviders {
    SlotProviders::from_json(
        r#"{
            "default": {
                "provider": {
                    "base_url": "https://api.deepseek.com",
                    "model": "deepseek-chat",
                    "api_key_env": "DEEPSEEK_API_KEY"
                }
            },
            "slots": {
                "GREEN": {
                    "provider": {
                        "base_url": "https://api.deepseek.com",
                        "model": "deepseek-reasoner",
                        "api_key_env": "DEEPSEEK_API_KEY"
                    }
                }
            }
        }"#,
    )
    .expect("the template document is valid")
}

/// The `Players` screen of a single game with the configured LLM models.
fn players() -> (Screen, UiContext) {
    let mut form = GameSetupForm::default();

    form.setup.player_name = "Tester".to_string();
    form.screen = SetupScreen::Players;
    form.offer_llm_models(&providers());

    (Screen::LocalSetup(form), context())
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

fn badge_of(screen: &Screen, row: usize) -> (String, bool) {
    let Screen::LocalSetup(form) = screen else {
        panic!("the Players screen must stay the setup form");
    };

    let badge = form.driver_badge(row).expect("a computer slot has a badge");

    (badge.label, badge.external)
}

/// The right click cycles all four driver kinds: `builtin` → `plugin` → `bt-tree` →
/// the first configured LLM model → the next model → `builtin`. The chosen ids are
/// exactly the ids the match start resolves against the same `SlotProviders` document.
#[test]
fn the_right_click_cycles_builtin_plugin_and_every_llm_model() {
    let (mut screen, mut ctx) = players();

    assert_eq!(driver_of(&screen, 1), None);
    assert_eq!(badge_of(&screen, 1), ("builtin".to_string(), false));

    assert_eq!(right_click(&mut screen, &mut ctx, 1), Transition::None);
    assert_eq!(
        driver_of(&screen, 1).as_deref(),
        Some(max_drivers::SCRIPTED_DRIVER_ID)
    );
    assert_eq!(badge_of(&screen, 1), ("plugin".to_string(), true));

    assert_eq!(right_click(&mut screen, &mut ctx, 1), Transition::None);
    assert_eq!(
        driver_of(&screen, 1).as_deref(),
        Some(max_drivers::BT_DRIVER_ID),
        "cycle 6: the training tree follows the plugin"
    );
    assert_eq!(
        badge_of(&screen, 1),
        ("bt-tree combined_arms".to_string(), true),
        "the badge carries the training profile"
    );

    assert_eq!(right_click(&mut screen, &mut ctx, 1), Transition::None);
    assert_eq!(
        driver_of(&screen, 1).as_deref(),
        Some("llm.deepseek-chat"),
        "the first model of the `llm` section follows the training tree"
    );
    assert_eq!(
        badge_of(&screen, 1),
        ("deepseek-chat".to_string(), true),
        "the badge names the model, not the driver kind (§6.3)"
    );

    assert_eq!(right_click(&mut screen, &mut ctx, 1), Transition::None);
    assert_eq!(
        driver_of(&screen, 1).as_deref(),
        Some("llm.deepseek-reasoner"),
        "every configured model is offered, in the document order"
    );
    assert_eq!(
        badge_of(&screen, 1),
        ("deepseek-reasoner".to_string(), true)
    );

    assert_eq!(right_click(&mut screen, &mut ctx, 1), Transition::None);
    assert_eq!(driver_of(&screen, 1), None, "the cycle returns to builtin");
    assert_eq!(badge_of(&screen, 1), ("builtin".to_string(), false));
}

/// Without an `llm` section the menu keeps the pre-LLM cycle and ends with the built-in
/// AI: `builtin` → `plugin` → `bt-tree` → `builtin`.
#[test]
fn no_llm_configuration_keeps_the_builtin_plugin_and_bt_tree_cycle() {
    let mut form = GameSetupForm::default();

    form.setup.player_name = "Tester".to_string();
    form.screen = SetupScreen::Players;
    let mut screen = Screen::LocalSetup(form);
    let mut ctx = context();

    assert_eq!(right_click(&mut screen, &mut ctx, 1), Transition::None);
    assert_eq!(
        driver_of(&screen, 1).as_deref(),
        Some(max_drivers::SCRIPTED_DRIVER_ID)
    );

    assert_eq!(right_click(&mut screen, &mut ctx, 1), Transition::None);
    assert_eq!(
        driver_of(&screen, 1).as_deref(),
        Some(max_drivers::BT_DRIVER_ID)
    );

    assert_eq!(right_click(&mut screen, &mut ctx, 1), Transition::None);
    assert_eq!(driver_of(&screen, 1), None);
}

/// The chosen LLM driver is a `Computer`-slot choice only and survives the left-click
/// path (the team type stays `Computer`); the badge rectangle is under the button.
#[test]
fn the_llm_choice_is_a_computer_slot_choice() {
    let (mut screen, mut ctx) = players();

    // builtin -> plugin -> bt-tree -> the first LLM model.
    right_click(&mut screen, &mut ctx, 1);
    right_click(&mut screen, &mut ctx, 1);
    right_click(&mut screen, &mut ctx, 1);
    assert!(driver_of(&screen, 1).is_some());

    let Screen::LocalSetup(form) = &screen else {
        panic!("the setup form");
    };
    assert_eq!(form.setup.team_types[1], TeamKind::Computer);

    let button = player_type_button_rect(1, 1);
    let badge = player_driver_badge_rect(1);
    assert_eq!(badge.ulx, button.ulx);
    assert_eq!(badge.width, button.width);
    assert!(badge.uly > button.uly + button.height - 1);

    // The human slot has no driver choice, even with LLM models configured.
    right_click(&mut screen, &mut ctx, 0);
    assert_eq!(driver_of(&screen, 0), None);
}

/// Application with real assets: the badge is drawn from the font, so the frame needs
/// the palette and the menu assets.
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

/// Pixels of `buffer` inside `rect` that have the exact `color` of the GNW palette.
fn color_pixels(buffer: &RgbaBuffer, rect: PixelRect, color: max_render::buffer::Rgba) -> usize {
    (rect.ulx..rect.ulx + rect.width)
        .flat_map(|x| (rect.uly..rect.uly + rect.height).map(move |y| (x, y)))
        .filter(|(x, y)| buffer.get(*x, *y) == Some(color))
        .count()
}

/// The LLM badge is visible on the screen itself (highlighted, like `plugin`), and
/// the `builtin` badge disappears: the owner sees the model name without logs.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_llm_badge_is_visible_on_the_players_screen() {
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
    let external = menu.palette.rgba(max_app::setup::YELLOW.0);

    let builtin_before = color_pixels(&buffer, rect, builtin);
    assert!(
        builtin_before > 20,
        "the `builtin` badge: {builtin_before} px"
    );

    // builtin -> plugin -> bt-tree -> llm.deepseek-chat
    right_click(&mut screen, &mut ctx, 1);
    right_click(&mut screen, &mut ctx, 1);
    right_click(&mut screen, &mut ctx, 1);
    screen.render(&mut buffer, ctx.view(Some(&app)));

    let external_rect = player_driver_label_rect(1, true);
    let builtin_after = color_pixels(&buffer, rect, builtin);
    let external_after = color_pixels(&buffer, external_rect, external);
    assert_eq!(
        builtin_after, 0,
        "the badge no longer says `builtin`: {builtin_after} px"
    );
    assert!(
        external_after > 20,
        "the model badge must be drawn and highlighted: {external_after} px"
    );
}
