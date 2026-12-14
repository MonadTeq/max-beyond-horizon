use super::*;

/// A unique temporary path (no `tempfile` dependency in the workspace).
fn temp_path(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);

    std::env::temp_dir().join(format!(
        "max_brh_settings_{tag}_{}_{stamp}.jsonc",
        std::process::id()
    ))
}

fn parse(text: &str) -> Settings {
    Settings::parse(text).expect("settings.jsonc must parse")
}

#[test]
fn default_path_is_the_documented_file_name() {
    assert_eq!(default_path(), PathBuf::from("settings.jsonc"));
    assert_eq!(SETTINGS_FILE_NAME, "settings.jsonc");
}

#[test]
fn empty_or_comment_only_files_are_the_defaults() {
    for text in ["", "   \n", "// only a comment\n", "/* block */\n"] {
        assert_eq!(parse(text), Settings::default(), "text = {text:?}");
    }

    assert_eq!(parse("{}").render_scale(), DEFAULT_RENDER_SCALE);
}

/// The file shape of the repository template: sections, comments (Russian is
/// allowed in a config file), a commented-out alternative and trailing commas.
#[test]
fn reads_the_documented_sections_with_comments_and_trailing_commas() {
    let text = r#"
{
  // Раздел display: разрешение окна (только презентация).
  "display": {
    "scale": 2, // 1 = 640x480, 2 = 1280x960, 4 = 2560x1920
    // "resolution": "640x480",
  },
  /* Раздел window: масштаб окна и полный экран. */
  "window": {
    "scale": 0, // 0 — подобрать под рабочий стол
    "fullscreen": false,
  },
}
"#;
    let settings = parse(text);

    assert_eq!(settings.display.scale, Some(RenderScale::Hd2));
    assert_eq!(settings.display.resolution, None);
    assert_eq!(settings.window.scale, None, "0 is 'fit the desktop'");
    assert_eq!(settings.window.fullscreen, Some(false));
    assert_eq!(settings.render_scale(), RenderScale::Hd2);
}

