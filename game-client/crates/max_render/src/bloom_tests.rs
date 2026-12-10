//! Unit tests of the pure bloom layer (`bloom-design.md` §2-§6).
//!
//! The emissive tests, the Gaussian parameters and the uniform blocks are
//! exactly the values `shaders/bloom_*.frag` uses, so the tests here are the
//! mirror that keeps the shader constants and Rust from drifting apart — the
//! same role the LUT const-asserts play in `gpu_present`.

use super::*;

/// The factory-light set accepts the bright phases and nothing else.
#[test]
fn the_factory_set_accepts_only_the_bright_phases() {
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

/// Every colour that must **not** glow as a factory light: dark phases, the
/// smoke range, the shot flash, the beacons, the water palettes, the UI and the
/// terrain.
#[test]
fn the_factory_set_rejects_dark_phases_smoke_and_the_other_cycles() {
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
        // The other two classes are not factory lights.
        (BLOOM_FLASH_YELLOW_RGB, "pale-yellow flash"),
        (BLOOM_FUEL_RGB, "fuel green"),
    ];

    for (rgb, what) in rejected {
        assert!(
            !BloomSettings::is_emissive(*rgb),
            "{what} {rgb:?} must not be in the factory set"
        );
    }
}

/// The flash set accepts exactly the measured explosion/muzzle colours.
#[test]
fn the_flash_set_accepts_the_measured_flash_colours() {
    for color in BLOOM_FLASH_COLORS {
        assert!(
            BloomSettings::is_flash(color),
            "{color:?} is a measured flash colour"
        );

        for delta in 0..=BLOOM_EPS_BYTES {
            for channel in 0..3 {
                let mut shifted = color;
                shifted[channel] = shifted[channel].saturating_add(delta);
                assert!(
                    BloomSettings::is_flash(shifted),
                    "{color:?} +{delta} on channel {channel} must stay a flash"
                );
            }
        }
    }

    // One step beyond the tolerance is a different colour.
    assert!(!BloomSettings::is_flash([
        BLOOM_FLASH_YELLOW_RGB[0],
        BLOOM_FLASH_YELLOW_RGB[1],
        BLOOM_FLASH_YELLOW_RGB[2] + BLOOM_EPS_BYTES + 1
    ]));

    // The white/cream explosion core is deliberately excluded: white is also
    // the UI/text colour, so the halo must come from the yellow/orange rim.
    for rejected in [
        ([252, 252, 252], "white explosion core"),
        ([240, 220, 208], "cream explosion core"),
        ([252, 248, 244], "warm white explosion core"),
        ([255, 255, 255], "UI white"),
        (BLOOM_FIRE_RGB, "factory fire"),
        (BLOOM_TEAL_RGB, "factory teal"),
        (BLOOM_FUEL_RGB, "fuel green"),
        ([12, 12, 12], "smoke"),
        ([0, 0, 0], "black"),
    ] {
        assert!(
            !BloomSettings::is_flash(rejected.0),
            "{} {:?} must not be in the flash set",
            rejected.1,
            rejected.0
        );
    }
}

/// The fuel set accepts the measured bright strip greens and rejects the
/// shades that also occur elsewhere (darker green-team/panel colours).
#[test]
fn the_fuel_set_accepts_the_measured_strip_greens() {
    for color in BLOOM_FUEL_COLORS {
        assert!(
            BloomSettings::is_fuel(color),
            "{color:?} is a measured fuel-strip colour"
        );

        for delta in 0..=BLOOM_EPS_BYTES {
            for channel in 0..3 {
                let mut shifted = color;
                shifted[channel] = shifted[channel].saturating_add(delta);
                assert!(
                    BloomSettings::is_fuel(shifted),
                    "{color:?} +{delta} on channel {channel} must stay fuel"
                );
            }
        }
    }

    for rejected in [
        ([76, 144, 4], "green-team body"),
        ([64, 116, 4], "green-team body"),
        ([84, 144, 56], "darker fuel-bar shade (also a panel green)"),
        ([56, 80, 32], "dark fuel-bar shading"),
        ([60, 120, 20], "terrain green"),
        ([44, 92, 4], "terrain green"),
        (BLOOM_FIRE_RGB, "factory fire"),
        (BLOOM_TEAL_RGB, "factory teal"),
        (BLOOM_FLASH_YELLOW_RGB, "flash yellow"),
        ([255, 255, 255], "UI white"),
    ] {
        assert!(
            !BloomSettings::is_fuel(rejected.0),
            "{} {:?} must not be in the fuel set",
            rejected.1,
            rejected.0
        );
    }
}

