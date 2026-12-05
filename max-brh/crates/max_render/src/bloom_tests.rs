//! Unit tests of the pure bloom layer (`bloom-design.md` §2.3, §3.2, §6).
//!
//! The emissive test, the Gaussian parameters and the uniform blocks are exactly
//! the values `shaders/bloom_*.frag` uses, so the tests here are the mirror that
//! keeps the shader constants and Rust from drifting apart — the same role the
//! LUT const-asserts play in `gpu_present`.

use super::*;

/// The emissive set accepts the bright phases and nothing else.
#[test]
fn the_emissive_set_accepts_only_the_bright_phases() {
    // Bright phases of the factory light cycles (21-24 and 17-20).
    assert!(
        BloomSettings::is_emissive(BLOOM_FIRE_RGB),
        "the orange lamp is a factory light"
    );
    assert!(
        BloomSettings::is_emissive(BLOOM_TEAL_RGB),
        "the power-station window is a factory light"
    );

    // The ±3 tolerance absorbs a rounding step on either side of every channel.
    for delta in 0..=BLOOM_EPS_BYTES {
        for channel in 0..3 {
            for color in [BLOOM_FIRE_RGB, BLOOM_TEAL_RGB] {
                let mut shifted = color;
                shifted[channel] = shifted[channel].saturating_add(delta);
                assert!(
                    BloomSettings::is_emissive(shifted),
                    "{color:?} +{delta} on channel {channel} must stay emissive"
                );

                let mut shifted = color;
                shifted[channel] = shifted[channel].saturating_sub(delta);
                assert!(
                    BloomSettings::is_emissive(shifted),
                    "{color:?} -{delta} on channel {channel} must stay emissive"
                );
            }
        }
    }

    // One step beyond the tolerance is a different colour.
    assert!(!BloomSettings::is_emissive([180, 100, BLOOM_EPS_BYTES + 1]));
    assert!(!BloomSettings::is_emissive([
        BLOOM_TEAL_RGB[0] + BLOOM_EPS_BYTES + 1,
        BLOOM_TEAL_RGB[1],
        BLOOM_TEAL_RGB[2]
    ]));
}

/// Every colour that must **not** glow: dark phases, the smoke range, the shot
/// flash, the beacons, the water palettes, the UI and the terrain.
#[test]
fn the_emissive_set_rejects_dark_phases_smoke_and_the_other_cycles() {
    let rejected: &[([u8; 3], &str)] = &[
        // Dark phases of the two light cycles.
        ([72, 56, 36], "dark phase of the lamp cycle"),
        ([40, 60, 72], "slate phase of the teal cycle"),
        ([12, 12, 12], "black pause of the cycles"),
        // The six smoke shades of cycles 25-30.
        ([12, 12, 12], "smoke 25"),
        ([24, 24, 24], "smoke 26"),
        ([36, 36, 36], "smoke 27"),
        ([48, 48, 48], "smoke 28"),
        ([60, 60, 60], "smoke 29"),
        ([72, 72, 72], "smoke 30a"),
        ([84, 80, 80], "smoke 30b"),
        // Slot 31: the shot flash, never present in a building frame.
        ([0, 252, 0], "shot flash bright"),
        ([0, 124, 0], "shot flash dark"),
        // Beacons (13-16) and the clan glow (9-12): not factory lights.
        ([252, 252, 156], "mine beacon"),
        ([232, 48, 48], "red beacon"),
        ([200, 200, 252], "blue glow"),
        // Water palettes measured in `bloom-design.md` §2.2.
        ([136, 84, 40], "GREEN_1 water"),
        ([76, 124, 160], "SNOW_1 water"),
        // UI chrome and plain terrain.
        ([0, 0, 0], "black"),
        ([255, 255, 255], "white text"),
        ([252, 252, 252], "bright UI cell"),
        ([128, 128, 128], "grey"),
        // Near misses that a channel-ratio rule would have caught.
        ([180, 100, 4], "almost the lamp colour"),
        ([20, 96, 136], "almost the window colour"),
        ([96, 20, 0], "red-ish, not the lamp"),
    ];

    for (rgb, what) in rejected {
        assert!(
            !BloomSettings::is_emissive(*rgb),
            "{what} {rgb:?} must not be in the emissive set"
        );
    }
}

/// The emissive tolerance is the documented 3/255, and the mask reads the
/// pre-anti-aliasing frame in the same normalised space.
#[test]
fn the_emissive_tolerance_is_three_8bit_steps() {
    assert_eq!(BLOOM_EPS_BYTES, 3);
    assert!((BLOOM_EPS - 3.0 / 255.0).abs() < f32::EPSILON);
    assert_eq!(BLOOM_FIRE_RGB, [180, 100, 0]);
    assert_eq!(BLOOM_TEAL_RGB, [20, 96, 132]);
}

