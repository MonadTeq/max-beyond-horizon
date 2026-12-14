use super::*;

#[test]
fn pixel_perfect_is_scale_one_and_unchanged() {
    let scale = RenderScale::default();

    assert_eq!(scale, RenderScale::PixelPerfect);
    assert_eq!(scale.scale(), 1);
    assert!(!scale.is_hd());
    assert_eq!(scale.hd_scale(), None);
    assert_eq!(scale.render_size(), (640, 480));
    assert_eq!(scale.frame_size(), (640, 480));
    assert_eq!(scale.tile_pixels(), 64);
    assert_eq!(scale.filter(), FilterMode::Nearest);
}

#[test]
fn hd_scales_match_the_owner_decision() {
    for (scale, multiplier) in [(RenderScale::Hd2, 2), (RenderScale::Hd4, 4)] {
        assert_eq!(scale.scale(), multiplier);
        assert!(scale.is_hd());
        assert_eq!(scale.hd_scale(), Some(multiplier));
        assert_eq!(scale.render_size(), (640 * multiplier, 480 * multiplier));
        assert_eq!(
            scale.frame_size(),
            (640, 480),
            "the logical frame stays 640x480"
        );
        assert_eq!(scale.tile_pixels(), 64 * multiplier);
        assert_eq!(scale.filter(), FilterMode::PixelArt);
    }
}

#[test]
fn unsupported_scales_are_rejected() {
    assert_eq!(RenderScale::from_scale(1), Some(RenderScale::PixelPerfect));
    assert_eq!(RenderScale::from_scale(2), Some(RenderScale::Hd2));
    assert_eq!(RenderScale::from_scale(4), Some(RenderScale::Hd4));
    // The remaster ships x2/x4 only (owner decision); x3 and x0 are invalid.
    for scale in [0, 3, 5, 8, u32::MAX] {
        assert_eq!(RenderScale::from_scale(scale), None, "S={scale}");
    }
}

#[test]
fn filtering_is_global_per_mode() {
    // Guardrail 5: one filter for the whole frame, not per asset.
    assert_eq!(RenderScale::PixelPerfect.filter(), FilterMode::Nearest);
    assert_eq!(RenderScale::Hd2.filter(), FilterMode::PixelArt);
    assert_eq!(RenderScale::Hd4.filter(), FilterMode::PixelArt);
}

#[test]
fn the_presentation_filters_are_nearest_pixel_art_and_downscale_linear() {
    // Owner decisions: Linear is not an upscale presentation filter
    // (`scaling-quality.md`, 2026-11-28); it is reintroduced **only** for the
    // downscale `k < 1` super-sampling (2026-11-30). The enumeration is the
    // contract, so a wrong variant breaks this test.
    assert_eq!(
        FilterMode::ALL,
        [
            FilterMode::Nearest,
            FilterMode::PixelArt,
            FilterMode::Linear
        ]
    );
    assert_eq!(
        FilterMode::default(),
        FilterMode::Nearest,
        "the default (and the 1:1 path) must stay nearest"
    );
    assert_ne!(FilterMode::default(), FilterMode::PixelArt);
    assert_ne!(FilterMode::default(), FilterMode::Linear);
}

#[test]
fn a_downscale_always_uses_the_linear_filter() {
    // The single mapping both the Canvas path and the GPU blit consult.
    for scale in [
        RenderScale::PixelPerfect,
        RenderScale::Hd2,
        RenderScale::Hd4,
    ] {
        for filter in PresentationFilter::ALL {
            assert_eq!(
                FilterMode::for_presentation(scale, true, filter),
                FilterMode::Linear,
                "S={} downscale must be super-sampled whatever the user filter is",
                scale.scale()
            );
            let expected = if filter == PresentationFilter::Linear {
                FilterMode::Linear
            } else {
                scale.filter()
            };

            assert_eq!(
                FilterMode::for_presentation(scale, false, filter),
                expected,
                "S={} at k >= 1 maps the user filter {filter:?}",
                scale.scale()
            );
        }
    }
}

#[test]
fn the_presentation_filter_defaults_to_nearest_and_parses_both_names() {
    assert_eq!(PresentationFilter::default(), PresentationFilter::Nearest);
    assert!(PresentationFilter::parse_flag("nearest").is_ok());
    assert!(PresentationFilter::parse_flag(" Linear ").is_ok());
    assert_eq!(
        PresentationFilter::parse_flag("linear").expect("linear"),
        PresentationFilter::Linear
    );
    assert!(PresentationFilter::parse_flag("bilinear").is_err());
    assert_eq!(PresentationFilter::Nearest.label(), "nearest");
    assert_eq!(PresentationFilter::Linear.label(), "linear");
    assert!(!PresentationFilter::Nearest.is_linear());
    assert!(PresentationFilter::Linear.is_linear());
}

