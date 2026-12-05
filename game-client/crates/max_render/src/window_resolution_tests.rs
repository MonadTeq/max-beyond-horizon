//! Unit tests A1 of `window-resolutions.md`: the nine-target table **is** the
//! "largest `S` with `fit ≥ 1`" rule, the legacy alias stays hidden and the
//! parser accepts exactly the shipped spellings.

use super::*;

/// Window-resolutions.md §"Таблица", transcribed independently of the code:
/// (target, width, height, S, k, content width, content height, side bars).
///
/// The test checks the table against [`TargetResolution::render_scale`] and the
/// fractional geometry, so a change of the rule without the table (or the other
/// way round) fails.
const TABLE: [(TargetResolution, u32, u32, u32, (u32, u32), u32, u32, u32); 9] = [
    (TargetResolution::R640x480, 640, 480, 1, (1, 1), 640, 480, 0),
    (TargetResolution::R800x600, 800, 600, 1, (5, 4), 800, 600, 0),
    (
        TargetResolution::R1024x768,
        1024,
        768,
        1,
        (8, 5),
        1024,
        768,
        0,
    ),
    (
        TargetResolution::R1280x960,
        1280,
        960,
        2,
        (1, 1),
        1280,
        960,
        0,
    ),
    (
        TargetResolution::R1280x720,
        1280,
        720,
        1,
        (3, 2),
        960,
        720,
        160,
    ),
    (
        TargetResolution::R1366x768,
        1366,
        768,
        1,
        (8, 5),
        1024,
        768,
        171,
    ),
    (
        TargetResolution::R1600x900,
        1600,
        900,
        1,
        (15, 8),
        1200,
        900,
        200,
    ),
    (
        TargetResolution::R1920x1080,
        1920,
        1080,
        2,
        (9, 8),
        1440,
        1080,
        240,
    ),
    (
        TargetResolution::R1920x1440,
        1920,
        1440,
        2,
        (3, 2),
        1920,
        1440,
        0,
    ),
];

/// The rule of the design: the largest `S ∈ {1, 2, 4}` whose render frame
/// `640·S × 480·S` fits the window at least once.
fn rule_scale(width: u32, height: u32) -> u32 {
    [1u32, 2, 4]
        .into_iter()
        .filter(|scale| width >= FRAME_WIDTH * scale && height >= FRAME_HEIGHT * scale)
        .max()
        .expect("S = 1 always fits a non-empty target")
}

#[test]
fn the_table_is_the_largest_scale_that_fits_rule() {
    for (target, width, height, scale, _, _, _, _) in TABLE {
        assert_eq!(target.size(), (width, height), "{target:?}");
        assert_eq!(
            target.render_scale().scale(),
            rule_scale(width, height),
            "{target:?}: the table scale and the fit rule disagree"
        );
        assert_eq!(target.render_scale().scale(), scale, "{target:?}");
        assert_eq!(
            target.render_size(),
            (FRAME_WIDTH * scale, FRAME_HEIGHT * scale),
            "{target:?}"
        );
    }
}

#[test]
fn the_table_content_and_bars_follow_the_aspect_ratio() {
    use crate::frame_scale::FractionalFrameScale;

    for (target, width, height, scale, (k_num, k_den), content_w, content_h, bars) in TABLE {
        // `k` of the table is the uniform scale of the **render frame**:
        // content = 640·S·k × 480·S·k.
        let expected_content = (
            ((FRAME_WIDTH * scale) as u64 * k_num as u64 / k_den as u64) as u32,
            ((FRAME_HEIGHT * scale) as u64 * k_num as u64 / k_den as u64) as u32,
        );
        assert_eq!(
            (content_w, content_h),
            expected_content,
            "{target:?}: k does not describe the content size"
        );

        let render = target.render_size();
        let layout = FractionalFrameScale::fit(width, height, render.0, render.1);
        let rect = layout.content_rect();

        assert_eq!(
            (rect.width, rect.height),
            (content_w as i32, content_h as i32),
            "{target:?}"
        );
        assert_eq!(rect.ulx, bars as i32, "{target:?}: left bar");
        assert_eq!(rect.uly, 0, "{target:?}: a 4:3 frame has no top bar");
        assert_eq!(
            (rect.ulx + rect.width) as u32 + bars,
            width,
            "{target:?}: the layout is centred"
        );
        assert_eq!(rect.height as u32, height, "{target:?}");
    }
}

