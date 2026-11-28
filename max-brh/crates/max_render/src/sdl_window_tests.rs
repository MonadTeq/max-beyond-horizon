use super::*;
use crate::frame_scale::{FRAME_HEIGHT, FRAME_WIDTH};

#[test]
fn wheel_deltas_quantize_into_notches_with_a_remainder() {
    let mut remainder = 0.0f32;

    // A normal notch.
    assert_eq!(quantize_wheel_axis(1.0, &mut remainder), 1);
    assert_eq!(remainder, 0.0);

    // A high-resolution wheel: four quarter notches make one notch, the rest is
    // kept for the next event (`mouse_quantize_wheel_axis`, `mouse.c:302`).
    assert_eq!(quantize_wheel_axis(0.25, &mut remainder), 0);
    assert_eq!(quantize_wheel_axis(0.25, &mut remainder), 0);
    assert_eq!(quantize_wheel_axis(0.25, &mut remainder), 0);
    assert_eq!(quantize_wheel_axis(0.25, &mut remainder), 1);
    assert_eq!(remainder, 0.0);

    // The other direction.
    assert_eq!(quantize_wheel_axis(-1.0, &mut remainder), -1);
    assert_eq!(remainder, 0.0);

    // Two notches in one event.
    assert_eq!(quantize_wheel_axis(2.0, &mut remainder), 2);
}

#[test]
fn focus_and_minimize_events_are_input_neutral() {
    for event in [
        WindowEvent::FocusLost,
        WindowEvent::FocusGained,
        WindowEvent::Minimized,
        WindowEvent::Restored,
        WindowEvent::Maximized,
        WindowEvent::Shown,
        WindowEvent::Hidden,
        WindowEvent::Exposed,
        WindowEvent::Occluded,
        WindowEvent::MouseEnter,
        WindowEvent::MouseLeave,
    ] {
        assert!(
            window_event_is_input_neutral(event),
                "{event:?} Р Р…Р Вµ Р Т‘Р С•Р В»Р В¶Р ВµР Р… Р С•РЎРѓРЎвЂљР В°Р Р…Р В°Р Р†Р В»Р С‘Р Р†Р В°РЎвЂљРЎРЉ РЎвЂ Р С‘Р С”Р В» Р С‘Р В»Р С‘ Р Т‘Р В°Р Р†Р В°РЎвЂљРЎРЉ Р Р†Р Р†Р С•Р Т‘"
        );
    }
}

#[test]
fn resize_move_and_close_are_not_neutral_input_events() {
    for event in [
        WindowEvent::Resized(640, 480),
        WindowEvent::Moved(10, 20),
        WindowEvent::CloseRequested,
        WindowEvent::HitTest(1, 2),
    ] {
        assert!(
            !window_event_is_input_neutral(event),
                "{event:?} Р Р…Р Вµ Р Т‘Р С•Р В»Р В¶Р ВµР Р… РЎРѓРЎвЂЎР С‘РЎвЂљР В°РЎвЂљРЎРЉРЎРѓРЎРЏ Р Р…Р ВµР в„–РЎвЂљРЎР‚Р В°Р В»РЎРЉР Р…РЎвЂ№Р С"
        );
    }
}

#[test]
fn alt_enter_is_the_fullscreen_shortcut_only_with_alt() {
    for code in [Keycode::Return, Keycode::Return2, Keycode::KpEnter] {
        assert!(is_toggle_fullscreen_shortcut(code, Mod::LALTMOD));
        assert!(is_toggle_fullscreen_shortcut(code, Mod::RALTMOD));
        assert!(!is_toggle_fullscreen_shortcut(code, Mod::NOMOD));
        assert!(!is_toggle_fullscreen_shortcut(
            code,
            Mod::LSHIFTMOD | Mod::RSHIFTMOD
        ));
    }

    // Alt + a letter is a game key (`Alt+P` РІР‚вЂќ pause), not fullscreen.
    assert!(!is_toggle_fullscreen_shortcut(Keycode::P, Mod::LALTMOD));
    // Enter without Alt is an ordinary UI key.
    assert!(!is_toggle_fullscreen_shortcut(Keycode::Return, Mod::NOMOD));
}

#[test]
fn focus_minimize_and_occlusion_change_drawing_only() {
    use crate::presentation::PresentationState;

    let mut state = PresentationState::new();

    assert!(state.should_draw());
    state.focus_lost();
    assert!(!state.is_focused());
    // Focus loss does not hide the window: the loop still draws it.
    assert!(state.should_draw());
    state.minimized();
    assert!(!state.should_draw());
    state.focus_gained();
    assert!(state.should_draw());
    state.occluded();
    assert!(!state.should_draw());
    state.exposed();
    assert!(state.should_draw());
    // No pause/state methods exist on the presentation state: it cannot
    // reset a match by construction.
}

