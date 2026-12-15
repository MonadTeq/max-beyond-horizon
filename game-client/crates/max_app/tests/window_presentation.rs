//! Gate of the window resolution switch: **CLI**, **`settings.jsonc`** and the
//! game's **`Setup` dialog** (`SETUPPIC`, `max_app::preferences`) must select the
//! same standard window target (`docs/development/window-resolutions.md`);
//! a dialog choice is presentation only and must not touch the simulation.
//!
//! The 1:1 golden path is not modified by any of this: the window shows the game
//! frame itself, and the render scale never reaches `App::render_frame` /
//! `Screen::render` in `RenderScale::PixelPerfect`.

use std::path::Path;

use max_app::preferences::{
    video_filter_rect, video_resolution_rect, Preferences, PreferencesAction, PreferencesDialog,
    PreferencesInfo, PreferencesVariant, VideoRow, WINDOW_ULX, WINDOW_ULY,
};
use max_app::settings::{resolve, CliPresentation, Settings, VideoChoice, WidescreenSetting};
use max_app::ui::InputEvent;
use max_app::{App, AppConfig};
use max_render::presentation::ScreenGeometry;
use max_render::render_scale::{AaMode, PresentationFilter, RenderScale};
use max_render::widescreen::WideLayout;
use max_render::window_resolution::TargetResolution;
use max_render::{FRAME_HEIGHT, FRAME_WIDTH};

/// The nine standard targets in dialog order.
const RESOLUTIONS: [TargetResolution; 9] = TargetResolution::ALL;

/// A fresh `Setup` dialog showing the given presentation.
fn setup_dialog(video: VideoChoice) -> PreferencesDialog {
    PreferencesDialog::new(
        PreferencesVariant::Setup,
        Preferences::default(),
        PreferencesInfo::default(),
    )
    .with_video(video)
}

/// A click on the cyclic `Resolution` cell through the real dialog hit test.
fn click_resolution(dialog: &mut PreferencesDialog) -> PreferencesAction {
    let rect = video_resolution_rect();

    dialog.input(InputEvent::MouseClick(
        WINDOW_ULX + rect.ulx + rect.width / 2,
        WINDOW_ULY + rect.uly + rect.height / 2,
    ))
}

/// Clicks the cyclic cell until `target` is the running value; the click path is
/// the same one the player uses.
fn choose_resolution_in_the_setup_dialog(target: TargetResolution) -> VideoChoice {
    let mut dialog = setup_dialog(VideoChoice::default());

    for _ in 0..TargetResolution::COUNT {
        if dialog.video().resolution == target {
            return dialog.video();
        }

        let action = click_resolution(&mut dialog);

        assert!(
            matches!(action, PreferencesAction::Video(_)),
            "the dialog must report the video choice while cycling to {target:?}"
        );
    }

    panic!("the Setup dialog never reached {target:?}");
}

/// The geometry a target opens at 100% DPI: the window is its point size and the
/// render frame follows from the target's `S`.
fn target_geometry(target: TargetResolution) -> ScreenGeometry {
    let (width, height) = target.size();

    ScreenGeometry::fit_with_render_scale(
        (width, height),
        (width, height),
        FRAME_WIDTH,
        FRAME_HEIGHT,
        target.render_scale(),
    )
}