#[test]
fn the_user_linear_filter_is_opt_in_only() {
    // The pixel-perfect default and the HD pixel-art policy are unchanged at
    // k >= 1; only an explicit linear request (or a downscale) turns the blit
    // linear.
    assert_eq!(
        FilterMode::for_presentation(
            RenderScale::PixelPerfect,
            false,
            PresentationFilter::Nearest
        ),
        FilterMode::Nearest
    );
    assert_eq!(
        FilterMode::for_presentation(RenderScale::Hd2, false, PresentationFilter::Nearest),
        FilterMode::PixelArt
    );
    assert_eq!(
        FilterMode::for_presentation(RenderScale::PixelPerfect, false, PresentationFilter::Linear),
        FilterMode::Linear
    );
    assert_eq!(
        FilterMode::for_presentation(RenderScale::Hd2, false, PresentationFilter::Linear),
        FilterMode::Linear
    );
}

#[test]
fn every_render_scale_maps_to_its_filter() {
    // Table of the whole mapping: PixelPerfect -> Nearest (byte-for-byte 1:1),
    // Hd2/Hd4 -> PixelArt (even blocks at a fractional window scale k).
    for (scale, expected) in [
        (RenderScale::PixelPerfect, FilterMode::Nearest),
        (RenderScale::Hd2, FilterMode::PixelArt),
        (RenderScale::Hd4, FilterMode::PixelArt),
    ] {
        assert_eq!(
            scale.filter(),
            expected,
            "S={} must use {:?}",
            scale.scale(),
            expected
        );
    }
}

#[test]
fn filter_labels_are_distinct() {
    assert_eq!(FilterMode::Nearest.label(), "nearest");
    assert_eq!(FilterMode::PixelArt.label(), "pixel-art");
    assert_eq!(FilterMode::Linear.label(), "linear");
    assert_ne!(FilterMode::Nearest.label(), FilterMode::PixelArt.label());
    assert_ne!(FilterMode::Nearest.label(), FilterMode::Linear.label());
    assert_ne!(FilterMode::PixelArt.label(), FilterMode::Linear.label());
}

#[test]
fn labels_are_distinct() {
    let labels = [
        RenderScale::PixelPerfect.label(),
        RenderScale::Hd2.label(),
        RenderScale::Hd4.label(),
    ];

    assert_eq!(labels, ["pixel-perfect", "hd-2x", "hd-4x"]);
}

// ---------------------------------------------------------------------------
// PresentationMode (§R7 switch)
// ---------------------------------------------------------------------------

/// The **type** default is the reference pipeline: a caller with no
/// configuration gets `S = 1`. The launch default of the window is the same 1:1
/// (`max_app::settings::DEFAULT_RENDER_SCALE`); HD is explicit — the two are
/// deliberately separate.
#[test]
fn the_type_default_presentation_mode_is_pixel_perfect() {
    let mode = PresentationMode::default();

    assert_eq!(mode, PresentationMode::PixelPerfect);
    assert!(!mode.is_hd());
    assert_eq!(mode.label(), "pixel-perfect");
    // Even with an HD scale in hand the pixel-perfect mode never uses it.
    assert_eq!(
        mode.render_scale(RenderScale::Hd4),
        RenderScale::PixelPerfect
    );
}

#[test]
fn hd_mode_resolves_to_the_chosen_hd_scale() {
    let mode = PresentationMode::Hd;

    assert!(mode.is_hd());
    assert_eq!(mode.label(), "hd");
    assert_eq!(mode.render_scale(RenderScale::Hd2), RenderScale::Hd2);
    assert_eq!(mode.render_scale(RenderScale::Hd4), RenderScale::Hd4);
    // The default is the multiplier R0 measured as affordable (×2).
    assert_eq!(PresentationMode::DEFAULT_HD_SCALE, RenderScale::Hd2);
}

