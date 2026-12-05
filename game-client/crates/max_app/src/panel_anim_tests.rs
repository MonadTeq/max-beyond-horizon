//! Unit tests of the `MenuLandingSequence` clock
//! (`origins/max-cpp-port/src/menulandingsequence.cpp`).
//!
//! The subject is the step math of the oracle: 12 frames, `239 / 12 = 19` px per
//! frame, `TIMER_FPS_TO_MS(24)` = 42 ms per frame, `OpenPanel` counting up and
//! `ClosePanel` counting down.

use super::*;

/// One step of the oracle's frame clock.
const STEP: f32 = PANEL_STEP_MS / 1000.0;

/// Advances `anim` by whole steps and returns the offset the frame shows.
fn step_offset(anim: &mut PanelAnimation) -> Option<i32> {
    anim.advance(STEP);

    anim.cover_offset()
}

#[test]
fn a_frame_without_a_started_animation_is_uncovered() {
    let anim = PanelAnimation::default();

    assert_eq!(anim.phase(), PanelPhase::Rest);
    assert_eq!(
        anim.cover_offset(),
        None,
        "the default frame is the interface"
    );
    // The point of the resting state: a static frame (`dt = 0`) must never draw
    // the plates, otherwise every golden 1:1 frame would change.
    assert_eq!(anim.step(), 0);
}

#[test]
fn the_step_geometry_matches_the_oracle() {
    // `image_1->GetHeight() / PANEL_STEP_COUNT` (`menulandingsequence.cpp:72`).
    assert_eq!(PANEL_STEP_PX, 19);
    assert_eq!(PANEL_STEP_COUNT, 12);
    // `TIMER_FPS_TO_MS(24)` (`timer.h:27`) is `(uint64_t)(1000/24 + 0.5f)` = 42.
    assert_eq!(PANEL_STEP_MS, 42.0);
    assert_eq!(PANEL_ANIMATION_MS, 504.0);
    // The plates travel 11 * 19 = 209 px in the 12th frame, not the full 239.
    assert_eq!((PANEL_STEP_COUNT - 1) as i32 * PANEL_STEP_PX, 209);
}

#[test]
fn open_panel_counts_up_from_the_covered_frame() {
    let mut anim = PanelAnimation::new();

    assert!(anim.open());
    assert_eq!(anim.phase(), PanelPhase::Opening);
    assert_eq!(
        anim.cover_offset(),
        Some(0),
        "`AnimateStep(0 * step_size)` — the panel is covered on the first frame"
    );

    for step in 1..PANEL_STEP_COUNT {
        assert_eq!(
            step_offset(&mut anim),
            Some(step as i32 * PANEL_STEP_PX),
            "`AnimateStep({step} * step_size)` (`menulandingsequence.cpp:121`)"
        );
        assert!(
            !anim.advance(0.0),
            "a zero frame time never finishes a phase"
        );
        assert_eq!(anim.phase(), PanelPhase::Opening);
    }

    // The 12th frame is held for its 42 ms as well, then the plates are dropped
    // (`menulandingsequence.cpp:124-138`).
    assert_eq!(anim.cover_offset(), Some(209));
    assert!(anim.advance(STEP), "12 * 42 ms finishes `OpenPanel`");
    assert_eq!(anim.phase(), PanelPhase::Open);
    assert_eq!(anim.cover_offset(), None);
}

#[test]
fn a_step_is_held_for_its_whole_frame_time() {
    let mut anim = PanelAnimation::new();

    anim.open();

    // 25 + 16 = 41 ms: still the first step — the oracle draws a step and only
    // then waits `TIMER_FPS_TO_MS(24)` (`menulandingsequence.cpp:105-109`).
    anim.advance(25.0 / 1000.0);
    anim.advance(16.0 / 1000.0);
    assert_eq!(anim.cover_offset(), Some(0));

    anim.advance(1.0 / 1000.0);
    assert_eq!(anim.cover_offset(), Some(PANEL_STEP_PX));
}

#[test]
fn close_panel_counts_down_to_the_covered_frame() {
    let mut anim = PanelAnimation::new();

    anim.open();
    anim.advance(PANEL_ANIMATION_MS / 1000.0);
    assert_eq!(anim.phase(), PanelPhase::Open);

    assert!(anim.close());
    assert_eq!(anim.phase(), PanelPhase::Closing);
    assert_eq!(
        anim.cover_offset(),
        Some(209),
        "`AnimateStep((12 - 1 - 0) * step_size)` (`menulandingsequence.cpp:152`)"
    );

    for step in 1..PANEL_STEP_COUNT {
        assert_eq!(
            step_offset(&mut anim),
            Some((PANEL_STEP_COUNT - 1 - step) as i32 * PANEL_STEP_PX)
        );
    }

    assert_eq!(anim.cover_offset(), Some(0));
    assert!(anim.advance(STEP));
    assert_eq!(anim.phase(), PanelPhase::Covered);
    assert_eq!(
        anim.cover_offset(),
        Some(0),
        "the plates rest over the interface: the panel is closed"
    );
}

#[test]
fn the_close_needs_an_fully_open_panel() {
    let mut anim = PanelAnimation::new();

    assert!(
        !anim.close(),
        "a panel that never opened is not closed again"
    );
    assert_eq!(anim.phase(), PanelPhase::Rest);

    anim.open();
    assert!(!anim.close(), "a running opening is not interrupted");
    assert_eq!(anim.phase(), PanelPhase::Opening);
}

#[test]
fn a_repeated_open_does_not_restart_the_animation() {
    let mut anim = PanelAnimation::new();

    assert!(anim.open());
    anim.advance(4.0 * STEP);
    assert_eq!(anim.cover_offset(), Some(4 * PANEL_STEP_PX));

    assert!(!anim.open(), "`OpenPanel` runs once per match start");
    assert_eq!(
        anim.cover_offset(),
        Some(4 * PANEL_STEP_PX),
        "a repeated trigger must not jump back to the covered frame"
    );
}

#[test]
fn a_zero_or_negative_frame_time_keeps_the_frame() {
    let mut anim = PanelAnimation::new();

    anim.open();

    for dt in [0.0f32, -0.5, f32::NAN, f32::INFINITY] {
        assert!(!anim.advance(dt));
        assert_eq!(anim.cover_offset(), Some(0), "dt = {dt}");
    }

    // A long frame (a slow machine, a minimized window) skips whole steps but
    // never overshoots the phase: `App` clamps the frame time to 250 ms anyway.
    anim.advance(0.25);
    assert_eq!(anim.cover_offset(), Some(5 * PANEL_STEP_PX));
}