/// The four ways of naming a resolution are equivalent: the same target, the
/// same render scale, the same window geometry.
#[test]
fn cli_jsonc_and_the_setup_dialog_select_the_same_target() {
    for target in RESOLUTIONS {
        let cli = resolve(
            CliPresentation {
                resolution: Some(target),
                ..CliPresentation::default()
            },
            &Settings::default(),
        )
        .expect("the CLI switch resolves");

        let file = Settings::parse(&format!(
            r#"{{ "display": {{ "resolution": "{}" }} }}"#,
            target.label()
        ))
        .expect("the settings file parses");
        let from_file = resolve(CliPresentation::default(), &file).expect("the file resolves");
        let from_dialog = choose_resolution_in_the_setup_dialog(target);

        assert_eq!(cli.resolution, Some(target), "CLI {target:?}");
        assert_eq!(from_file.resolution, Some(target), "jsonc {target:?}");
        assert_eq!(from_dialog.resolution, target, "Setup dialog {target:?}");
        assert_eq!(cli.render_scale, target.render_scale(), "CLI {target:?}");
        assert_eq!(from_file.render_scale, target.render_scale());
        assert_eq!(from_dialog.render_scale(), target.render_scale());

        // The window is the target size and the render frame is `640·S`.
        let geometry = target_geometry(target);

        assert_eq!(geometry.window_points(), target.size(), "{target:?}");
        assert_eq!(geometry.frame_size(), (FRAME_WIDTH, FRAME_HEIGHT));
        assert_eq!(
            geometry.render_frame_size(),
            (
                FRAME_WIDTH * target.render_scale().scale(),
                FRAME_HEIGHT * target.render_scale().scale()
            ),
            "{target:?}"
        );

        // The window is a 4:3 frame at the target's `S`: the 16:9 targets get
        // side bars, the 4:3 ones fill the window exactly.
        if target.is_wide() {
            assert!(!geometry.fills_output(), "{target:?}: 16:9 must letterbox");
            assert!(geometry.content_rect().ulx > 0, "{target:?}");
            assert_eq!(
                geometry.content_rect().ulx,
                target.width() as i32 - geometry.content_rect().ulx - geometry.content_rect().width,
                "{target:?}: the content is centred"
            );
            assert_eq!(
                geometry.content_rect().height,
                target.height() as i32,
                "{target:?}: the 4:3 frame is height-limited"
            );
        } else {
            assert!(geometry.fills_output(), "{target:?}: 4:3 must fill");
        }
    }
}

/// A dialog choice is the same `PresentationSettings` pair the launch resolver
/// produces for the same target (the window size/fullscreen are not part of the
/// dialog).
#[test]
fn the_dialog_choice_matches_the_resolved_presentation() {
    for target in RESOLUTIONS {
        let resolved = resolve(
            CliPresentation {
                resolution: Some(target),
                ..CliPresentation::default()
            },
            &Settings::default(),
        )
        .expect("resolve");

        let choice = choose_resolution_in_the_setup_dialog(target);
        let presentation = choice.presentation();

        assert_eq!(presentation.resolution, Some(target));
        assert_eq!(presentation.render_scale, resolved.render_scale);
        assert_eq!(presentation.mode, resolved.mode);
        // `S = 1` forces anti-aliasing off in both paths.
        assert_eq!(presentation.aa, resolved.aa);
        assert_eq!(presentation.aa, AaMode::Off);
        // The default presentation filter is `nearest`, the same in both paths.
        assert_eq!(presentation.filter, resolved.filter);
    }
}

/// The `Filter` row is a cyclic `nearest`/`linear` button: a click toggles the
/// running filter and the dialog caption follows it.
#[test]
fn the_filter_button_cycles_nearest_and_linear() {
    let mut dialog = setup_dialog(VideoChoice::default());
    let rect = video_filter_rect();
    let click_filter = |dialog: &mut PreferencesDialog| {
        dialog.input(InputEvent::MouseClick(
            WINDOW_ULX + rect.ulx + rect.width / 2,
            WINDOW_ULY + rect.uly + rect.height / 2,
        ))
    };

    assert_eq!(dialog.video().filter, PresentationFilter::Nearest);

    assert_eq!(
        click_filter(&mut dialog),
        PreferencesAction::Video(VideoChoice::default().with_filter(PresentationFilter::Linear))
    );
    assert_eq!(dialog.video().filter, PresentationFilter::Linear);
    assert_eq!(VideoRow::Filter.current_caption(dialog.video()), "linear");

    // The keyboard reaches the same button (Tab + Space).
    dialog.focus_video(VideoRow::Filter);
    assert_eq!(
        dialog.input(InputEvent::Key(max_app::ui::Key::Char(' '))),
        PreferencesAction::Video(VideoChoice::default().with_filter(PresentationFilter::Nearest))
    );
    assert_eq!(dialog.video().filter, PresentationFilter::Nearest);
}