/// The automatic window scale (`--scale 0`/no flag) fits the **render frame** of
/// the selected resolution into the desktop: this is the rule `reopen_with_render_scale`
/// re-applies when the user picks another resolution in the window menu.
#[test]
fn the_automatic_window_scale_fits_the_render_frame_into_the_desktop() {
    // No usable bounds: the window is at least as large as the render frame.
    assert_eq!(auto_window_scale(None, 640, 496), 1);
    // A 1920x1080 desktop fits 640x496 twice, but 1280x992 only once.
    assert_eq!(auto_window_scale(Some((1920, 1080)), 640, 496), 2);
    assert_eq!(auto_window_scale(Some((1920, 1080)), 1280, 992), 1);
    // The automatic scale is capped at 4 (the historical default, item F).
    assert_eq!(auto_window_scale(Some((7680, 4320)), 640, 496), 4);
    // A desktop smaller than the render frame still gets a 1x window.
    assert_eq!(auto_window_scale(Some((320, 240)), 640, 496), 1);
}

/// A standard target opens **exactly** its point size — never the render frame
/// times a window scale (`window-resolutions.md`, E1). `S` only selects the
/// render frame and the filter, not the window size.
#[test]
fn the_resolution_constructor_opens_exactly_the_target_size() {
    for target in TargetResolution::ALL
        .into_iter()
        .chain([TargetResolution::Legacy2560x1920])
    {
        let (width, height) = resolve_window_size(
            None,
            FRAME_WIDTH,
            FRAME_HEIGHT,
            target.render_scale(),
            WindowSize::Exact(target.width(), target.height()),
        );

        assert_eq!((width, height), target.size(), "{target:?}");
        // It is not the legacy `frame · S · scale` window: e.g. 800x600 must
        // not become 640x480 or 2560x1920.
        assert_eq!(
            (width, height),
            (target.width(), target.height()),
            "{target:?}"
        );
    }
}

/// The legacy `--scale`/`--hd-scale` rule is unchanged next to the target path.
#[test]
fn the_legacy_scale_rule_is_unchanged() {
    assert_eq!(
        resolve_window_size(
            None,
            FRAME_WIDTH,
            FRAME_HEIGHT,
            RenderScale::Hd2,
            WindowSize::Scale(Some(2))
        ),
        (2560, 1920),
        "frame · S · scale"
    );
    assert_eq!(
        resolve_window_size(
            Some((1920, 1080)),
            FRAME_WIDTH,
            FRAME_HEIGHT,
            RenderScale::PixelPerfect,
            WindowSize::Scale(None)
        ),
        (1280, 960),
        "auto-fit of the 640x480 render frame"
    );
}

// ---------------------------------------------------------------------------
// Canvas filter -> SDL scale mode (scaling-quality.md)
// ---------------------------------------------------------------------------

#[test]
fn the_pixel_art_scale_mode_starts_at_sdl_3_4() {
    // SDL_SCALEMODE_PIXELART exists since SDL 3.4: the runtime guard must accept
    // 3.4+ and reject every older library, including the 3.2 line a system-SDL3
    // or vcpkg build could link. A wrong boundary either sends an unknown value
    // to old SDL or loses the even HD blocks on new SDL.
    for (version, supported) in [
        ((2, 9), false),
        ((3, 0), false),
        ((3, 2), false),
        ((3, 3), false),
        ((3, 4), true),
        ((3, 5), true),
        ((4, 0), true),
    ] {
        assert_eq!(
            sdl_version_has_pixel_art(version),
            supported,
            "SDL {version:?}"
        );
    }
}

#[test]
fn the_canvas_filter_maps_to_the_sdl_scale_mode() {
    // Guardrail 5 + owner decision 2026-11-28: Nearest in PixelPerfect, PixelArt
    // in HD; below SDL 3.4 the HD mode degrades to Nearest instead of failing.
    assert_eq!(
        scale_mode_for_filter(FilterMode::Nearest, true),
        ScaleMode::Nearest
    );
    assert_eq!(
        scale_mode_for_filter(FilterMode::Nearest, false),
        ScaleMode::Nearest
    );
    assert_eq!(
        scale_mode_for_filter(FilterMode::PixelArt, true),
        ScaleMode::PixelArt
    );
    assert_eq!(
        scale_mode_for_filter(FilterMode::PixelArt, false),
        ScaleMode::Nearest,
        "SDL < 3.4 must fall back to nearest, not send an unknown value"
    );
}

#[test]
fn the_presentation_filter_follows_the_linked_sdl_version() {
    // The wrapper must agree with the version guard of the library it links.
    let expected_pixel_art = if sdl_supports_pixel_art() {
        ScaleMode::PixelArt
    } else {
        ScaleMode::Nearest
    };

    assert_eq!(
        presentation_scale_mode(FilterMode::PixelArt),
        expected_pixel_art,
        "linked SDL {}",
        sdl3::version::version()
    );
    assert_eq!(
        presentation_scale_mode(FilterMode::Nearest),
        ScaleMode::Nearest
    );
}
