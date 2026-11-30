//! Unit tests of the adaptive render-scale rule (`adaptive-scale.md`).
//!
//! The property is the owner's rule itself: the largest `S ∈ {1, 2, 4}` whose
//! render frame covers the 4:3 content area at `k <= 1` while staying under the
//! exclusive twice-the-content bound, so the final blit is 1:1 or a downscale.

use super::*;

/// Frame size of the chosen multiplier.
fn chosen_frame(scale: RenderScale) -> (u32, u32) {
    let factor = scale.scale();

    (FRAME_WIDTH * factor, FRAME_HEIGHT * factor)
}

#[test]
fn the_owner_examples_pick_the_documented_multiplier() {
    // Content areas directly (the rule's input).
    for (content_w, content_h, expected) in [
        (640, 480, 1),
        (1024, 768, 2),
        (1280, 960, 2),
        (1440, 1080, 4),
        (1920, 1440, 4),
    ] {
        assert_eq!(
            adaptive_scale(content_w, content_h).scale(),
            expected,
            "content {content_w}x{content_h}"
        );
    }

    // The same through a drawable: a 16:9 window is judged by its 4:3 content.
    for (window_w, window_h, expected) in [
        (640, 480, 1),
        (1024, 768, 2),
        (1280, 960, 2),
        (1920, 1080, 4),
        (2560, 1440, 4),
    ] {
        assert_eq!(
            adaptive_scale_for_window(window_w, window_h).scale(),
            expected,
            "window {window_w}x{window_h}"
        );
    }
}

#[test]
fn the_twice_the_content_bound_is_exclusive() {
    // 1280×960 is the owner's 1:1 example: the ×4 frame is exactly twice the
    // content on both axes and the next multiplier down (×2, k = 1) wins.
    assert_eq!(adaptive_scale(1280, 960), RenderScale::Hd2);

    // One pixel past the boundary the ×4 frame is under the bound and covers.
    assert_eq!(adaptive_scale(1281, 961), RenderScale::Hd4);

    // The same boundary at the base frame: a 640×480 window keeps S = 1 even
    // though the ×2 frame covers it exactly.
    assert_eq!(adaptive_scale(640, 480), RenderScale::PixelPerfect);
    assert_eq!(adaptive_scale(641, 481), RenderScale::Hd2);
}

#[test]
fn the_largest_covering_multiplier_wins_over_the_smaller_frames() {
    // 1500×1000: ×2 does not cover the width, ×4 covers and is within budget.
    assert_eq!(adaptive_scale(1500, 1000), RenderScale::Hd4);
    // 1100×800: ×2 covers and is within budget (1280 < 2200, 960 < 1600).
    assert_eq!(adaptive_scale(1100, 800), RenderScale::Hd2);
    // 500×400: ×1 covers and is within budget (640 < 1000, 480 < 800); ×2
    // would be over budget (1280 >= 1000).
    assert_eq!(adaptive_scale(500, 400), RenderScale::PixelPerfect);
}

#[test]
fn a_window_without_a_matching_multiplier_falls_back_near_one_to_one() {
    // Under half the base frame: only downscales are possible, so S = 1.
    for (content_w, content_h) in [(320, 240), (200, 150), (1, 1), (0, 0)] {
        assert_eq!(
            adaptive_scale(content_w, content_h),
            RenderScale::PixelPerfect,
            "content {content_w}x{content_h}"
        );
    }

    // Larger than the ×4 frame: the largest multiplier keeps the upscale small.
    for (content_w, content_h) in [(3000, 2000), (3840, 2160), (6000, 3000)] {
        assert_eq!(
            adaptive_scale(content_w, content_h),
            RenderScale::Hd4,
            "content {content_w}x{content_h}"
        );
    }

    // A 4K drawable: its 2880×2160 content area is over the ×4 frame.
    assert_eq!(
        adaptive_scale_for_window(3840, 2160),
        RenderScale::Hd4,
        "4K fullscreen"
    );
}

#[test]
fn wide_windows_are_judged_by_their_four_by_three_content() {
    // 16:9 and 16:10 targets: the content is height-limited, so the rule sees
    // the same area as the explicit-target table, but prefers supersampling.
    for (window_w, window_h, content_w, content_h, expected) in [
        (1366, 768, 1024, 768, 2),
        (1280, 720, 960, 720, 2),
        (1600, 900, 1200, 900, 2),
        (1920, 1080, 1440, 1080, 4),
        (2560, 1080, 1440, 1080, 4),
        (2560, 1600, 2133, 1600, 4),
    ] {
        let layout = FractionalFrameScale::fit(window_w, window_h, FRAME_WIDTH, FRAME_HEIGHT);

        assert_eq!(
            layout.content_size(),
            (content_w, content_h),
            "{window_w}x{window_h}"
        );
        assert_eq!(
            adaptive_scale_for_window(window_w, window_h),
            adaptive_scale(content_w, content_h),
            "{window_w}x{window_h}"
        );
        assert_eq!(
            adaptive_scale_for_window(window_w, window_h).scale(),
            expected,
            "{window_w}x{window_h}"
        );
    }
}

#[test]
fn a_chosen_multiplier_covers_its_content_within_the_budget() {
    // The rule's two conditions, checked over a sweep of plausible windows: the
    // answer is the largest multiplier that satisfies both, or the documented
    // fallback when none does.
    for step in 0..=4u32 {
        for width in (320..=4000).step_by(137) {
            for height in (240..=2400).step_by(113) {
                let content_w = width + step;
                let content_h = height + step;
                let eligible = |scale: u32| {
                    let (frame_w, frame_h) = frame_size(scale);

                    u64::from(frame_w) >= u64::from(content_w)
                        && u64::from(frame_h) >= u64::from(content_h)
                        && u64::from(frame_w) < 2 * u64::from(content_w)
                        && u64::from(frame_h) < 2 * u64::from(content_h)
                };
                let expected = ADAPTIVE_SCALES.into_iter().find(|scale| eligible(*scale));
                let chosen = adaptive_scale(content_w, content_h);
                let (frame_w, frame_h) = chosen_frame(chosen);

                match expected {
                    Some(expected) => {
                        assert_eq!(chosen.scale(), expected, "{content_w}x{content_h}");
                        // The chosen answer itself satisfies both conditions.
                        assert!(
                            u64::from(frame_w) >= u64::from(content_w),
                            "{content_w}x{content_h}: S={} does not cover",
                            chosen.scale()
                        );
                        assert!(
                            u64::from(frame_w) < 2 * u64::from(content_w)
                                && u64::from(frame_h) < 2 * u64::from(content_h),
                            "{content_w}x{content_h}: S={} is over budget",
                            chosen.scale()
                        );
                    }
                    None => assert!(
                        matches!(chosen, RenderScale::PixelPerfect | RenderScale::Hd4),
                        "{content_w}x{content_h}: the fallback must stay at the extremes"
                    ),
                }
            }
        }
    }
}

#[test]
fn a_zero_sized_window_is_stable() {
    assert_eq!(
        adaptive_scale_for_window(0, 0),
        RenderScale::PixelPerfect,
        "a zero drawable keeps the smallest frame instead of panicking"
    );
}