/// `display.resolution` names a standard **window target**: the window opens
/// exactly that size and `S` follows from it (`window-resolutions.md`).
#[test]
fn resolution_names_a_standard_window_target() {
    let settings = parse(r#"{ "display": { "resolution": "1920x1080" } }"#);

    assert_eq!(
        settings.resolution(),
        Some(max_render::window_resolution::TargetResolution::R1920x1080)
    );
    assert_eq!(settings.render_scale(), RenderScale::Hd2, "16:9 at S = 2");
    assert_eq!(settings.display.scale, None);

    // The hidden legacy alias parses as a target too.
    let legacy = parse(r#"{ "display": { "resolution": "2560x1920" } }"#);

    assert_eq!(
        legacy.resolution(),
        Some(max_render::window_resolution::TargetResolution::Legacy2560x1920)
    );
    assert_eq!(legacy.render_scale(), RenderScale::Hd4);

    // Surrounding whitespace and the uppercase separator are accepted; a
    // fractional target keeps its own `S` (the bars are a layout property).
    assert_eq!(
        parse(r#"{ "display": { "resolution": " 1280X960 " } }"#).render_scale(),
        RenderScale::Hd2
    );
    assert_eq!(
        parse(r#"{ "display": { "resolution": "800x600" } }"#).render_scale(),
        RenderScale::PixelPerfect
    );
}

#[test]
fn both_display_values_with_the_same_scale_are_accepted() {
    let settings = parse(r#"{ "display": { "scale": 4, "resolution": "2560x1920" } }"#);

    assert_eq!(settings.render_scale(), RenderScale::Hd4);

    let settings = parse(r#"{ "display": { "scale": 2, "resolution": "1920x1080" } }"#);

    assert_eq!(settings.render_scale(), RenderScale::Hd2);
}

#[test]
fn unsupported_scales_are_rejected() {
    for value in [0, 3, 5, 8] {
        let error = Settings::parse(&format!(r#"{{ "display": {{ "scale": {value} }} }}"#))
            .expect_err("an unsupported display.scale is an error");

        assert!(
            matches!(error, SettingsError::UnsupportedScale { value: got } if got == value),
            "{error}"
        );
        assert!(error.to_string().contains("640x480"), "{error}");
    }
}

#[test]
fn unsupported_resolutions_are_rejected() {
    for value in [
        "1024x720",
        "1280x1024",
        "1920x1200",
        "640",
        "abc",
        "1280x",
        "0x0",
        "1920x1080x",
    ] {
        let error = Settings::parse(&format!(
            r#"{{ "display": {{ "resolution": "{value}" }} }}"#
        ))
        .expect_err("an unsupported display.resolution is an error");

        assert!(
            matches!(&error, SettingsError::UnsupportedResolution { value: got } if got == value.trim()),
            "{error}"
        );
        assert!(error.to_string().contains("1920x1440"), "{error}");
    }
}

#[test]
fn conflicting_display_values_are_rejected() {
    let error = Settings::parse(r#"{ "display": { "scale": 2, "resolution": "2560x1920" } }"#)
        .expect_err("different render scales must not be named twice");

    assert!(
        matches!(error, SettingsError::ConflictingDisplay { scale: 2, .. }),
        "{error}"
    );
    assert!(error.to_string().contains("2560x1920"), "{error}");

    // A 16:9 target carries `S` too: `1920x1080` is the `×2` render frame.
    let error = Settings::parse(r#"{ "display": { "scale": 4, "resolution": "1920x1080" } }"#)
        .expect_err("S = 4 and S = 2 do not match");

    assert!(
        matches!(error, SettingsError::ConflictingDisplay { scale: 4, .. }),
        "{error}"
    );
}

/// A standard target fixes the exact window size; an integer window multiplier
/// on top of it is a visible conflict (`window-resolutions.md`, E2 conflicts).
#[test]
fn window_scale_conflicts_with_a_resolution_target() {
    for scale in [0, 1, 2, 8] {
        let error = Settings::parse(&format!(
            r#"{{ "display": {{ "resolution": "1920x1080" }}, "window": {{ "scale": {scale} }} }}"#
        ))
        .expect_err("a window scale with a target is a conflict");

        assert!(
            matches!(error, SettingsError::ConflictingWindowResolution { scale: got, .. } if got == scale),
            "{error}"
        );
        assert!(error.to_string().contains("window scale"), "{error}");
    }
}

#[test]
fn window_scale_is_bounded_and_zero_means_auto() {
    assert_eq!(parse(r#"{ "window": { "scale": 0 } }"#).window.scale, None);
    assert_eq!(
        parse(r#"{ "window": { "scale": 8 } }"#).window.scale,
        Some(8)
    );

    let error = parse_result(r#"{ "window": { "scale": 9 } }"#).expect_err("9 is out of range");

    assert!(
        matches!(error, SettingsError::WindowScale { value: 9, max: 8 }),
        "{error}"
    );
}

fn parse_result(text: &str) -> Result<Settings, SettingsError> {
    Settings::parse(text)
}

#[test]
fn unknown_keys_are_rejected_instead_of_silently_ignored() {
    for text in [
        r#"{ "display": { "scael": 2 } }"#,
        r#"{ "displays": { "scale": 2 } }"#,
        r#"{ "window": { "fullscren": true } }"#,
    ] {
        let error = Settings::parse(text).expect_err("a typo must not fall back to a default");

        assert!(matches!(error, SettingsError::Syntax { .. }), "{error}");
    }
}

/// Comments are replaced by spaces, so the `serde_json` position points into
/// the original file (the comment line is preserved).
#[test]
fn syntax_errors_report_the_original_line() {
    let error = Settings::parse(
        "{\n  // a comment on line 2\n  \"display\": { \"scale\": 2 },\n  broken\n}\n",
    )
    .expect_err("malformed JSON must be reported");

    match error {
        SettingsError::Syntax { line, .. } => assert_eq!(line, 4),
        other => panic!("expected a syntax error, got {other}"),
    }
}

#[test]
fn comment_markers_inside_strings_are_values_not_comments() {
    let text = r#"{ "future": "http://example.test/a//b" }"#;
    let stripped = strip_jsonc(text);

    assert!(stripped.contains("http://example.test/a//b"), "{stripped}");
    // Unknown top-level sections are rejected, but the string survived intact.
    assert!(serde_json::from_str::<serde_json::Value>(&stripped).is_ok());
}

#[test]
fn a_utf8_bom_is_accepted() {
    let settings = parse("\u{feff}{ \"display\": { \"scale\": 4 } }");

    assert_eq!(settings.render_scale(), RenderScale::Hd4);
}

#[test]
fn load_missing_file_is_none() {
    let path = temp_path("missing");

    assert_eq!(
        Settings::load(&path).expect("missing file is not an error"),
        None
    );
    assert_eq!(
        Settings::load_or_default(&path).expect("defaults"),
        Settings::default()
    );
}

#[test]
fn load_reads_a_file_from_disk() {
    let path = temp_path("disk");
    std::fs::write(&path, "{\n  // 4x\n  \"display\": { \"scale\": 4 },\n}\n")
        .expect("write the temporary settings file");

    let settings = Settings::load(&path)
        .expect("the file parses")
        .expect("the file exists");

    assert_eq!(settings.render_scale(), RenderScale::Hd4);

    let _ = std::fs::remove_file(&path);
}

#[test]
fn cli_presentation_overrides_the_file() {
    let file = parse(r#"{ "display": { "scale": 2 } }"#);

    // No CLI presentation flag: the file applies.
    let resolved = resolve(CliPresentation::default(), &file).expect("resolve");
    assert_eq!(resolved.render_scale, RenderScale::Hd2);
    assert_eq!(resolved.mode, PresentationMode::Hd);

    // `--hd-scale 4` wins over `display.scale = 2`.
    let resolved = resolve(
        CliPresentation {
            hd_scale: Some(4),
            ..CliPresentation::default()
        },
        &file,
    )
    .expect("resolve");
    assert_eq!(resolved.render_scale, RenderScale::Hd4);

    // `--hd` alone is the R0 default (`S = 2`), not the file's value.
    let file4 = parse(r#"{ "display": { "scale": 4 } }"#);
    let resolved = resolve(
        CliPresentation {
            hd: true,
            ..CliPresentation::default()
        },
        &file4,
    )
    .expect("resolve");
    assert_eq!(resolved.render_scale, RenderScale::Hd2);

    // `--hd-scale 1` is pixel-perfect through the same switch.
    let resolved = resolve(
        CliPresentation {
            hd_scale: Some(1),
            ..CliPresentation::default()
        },
        &file4,
    )
    .expect("resolve");
    assert_eq!(resolved.render_scale, RenderScale::PixelPerfect);
    assert_eq!(resolved.mode, PresentationMode::PixelPerfect);
}

/// A launch without flags is pixel-perfect 1:1: the default
/// (`DEFAULT_RENDER_SCALE`, owner decision 2026-12-10) with the auto-fit window
/// and no explicit target. HD is an explicit presentation choice — it is not
/// the default.
#[test]
fn defaults_are_pixel_perfect_when_neither_cli_nor_file_names_a_resolution() {
    let resolved = resolve(CliPresentation::default(), &Settings::default()).expect("resolve");

    assert_eq!(DEFAULT_RENDER_SCALE, RenderScale::PixelPerfect);
    assert_eq!(resolved.render_scale, RenderScale::PixelPerfect);
    assert_eq!(resolved.mode, PresentationMode::PixelPerfect);
    assert_eq!(
        resolved.resolution, None,
        "the window auto-fits the desktop"
    );
    assert_eq!(resolved.window_scale, None);
    assert!(!resolved.fullscreen);
    assert_eq!(resolved.render_scale.render_size(), (640, 480));
    assert!(
        resolved.auto_scale,
        "no presentation switch named: auto mode"
    );

    // The `Setup` dialog default names the same presentation: 640×480 is the
    // pixel-perfect frame itself.
    assert_eq!(
        VideoChoice::default().resolution,
        TargetResolution::R640x480
    );
    assert_eq!(
        VideoChoice::default().render_scale(),
        RenderScale::PixelPerfect
    );

    // HD stays reachable: an explicit value is not overridden by the default.
    for (file, expected) in [
        (r#"{ "display": { "scale": 2 } }"#, RenderScale::Hd2),
        (
            r#"{ "display": { "resolution": "1280x960" } }"#,
            RenderScale::Hd2,
        ),
    ] {
        let resolved = resolve(CliPresentation::default(), &parse(file)).expect("resolve");
        assert_eq!(resolved.render_scale, expected, "{file}");
        assert_eq!(resolved.mode, PresentationMode::Hd, "{file}");
    }

    let resolved = resolve(
        CliPresentation {
            hd_scale: Some(1),
            ..CliPresentation::default()
        },
        &Settings::default(),
    )
    .expect("--hd-scale 1 resolves");
    assert_eq!(resolved.render_scale, RenderScale::PixelPerfect);
}

/// The legacy `--scale N` (`N > 0`) window path keeps the pixel-perfect frame:
/// `--scale 1` is the historical `640×480` window and `--scale 2` is
/// `1280×960`, even with the HD default. This is what the live UI tests
/// (`ui-test-*.ps1`, logical 640×480 coordinates) and the release checklist rely
/// on; an explicit HD flag keeps the HD frame under the same multiplier.
#[test]
fn the_legacy_scale_window_path_keeps_pixel_perfect() {
    let file_hd = parse(r#"{ "display": { "scale": 2 } }"#);

    for scale in [1u32, 2] {
        // The legacy path wins over `display.scale` too: it names the window in
        // logical-frame units, so the file cannot turn it into a render-frame × N.
        for settings in [Settings::default(), file_hd.clone()] {
            let resolved = resolve(
                CliPresentation {
                    window_scale: Some(scale),
                    ..CliPresentation::default()
                },
                &settings,
            )
            .expect("--scale resolves");

            assert_eq!(
                resolved.render_scale,
                RenderScale::PixelPerfect,
                "--scale {scale}"
            );
            assert_eq!(resolved.window_scale, Some(scale));
            assert_eq!(
                max_render::presentation::window_points_for(640, 480, resolved.render_scale, scale),
                (640 * scale, 480 * scale),
                "--scale {scale} is the historical 640·N window"
            );
        }
    }

    // `--scale 0` means "fit the desktop" and keeps the resolved (1:1) scale.
    let resolved = resolve(
        CliPresentation {
            window_scale: Some(0),
            ..CliPresentation::default()
        },
        &Settings::default(),
    )
    .expect("--scale 0 resolves");
    assert_eq!(resolved.render_scale, RenderScale::PixelPerfect);
    assert_eq!(resolved.window_scale, None);

    // HD named on the command line keeps the HD frame with the same multiplier.
    for cli in [
        CliPresentation {
            hd: true,
            window_scale: Some(1),
            ..CliPresentation::default()
        },
        CliPresentation {
            hd_scale: Some(2),
            window_scale: Some(1),
            ..CliPresentation::default()
        },
    ] {
        let resolved = resolve(cli, &Settings::default()).expect("--hd --scale resolves");
        assert_eq!(resolved.render_scale, RenderScale::Hd2, "{cli:?}");
        assert_eq!(resolved.window_scale, Some(1));
    }
}

/// `--resolution WxH` selects the standard target and its render scale; the
/// nine targets map to `S = 1`/`2` exactly as the table says.
#[test]
fn the_cli_resolution_selects_the_target_and_its_render_scale() {
    use max_render::render_scale::AaMode;
    use max_render::window_resolution::TargetResolution;

    for (target, scale) in [
        (TargetResolution::R640x480, RenderScale::PixelPerfect),
        (TargetResolution::R800x600, RenderScale::PixelPerfect),
        (TargetResolution::R1366x768, RenderScale::PixelPerfect),
        (TargetResolution::R1920x1080, RenderScale::Hd2),
        (TargetResolution::R1920x1440, RenderScale::Hd2),
        (TargetResolution::Legacy2560x1920, RenderScale::Hd4),
    ] {
        let resolved = resolve(
            CliPresentation {
                resolution: Some(target),
                ..CliPresentation::default()
            },
            &Settings::default(),
        )
        .expect("the CLI target resolves");

        assert_eq!(resolved.resolution, Some(target));
        assert_eq!(resolved.render_scale, scale, "{target:?}");
        assert_eq!(resolved.mode, presentation_mode_of(scale), "{target:?}");
        assert_eq!(resolved.window_scale, None, "{target:?}");
        assert_eq!(resolved.aa, AaMode::Off, "{target:?}");
    }
}

/// The target fixes `S`, so the CLI only confirms it: a matching `--hd-scale` is
/// accepted, a mismatch is a visible error, and `--scale` cannot be combined
/// with a target (the target is already the exact window size).
#[test]
fn resolution_conflicts_are_visible_errors() {
    use max_render::window_resolution::TargetResolution;

    let error = resolve(
        CliPresentation {
            resolution: Some(TargetResolution::R800x600),
            hd_scale: Some(2),
            ..CliPresentation::default()
        },
        &Settings::default(),
    )
    .expect_err("S = 2 does not match the 800x600 target");
    assert!(
        matches!(
            error,
            SettingsError::ConflictingHdScale {
                scale: 2,
                expected: 1,
                ..
            }
        ),
        "{error}"
    );

    let resolved = resolve(
        CliPresentation {
            resolution: Some(TargetResolution::R1920x1080),
            hd_scale: Some(2),
            ..CliPresentation::default()
        },
        &Settings::default(),
    )
    .expect("a matching --hd-scale is accepted");
    assert_eq!(resolved.render_scale, RenderScale::Hd2);

    let error = resolve(
        CliPresentation {
            resolution: Some(TargetResolution::R640x480),
            hd: true,
            ..CliPresentation::default()
        },
        &Settings::default(),
    )
    .expect_err("--hd cannot be combined with a pixel-perfect target");
    assert!(
        matches!(error, SettingsError::ConflictingHd { .. }),
        "{error}"
    );

    let error = resolve(
        CliPresentation {
            resolution: Some(TargetResolution::R1920x1080),
            window_scale: Some(2),
            ..CliPresentation::default()
        },
        &Settings::default(),
    )
    .expect_err("--resolution and --scale are mutually exclusive");
    assert!(
        matches!(
            error,
            SettingsError::ConflictingWindowResolution { scale: 2, .. }
        ),
        "{error}"
    );

    // A file window scale + a CLI target is the same conflict.
    let file = parse(r#"{ "window": { "scale": 2 } }"#);
    let error = resolve(
        CliPresentation {
            resolution: Some(TargetResolution::R1920x1080),
            ..CliPresentation::default()
        },
        &file,
    )
    .expect_err("the file window scale cannot be combined with a CLI target");
    assert!(
        matches!(
            error,
            SettingsError::ConflictingWindowResolution { scale: 2, .. }
        ),
        "{error}"
    );
}

/// The presentation mode of a render scale (`S = 1` is the historical pipeline).
fn presentation_mode_of(scale: RenderScale) -> PresentationMode {
    if scale.is_hd() {
        PresentationMode::Hd
    } else {
        PresentationMode::PixelPerfect
    }
}

#[test]
fn window_scale_and_fullscreen_follow_the_same_priority() {
    let file = parse(r#"{ "window": { "scale": 3, "fullscreen": true } }"#);

    let resolved = resolve(CliPresentation::default(), &file).expect("resolve");
    assert_eq!(resolved.window_scale, Some(3));
    assert!(resolved.fullscreen);

    // `--scale` wins; `--scale 0` means "fit the desktop" and overrides the file.
    let resolved = resolve(
        CliPresentation {
            window_scale: Some(2),
            ..CliPresentation::default()
        },
        &file,
    )
    .expect("resolve");
    assert_eq!(resolved.window_scale, Some(2));

    let resolved = resolve(
        CliPresentation {
            window_scale: Some(0),
            ..CliPresentation::default()
        },
        &file,
    )
    .expect("resolve");
    assert_eq!(resolved.window_scale, None);

    // A bare `--fullscreen` can only enable it; the file cannot turn it off.
    let file_off = parse(r#"{ "window": { "fullscreen": false } }"#);
    let resolved = resolve(
        CliPresentation {
            fullscreen: true,
            ..CliPresentation::default()
        },
        &file_off,
    )
    .expect("resolve");
    assert!(resolved.fullscreen);
}

#[test]
fn invalid_cli_scale_is_reported_by_the_presentation_switch() {
    let error = resolve(
        CliPresentation {
            hd_scale: Some(3),
            ..CliPresentation::default()
        },
        &Settings::default(),
    )
    .expect_err("3 is not a shipped scale");

    assert!(matches!(
        error,
        SettingsError::Presentation(PresentationModeError::UnsupportedScale(3))
    ));
}

// ---------------------------------------------------------------------------
// display.aa — GPU anti-aliasing (gpu-aa-design.md)
// ---------------------------------------------------------------------------

#[test]
fn the_display_aa_value_is_parsed_and_defaults_to_off() {
    use max_render::render_scale::AaMode;

    assert_eq!(Settings::default().display.aa, None);
    assert_eq!(
        parse("{}").display.aa,
        None,
        "a file without aa keeps the built-in default"
    );

    for (value, expected) in [
        ("off", AaMode::Off),
        ("fxaa", AaMode::Fxaa),
        ("smaa", AaMode::Smaa),
        ("FXAA", AaMode::Fxaa),
    ] {
        let settings = parse(&format!(r#"{{ "display": {{ "aa": "{value}" }} }}"#));

        assert_eq!(settings.display.aa, Some(expected), "display.aa = {value}");
    }
}

#[test]
fn unsupported_display_aa_values_are_rejected() {
    // The retired SSAA multipliers and unknown words are launch errors: `--aa`
    // is a clean break, so a number must not silently mean something else.
    for value in ["2", "4", "0", "1", "fast", "aa-2x"] {
        let text = if value.chars().all(|c| c.is_ascii_digit()) {
            format!(r#"{{ "display": {{ "aa": {value} }} }}"#)
        } else {
            format!(r#"{{ "display": {{ "aa": "{value}" }} }}"#)
        };
        let error = Settings::parse(&text).expect_err("an unsupported aa mode is an error");

        assert!(
            matches!(&error, SettingsError::UnsupportedAa { value: got } if *got == value),
            "{value}: {error}"
        );
        assert!(error.to_string().contains("fxaa"), "{error}");
    }
}

#[test]
fn antialiasing_follows_cli_then_the_file() {
    use max_render::render_scale::{AaMode, RenderScale};

    // The file at S=2 with aa=fxaa.
    let file = parse(r#"{ "display": { "scale": 2, "aa": "fxaa" } }"#);
    let resolved = resolve(CliPresentation::default(), &file).expect("resolve");
    assert_eq!(resolved.render_scale, RenderScale::Hd2);
    assert_eq!(resolved.aa, AaMode::Fxaa);

    // `--aa smaa` wins over the file, `--aa off` disables it.
    let resolved = resolve(
        CliPresentation {
            aa: Some(AaMode::Smaa),
            ..CliPresentation::default()
        },
        &file,
    )
    .expect("resolve");
    assert_eq!(resolved.aa, AaMode::Smaa);

    let resolved = resolve(
        CliPresentation {
            aa: Some(AaMode::Off),
            ..CliPresentation::default()
        },
        &file,
    )
    .expect("resolve");
    assert_eq!(resolved.aa, AaMode::Off);

    // A file without aa and no flag is off.
    let resolved = resolve(
        CliPresentation::default(),
        &parse(r#"{ "display": { "scale": 4 } }"#),
    )
    .expect("resolve");
    assert_eq!(resolved.aa, AaMode::Off);
}

/// `S = 1` forces the anti-aliasing off, whatever the CLI or the file says: the
/// pixel-perfect frame and its golden stay byte-for-byte.
#[test]
fn pixel_perfect_forces_antialiasing_off() {
    use max_render::render_scale::AaMode;

    let file = parse(r#"{ "display": { "scale": 1, "aa": "fxaa" } }"#);
    let resolved = resolve(CliPresentation::default(), &file).expect("resolve");

    assert_eq!(resolved.render_scale, RenderScale::PixelPerfect);
    assert_eq!(resolved.aa, AaMode::Off, "S=1 must ignore display.aa");
    assert_eq!(resolved.render_scale.scale(), 1);

    // A CLI `--aa fxaa` cannot turn it on either: a launch without a presentation
    // switch is the automatic 1:1 default, so AA is forced off. HD carries it
    // only when the HD frame is named explicitly.
    let resolved = resolve(
        CliPresentation {
            aa: Some(AaMode::Fxaa),
            ..CliPresentation::default()
        },
        &Settings::default(),
    )
    .expect("resolve");
    assert_eq!(resolved.render_scale, RenderScale::PixelPerfect);
    assert_eq!(resolved.aa, AaMode::Off, "the 1:1 default forces AA off");

    let resolved = resolve(
        CliPresentation {
            hd: true,
            aa: Some(AaMode::Fxaa),
            ..CliPresentation::default()
        },
        &Settings::default(),
    )
    .expect("resolve");
    assert_eq!(resolved.render_scale, RenderScale::Hd2);
    assert_eq!(resolved.aa, AaMode::Fxaa, "HD carries the requested AA");
}

/// Anti-aliasing is an output-layer parameter: it never multiplies the render
/// frame, so the frame size of a presentation setting is only `S`.
#[test]
fn antialiasing_never_changes_the_render_scale() {
    use max_render::render_scale::AaMode;

    for (aa, expected) in [
        (AaMode::Off, (1280, 960)),
        (AaMode::Fxaa, (1280, 960)),
        (AaMode::Smaa, (1280, 960)),
    ] {
        let resolved = resolve(
            CliPresentation {
                hd: true,
                aa: Some(aa),
                ..CliPresentation::default()
            },
            &Settings::default(),
        )
        .expect("resolve");

        assert_eq!(resolved.render_scale.render_size(), expected, "{aa:?}");
    }
}

// ---------------------------------------------------------------------------
// display.bloom — factory-light glow (bloom-design.md)
// ---------------------------------------------------------------------------

#[test]
fn the_settings_file_carries_bloom_off_on_intensity_and_radius() {
    use max_render::bloom::{
        BloomSettings, DEFAULT_BLOOM_FLASH_INTENSITY, DEFAULT_BLOOM_FLASH_RADIUS,
        DEFAULT_BLOOM_FUEL_INTENSITY, DEFAULT_BLOOM_INTENSITY, DEFAULT_BLOOM_RADIUS,
    };

    // Absent: the launch default is **off** (owner decision 2026-12-10) with the
    // documented base/flash/fuel values.
    for text in ["{}", r#"{ "display": {} }"#] {
        let resolved =
            resolve(CliPresentation::default(), &Settings::parse(text).unwrap()).expect("resolve");

        assert!(
            resolved.bloom.is_off(),
            "the launch default of the glow is off (owner decision 2026-12-10)"
        );
        assert_eq!(resolved.bloom.intensity_percent, DEFAULT_BLOOM_INTENSITY);
        assert_eq!(resolved.bloom.radius, DEFAULT_BLOOM_RADIUS);
        assert_eq!(
            resolved.bloom.flash_intensity_percent,
            DEFAULT_BLOOM_FLASH_INTENSITY
        );
        assert_eq!(resolved.bloom.flash_radius, DEFAULT_BLOOM_FLASH_RADIUS);
        assert_eq!(
            resolved.bloom.fuel_intensity_percent,
            DEFAULT_BLOOM_FUEL_INTENSITY
        );
        assert_eq!(resolved.bloom, BloomSettings::off());
    }

    // The documented token, the base strength/radius and the per-class values
    // reach the presentation.
    let file = parse(
        r#"{ "display": { "scale": 2, "bloom": "on", "bloom_intensity": 75,
             "bloom_radius": 4, "bloom_flash_intensity": 100,
             "bloom_flash_radius": 4, "bloom_fuel_intensity": 20 } }"#,
    );
    let resolved = resolve(CliPresentation::default(), &file).expect("resolve");

    assert_eq!(resolved.render_scale, RenderScale::Hd2);
    assert!(resolved.bloom.enabled);
    assert_eq!(resolved.bloom.intensity_percent, 75);
    assert_eq!(resolved.bloom.radius, 4);
    assert_eq!(resolved.bloom.flash_intensity_percent, 100);
    assert_eq!(resolved.bloom.flash_radius, 4);
    assert_eq!(resolved.bloom.fuel_intensity_percent, 20);
    assert!(resolved.bloom.is_on());
    // Radius 4 at S = 2 is the 13-tap worst case of §3.2's table.
    assert_eq!(resolved.bloom.taps(2), 13);

    // `"off"` is accepted and parses as the disabled switch.
    let resolved = resolve(
        CliPresentation::default(),
        &parse(r#"{ "display": { "scale": 2, "bloom": "off" } }"#),
    )
    .expect("resolve");
    assert!(!resolved.bloom.enabled);
    assert!(resolved.bloom.is_off());
}

#[test]
fn unsupported_display_bloom_values_are_rejected() {
    // Unknown tokens, booleans and numbers are launch errors, never a silent
    // default (`bloom-design.md` §4.1 — the same rule as `display.aa`).
    for text in [
        r#"{ "display": { "bloom": "1" } }"#,
        r#"{ "display": { "bloom": "true" } }"#,
        r#"{ "display": { "bloom": "glow" } }"#,
        r#"{ "display": { "bloom": 1 } }"#,
        r#"{ "display": { "bloom": true } }"#,
    ] {
        let error = Settings::parse(text).expect_err("an unsupported glow value is an error");

        assert!(
            matches!(&error, SettingsError::UnsupportedBloom { .. }),
            "{text}: {error}"
        );
        assert!(error.to_string().contains("\"off\""), "{error}");
        assert!(error.to_string().contains("\"on\""), "{error}");
    }

    // The ranges are checked with an explicit message, not by the integer type.
    for (text, expected) in [
        (r#"{ "display": { "bloom_intensity": 101 } }"#, 101i64),
        (r#"{ "display": { "bloom_intensity": 150 } }"#, 150i64),
        (r#"{ "display": { "bloom_intensity": -1 } }"#, -1i64),
    ] {
        let error = Settings::parse(text).expect_err("intensity out of range");

        assert!(
            matches!(&error, SettingsError::BloomIntensity { value } if *value == expected),
            "{text}: {error}"
        );
        assert!(error.to_string().contains("0..=100"), "{error}");
    }

    for (text, expected) in [
        (r#"{ "display": { "bloom_radius": 0 } }"#, 0i64),
        (r#"{ "display": { "bloom_radius": 5 } }"#, 5i64),
        (r#"{ "display": { "bloom_radius": -2 } }"#, -2i64),
    ] {
        let error = Settings::parse(text).expect_err("radius out of range");

        assert!(
            matches!(&error, SettingsError::BloomRadius { value } if *value == expected),
            "{text}: {error}"
        );
        assert!(error.to_string().contains("1..=4"), "{error}");
    }

    // The per-class keys follow the same visible-error rule.
    for (text, expected) in [
        (r#"{ "display": { "bloom_flash_intensity": 101 } }"#, 101i64),
        (r#"{ "display": { "bloom_flash_intensity": -1 } }"#, -1i64),
    ] {
        let error = Settings::parse(text).expect_err("flash intensity out of range");

        assert!(
            matches!(&error, SettingsError::BloomFlashIntensity { value } if *value == expected),
            "{text}: {error}"
        );
        assert!(error.to_string().contains("0..=100"), "{error}");
    }

    for (text, expected) in [
        (r#"{ "display": { "bloom_flash_radius": 0 } }"#, 0i64),
        (r#"{ "display": { "bloom_flash_radius": 5 } }"#, 5i64),
    ] {
        let error = Settings::parse(text).expect_err("flash radius out of range");

        assert!(
            matches!(&error, SettingsError::BloomFlashRadius { value } if *value == expected),
            "{text}: {error}"
        );
        assert!(error.to_string().contains("1..=4"), "{error}");
    }

    for (text, expected) in [
        (r#"{ "display": { "bloom_fuel_intensity": 101 } }"#, 101i64),
        (r#"{ "display": { "bloom_fuel_intensity": -3 } }"#, -3i64),
    ] {
        let error = Settings::parse(text).expect_err("fuel intensity out of range");

        assert!(
            matches!(&error, SettingsError::BloomFuelIntensity { value } if *value == expected),
            "{text}: {error}"
        );
        assert!(error.to_string().contains("0..=100"), "{error}");
    }

    // The edges of both ranges are accepted.
    for text in [
        r#"{ "display": { "bloom_intensity": 0 } }"#,
        r#"{ "display": { "bloom_intensity": 100 } }"#,
        r#"{ "display": { "bloom_radius": 1 } }"#,
        r#"{ "display": { "bloom_radius": 4 } }"#,
        r#"{ "display": { "bloom_flash_intensity": 0 } }"#,
        r#"{ "display": { "bloom_flash_intensity": 100 } }"#,
        r#"{ "display": { "bloom_flash_radius": 1 } }"#,
        r#"{ "display": { "bloom_flash_radius": 4 } }"#,
        r#"{ "display": { "bloom_fuel_intensity": 0 } }"#,
        r#"{ "display": { "bloom_fuel_intensity": 100 } }"#,
    ] {
        Settings::parse(text).expect("an edge of the documented range is legal");
    }
}

#[test]
fn the_glow_follows_cli_then_the_file() {
    use max_render::bloom::BloomSettings;

    let file = parse(
        r#"{ "display": { "scale": 2, "bloom": "on", "bloom_intensity": 25,
             "bloom_radius": 1 } }"#,
    );

    // The file alone.
    let resolved = resolve(CliPresentation::default(), &file).expect("resolve");
    assert_eq!(resolved.bloom, BloomSettings::on(25, 1).expect("in range"));

    // `--bloom off` wins over the file switch and keeps its strength/radius.
    let resolved = resolve(
        CliPresentation {
            bloom: Some(false),
            ..CliPresentation::default()
        },
        &file,
    )
    .expect("resolve");
    assert!(!resolved.bloom.enabled);
    assert_eq!(resolved.bloom.intensity_percent, 25);
    assert_eq!(resolved.bloom.radius, 1);

    // `--bloom-intensity`/`--bloom-radius` win one value at a time.
    let resolved = resolve(
        CliPresentation {
            bloom_intensity: Some(100),
            bloom_radius: Some(3),
            ..CliPresentation::default()
        },
        &file,
    )
    .expect("resolve");
    assert_eq!(resolved.bloom, BloomSettings::on(100, 3).expect("in range"));

    // The per-class CLI flags win one value at a time.
    let resolved = resolve(
        CliPresentation {
            bloom_flash_intensity: Some(100),
            bloom_flash_radius: Some(4),
            bloom_fuel_intensity: Some(10),
            ..CliPresentation::default()
        },
        &file,
    )
    .expect("resolve");
    assert_eq!(
        resolved.bloom,
        BloomSettings::on(25, 1)
            .and_then(|settings| settings.with_flash(100, 4))
            .and_then(|settings| settings.with_fuel(10))
            .expect("in range")
    );

    // A file without the glow keys but with a CLI switch.
    let resolved = resolve(
        CliPresentation {
            bloom: Some(true),
            ..CliPresentation::default()
        },
        &parse(r#"{ "display": { "scale": 4 } }"#),
    )
    .expect("resolve");
    assert_eq!(resolved.render_scale, RenderScale::Hd4);
    assert!(resolved.bloom.enabled);
    assert_eq!(
        (resolved.bloom.intensity_percent, resolved.bloom.radius),
        (50, 2),
        "the strength and the radius keep their documented defaults"
    );
}

/// The glow follows the `S = 1` rule of the anti-aliasing mode: the
/// pixel-perfect frame and its golden stay byte-for-byte.
#[test]
fn pixel_perfect_forces_bloom_off() {
    use max_render::bloom::BloomSettings;

    // File at S = 1 with the glow on.
    let file = parse(r#"{ "display": { "scale": 1, "bloom": "on" } }"#);
    let resolved = resolve(CliPresentation::default(), &file).expect("resolve");

    assert_eq!(resolved.render_scale, RenderScale::PixelPerfect);
    assert_eq!(resolved.aa, AaMode::Off);
    assert_eq!(
        resolved.bloom,
        BloomSettings::off(),
        "S=1 must ignore display.bloom"
    );
    assert_eq!(resolved.bloom.intensity_percent, 50);
    assert_eq!(resolved.bloom.radius, 2);

    // A CLI switch cannot turn it on either.
    let resolved = resolve(
        CliPresentation {
            bloom: Some(true),
            bloom_intensity: Some(100),
            ..CliPresentation::default()
        },
        &parse(r#"{ "display": { "scale": 1 } }"#),
    )
    .expect("resolve");
    assert_eq!(resolved.bloom, BloomSettings::off());

    // A pixel-perfect window target (`640x480`) behaves the same.
    let resolved = resolve(
        CliPresentation {
            resolution: Some(TargetResolution::R640x480),
            bloom: Some(true),
            aa: Some(AaMode::Fxaa),
            ..CliPresentation::default()
        },
        &Settings::default(),
    )
    .expect("resolve");
    assert_eq!(resolved.render_scale, RenderScale::PixelPerfect);
    assert_eq!(resolved.aa, AaMode::Off);
    assert_eq!(resolved.bloom, BloomSettings::off());

    // The glow never changes the render scale (it is a post pass).
    for bloom in [false, true] {
        let resolved = resolve(
            CliPresentation {
                hd: true,
                bloom: Some(bloom),
                ..CliPresentation::default()
            },
            &Settings::default(),
        )
        .expect("resolve");

        assert_eq!(resolved.render_scale.render_size(), (1280, 960));
    }
}

/// The glow keys survive the `display.gpu_adapter` rewrite of the `Setup` dialog:
/// the dialog writes one value back into the hand-maintained file.
#[test]
fn the_bloom_keys_survive_the_gpu_adapter_rewrite() {
    let source = "// settings.jsonc\n{\n  \"display\": {\n    \"scale\": 2,\n    \
                  \"bloom\": \"on\",\n    \"bloom_intensity\": 75,\n    \
                  \"bloom_radius\": 3,\n    \"bloom_flash_intensity\": 100,\n    \
                  \"bloom_flash_radius\": 4,\n    \"bloom_fuel_intensity\": 20,\n    \
                  \"gpu_adapter\": \"old name\"\n  }\n}\n";

    let updated = with_gpu_adapter(source, Some("new name"));
    let settings = Settings::parse(&updated).expect("parse");

    assert_eq!(settings.display.bloom, Some(true));
    assert_eq!(settings.display.bloom_intensity, Some(75));
    assert_eq!(settings.display.bloom_radius, Some(3));
    assert_eq!(settings.display.bloom_flash_intensity, Some(100));
    assert_eq!(settings.display.bloom_flash_radius, Some(4));
    assert_eq!(settings.display.bloom_fuel_intensity, Some(20));
    assert_eq!(settings.display.gpu_adapter.as_deref(), Some("new name"));
    assert!(updated.contains("\"bloom\": \"on\""), "{updated}");
    assert!(
        updated.contains("\"bloom_flash_intensity\": 100"),
        "{updated}"
    );
    assert!(updated.contains("// settings.jsonc"), "{updated}");
}

// ---------------------------------------------------------------------------
// Auto mode: the adaptive render scale (`adaptive-scale.md`)
// ---------------------------------------------------------------------------

/// A launch that names no presentation switch is the auto mode: the window
/// measures itself and stays pixel-perfect (owner decision 2026-12-10). Every
/// explicit `S`/window-target switch disables it.
#[test]
fn the_adaptive_rule_is_on_only_when_nothing_presentation_was_named() {
    // A plain launch (and the shipped template after its `display.scale` is
    // commented out) is auto.
    let resolved = resolve(CliPresentation::default(), &Settings::default()).expect("resolve");
    assert!(resolved.auto_scale, "no switch named: adaptive S");
    assert_eq!(resolved.render_scale, DEFAULT_RENDER_SCALE);
    assert!(resolved.resolution.is_none());

    // `--fullscreen` and `--aa` do not name `S`/the window size: auto stays.
    for cli in [
        CliPresentation {
            fullscreen: true,
            ..CliPresentation::default()
        },
        CliPresentation {
            aa: Some(AaMode::Fxaa),
            ..CliPresentation::default()
        },
        CliPresentation {
            window_scale: Some(0),
            ..CliPresentation::default()
        },
    ] {
        assert!(
            resolve(cli, &Settings::default())
                .expect("resolve")
                .auto_scale,
            "{cli:?} must keep the adaptive scale"
        );
    }

    // CLI `S`/target switches are explicit.
    for cli in [
        CliPresentation {
            hd: true,
            ..CliPresentation::default()
        },
        CliPresentation {
            hd_scale: Some(2),
            ..CliPresentation::default()
        },
        CliPresentation {
            resolution: Some(TargetResolution::R1920x1080),
            ..CliPresentation::default()
        },
        CliPresentation {
            window_scale: Some(2),
            ..CliPresentation::default()
        },
    ] {
        assert!(
            !resolve(cli, &Settings::default())
                .expect("resolve")
                .auto_scale,
            "{cli:?} names the presentation and must disable the adaptive scale"
        );
    }

    // File switches are explicit too.
    for file in [
        parse(r#"{ "display": { "scale": 2 } }"#),
        parse(r#"{ "display": { "resolution": "1920x1080" } }"#),
        parse(r#"{ "window": { "scale": 2 } }"#),
    ] {
        assert!(
            !resolve(CliPresentation::default(), &file)
                .expect("resolve")
                .auto_scale,
            "the file named the presentation"
        );
    }

    // A `Setup` dialog choice is explicit by construction.
    assert!(!VideoChoice::default().presentation().auto_scale);
}

// ---------------------------------------------------------------------------
// Launch path resolution (`distro-installers.md` §B)
// ---------------------------------------------------------------------------

/// A unique temporary directory of the test.
fn temp_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "max_brh_settings_{tag}_{}_{stamp}",
        std::process::id()
    ));

    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn write_settings(dir: &Path, scale: u32) {
    std::fs::write(
        dir.join(SETTINGS_FILE_NAME),
        format!("{{ \"display\": {{ \"scale\": {scale} }} }}"),
    )
    .expect("write settings.jsonc");
}

/// The portable catalog: `game.exe` and `settings.jsonc` share the game root.
#[test]
fn installed_layout_reads_settings_next_to_the_executable() {
    let root = temp_dir("installed");
    let exe_dir = root.join("game");
    let cwd = root.join("foreign");
    std::fs::create_dir_all(&exe_dir).expect("exe dir");
    std::fs::create_dir_all(&cwd).expect("cwd");
    write_settings(&exe_dir, 2);
    write_settings(&cwd, 4);

    let path = resolve_path(
        Some(&exe_dir.join("game.exe")),
        Some(&exe_dir),
        Some(&cwd),
        None,
    );

    assert_eq!(path, exe_dir.join(SETTINGS_FILE_NAME));
    assert_eq!(
        Settings::load(&path)
            .expect("settings")
            .expect("present")
            .render_scale(),
        RenderScale::Hd2
    );

    std::fs::remove_dir_all(root).ok();
}

/// An installed build never reads a `settings.jsonc` from a foreign CWD: with no
/// file in the catalog the built-in defaults apply.
#[test]
fn installed_layout_ignores_the_working_directory() {
    let root = temp_dir("installed-cwd");
    let exe_dir = root.join("game");
    let cwd = root.join("foreign");
    std::fs::create_dir_all(&exe_dir).expect("exe dir");
    std::fs::create_dir_all(&cwd).expect("cwd");
    write_settings(&cwd, 4);

    let path = resolve_path(
        Some(&exe_dir.join("game.exe")),
        Some(&exe_dir),
        Some(&cwd),
        None,
    );

    assert_ne!(
        path,
        cwd.join(SETTINGS_FILE_NAME),
        "CWD не участвует в поиске установленной версии"
    );
    assert!(!path.is_file());
    assert_eq!(
        Settings::load_or_default(&path).expect("defaults"),
        Settings::default()
    );

    std::fs::remove_dir_all(root).ok();
}

/// `game.exe` may live in a subdirectory of the catalog; the game root is the
/// second candidate.
#[test]
fn game_root_is_searched_when_the_exe_lives_in_a_subdirectory() {
    let root = temp_dir("subdir");
    let bin = root.join("bin");
    let cwd = root.join("foreign");
    std::fs::create_dir_all(&bin).expect("bin");
    std::fs::create_dir_all(&cwd).expect("cwd");
    write_settings(&root, 2);

    let path = resolve_path(Some(&bin.join("game.exe")), Some(&root), Some(&cwd), None);

    assert_eq!(path, root.join(SETTINGS_FILE_NAME));

    std::fs::remove_dir_all(root).ok();
}

/// A development checkout keeps the historical repository-root candidate.
#[test]
fn development_checkout_keeps_the_repository_root_candidate() {
    let root = temp_dir("dev");
    let repo = root.join("repo");
    let exe_dir = root.join("target/debug");
    let cwd = root.join("foreign");
    for dir in [&repo, &exe_dir, &cwd] {
        std::fs::create_dir_all(dir).expect("dir");
    }
    write_settings(&repo, 4);

    let path = resolve_path(
        Some(&exe_dir.join("max_app.exe")),
        Some(&repo),
        Some(&cwd),
        Some(&repo),
    );

    assert_eq!(path, repo.join(SETTINGS_FILE_NAME));

    std::fs::remove_dir_all(root).ok();
}

#[test]
fn the_settings_file_carries_the_gpu_adapter() {
    // Absent or empty: auto (SDL decides).
    for text in [
        r#"{ "display": { "aa": "smaa" } }"#,
        r#"{ "display": { "gpu_adapter": "" } }"#,
        r#"{ "display": { "gpu_adapter": "   " } }"#,
    ] {
        let settings = Settings::parse(text).expect("parse");

        assert_eq!(settings.display.gpu_adapter, None, "{text}");
    }

    // A name or a class token is kept verbatim (trimmed) and reaches the
    // resolved presentation, which the driver applies to the GPU device.
    for (value, expected) in [
        ("NVIDIA GeForce RTX 3080 Ti", "NVIDIA GeForce RTX 3080 Ti"),
        ("low-power", "low-power"),
        ("auto", "auto"),
    ] {
        let text = format!(r#"{{ "display": {{ "aa": "fxaa", "gpu_adapter": "{value}" }} }}"#);
        let settings = Settings::parse(&text).expect("parse");

        assert_eq!(settings.display.gpu_adapter.as_deref(), Some(expected));

        let resolved = resolve(CliPresentation::default(), &settings).expect("resolve");

        assert_eq!(resolved.gpu_adapter.as_deref(), Some(expected));
    }
}

#[test]
fn the_gpu_adapter_survives_a_round_trip_through_the_file() {
    let root = temp_dir("adapter-roundtrip");
    let path = root.join(SETTINGS_FILE_NAME);
    std::fs::write(
        &path,
        "// hand-written comment\n{\n  \"display\": {\n    \"aa\": \"fxaa\"\n  }\n}\n",
    )
    .expect("write");

    save_gpu_adapter(&path, Some("Intel(R) UHD Graphics 630")).expect("save");

    let text = std::fs::read_to_string(&path).expect("read");
    // The comment and the existing key are preserved.
    assert!(text.contains("// hand-written comment"), "{text}");
    assert!(text.contains("\"aa\": \"fxaa\""), "{text}");

    let settings = Settings::load(&path).expect("load").expect("file");
    assert_eq!(
        settings.display.gpu_adapter.as_deref(),
        Some("Intel(R) UHD Graphics 630")
    );

    // Choosing `Auto` later writes the token, and a missing file is created.
    save_gpu_adapter(&path, None).expect("save auto");
    let settings = Settings::load(&path).expect("load").expect("file");
    assert_eq!(
        settings.display.gpu_adapter.as_deref(),
        Some(GPU_ADAPTER_AUTO)
    );

    let fresh = root.join("fresh.jsonc");
    save_gpu_adapter(&fresh, Some("low-power")).expect("create");
    let settings = Settings::load(&fresh).expect("load").expect("file");
    assert_eq!(settings.display.gpu_adapter.as_deref(), Some("low-power"));

    std::fs::remove_dir_all(root).ok();
}

#[test]
fn writing_the_gpu_adapter_preserves_the_jsonc_layout() {
    let source = "// settings.jsonc\n{\n  // display section\n  \"display\": {\n    // aa\n    \
                  \"aa\": \"smaa\",\n    \"gpu_adapter\": \"old name\"\n  },\n  \"window\": {\n    \
                  \"scale\": 0\n  }\n}\n";

    let updated = with_gpu_adapter(source, Some("new name"));

    assert!(
        updated.contains("\"gpu_adapter\": \"new name\""),
        "{updated}"
    );
    assert!(updated.contains("// display section"), "{updated}");
    assert!(updated.contains("// aa"), "{updated}");
    assert!(!updated.contains("old name"), "{updated}");

    // The result is still a valid file with the same other values.
    let settings = Settings::parse(&updated).expect("parse");
    assert_eq!(settings.display.gpu_adapter.as_deref(), Some("new name"));
    assert_eq!(settings.display.aa, Some(AaMode::Smaa));
    assert_eq!(settings.window.scale, None);
}

#[test]
fn writing_the_gpu_adapter_handles_a_missing_display_section() {
    // A display object without the key gets one inserted.
    let updated = with_gpu_adapter(
        "{\n  \"display\": { \"aa\": \"off\" }\n}",
        Some("low-power"),
    );
    assert_eq!(
        Settings::parse(&updated)
            .expect("parse")
            .display
            .gpu_adapter
            .as_deref(),
        Some("low-power")
    );

    // An empty display object gets the single member (no trailing comma).
    let updated = with_gpu_adapter("{\"display\": {}}", Some("low-power"));
    assert!(updated.contains("\"gpu_adapter\""), "{updated}");
    assert_eq!(
        Settings::parse(&updated)
            .expect("parse")
            .display
            .gpu_adapter
            .as_deref(),
        Some("low-power")
    );

    // A file without a display section gets one, next to its other sections.
    let updated = with_gpu_adapter("{\n  \"window\": { \"scale\": 2 }\n}", Some("low-power"));
    let settings = Settings::parse(&updated).expect("parse");
    assert_eq!(settings.display.gpu_adapter.as_deref(), Some("low-power"));
    assert_eq!(settings.window.scale, Some(2));

    // An empty file becomes a minimal document.
    let updated = with_gpu_adapter("", None);
    assert_eq!(
        Settings::parse(&updated)
            .expect("parse")
            .display
            .gpu_adapter
            .as_deref(),
        Some(GPU_ADAPTER_AUTO)
    );
}

#[test]
fn the_llm_section_is_a_slot_providers_document() {
    let settings = parse(
        r#"{
            "llm": {
                "default": {
                    "provider": {
                        "base_url": "https://api.deepseek.com",
                        "model": "deepseek-chat",
                        "api_key_env": "DEEPSEEK_API_KEY"
                    }
                }
            }
        }"#,
    );

    let llm = settings.llm.expect("the llm section is kept");
    assert_eq!(llm.models(), ["deepseek-chat"]);
    assert_eq!(
        llm.default.provider.base_url, "https://api.deepseek.com",
        "the template endpoint is the owner-specified one"
    );
    assert_eq!(
        llm.default.provider.api_key_env.as_deref(),
        Some("DEEPSEEK_API_KEY"),
        "the key stays in the environment, never in the file"
    );

    // Absent: no LLM choice in the setup screen (the pre-LLM behavior).
    assert_eq!(parse(r#"{ "window": { "scale": 0 } }"#).llm, None);
}

/// The repository `settings.jsonc` itself (the shipped template) parses.
#[test]
fn the_repository_settings_file_parses() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../settings.jsonc");

    if !path.is_file() {
        return;
    }

    let text = std::fs::read_to_string(&path).expect("read the repository settings");

    Settings::parse(&text).expect("the shipped settings.jsonc must parse");
}

#[test]
fn a_broken_llm_section_is_a_visible_launch_error() {
    // Empty endpoint: the document parses but is unusable.
    let error = Settings::parse(
        r#"{ "llm": { "default": { "provider": { "base_url": "", "model": "m" } } } }"#,
    )
    .expect_err("an empty endpoint must not silently default");
    assert!(matches!(error, SettingsError::Llm(_)), "{error}");

    // An unknown slot name is a typo, not a valid override.
    let error = Settings::parse(
        r#"{ "llm": { "default": { "provider": { "base_url": "http://x/v1", "model": "m" } },
                       "slots": { "PURPLE": { "provider": { "base_url": "http://x/v1", "model": "n" } } } } }"#,
    )
    .expect_err("an unknown slot must be reported");
    assert!(matches!(error, SettingsError::Llm(_)), "{error}");

    // An unknown top-level section is still a launch error (typo protection).
    Settings::parse(r#"{ "llm": {}, "lllm": {} }"#)
        .expect_err("an unknown section must be reported");
}

// ---------------------------------------------------------------------------
// Presentation filter and widescreen (`widescreen-and-filter-design.md`)
// ---------------------------------------------------------------------------

#[test]
fn the_presentation_filter_defaults_to_nearest_and_resolves_cli_over_file() {
    // Default: nearest, no switch named.
    let resolved = resolve(CliPresentation::default(), &Settings::default()).expect("resolve");
    assert_eq!(resolved.filter, PresentationFilter::Nearest);

    // The file selects linear.
    let file = parse(r#"{ "display": { "filter": "linear" } }"#);
    assert_eq!(file.display.filter, Some(PresentationFilter::Linear));
    let resolved = resolve(CliPresentation::default(), &file).expect("resolve");
    assert_eq!(resolved.filter, PresentationFilter::Linear);

    // The CLI wins over the file.
    let resolved = resolve(
        CliPresentation {
            filter: Some(PresentationFilter::Nearest),
            ..CliPresentation::default()
        },
        &file,
    )
    .expect("resolve");
    assert_eq!(resolved.filter, PresentationFilter::Nearest);

    // A bad value is a visible launch error, not a silent default.
    let error = Settings::parse(r#"{ "display": { "filter": "bilinear" } }"#)
        .expect_err("an unknown filter must be reported");
    assert!(
        matches!(error, SettingsError::UnsupportedFilter { .. }),
        "{error}"
    );
}

#[test]
fn widescreen_defaults_off_and_accepts_false_true_and_auto() {
    let resolved = resolve(CliPresentation::default(), &Settings::default()).expect("resolve");
    assert_eq!(resolved.widescreen, WidescreenSetting::Off);

    for (text, expected) in [
        (
            r#"{ "display": { "widescreen": false } }"#,
            WidescreenSetting::Off,
        ),
        (
            r#"{ "display": { "widescreen": true } }"#,
            WidescreenSetting::On,
        ),
        (
            r#"{ "display": { "widescreen": "auto" } }"#,
            WidescreenSetting::Auto,
        ),
    ] {
        let file = parse(text);

        assert_eq!(file.display.widescreen, Some(expected), "{text}");
        let resolved = resolve(CliPresentation::default(), &file).expect("resolve");
        assert_eq!(resolved.widescreen, expected, "{text}");
    }

    // `--widescreen` wins over the file.
    let file = parse(r#"{ "display": { "widescreen": false } }"#);
    let resolved = resolve(
        CliPresentation {
            widescreen: Some(WidescreenSetting::On),
            ..CliPresentation::default()
        },
        &file,
    )
    .expect("resolve");
    assert_eq!(resolved.widescreen, WidescreenSetting::On);

    let error = Settings::parse(r#"{ "display": { "widescreen": "sometimes" } }"#)
        .expect_err("an unknown widescreen value must be reported");
    assert!(
        matches!(error, SettingsError::UnsupportedWidescreen { .. }),
        "{error}"
    );
}

#[test]
fn widescreen_auto_follows_the_target_aspect() {
    // 16:9 targets are wider than 4:3; the 4:3 targets are not.
    assert!(!WidescreenSetting::Off.enabled_for(Some(TargetResolution::R1920x1080)));
    assert!(WidescreenSetting::On.enabled_for(Some(TargetResolution::R640x480)));
    assert!(WidescreenSetting::Auto.enabled_for(Some(TargetResolution::R1920x1080)));
    assert!(WidescreenSetting::Auto.enabled_for(Some(TargetResolution::R1280x720)));
    assert!(!WidescreenSetting::Auto.enabled_for(Some(TargetResolution::R640x480)));
    assert!(!WidescreenSetting::Auto.enabled_for(Some(TargetResolution::R1280x960)));
    // Without a named target the window fits the desktop, assumed wide.
    assert!(WidescreenSetting::Auto.enabled_for(None));
}