/// The region gate of the mask: the UI hits measured on the real session frame
/// are outside the target zones and never seed the chain, while the targets
/// inside their zones still do. The colour sets stay unchanged — the region,
/// not a tighter tolerance, is what keeps the UI out (the UI has the same
/// palette slots at the runtime's `+3` expansion).
#[test]
fn the_mask_regions_keep_the_ui_out_and_the_targets_in() {
    let regions = BloomRegions::documented();

    assert_eq!(regions.map, crate::layout::MAIN_MAP);
    assert_eq!(regions.fuel[..3], crate::layout::ALLOC_FUEL_BARS);
    assert_eq!(regions.fuel[3], crate::layout::CARGO_BAR);
    assert_eq!(regions.fuel[4], crate::layout::XFER_FUEL_BAR);
    assert_eq!(regions.fuel.len(), BLOOM_FUEL_REGIONS);

    // The measured UI collisions of `build/cap-ingame-real-s2.png` (logical
    // pixels): the chrome highlight is the pale-yellow flash `+3`, the portrait
    // greens are the fuel/flash palette slots `+3`.
    let ui: &[([u8; 3], i32, i32, i32, &str)] = &[
        (
            [255, 255, 147],
            632,
            24,
            BLOOM_MASK_FLASH,
            "map-frame highlight",
        ),
        (
            [255, 255, 147],
            120,
            285,
            BLOOM_MASK_FLASH,
            "zoom-slider highlight",
        ),
        (
            [131, 187, 27],
            99,
            129,
            BLOOM_MASK_FACTORY,
            "portrait fuel green",
        ),
        ([23, 99, 135], 30, 123, BLOOM_MASK_FACTORY, "portrait teal"),
    ];

    for (rgb, x, y, mode, what) in ui {
        assert!(
            !BloomSettings::is_mask_hit(*mode, *rgb, *x, *y, &regions),
            "{what} {rgb:?} at ({x},{y}) must not glow"
        );

        // The colour itself is still in the set: only the region excludes it.
        let in_set = if *mode == BLOOM_MASK_FLASH {
            BloomSettings::is_flash(*rgb)
        } else {
            BloomSettings::is_emissive(*rgb) || BloomSettings::is_fuel(*rgb)
        };
        assert!(in_set, "{what} {rgb:?} is still an emissive colour");
    }

    // Factory lights and flashes inside the map content rect.
    for rgb in [BLOOM_FIRE_RGB, BLOOM_TEAL_RGB] {
        assert!(BloomSettings::is_mask_hit(
            BLOOM_MASK_FACTORY,
            rgb,
            300,
            300,
            &regions
        ));
    }
    for rgb in BLOOM_FLASH_COLORS {
        assert!(
            BloomSettings::is_mask_hit(BLOOM_MASK_FLASH, rgb, 300, 300, &regions),
            "{rgb:?} inside the map must be a flash"
        );
    }

    // The map rect is half-open: the last pixel passes its own centre.
    assert!(BloomSettings::is_mask_hit(
        BLOOM_MASK_FLASH,
        BLOOM_FLASH_LEMON_RGB,
        regions.map.ulx,
        regions.map.uly,
        &regions
    ));
    assert!(BloomSettings::is_mask_hit(
        BLOOM_MASK_FLASH,
        BLOOM_FLASH_LEMON_RGB,
        regions.map.lrx() - 1,
        regions.map.lry() - 1,
        &regions
    ));
    for (x, y) in [
        (regions.map.ulx - 1, regions.map.uly),
        (regions.map.lrx(), regions.map.lry() - 1),
        (regions.map.ulx, regions.map.lry()),
    ] {
        assert!(
            !BloomSettings::is_mask_hit(BLOOM_MASK_FLASH, BLOOM_FLASH_LEMON_RGB, x, y, &regions),
            "({x},{y}) is outside the map content rect"
        );
    }

    // Fuel targets: the three `BARFUEL` rows, the `VERTFUEL` cargo bar and the
    // `SMBRFUEL` X-FER bar.
    for (rgb, x, y) in [
        (BLOOM_FUEL_RGB, 200, 200),
        (BLOOM_FUEL_MID_RGB, 200, 240),
        (BLOOM_FUEL_HIGHLIGHT_RGB, 200, 280),
        (BLOOM_FUEL_RGB, 430, 350),
        (BLOOM_FUEL_RGB, 450, 255),
    ] {
        assert!(
            BloomSettings::is_mask_hit(BLOOM_MASK_FACTORY, rgb, x, y, &regions),
            "{rgb:?} at the fuel bar ({x},{y}) must glow"
        );
    }

    // The X-FER bar is half-open too; x=450 is outside the allocation bars and
    // the cargo bar, so only the X-FER bar can accept it.
    for (x, y) in [(450, 249), (450, 264)] {
        assert!(
            BloomSettings::is_mask_hit(BLOOM_MASK_FACTORY, BLOOM_FUEL_RGB, x, y, &regions),
            "({x},{y}) is inside the X-FER fuel bar"
        );
    }
    for (x, y) in [(450, 248), (450, 265), (516, 255)] {
        assert!(
            !BloomSettings::is_mask_hit(BLOOM_MASK_FACTORY, BLOOM_FUEL_RGB, x, y, &regions),
            "({x},{y}) is outside every fuel bar"
        );
    }

    // Fuel colours outside the bars: the gaps between the rows, the map, and
    // the portrait cells measured on the real frame.
    for (x, y) in [(200, 220), (300, 300), (450, 240), (60, 100), (99, 129)] {
        assert!(
            !BloomSettings::is_mask_hit(BLOOM_MASK_FACTORY, BLOOM_FUEL_RGB, x, y, &regions),
            "fuel colour at ({x},{y}) is outside every bar"
        );
    }

    // Even a fuel colour inside the map is not a factory light: the two zones
    // are exclusive per class.
    assert!(!BloomSettings::is_mask_hit(
        BLOOM_MASK_FACTORY,
        BLOOM_FUEL_RGB,
        regions.map.ulx + 1,
        regions.map.uly + 1,
        &regions
    ));

    // No region accepts a pixel.
    let none = BloomRegions::none();
    for (mode, rgb) in [
        (BLOOM_MASK_FACTORY, BLOOM_FIRE_RGB),
        (BLOOM_MASK_FACTORY, BLOOM_FUEL_RGB),
        (BLOOM_MASK_FLASH, BLOOM_FLASH_YELLOW_RGB),
    ] {
        assert!(!BloomSettings::is_mask_hit(mode, rgb, 200, 200, &none));
        assert!(!BloomSettings::is_mask_hit(mode, rgb, 430, 350, &none));
    }
}