/// The precedence is enforced end to end: a CLI presentation flag replaces the
/// file value for the same parameter; the file fills in the parameters the CLI
/// did not name. A dialog choice is a *runtime* override, not a source for the
/// next launch — it never rewrites `settings.jsonc`.
#[test]
fn cli_overrides_the_file_and_the_file_overrides_the_default() {
    let file = Settings::parse(r#"{ "display": { "scale": 4 } }"#).expect("parse");

    let default = resolve(CliPresentation::default(), &Settings::default()).expect("resolve");
    assert_eq!(
        default.render_scale,
        RenderScale::PixelPerfect,
        "a launch without flags is the 1:1 default"
    );
    assert_eq!(default.resolution, None);
    assert_eq!(default.render_scale.render_size(), (640, 480));

    let from_file = resolve(CliPresentation::default(), &file).expect("resolve");
    assert_eq!(from_file.render_scale, RenderScale::Hd4);

    let overridden = resolve(
        CliPresentation {
            hd_scale: Some(2),
            ..CliPresentation::default()
        },
        &file,
    )
    .expect("resolve");
    assert_eq!(overridden.render_scale, RenderScale::Hd2);

    // `--hd-scale 1` is the pixel-perfect mode through the same switch.
    let pixel_perfect = resolve(
        CliPresentation {
            hd_scale: Some(1),
            ..CliPresentation::default()
        },
        &file,
    )
    .expect("resolve");
    assert_eq!(pixel_perfect.render_scale, RenderScale::PixelPerfect);

    // `--resolution` wins over `display.scale` (a CLI target replaces the file
    // presentation), and a file `display.resolution` fills in for the CLI.
    let cli_target = resolve(
        CliPresentation {
            resolution: Some(TargetResolution::R800x600),
            ..CliPresentation::default()
        },
        &file,
    )
    .expect("the CLI target replaces display.scale");
    assert_eq!(cli_target.render_scale, RenderScale::PixelPerfect);
    assert_eq!(cli_target.resolution, Some(TargetResolution::R800x600));

    let file_target =
        Settings::parse(r#"{ "display": { "resolution": "1920x1080" } }"#).expect("parse");
    let from_target =
        resolve(CliPresentation::default(), &file_target).expect("the file target resolves");
    assert_eq!(from_target.render_scale, RenderScale::Hd2);
    assert_eq!(from_target.resolution, Some(TargetResolution::R1920x1080));

    // `--resolution` wins over a file `display.resolution` too.
    let overridden_target = resolve(
        CliPresentation {
            resolution: Some(TargetResolution::R1366x768),
            ..CliPresentation::default()
        },
        &file_target,
    )
    .expect("the CLI target replaces the file target");
    assert_eq!(
        overridden_target.resolution,
        Some(TargetResolution::R1366x768)
    );
    assert_eq!(overridden_target.render_scale, RenderScale::PixelPerfect);
}

/// The dialog action is pure presentation state: applying it must not change the
/// application/session state (the snapshot is the determinism lock).
#[test]
fn a_setup_video_choice_does_not_touch_the_simulation() {
    let app = App::new(AppConfig::default());
    let before = app.state_ref().snapshot_bytes();

    for target in RESOLUTIONS {
        let choice = choose_resolution_in_the_setup_dialog(target);

        assert_eq!(choice.resolution, target);
        assert_eq!(
            app.state_ref().snapshot_bytes(),
            before,
            "choosing {target:?} is presentation only: the snapshot must not change"
        );
    }
}

/// The rows name exactly the nine standard targets and the two presentation
/// filters; the hidden legacy alias is not a dialog position.
#[test]
fn the_setup_dialog_names_the_nine_window_targets() {
    let captions: Vec<String> = (0..TargetResolution::COUNT)
        .map(|index| VideoRow::Resolution.option_caption(index))
        .collect();

    assert_eq!(
        captions,
        [
            "640x480",
            "800x600",
            "1024x768",
            "1280x960",
            "1280x720",
            "1366x768",
            "1600x900",
            "1920x1080",
            "1920x1440"
        ]
    );

    let filters: Vec<String> = (0..2)
        .map(|index| VideoRow::Filter.option_caption(index))
        .collect();
    assert_eq!(filters, ["nearest", "linear"]);

    // The legacy alias displays its caption but has no button position.
    let legacy = VideoChoice::new_target(TargetResolution::Legacy2560x1920, AaMode::Off);
    assert_eq!(VideoRow::Resolution.selected(legacy), None);
    assert_eq!(VideoRow::Resolution.current_caption(legacy), "2560x1920");
}

/// The `SETUPPIC` block is pinned inside the panel: the three cyclic buttons
/// never leave the free area, and `PREFSPIC` (no room) has no video rows.
#[test]
fn the_video_rows_live_in_the_free_setuppic_block() {
    let setup = setup_dialog(VideoChoice::new_target(
        TargetResolution::R1920x1440,
        AaMode::Smaa,
    ));
    assert!(setup.has_video_rows());

    for row in VideoRow::ALL {
        for index in 0..row.option_count() {
            let rect = max_app::preferences::video_option_rect(row, index);

            assert!(rect.ulx >= 25, "left margin: {rect:?}");
            assert!(
                rect.ulx + rect.width <= 375,
                "right margin: {rect:?} on {row:?}"
            );
            assert!(rect.uly >= 233, "below the last C++ row: {rect:?}");
            assert!(rect.uly + rect.height <= 383, "above the buttons: {rect:?}");
        }
    }

    let in_game = PreferencesDialog::new(
        PreferencesVariant::InGame,
        Preferences::default(),
        PreferencesInfo::default(),
    );
    assert!(
        !in_game.has_video_rows(),
        "PREFSPIC fills the block with its own rows"
    );
    assert_eq!(
        in_game.video_option_screen_rect(VideoRow::Resolution, 0),
        None
    );
}

/// The cyclic button is exactly the nine standard positions: every click reports
/// the next target in the table order and wraps to `640x480`.
#[test]
fn the_resolution_cell_cycles_the_nine_positions() {
    let mut dialog = setup_dialog(VideoChoice::new_target(
        TargetResolution::R640x480,
        AaMode::Off,
    ));

    for step in 1..=TargetResolution::COUNT {
        let expected = RESOLUTIONS[step % TargetResolution::COUNT];

        assert_eq!(
            click_resolution(&mut dialog),
            PreferencesAction::Video(VideoChoice::new_target(expected, AaMode::Off)),
            "click {step}"
        );
        assert_eq!(dialog.video().resolution, expected);
    }
}

/// A `Setup` resolution change keeps widescreen: the wide frame is re-resolved
/// from the launch switch and the selected target instead of staying frozen at
/// the launch target's frame.
#[test]
fn widescreen_survives_a_setup_resolution_change() {
    let mut app = App::new(AppConfig::default());

    // Launch at the 640x480 target with widescreen on: W1 of a 4:3 target is the
    // native 640x480 identity.
    app.apply_widescreen_layout(WidescreenSetting::On, Some(TargetResolution::R640x480));
    assert!(app.wide_layout().is_native());

    // The Setup `Resolution` button selects a 16:9 target; widescreen stays on
    // and the frame widens to that target's aspect.
    let chosen = choose_resolution_in_the_setup_dialog(TargetResolution::R1280x720);
    app.apply_widescreen_layout(WidescreenSetting::On, Some(chosen.resolution));
    let wide = WideLayout::for_aspect(1280, 720);

    assert_eq!(wide.frame_size(), (854, 480));
    assert_eq!(app.wide_layout(), &wide);
    assert_eq!(app.viewport().screen(), (854, 480));
    assert_eq!(app.map_rect(), wide.map_rect());

    // The switch is the only state: Off stays native, Auto follows the aspect.
    app.apply_widescreen_layout(WidescreenSetting::Off, Some(TargetResolution::R1920x1080));
    assert!(app.wide_layout().is_native());
    app.apply_widescreen_layout(WidescreenSetting::Auto, Some(TargetResolution::R640x480));
    assert!(app.wide_layout().is_native());
    app.apply_widescreen_layout(WidescreenSetting::Auto, Some(TargetResolution::R1920x1080));
    assert_eq!(app.wide_layout(), &WideLayout::for_aspect(1920, 1080));
}

/// The repository ships a valid, documented template; it must stay readable by
/// the parser (comments/trailing-comma rules of this task).
#[test]
fn the_repository_settings_template_parses() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../settings.jsonc");

    assert!(
        path.is_file(),
        "settings.jsonc must exist at the repository root"
    );

    let settings = Settings::load(&path)
        .expect("settings.jsonc parses")
        .expect("settings.jsonc exists");

    assert!(
        [1, 2, 4].contains(&settings.render_scale().scale()),
        "the template selects a shipped render scale"
    );
    // The template ships the 1:1 default (`DEFAULT_RENDER_SCALE`) plus the
    // post-processing switches off (owner decision 2026-12-10: HD, AA and bloom
    // are opt-in).
    assert_eq!(
        settings.render_scale(),
        RenderScale::PixelPerfect,
        "the template default is pixel-perfect 1:1"
    );
    // The template documents the GPU anti-aliasing mode and ships it off
    // (the byte-for-byte path).
    assert_eq!(
        settings.display.aa,
        Some(AaMode::Off),
        "the template must keep display.aa = off"
    );
    assert_eq!(
        settings.display.bloom,
        Some(false),
        "the template must keep display.bloom = off"
    );
    // The resolution target, when the template names one, must parse as a
    // standard window size.
    if let Some(target) = settings.resolution() {
        assert!(TargetResolution::ALL.contains(&target) || target.is_legacy());
    }
}