/// `off` is the default and the documented 50 % / 2 px; `on` validates its
/// arguments instead of clamping them.
#[test]
fn the_settings_default_to_off_with_the_documented_strength_and_radius() {
    let off = BloomSettings::default();

    assert_eq!(off, BloomSettings::off());
    assert!(!off.enabled);
    assert!(off.is_off());
    assert!(!off.is_on());
    assert_eq!(off.intensity_percent, 50);
    assert_eq!(off.radius, 2);
    assert_eq!(off.label(), BLOOM_OFF);

    let on = BloomSettings::on(50, 2).expect("50 %/2 px is the documented pair");
    assert!(on.enabled && on.is_on());
    assert_eq!(on.label(), BLOOM_ON);

    // Out of range is `None`: the caller reports a launch error, never a clamp.
    assert_eq!(BloomSettings::on(101, 2), None);
    assert_eq!(BloomSettings::on(50, 0), None);
    assert_eq!(BloomSettings::on(50, 5), None);

    // The accepted edges.
    assert!(BloomSettings::on(0, 1).is_some());
    assert!(BloomSettings::on(100, 4).is_some());

    // `intensity = 0` runs no pass even though the switch is on.
    let zero = BloomSettings::on(0, 2).expect("0 % is a legal intensity");
    assert!(zero.enabled);
    assert!(zero.is_off(), "0 % is the same work as off");
}

/// `bloom` and `aa` share the rule: `S = 1` forces the effect off.
#[test]
fn the_pixel_perfect_scale_forces_the_effect_off() {
    let on = BloomSettings::on(75, 3).expect("in range");

    assert_eq!(
        on.for_scale(RenderScale::PixelPerfect),
        BloomSettings::off()
    );
    assert_eq!(on.for_scale(RenderScale::Hd2), on);
    assert_eq!(on.for_scale(RenderScale::Hd4), on);

    // A `Setup` toggle keeps the strength and the radius.
    let off = on.with_enabled(false);
    assert_eq!((off.intensity_percent, off.radius), (75, 3));
    assert!(off.is_off());
    assert_eq!(off.with_enabled(true), on);
}

/// The glow selects the GPU output path even at `aa = Off`; the Canvas path is
/// only `aa = Off` **and** `bloom = off`.
#[test]
fn the_glow_keeps_the_gpu_path_at_aa_off() {
    let off = BloomSettings::off();
    let on = BloomSettings::on(50, 2).expect("in range");

    assert!(!off.forces_gpu_path(AaMode::Off));
    assert!(off.forces_gpu_path(AaMode::Fxaa));
    assert!(off.forces_gpu_path(AaMode::Smaa));
    assert!(
        on.forces_gpu_path(AaMode::Off),
        "glow alone runs on the GPU"
    );
    assert!(on.forces_gpu_path(AaMode::Smaa));
}

/// The blur parameters follow the documented table: sigma in quarter texels and
/// `2·ceil(3σ)+1` taps, clamped at 25.
#[test]
fn the_gaussian_follows_the_radius_and_the_scale() {
    // σ = radius·S/4, rounded up to the quarter grid floors at 0.5.
    let cases: &[(u8, u32, f32, u32)] = &[
        (1, 2, 0.5, 5),
        (2, 2, 1.0, 7),
        (3, 2, 1.5, 11),
        (4, 2, 2.0, 13),
        (1, 4, 1.0, 7),
        (2, 4, 2.0, 13),
        (3, 4, 3.0, 19),
        (4, 4, 4.0, 25),
    ];

    for (radius, scale, sigma, taps) in cases {
        let bloom = BloomSettings::on(50, *radius).expect("in range");

        assert!(
            (bloom.sigma(*scale) - sigma).abs() < 1e-6,
            "radius {radius} at S={scale}: sigma {} != {sigma}",
            bloom.sigma(*scale)
        );
        assert_eq!(
            bloom.taps(*scale),
            *taps,
            "radius {radius} at S={scale}: taps"
        );
        assert_eq!(bloom.taps(*scale) % 2, 1, "the kernel keeps its centre tap");
        assert!(bloom.taps(*scale) <= BLOOM_MAX_TAPS);
    }

    // The documented pairs of §3.2 in words: radius 2 is 7 taps at S = 2 and
    // 13 at S = 4, so the halo has one visual size; radius 4 at S = 4 is the
    // bounded worst case.
    let radius_two = BloomSettings::on(50, 2).expect("in range");
    assert_eq!(radius_two.taps(2), 7);
    assert_eq!(radius_two.taps(4), 13);
    assert_eq!(BloomSettings::on(50, 4).expect("in range").taps(4), 25);

    // σ stays above the 0.5 floor at every accepted radius/scale.
    for radius in BLOOM_RADIUS_CHOICES {
        let bloom = BloomSettings::on(50, radius).expect("in range");
        for scale in [2, 4] {
            assert!(bloom.sigma(scale) >= 0.5);
        }
    }
}

