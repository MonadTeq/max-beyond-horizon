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

    // Alt + a letter is a game key (`Alt+P` — pause), not fullscreen.
    assert!(!is_toggle_fullscreen_shortcut(Keycode::P, Mod::LALTMOD));
    // Enter without Alt is an ordinary UI key.
    assert!(!is_toggle_fullscreen_shortcut(Keycode::Return, Mod::NOMOD));
}

/// `Alt+Enter` toggles in **both** directions: entering remembers the windowed
/// point size, leaving restores exactly it. The toggle is derived from the key
/// predicate above, so the shortcut and the state machine are covered together.
#[test]
fn alt_enter_fullscreen_toggles_both_ways_and_restores_the_windowed_size() {
    for code in [Keycode::Return, Keycode::Return2, Keycode::KpEnter] {
        let mut toggle = FullscreenToggle::new();

        // Windowed → fullscreen: the current point size is remembered.
        assert!(is_toggle_fullscreen_shortcut(code, Mod::LALTMOD));
        assert!(toggle.enter((1280, 960)));
        assert!(toggle.is_fullscreen());

        // Fullscreen → windowed: the exact size comes back (not a desktop one).
        assert_eq!(toggle.leave(), Some((1280, 960)));
        assert!(!toggle.is_fullscreen());

        // A second round from another resolution keeps working both ways.
        assert!(toggle.enter((1920, 1080)));
        assert!(toggle.is_fullscreen());
        assert_eq!(toggle.leave(), Some((1920, 1080)));
        assert!(!toggle.is_fullscreen());
    }
}

/// A repeated enter (e.g. `Alt+Enter` auto-repeat filtered out, or the OS
/// EnterFullscreen event) must not overwrite the remembered size, and a
/// window-manager leave has nothing left to restore.
#[test]
fn repeated_fullscreen_entries_keep_the_first_windowed_size() {
    let mut toggle = FullscreenToggle::new();

    assert!(toggle.enter((640, 480)));
    assert!(!toggle.enter((1920, 1080)), "already fullscreen");
    assert_eq!(toggle.leave(), Some((640, 480)));

    // The WM entered fullscreen on its own (no remembered size) and left again.
    toggle.observe(true);
    assert!(toggle.is_fullscreen());
    assert_eq!(toggle.leave(), None);
    assert!(!toggle.is_fullscreen());
}