/// The per-frame class gate empties only the group it disables: the app turns
/// the map classes off while a UI overlay is over the map and the fuel class on
/// only while a fuel-bar dialog is open (`bloom-design.md` §2.6).
#[test]
fn the_per_frame_class_gate_empties_only_its_group() {
    let all = BloomRegions::documented();

    assert_eq!(BloomRegions::for_frame(true, true), all);
    assert_eq!(BloomRegions::for_frame(false, false), BloomRegions::none());

    let map_only = BloomRegions::for_frame(true, false);
    assert_eq!(map_only.map, all.map);
    assert!(map_only.fuel.iter().all(|rect| rect.is_empty()));

    let fuel_only = BloomRegions::for_frame(false, true);
    assert!(fuel_only.map.is_empty());
    assert_eq!(fuel_only.fuel, all.fuel);

    assert!(BloomSettings::is_mask_hit(
        BLOOM_MASK_FLASH,
        BLOOM_FLASH_YELLOW_RGB,
        300,
        300,
        &map_only
    ));
    assert!(!BloomSettings::is_mask_hit(
        BLOOM_MASK_FACTORY,
        BLOOM_FUEL_RGB,
        200,
        200,
        &map_only
    ));
    assert!(!BloomSettings::is_mask_hit(
        BLOOM_MASK_FLASH,
        BLOOM_FLASH_YELLOW_RGB,
        300,
        300,
        &fuel_only
    ));
    assert!(BloomSettings::is_mask_hit(
        BLOOM_MASK_FACTORY,
        BLOOM_FUEL_RGB,
        200,
        200,
        &fuel_only
    ));
}