/// The uniform blocks match the std140 sizes the shaders declare: 32 bytes for
/// the blur and 16 for the composite.
#[test]
fn the_uniform_blocks_have_the_std140_sizes() {
    assert_eq!(std::mem::size_of::<BlurParams>(), BLUR_PARAMS_BYTES);
    assert_eq!(BLUR_PARAMS_BYTES, 32);
    assert_eq!(
        std::mem::size_of::<BloomCompositeParams>(),
        BLOOM_COMPOSITE_PARAMS_BYTES
    );
    assert_eq!(BLOOM_COMPOSITE_PARAMS_BYTES, 16);

    // Member offsets of the std140 layout: vec2, vec2, float, int, padding.
    let blur = BloomSettings::on(50, 2)
        .expect("in range")
        .blur_params((1280, 960), 2, [1.0, 0.0]);
    assert_eq!(blur.texel, [4.0 / 1280.0, 4.0 / 960.0]);
    assert_eq!(blur.direction, [1.0, 0.0]);
    assert_eq!(blur.sigma, 1.0);
    assert_eq!(blur.taps, 7);
    assert_eq!(blur.padding, [0.0; 2]);
}

/// The composite uniform carries the strength as `percent / 100 × halo gain`.
#[test]
fn the_composite_carries_the_intensity_as_a_fraction() {
    for percent in [0u8, 25, 50, 75, 100] {
        let bloom = BloomSettings::on(percent, 2).expect("in range");
        let params = bloom.composite_params();
        let expected = f32::from(percent) / 100.0 * super::BLOOM_HALO_GAIN;

        assert!(
            (params.intensity - expected).abs() < 1e-6,
            "{percent}%: {} != {expected}",
            params.intensity
        );
        assert_eq!(params.padding, [0.0; 3]);
    }

    // The gain compensates the normalised Gaussian's attenuation of a point
    // light (measured 0.6/255 without it), so 100 % is not a 1.0 uniform.
    assert!(super::BLOOM_HALO_GAIN > 1.0);
    assert_eq!(
        BloomSettings::on(100, 2).expect("in range").intensity(),
        super::BLOOM_HALO_GAIN
    );

    // The default block of a file without the keys is the 50 % of `off()`.
    assert!(
        (BloomCompositeParams::default().intensity - 0.5 * super::BLOOM_HALO_GAIN).abs() < 1e-6,
        "the documented default strength is 50 %"
    );
}

/// The masks are a quarter of the frame, at least one texel, and the transient
/// VRAM number is the documented one (5.5 MiB at `S = 2`, 22.1 at `S = 4`).
#[test]
fn the_masks_are_a_quarter_of_the_frame() {
    assert_eq!(BloomSettings::mask_size((1280, 960)), (320, 240));
    assert_eq!(BloomSettings::mask_size((2560, 1920)), (640, 480));
    assert_eq!(BloomSettings::mask_size((4, 4)), (1, 1));
    assert_eq!(
        BloomSettings::mask_size((0, 0)),
        (1, 1),
        "never a zero target"
    );

    let hd2 = BloomSettings::target_bytes((1280, 960));
    let hd4 = BloomSettings::target_bytes((2560, 1920));

    assert_eq!(hd2, 320 * 240 * 4 * 2 + 1280 * 960 * 4);
    assert_eq!(hd4, 640 * 480 * 4 * 2 + 2560 * 1920 * 4);
    // The design's table, rounded to MiB: +5.5 MiB at S = 2, +22.1 at S = 4.
    assert_eq!(hd2, 5_529_600);
    assert!((hd2 as f64 / (1024.0 * 1024.0) - 5.27).abs() < 0.05);
    assert_eq!(hd4, 22_118_400);
    assert!((hd4 as f64 / (1024.0 * 1024.0) - 21.09).abs() < 0.1);
}

/// `display.bloom` / `--bloom` accepts only the two documented tokens.
#[test]
fn the_flag_parses_off_and_on() {
    assert_eq!(BloomSettings::parse_flag("off"), Ok(false));
    assert_eq!(BloomSettings::parse_flag("on"), Ok(true));
    assert_eq!(BloomSettings::parse_flag("ON"), Ok(true));
    assert_eq!(BloomSettings::parse_flag(" Off "), Ok(false));

    for rejected in ["0", "1", "true", "yes", "glow", ""] {
        let error = BloomSettings::parse_flag(rejected).expect_err("not a token");

        assert_eq!(
            error,
            BloomFlagError::InvalidFlag(rejected.trim().to_string())
        );
        assert!(error.to_string().contains("off"), "{error}");
        assert!(error.to_string().contains("on"), "{error}");
    }
}

/// The `Setup` dialog cells are the documented percentages and radii.
#[test]
fn the_dialog_choices_are_the_documented_ones() {
    assert_eq!(BLOOM_INTENSITY_CHOICES, [25, 50, 75, 100]);
    assert_eq!(BLOOM_RADIUS_CHOICES, [1, 2, 3, 4]);
    assert!(BLOOM_INTENSITY_CHOICES.contains(&DEFAULT_BLOOM_INTENSITY));
    assert!(BLOOM_RADIUS_CHOICES.contains(&DEFAULT_BLOOM_RADIUS));
    assert_eq!(BLOOM_PASSES, 4, "bright, blur H, blur V, composite");
}