/// A resolution change that rebuilds the window while fullscreen makes the new
/// windowed size the one to restore; a windowed rebuild resets the state.
#[test]
fn a_rebuilt_window_keeps_the_fullscreen_state_and_its_new_size() {
    let mut rebuilt = FullscreenToggle::for_window(true, (1280, 960));
    assert!(rebuilt.is_fullscreen());
    assert_eq!(rebuilt.leave(), Some((1280, 960)));

    let mut windowed = FullscreenToggle::for_window(false, (800, 600));
    assert!(!windowed.is_fullscreen());
    assert_eq!(windowed.windowed_size, None);
    assert_eq!(windowed.leave(), None);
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
    // Guardrail 5 + owner decisions: Nearest in PixelPerfect, PixelArt in HD;
    // below SDL 3.4 the HD mode degrades to Nearest instead of failing. Linear
    // is the downscale (`k < 1`) super-sampling filter and is always supported.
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
    assert_eq!(
        scale_mode_for_filter(FilterMode::Linear, true),
        ScaleMode::Linear
    );
    assert_eq!(
        scale_mode_for_filter(FilterMode::Linear, false),
        ScaleMode::Linear,
        "linear is a core SDL scale mode, independent of the pixel-art version"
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
    assert_eq!(
        presentation_scale_mode(FilterMode::Linear),
        ScaleMode::Linear,
        "the downscale filter does not depend on SDL 3.4"
    );
}

/// The QoL rule: two presses at the same place no more than 500 ms apart are a
/// real double click; a slower repeat is not — the owner's defect was that a
/// click a second later still opened the screen.
#[test]
fn only_two_presses_within_the_500ms_window_are_a_double_click() {
    let at = |timestamp| ClickSample {
        timestamp,
        x: 320,
        y: 240,
    };
    let first = at(1_000);

    assert!(
        is_double_click(Some(first), at(1_000 + DOUBLE_CLICK_TIME_MS), 1),
        "exactly 500 ms between the presses is still a double click"
    );
    assert!(
        !is_double_click(Some(first), at(1_000 + DOUBLE_CLICK_TIME_MS + 1), 1),
        "501 ms is already a new click"
    );
    assert!(
        !is_double_click(Some(first), at(1_600), 1),
        "600 ms must not open the QoL screen"
    );
    assert!(
        !is_double_click(Some(first), at(2_000), 1),
        "the second click a second later is the reported defect"
    );
}

/// SDL's own click counter (`clicks >= 2`) is authoritative: the hint publishes
/// the same 500 ms window to it.
#[test]
fn the_sdl_click_counter_is_the_primary_double_click_signal() {
    let press = ClickSample {
        timestamp: 1_000,
        x: 320,
        y: 240,
    };

    assert!(
        is_double_click(None, press, 2),
        "SDL already decided the pair is a double click"
    );
    assert!(
        is_double_click(
            Some(ClickSample {
                timestamp: 0,
                x: 0,
                y: 0
            }),
            press,
            3
        ),
        "a triple click keeps counting as a double click"
    );
    assert!(
        !is_double_click(None, press, 1),
        "a single press without a previous one is not a double click"
    );
}

/// SDL3 event timestamps are nanoseconds, the detector works in milliseconds:
/// without the conversion a 400 ms pair looks like 400 000 000 "ms" and the
/// fallback would never fire.
#[test]
fn sdl_nanosecond_timestamps_are_converted_to_milliseconds() {
    assert_eq!(event_timestamp_ms(0), 0);
    assert_eq!(event_timestamp_ms(1_499_999), 1);
    assert_eq!(event_timestamp_ms(1_500_000_000), 1_500);

    // Two presses 400 ms apart are inside the 500 ms window.
    let first = ClickSample {
        timestamp: event_timestamp_ms(1_000_000_000),
        x: 320,
        y: 240,
    };
    let second = ClickSample {
        timestamp: event_timestamp_ms(1_400_000_000),
        x: 320,
        y: 240,
    };

    assert!(
        is_double_click(Some(first), second, 1),
        "400 ms apart is a double click once the nanoseconds are converted"
    );
}

/// The fallback also requires the same place: a fast click on another cell is a
/// separate click, not a double click.
#[test]
fn the_fallback_requires_the_same_position() {
    let press = ClickSample {
        timestamp: 1_000,
        x: 320,
        y: 240,
    };
    let other = ClickSample {
        timestamp: 1_100,
        x: 320 + DOUBLE_CLICK_RADIUS_FRAME_PX + 1,
        y: 240,
    };

    assert!(
        !is_double_click(Some(press), other, 1),
        "a press a cell away is not a repeat"
    );
    assert!(
        is_double_click(
            Some(press),
            ClickSample {
                timestamp: 1_100,
                x: 320 + DOUBLE_CLICK_RADIUS_FRAME_PX,
                y: 240
            },
            1
        ),
        "a press inside the radius is a repeat"
    );
}

/// `Cursor_ComputeScale` (`cursor.cpp:360-384`): the hardware cursor follows the
/// drawable/logical scale of the frame, the smaller axis (letterbox) winning.
#[test]
fn the_hardware_cursor_scales_with_the_presentation() {
    use super::state::cursor_presentation_scale;

    assert_eq!(cursor_presentation_scale((640, 480), (640, 480)), 1.0);
    assert_eq!(cursor_presentation_scale((640, 480), (1280, 960)), 2.0);
    // 640×480 fitted into 1600×900: height-limited, 1.875.
    assert!((cursor_presentation_scale((640, 480), (1600, 900)) - 1.875).abs() < f32::EPSILON);
    assert_eq!(cursor_presentation_scale((640, 480), (0, 0)), 1.0);
    assert_eq!(cursor_presentation_scale((0, 0), (1280, 960)), 1.0);
}

/// `Cursor_CreateScaledSurface` (`cursor.cpp:83-144`): nearest-neighbour
/// enlargement keeps every source pixel as a block and scales the hotspot with
/// the same factor.
#[test]
fn the_hardware_cursor_image_is_scaled_nearest_neighbour() {
    use super::state::{scale_cursor_coordinate, scale_cursor_rgba};

    let pixel = |value: u8| [value, value + 1, value + 2, 255];
    let mut rgba = Vec::new();

    for value in [10u8, 20, 30, 40] {
        rgba.extend_from_slice(&pixel(value));
    }

    let (scaled, width, height) = scale_cursor_rgba(&rgba, 2, 2, 2.0);
    assert_eq!((width, height), (4, 4));

    let at = |x: u32, y: u32| -> [u8; 4] {
        let offset = (y as usize * width as usize + x as usize) * 4;
        [
            scaled[offset],
            scaled[offset + 1],
            scaled[offset + 2],
            scaled[offset + 3],
        ]
    };

    assert_eq!(at(0, 0), pixel(10));
    assert_eq!(at(1, 0), pixel(10));
    assert_eq!(at(2, 0), pixel(20));
    assert_eq!(at(3, 1), pixel(20));
    assert_eq!(at(0, 2), pixel(30));
    assert_eq!(at(3, 3), pixel(40));
    assert_eq!(scale_cursor_coordinate(3, 2.0), 6);
    assert_eq!(scale_cursor_coordinate(3, 1.875), 6);
}