/// The emissive constants are the measured palette values; the sets are
/// pairwise disjoint by construction.
#[test]
fn the_emissive_constants_are_the_measured_ones() {
    assert_eq!(BLOOM_EPS_BYTES, 3);
    assert!((BLOOM_EPS - 3.0 / 255.0).abs() < f32::EPSILON);
    assert_eq!(BLOOM_FIRE_RGB, [180, 100, 0]);
    assert_eq!(BLOOM_TEAL_RGB, [20, 96, 132]);

    assert_eq!(
        BLOOM_FLASH_COLORS,
        [[252, 252, 144], [252, 252, 0], [252, 168, 0], [252, 68, 0]]
    );
    assert_eq!(
        BLOOM_FUEL_COLORS,
        [[108, 168, 12], [92, 156, 8], [128, 184, 24]]
    );
    assert_eq!(BLOOM_FUEL_RGB, BLOOM_FUEL_COLORS[0], "the halo tint");

    for factory in [BLOOM_FIRE_RGB, BLOOM_TEAL_RGB] {
        assert!(!BloomSettings::is_flash(factory));
        assert!(!BloomSettings::is_fuel(factory));
    }
    for flash in BLOOM_FLASH_COLORS {
        assert!(!BloomSettings::is_emissive(flash));
        assert!(!BloomSettings::is_fuel(flash));
    }
    for fuel in BLOOM_FUEL_COLORS {
        assert!(!BloomSettings::is_emissive(fuel));
        assert!(!BloomSettings::is_flash(fuel));
    }
}

/// `off` keeps the documented values for all three classes; `on` validates its
/// base arguments instead of clamping them and fills the class defaults.
#[test]
fn the_settings_defaults_and_validation() {
    let off = BloomSettings::default();

    assert_eq!(off, BloomSettings::off());
    assert!(!off.enabled);
    assert!(off.is_off());
    assert!(!off.is_on());
    assert_eq!(off.intensity_percent, 50);
    assert_eq!(off.radius, 2);
    assert_eq!(off.flash_intensity_percent, 80);
    assert_eq!(off.flash_radius, 3);
    assert_eq!(off.fuel_intensity_percent, 30);
    assert_eq!(off.label(), BLOOM_OFF);
    const {
        assert!(
            !DEFAULT_BLOOM_ENABLED,
            "the launch default is off (owner decision 2026-12-10)"
        )
    };

    let on = BloomSettings::on(50, 2).expect("50 %/2 px is the documented pair");
    assert!(on.enabled && on.is_on());
    assert_eq!(on.flash_intensity_percent, DEFAULT_BLOOM_FLASH_INTENSITY);
    assert_eq!(on.flash_radius, DEFAULT_BLOOM_FLASH_RADIUS);
    assert_eq!(on.fuel_intensity_percent, DEFAULT_BLOOM_FUEL_INTENSITY);
    assert!(
        on.flash_intensity() > on.intensity(),
        "the flash is the intensive class"
    );
    assert!(
        on.fuel_intensity() < on.intensity(),
        "the fuel glow is moderate"
    );
    assert_eq!(on.label(), BLOOM_ON);

    // Out of range is `None`: the caller reports a launch error, never a clamp.
    assert_eq!(BloomSettings::on(101, 2), None);
    assert_eq!(BloomSettings::on(50, 0), None);
    assert_eq!(BloomSettings::on(50, 5), None);
    assert_eq!(on.with_flash(101, 3), None);
    assert_eq!(on.with_flash(80, 0), None);
    assert_eq!(on.with_flash(80, 5), None);
    assert_eq!(on.with_fuel(101), None);

    // The accepted edges.
    assert!(BloomSettings::on(0, 1).is_some());
    assert!(BloomSettings::on(100, 4).is_some());
    assert!(on.with_flash(100, 4).is_some());
    assert!(on.with_fuel(100).is_some());

    // `intensity = 0` runs no pass even though the switch is on — unless
    // another class is still on.
    let zero = BloomSettings::on(0, 2).expect("0 % is a legal intensity");
    assert!(zero.enabled);
    assert!(zero.is_on(), "the flash/fuel defaults keep the chain alive");
    let all_zero = zero
        .with_flash(0, 2)
        .and_then(|settings| settings.with_fuel(0))
        .expect("in range");
    assert!(all_zero.enabled);
    assert!(
        all_zero.is_off(),
        "every class at 0 % is the same work as off"
    );

    // The per-class setters keep the other fields.
    let tuned = on
        .with_flash(100, 4)
        .and_then(|settings| settings.with_fuel(10))
        .expect("in range");
    assert_eq!((tuned.intensity_percent, tuned.radius), (50, 2));
    assert_eq!(
        (tuned.flash_intensity_percent, tuned.flash_radius),
        (100, 4)
    );
    assert_eq!(tuned.fuel_intensity_percent, 10);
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

    // A `Setup` toggle keeps the strengths and the radii.
    let off = on.with_enabled(false);
    assert_eq!((off.intensity_percent, off.radius), (75, 3));
    assert_eq!((off.flash_intensity_percent, off.flash_radius), (80, 3));
    assert_eq!(off.fuel_intensity_percent, 30);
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
/// `2·ceil(3σ)+1` taps, clamped at 25 — for the base and the flash chains.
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
        assert_eq!(
            bloom.sigma(*scale),
            BloomSettings::sigma_of(*radius, *scale)
        );
        assert_eq!(bloom.taps(*scale), BloomSettings::taps_of(*radius, *scale));
    }

    // The documented pairs of §3.2 in words: radius 2 is 7 taps at S = 2 and
    // 13 at S = 4, so the halo has one visual size; radius 4 at S = 4 is the
    // bounded worst case.
    let radius_two = BloomSettings::on(50, 2).expect("in range");
    assert_eq!(radius_two.taps(2), 7);
    assert_eq!(radius_two.taps(4), 13);
    assert_eq!(BloomSettings::on(50, 4).expect("in range").taps(4), 25);

    // The flash chain has its own, larger default radius (3 > 2).
    assert_eq!(radius_two.flash_radius, 3);
    assert_eq!(radius_two.flash_sigma(2), 1.5);
    assert_eq!(radius_two.flash_taps(2), 11);
    assert!(radius_two.flash_taps(2) > radius_two.taps(2));

    // σ stays above the 0.5 floor at every accepted radius/scale.
    for radius in BLOOM_RADIUS_CHOICES {
        let bloom = BloomSettings::on(50, radius).expect("in range");
        for scale in [2, 4] {
            assert!(bloom.sigma(scale) >= 0.5);
            assert!(bloom.flash_sigma(scale) >= 0.5);
        }
    }
}