#[test]
fn the_nine_targets_are_unique_and_ordered_as_the_table() {
    assert_eq!(TargetResolution::ALL.len(), TargetResolution::COUNT);
    assert_eq!(TargetResolution::COUNT, 9);

    let mut labels: Vec<&str> = TargetResolution::ALL
        .iter()
        .map(|target| target.label())
        .collect();
    labels.sort_unstable();
    labels.dedup();
    assert_eq!(labels.len(), 9, "the dialog captions must be unique");

    let table_order: Vec<TargetResolution> = TABLE.iter().map(|row| row.0).collect();
    assert_eq!(TargetResolution::ALL.to_vec(), table_order);

    for target in TargetResolution::ALL {
        assert_eq!(
            TargetResolution::from_size(target.width(), target.height()),
            Some(target)
        );
        assert_eq!(TargetResolution::parse(target.label()), Ok(target));
        assert!(!target.is_legacy(), "{target:?} is a standard target");
    }
}

#[test]
fn the_wide_targets_are_the_letterboxed_ones() {
    for (target, _, _, _, _, _, _, bars) in TABLE {
        assert_eq!(target.is_wide(), bars > 0, "{target:?}");
        assert_eq!(
            target.width() * 3 > target.height() * 4,
            bars > 0,
            "{target:?}"
        );
    }

    // The five 4:3 targets fill the window, the four 16:9 ones get side bars.
    let wide = TargetResolution::ALL
        .iter()
        .filter(|target| target.is_wide())
        .count();
    assert_eq!(wide, 4);
}

#[test]
fn the_legacy_2560x1920_alias_is_hidden_but_parsed() {
    let legacy = TargetResolution::Legacy2560x1920;

    assert!(legacy.is_legacy());
    assert!(!TargetResolution::ALL.contains(&legacy));
    assert_eq!(legacy.size(), (2560, 1920));
    assert_eq!(legacy.render_scale(), RenderScale::Hd4);
    assert_eq!(legacy.render_size(), (2560, 1920));
    assert!(!legacy.is_wide());
    assert_eq!(TargetResolution::parse("2560x1920"), Ok(legacy));
    assert_eq!(TargetResolution::from_size(2560, 1920), Some(legacy));
    assert_eq!(TargetResolution::Legacy2560x1920.label(), "2560x1920");
}

#[test]
fn the_parser_accepts_the_documented_spellings_and_rejects_everything_else() {
    for value in ["1280x960", " 1280X960 ", "1280×960", "\t1920x1080\n"] {
        let target = TargetResolution::parse(value).expect("a documented spelling");
        assert_eq!(
            target.size(),
            if value.contains("1920") {
                (1920, 1080)
            } else {
                (1280, 960)
            },
            "{value:?}"
        );
    }

    for value in [
        "",
        " ",
        "640",
        "640x",
        "x480",
        "abc",
        "1280x1024",
        "1024x720",
        "1920x1200",
        "0x0",
        "640x480x",
        "-640x480",
        "640.0x480",
    ] {
        let error = TargetResolution::parse(value).expect_err("not a shipped window target");
        assert_eq!(error.value(), value.trim(), "{value:?}");
        assert!(error.to_string().contains("640x480"), "{error}");
        assert!(error.to_string().contains("2560x1920"), "{error}");
    }
}

#[test]
fn a_bare_render_scale_maps_to_the_historical_window() {
    assert_eq!(
        TargetResolution::for_render_scale(RenderScale::PixelPerfect),
        TargetResolution::R640x480
    );
    assert_eq!(
        TargetResolution::for_render_scale(RenderScale::Hd2),
        TargetResolution::R1280x960
    );
    assert_eq!(
        TargetResolution::for_render_scale(RenderScale::Hd4),
        TargetResolution::Legacy2560x1920
    );
}

#[test]
fn every_target_fits_its_render_frame_at_least_once() {
    // The rule guarantees `content >= render frame`: the fractional fit never
    // downscales (`k < 1` is not a supported phase).
    for target in TargetResolution::ALL
        .into_iter()
        .chain([TargetResolution::Legacy2560x1920])
    {
        let render = target.render_size();
        assert!(
            target.width() >= render.0 && target.height() >= render.1,
            "{target:?}"
        );
    }
}
