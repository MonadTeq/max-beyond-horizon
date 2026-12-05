//! Unit tests of the adaptive render-scale rule (`adaptive-scale.md`).
//!
//! The property is the owner's rule itself: the largest automatic
//! `S ∈ {1, 2}` whose render frame covers the 4:3 content area at `k <= 1`
//! while staying under the exclusive twice-the-content bound, so the final blit
//! is 1:1 or a downscale; a window outside that range falls back to the
//! multiplier closest to 1 and the answer is never the CPU-unplayable `S = 4`.

use super::*;
use crate::render_scale::HD_SCALE_X4;

/// Frame size of the chosen multiplier.
fn chosen_frame(scale: RenderScale) -> (u32, u32) {
    let factor = scale.scale();

    (FRAME_WIDTH * factor, FRAME_HEIGHT * factor)
}

#[test]
fn the_owner_examples_pick_the_documented_multiplier() {
    // Content areas directly (the rule's input). A large window is served by
    // the ×2 frame (upscaled) because the automatic rule is capped at S = 2.
    for (content_w, content_h, expected) in [
        (640, 480, 1),
        (1024, 768, 2),
        (1280, 960, 2),
        (1440, 1080, 2),
        (1920, 1440, 2),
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
        (1920, 1080, 2),
        (2560, 1440, 2),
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
    // 1280×960 is the owner's 1:1 example: the automatic top multiplier (×2)
    // is exactly 1:1 there and wins over the smaller frame.
    assert_eq!(adaptive_scale(1280, 960), RenderScale::Hd2);

    // The base frame: a 640×480 window keeps S = 1 even though the ×2 frame
    // covers it exactly.
    assert_eq!(adaptive_scale(640, 480), RenderScale::PixelPerfect);
    assert_eq!(adaptive_scale(641, 481), RenderScale::Hd2);
}

#[test]
fn the_largest_covering_multiplier_wins() {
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

    // Larger than the ×2 frame: the largest automatic multiplier keeps the
    // upscale minimal. ×4 is never chosen automatically (CPU budget).
    for (content_w, content_h) in [(1500, 1000), (2560, 1920), (3000, 2000), (3840, 2160)] {
        assert_eq!(
            adaptive_scale(content_w, content_h),
            RenderScale::Hd2,
            "content {content_w}x{content_h}"
        );
    }

    // A 4K drawable: its 2880×2160 content area is over the ×2 frame.
    assert_eq!(
        adaptive_scale_for_window(3840, 2160),
        RenderScale::Hd2,
        "4K fullscreen"
    );
}

#[test]
fn a_1440p_fullscreen_is_served_by_the_x2_frame() {
    // The regression case of 2026-11-30: the rule climbed to ×4 here, which
    // rendered at ~15 fps and made the whole picture jerky.
    assert_eq!(adaptive_scale_for_window(2560, 1440), RenderScale::Hd2);
    assert_eq!(adaptive_scale_for_window(1920, 1080), RenderScale::Hd2);
}

#[test]
fn the_automatic_rule_never_exceeds_the_cpu_budget() {
    assert_eq!(ADAPTIVE_MAX_SCALE, HD_SCALE_X2);
    assert!(
        !ADAPTIVE_SCALES.contains(&HD_SCALE_X4),
        "×4 is an explicit choice, not an automatic one"
    );

    for content_w in (0..=8000).step_by(97) {
        for content_h in (0..=6000).step_by(89) {
            let chosen = adaptive_scale(content_w, content_h);
            assert_ne!(
                chosen,
                RenderScale::Hd4,
                "content {content_w}x{content_h} must not pick ×4"
            );
            assert!(chosen.scale() <= ADAPTIVE_MAX_SCALE);
        }
    }

    // The explicit path still offers ×4 (`--hd-scale 4`, `display.scale: 4`).
    assert_eq!(RenderScale::from_scale(4), Some(RenderScale::Hd4));
}

#[test]
fn wide_windows_are_judged_by_their_four_by_three_content() {
    // 16:9 and 16:10 targets: the content is height-limited, so the rule sees
    // the same area as the explicit-target table, but prefers supersampling.
    for (window_w, window_h, content_w, content_h, expected) in [
        (1366, 768, 1024, 768, 2),
        (1280, 720, 960, 720, 2),
        (1600, 900, 1200, 900, 2),
        (1920, 1080, 1440, 1080, 2),
        (2560, 1080, 1440, 1080, 2),
        (2560, 1600, 2133, 1600, 2),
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
                        matches!(chosen, RenderScale::PixelPerfect | RenderScale::Hd2),
                        "{content_w}x{content_h}: the fallback must stay at the automatic extremes"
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