/// The uniform blocks match the std140 sizes the shaders declare: 32 bytes for
/// the blur, 112 for the bright pass (4 ints + 6 vec4 rects) and 16 for the
/// composite.
#[test]
fn the_uniform_blocks_have_the_std140_sizes() {
    assert_eq!(std::mem::size_of::<BlurParams>(), BLUR_PARAMS_BYTES);
    assert_eq!(BLUR_PARAMS_BYTES, 32);
    assert_eq!(std::mem::size_of::<BrightParams>(), BRIGHT_PARAMS_BYTES);
    assert_eq!(BRIGHT_PARAMS_BYTES, 112);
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

    // The flash chain gets its own radius in the same block.
    let flash = BloomSettings::on(50, 2)
        .expect("in range")
        .flash_blur_params((1280, 960), 2, [0.0, 1.0]);
    assert_eq!(flash.sigma, 1.5);
    assert_eq!(flash.taps, 11);

    // The bright block carries the chain selector and the region lists.
    let regions = BloomRegions::documented();
    let bright = BloomSettings::on(50, 2)
        .expect("in range")
        .bright_params(BLOOM_MASK_FACTORY, &regions);
    assert_eq!(bright.mode, 0);
    assert_eq!(bright.map_rects, 1);
    assert_eq!(bright.fuel_rects, BLOOM_FUEL_REGIONS as i32);
    assert_eq!(bright.padding, 0);
    assert_eq!(bright.map[0], normalized_rect(crate::layout::MAIN_MAP));
    assert_eq!(
        bright.fuel[0],
        normalized_rect(crate::layout::ALLOC_FUEL_BARS[0])
    );
    assert_eq!(bright.fuel[3], normalized_rect(crate::layout::CARGO_BAR));
    assert_eq!(
        bright.fuel[BLOOM_FUEL_REGIONS - 1],
        normalized_rect(crate::layout::XFER_FUEL_BAR)
    );
    assert_eq!(BLOOM_MASK_FACTORY, 0);
    assert_eq!(BLOOM_MASK_FLASH, 1);
    assert_eq!(
        BloomSettings::on(50, 2)
            .expect("in range")
            .bright_params(BLOOM_MASK_FLASH, &regions)
            .mode,
        1
    );

    // No region accepts a pixel: the lists are disabled, not just empty.
    let none = BloomRegions::none();
    let no_region = BloomSettings::on(50, 2)
        .expect("in range")
        .bright_params(BLOOM_MASK_FLASH, &none);
    assert_eq!(no_region.map_rects, 0);
}