#[test]
fn cli_flags_select_the_mode_and_scale() {
    // No flag: the historical pipeline.
    assert_eq!(
        PresentationMode::from_flags(false, None),
        Ok((PresentationMode::PixelPerfect, RenderScale::PixelPerfect))
    );
    // `--hd` alone: the default HD scale.
    assert_eq!(
        PresentationMode::from_flags(true, None),
        Ok((PresentationMode::Hd, RenderScale::Hd2))
    );
    // `--hd --hd-scale N`.
    for (scale, expected) in [(2u32, RenderScale::Hd2), (4, RenderScale::Hd4)] {
        assert_eq!(
            PresentationMode::from_flags(true, Some(scale)),
            Ok((PresentationMode::Hd, expected)),
            "--hd-scale {scale}"
        );
        // `--hd-scale` implies HD: naming a multiplier asks for the HD mode.
        assert_eq!(
            PresentationMode::from_flags(false, Some(scale)),
            Ok((PresentationMode::Hd, expected)),
            "--hd-scale {scale} without --hd"
        );
    }
    // `--hd-scale 1` is the pixel-perfect mode through the same switch.
    assert_eq!(
        PresentationMode::from_flags(true, Some(1)),
        Ok((PresentationMode::PixelPerfect, RenderScale::PixelPerfect))
    );
}

#[test]
fn unsupported_cli_scales_are_rejected() {
    for scale in [0u32, 3, 5, 8, u32::MAX] {
        let error = PresentationMode::from_flags(true, Some(scale))
            .expect_err(&format!("S={scale} must be rejected"));

        assert_eq!(error, PresentationModeError::UnsupportedScale(scale));
        assert_eq!(error.scale(), scale);
        assert!(!error.to_string().is_empty());
    }
}

// ---------------------------------------------------------------------------
// AaMode (GPU anti-aliasing, gpu-aa-design.md)
// ---------------------------------------------------------------------------

#[test]
fn antialiasing_is_off_by_default() {
    let aa = AaMode::default();

    assert_eq!(aa, AaMode::Off);
    assert!(aa.is_off());
    assert!(!aa.is_on());
    assert_eq!(aa.label(), "off");
    assert_eq!(aa.menu_label(), "Off");
}

#[test]
fn the_owner_decision_modes_are_off_fxaa_smaa() {
    // Owner decision 2026-11-27: SSAA is replaced by a GPU AA mode, and the
    // flag is a clean break (`off`/`fxaa`/`smaa`).
    assert_eq!(AaMode::ALL, [AaMode::Off, AaMode::Fxaa, AaMode::Smaa]);
    assert!(AaMode::Fxaa.is_on());
    assert!(AaMode::Smaa.is_on());
    assert_eq!(AaMode::Fxaa.label(), "fxaa");
    assert_eq!(AaMode::Smaa.label(), "smaa");
    assert_eq!(AaMode::Fxaa.menu_label(), "FXAA");
    assert_eq!(AaMode::Smaa.menu_label(), "SMAA");
}

#[test]
fn the_cli_flag_accepts_the_three_names_case_insensitively() {
    for (value, expected) in [
        ("off", AaMode::Off),
        ("OFF", AaMode::Off),
        (" Off ", AaMode::Off),
        ("fxaa", AaMode::Fxaa),
        ("FXAA", AaMode::Fxaa),
        ("Fxaa", AaMode::Fxaa),
        ("smaa", AaMode::Smaa),
        ("SMAA", AaMode::Smaa),
    ] {
        assert_eq!(AaMode::parse_flag(value), Ok(expected), "{value:?}");
    }
}

#[test]
fn the_cli_flag_rejects_the_retired_multipliers() {
    // The SSAA multipliers are a clean break, not a silent alias.
    for value in ["0", "1", "2", "4", "3", "8", "16"] {
        let error = AaMode::parse_flag(value).expect_err("a retired multiplier");

        assert_eq!(
            error,
            AaModeError::InvalidFlag(value.to_string()),
            "{value}"
        );
        assert!(!error.to_string().is_empty());
    }
}

#[test]
fn the_cli_flag_rejects_unknown_words() {
    for value in ["", " ", "two", "aa-2x", "x2", "-2", "2x", "fxaa2"] {
        let error = AaMode::parse_flag(value).expect_err("not a mode");

        assert!(matches!(error, AaModeError::InvalidFlag(_)), "{value:?}");
    }
}

#[test]
fn the_flag_error_names_the_three_modes() {
    let message = AaMode::parse_flag("2")
        .expect_err("a retired multiplier")
        .to_string();

    assert!(message.contains("off"), "{message}");
    assert!(message.contains("fxaa"), "{message}");
    assert!(message.contains("smaa"), "{message}");
}