/// The composite uniform carries the three strengths as
/// `percent / 100 × halo gain`.
#[test]
fn the_composite_carries_the_three_intensities() {
    for percent in [0u8, 25, 50, 75, 100] {
        let bloom = BloomSettings::on(percent, 2).expect("in range");
        let params = bloom.composite_params();

        for (actual, expected) in [
            (
                params.intensity,
                f32::from(percent) / 100.0 * super::BLOOM_HALO_GAIN,
            ),
            (
                params.flash_intensity,
                f32::from(DEFAULT_BLOOM_FLASH_INTENSITY) / 100.0 * super::BLOOM_HALO_GAIN,
            ),
            (
                params.fuel_intensity,
                f32::from(DEFAULT_BLOOM_FUEL_INTENSITY) / 100.0 * super::BLOOM_HALO_GAIN,
            ),
        ] {
            assert!(
                (actual - expected).abs() < 1e-6,
                "{percent}%: {actual} != {expected}"
            );
        }
        assert_eq!(params.padding, 0.0);
    }

    // The gain compensates the normalised Gaussian's attenuation of a point
    // light (measured 0.6/255 without it), so 100 % is not a 1.0 uniform.
    const { assert!(super::BLOOM_HALO_GAIN > 1.0) };
    assert_eq!(
        BloomSettings::on(100, 2).expect("in range").intensity(),
        super::BLOOM_HALO_GAIN
    );

    // The default block of a file without the keys is the documented trio.
    let default = BloomCompositeParams::default();
    assert!(
        (default.intensity - 0.5 * super::BLOOM_HALO_GAIN).abs() < 1e-6,
        "the documented default strength is 50 %"
    );
    assert!((default.flash_intensity - 0.8 * super::BLOOM_HALO_GAIN).abs() < 1e-6);
    assert!((default.fuel_intensity - 0.3 * super::BLOOM_HALO_GAIN).abs() < 1e-6);
}

/// The masks are a quarter of the frame, at least one texel; the transient
/// VRAM number covers four quarter masks and the composite.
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

    assert_eq!(hd2, 320 * 240 * 4 * 4 + 1280 * 960 * 4);
    assert_eq!(hd4, 640 * 480 * 4 * 4 + 2560 * 1920 * 4);
    assert_eq!(hd2, 6_144_000);
    assert_eq!(hd4, 24_576_000);
    assert!((hd2 as f64 / (1024.0 * 1024.0) - 5.86).abs() < 0.02);
    assert!((hd4 as f64 / (1024.0 * 1024.0) - 23.44).abs() < 0.02);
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

/// The `Setup` dialog cells are the documented percentages and radii; the
/// chain is two bright + four blur + one composite pass.
#[test]
fn the_dialog_choices_and_the_pass_count_are_the_documented_ones() {
    assert_eq!(BLOOM_INTENSITY_CHOICES, [25, 50, 75, 100]);
    assert_eq!(BLOOM_RADIUS_CHOICES, [1, 2, 3, 4]);
    assert!(BLOOM_INTENSITY_CHOICES.contains(&DEFAULT_BLOOM_INTENSITY));
    assert!(BLOOM_RADIUS_CHOICES.contains(&DEFAULT_BLOOM_RADIUS));
    assert_eq!(
        BLOOM_PASSES, 7,
        "two bright, four blur (two axes x two chains), one composite"
    );
    assert_eq!(BloomSettings::BRIGHT_TAPS, 4);
    assert_eq!(BloomSettings::BRIGHT_TAP_STEP, 0.5);
}
