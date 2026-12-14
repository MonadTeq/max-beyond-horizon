use super::*;

/// Parsing without `std::env::args` and without checking the `sdl` feature.
fn parse(args: &[&str]) -> Result<Cli> {
    Cli::parse_from(args.iter().map(|arg| (*arg).to_string()))
}

#[test]
fn no_flags_selects_gui_mode() {
    let cli = parse(&[]).expect("пустой список аргументов разбирается");

    assert_eq!(cli.mode, Mode::Ui);
    assert_eq!(cli.config.mode, AppMode::Ui);
}

#[test]
fn ui_flag_is_a_compatible_alias_for_the_default() {
    let cli = parse(&["--ui"]).expect("--ui разбирается");

    assert_eq!(cli.mode, Mode::Ui);
    assert_eq!(cli.config.mode, AppMode::Ui);
}

#[test]
fn fullscreen_and_fps_flags_are_parsed() {
    let cli = parse(&["--ui", "--fullscreen", "--fps", "--scale", "2"])
        .expect("--fullscreen/--fps разбираются");

    assert!(cli.fullscreen);
    assert!(cli.fps_stats);
    assert_eq!(cli.window_scale, Some(2));

    // Defaults: windowed, no presentation statistics.
    let cli = parse(&[]).expect("пустой список аргументов разбирается");
    assert!(!cli.fullscreen);
    assert!(!cli.fps_stats);
}

/// Debug observation mode: `--no-fow` is a flag, off by default, and it does
/// not change any other mode.
#[test]
fn no_fow_flag_is_parsed() {
    let cli = parse(&["--no-fow"]).expect("--no-fow разбирается");

    assert!(cli.no_fow);
    assert_eq!(cli.mode, Mode::Ui, "the flag keeps the interactive mode");

    let cli = parse(&[]).expect("пустой список аргументов разбирается");
    assert!(!cli.no_fow);
}

/// R7 presentation switch: `--hd` / `--hd-scale N` / `--remaster-dir DIR`.
///
/// This is the **flags-only** normalization (`PresentationMode::from_flags`): an
/// empty flag set is the historical `S = 1`, which is also the launch default of
/// the window through `settings.jsonc`/`Settings::default()` — see
/// [`settings_file_fills_in_the_presentation_unless_the_cli_overrides_it`].
/// `--hd` alone is the R0-recommended `S = 2`, `--hd-scale` implies `--hd`, and
/// `--hd-scale 1` is the historical pipeline through the same switch. An
/// unsupported multiplier is a launch error: an asset tag exists only for the
/// shipped `×2`/`×4`.
#[test]
fn hd_flags_select_the_presentation_mode() {
    use max_render::render_scale::{PresentationMode, RenderScale};

    let cli = parse(&[]).expect("пустой список аргументов разбирается");
    assert!(!cli.hd);
    assert_eq!(cli.hd_scale, None);
    assert_eq!(
        cli.presentation().expect("the flags-only default resolves"),
        (PresentationMode::PixelPerfect, RenderScale::PixelPerfect)
    );

    let cli = parse(&["--hd"]).expect("--hd разбирается");
    assert!(cli.hd);
    assert_eq!(
        cli.presentation().expect("--hd resolves"),
        (PresentationMode::Hd, RenderScale::Hd2),
        "the default HD multiplier is the R0 recommendation"
    );

    for (value, expected) in [("2", RenderScale::Hd2), ("4", RenderScale::Hd4)] {
        let cli = parse(&["--hd", "--hd-scale", value]).expect("--hd-scale разбирается");

        assert_eq!(cli.hd_scale, Some(expected.scale()));
        assert_eq!(
            cli.presentation().expect("--hd-scale resolves"),
            (PresentationMode::Hd, expected)
        );
        // `--hd-scale` implies `--hd`.
        let cli = parse(&["--hd-scale", value]).expect("--hd-scale без --hd разбирается");
        assert_eq!(
            cli.presentation().expect("--hd-scale implies --hd"),
            (PresentationMode::Hd, expected)
        );
    }

    // `S = 1` is the historical pipeline via the same switch.
    let cli = parse(&["--hd", "--hd-scale", "1"]).expect("--hd-scale 1 разбирается");
    assert_eq!(
        cli.presentation().expect("S=1 resolves"),
        (PresentationMode::PixelPerfect, RenderScale::PixelPerfect)
    );

    // Any other multiplier is rejected at parse time.
    for value in ["0", "3", "8"] {
        assert!(
            parse(&["--hd", "--hd-scale", value]).is_err(),
            "--hd-scale {value} must be rejected"
        );
    }

    let cli = parse(&["--hd", "--remaster-dir", "D:/hd"]).expect("--remaster-dir разбирается");
    assert_eq!(
        cli.remaster_dir.as_deref(),
        Some(std::path::Path::new("D:/hd"))
    );

    // The switch belongs to the GUI window: headless modes and the direct
    // `--connect --sdl` window reject it instead of silently ignoring it.
    assert!(parse(&["--demo", "save.cam", "--hd"]).is_err());
    assert!(parse(&["--new-game", "--hd"]).is_err());
    assert!(parse(&["--host", "--hd"]).is_err());
    assert!(parse(&["--connect", "127.0.0.1:8082", "--join", "game", "--hd"]).is_err());
}

/// `--resolution WxH`: the standard window targets (`window-resolutions.md`).
/// The window opens exactly `WxH`; `S` follows from the target. The flag is a
/// GUI-window switch (like `--hd`) and cannot be combined with `--scale`; with
/// `--hd-scale`/`--hd` it is accepted only when the render scale matches.
#[test]
fn resolution_flag_selects_a_standard_window_target() {
    use max_render::window_resolution::TargetResolution;

    let cli = parse(&[]).expect("пустой список аргументов разбирается");
    assert_eq!(cli.resolution, None);

    for (value, expected) in [
        ("640x480", TargetResolution::R640x480),
        ("800x600", TargetResolution::R800x600),
        ("1024x768", TargetResolution::R1024x768),
        ("1280x960", TargetResolution::R1280x960),
        ("1280x720", TargetResolution::R1280x720),
        ("1366x768", TargetResolution::R1366x768),
        ("1600x900", TargetResolution::R1600x900),
        ("1920x1080", TargetResolution::R1920x1080),
        ("1920x1440", TargetResolution::R1920x1440),
        ("2560x1920", TargetResolution::Legacy2560x1920),
    ] {
        let cli = parse(&["--resolution", value]).expect("--resolution разбирается");

        assert_eq!(cli.resolution, Some(expected), "--resolution {value}");
        assert_eq!(cli.mode, Mode::Ui, "the flag keeps the interactive mode");
    }

    // Whitespace and the uppercase/typographic separator are accepted.
    assert_eq!(
        parse(&["--resolution", " 1280X960 "])
            .expect("--resolution разбирается")
            .resolution,
        Some(TargetResolution::R1280x960)
    );

    for value in ["1024x720", "1920x1200", "640", "abc", ""] {
        assert!(
            parse(&["--resolution", value]).is_err(),
            "--resolution {value:?} must be rejected"
        );
    }
    assert!(
        parse(&["--resolution"]).is_err(),
        "--resolution без значения"
    );

    // The target is the exact window size: `--scale` is a conflict.
    for scale in ["0", "1", "2"] {
        assert!(
            parse(&["--resolution", "1920x1080", "--scale", scale]).is_err(),
            "--resolution + --scale {scale} must be rejected"
        );
    }

    // `--hd-scale`/`--hd` may only confirm the target's `S`.
    assert!(parse(&["--resolution", "800x600", "--hd-scale", "2"]).is_err());
    assert!(parse(&["--resolution", "640x480", "--hd"]).is_err());
    assert!(parse(&["--resolution", "1920x1080", "--hd-scale", "2"]).is_ok());
    assert!(parse(&["--resolution", "1920x1080", "--hd"]).is_ok());
    assert!(parse(&["--resolution", "1920x1440", "--hd-scale", "4"]).is_err());

    // The switch belongs to the GUI window: headless modes reject it.
    assert!(parse(&["--demo", "save.cam", "--resolution", "800x600"]).is_err());
    assert!(parse(&["--new-game", "--resolution", "800x600"]).is_err());
    assert!(parse(&["--host", "--resolution", "800x600"]).is_err());
    assert!(parse(&[
        "--connect",
        "127.0.0.1:8082",
        "--join",
        "g",
        "--resolution",
        "800x600"
    ])
    .is_err());
}

#[test]
fn demo_flag_selects_headless_demo() {
    let cli = parse(&["--demo", "origins/max-original/SAVE1.CAM", "--turns", "7"])
        .expect("--demo разбирается");

    assert_eq!(cli.mode, Mode::Demo);
    assert_eq!(cli.config.mode, AppMode::Demo);
    assert_eq!(cli.turns, Some(7));
    assert_eq!(
        cli.save.as_deref(),
        Some(std::path::Path::new("origins/max-original/SAVE1.CAM"))
    );
}

#[test]
fn new_game_flag_selects_headless_new_game() {
    let cli = parse(&["--new-game", "--world", "12"]).expect("--new-game разбирается");

    assert_eq!(cli.mode, Mode::NewGame);
    assert_eq!(cli.config.mode, AppMode::NewGame);
}

#[test]
fn connect_flag_selects_headless_connect() {
    let cli =
        parse(&["--connect", "127.0.0.1:8082", "--join", "demo"]).expect("--connect разбирается");

    assert_eq!(cli.mode, Mode::Connect);
    assert_eq!(cli.config.mode, AppMode::Connect);
    assert_eq!(cli.config.horizon_host, "127.0.0.1");
    assert_eq!(cli.config.horizon_port, 8082);
    assert_eq!(cli.game_id.as_deref(), Some("demo"));
    assert!(cli.endpoint.is_none(), "с --join это режим Horizon");
    assert!(!cli.sdl, "без --sdl сессия остаётся headless");
}

#[test]
fn connect_without_join_is_a_direct_host_endpoint() {
    let cli = parse(&["--connect", "127.0.0.1:31554"]).expect("прямой --connect");

    assert_eq!(cli.mode, Mode::Connect);
    assert_eq!(cli.game_id, None);
    assert!(!cli.sdl);
    let endpoint = cli.endpoint.as_ref().expect("прямой endpoint");
    assert_eq!(endpoint.host, "127.0.0.1");
    assert_eq!(endpoint.port, 31554);
}

#[test]
fn direct_connect_defaults_to_the_host_port() {
    let cli = parse(&["--connect", "127.0.0.1"]).expect("прямой --connect без порта");

    assert_eq!(cli.endpoint.expect("endpoint").port, DEFAULT_HOST_PORT);
}

#[test]
fn host_flag_selects_the_server_lobby() {
    let cli = parse(&[
        "--host",
        "--listen",
        "127.0.0.1",
        "--host-port",
        "31554",
        "--min-players",
        "3",
        "--host-policy",
        "eliminate",
    ])
    .expect("--host разбирается");

    assert_eq!(cli.mode, Mode::Host);
    assert_eq!(cli.config.mode, AppMode::Host);
    assert_eq!(cli.listen, Some(Ipv4Addr::LOCALHOST));
    assert_eq!(cli.host_port, Some(31554));
    assert_eq!(cli.min_players, Some(3));
    assert_eq!(
        cli.host_policy,
        Some(SessionPolicy::EliminateAfter {
            ticks: max_app::host::DEFAULT_ELIMINATION_TICKS
        })
    );
    assert!(cli.endpoint.is_none());
}

#[test]
fn host_flags_require_the_host_mode() {
    let error = parse(&["--demo", "save.cam", "--min-players", "3"])
        .expect_err("--min-players без --host отклоняется");

    assert!(error.to_string().contains("--min-players"), "{error:#}");
}

#[test]
fn host_and_connect_are_mutually_exclusive() {
    let error = parse(&["--host", "--connect", "127.0.0.1:31554"])
        .expect_err("--host + --connect отклоняется");

    assert!(error.to_string().contains("--host"), "{error:#}");
}

#[test]
fn host_policy_rejects_unknown_values() {
    let error = parse(&["--host", "--host-policy", "banish"])
        .expect_err("неизвестная политика отклоняется");

    assert!(error.to_string().contains("pause"), "{error:#}");
}

#[test]
fn direct_connect_rejects_sdl() {
    let error = parse(&["--connect", "127.0.0.1:31554", "--sdl"])
        .expect_err("--sdl для прямого --connect отклоняется");

    assert!(error.to_string().contains("--sdl"), "{error:#}");
}

#[test]
fn record_is_accepted_in_the_default_gui_mode() {
    let cli = parse(&["--record", "run.qa"]).expect("--record в GUI разбирается");

    assert_eq!(cli.mode, Mode::Ui);
    assert_eq!(cli.record.as_deref(), Some(std::path::Path::new("run.qa")));
}

/// `--settings PATH` names the `settings.jsonc` read at launch; the default is
/// the file in the working/repository directory (`None` here).
#[test]
fn settings_flag_selects_the_configuration_file() {
    let cli = parse(&["--settings", "D:/cfg/settings.jsonc"]).expect("--settings разбирается");

    assert_eq!(
        cli.settings.as_deref(),
        Some(std::path::Path::new("D:/cfg/settings.jsonc"))
    );

    let cli = parse(&[]).expect("пустой список аргументов разбирается");
    assert_eq!(cli.settings, None);
}

/// `settings.jsonc` supplies the presentation the CLI did not name; the CLI
/// flags replace the same parameter (`CLI > file > default`).
#[test]
fn settings_file_fills_in_the_presentation_unless_the_cli_overrides_it() {
    use max_app::settings::Settings;
    use max_render::render_scale::{PresentationMode, RenderScale};

    let file = Settings::parse(r#"{ "display": { "scale": 4 } }"#).expect("settings parse");

    let cli = parse(&[]).expect("пустой список аргументов разбирается");
    let resolved = cli.presentation_settings(&file).expect("the file resolves");

    assert_eq!(resolved.render_scale, RenderScale::Hd4);
    assert_eq!(resolved.mode, PresentationMode::Hd);

    let cli = parse(&["--hd-scale", "2"]).expect("--hd-scale разбирается");
    let resolved = cli
        .presentation_settings(&file)
        .expect("the CLI overrides the file");

    assert_eq!(resolved.render_scale, RenderScale::Hd2);

    // No file and no CLI flags: the 1:1 default (`DEFAULT_RENDER_SCALE`).
    let cli = parse(&[]).expect("пустой список аргументов разбирается");
    let resolved = cli
        .presentation_settings(&Settings::default())
        .expect("the default resolves");

    assert_eq!(resolved.render_scale, RenderScale::PixelPerfect);
    assert_eq!(resolved.mode, PresentationMode::PixelPerfect);
    assert_eq!(resolved.render_scale.render_size(), (640, 480));

    // The explicit byte-for-byte mode through the same launch path.
    let cli = parse(&["--hd-scale", "1"]).expect("--hd-scale 1 разбирается");
    let resolved = cli
        .presentation_settings(&Settings::default())
        .expect("S=1 resolves");
    assert_eq!(resolved.render_scale, RenderScale::PixelPerfect);
    assert_eq!(resolved.mode, PresentationMode::PixelPerfect);
}

/// GPU anti-aliasing switch (`gpu-aa-design.md`): `--aa off|fxaa|smaa`; the
/// mode is presentation-only and belongs to the GUI window, like `--hd`.
#[test]
fn aa_flag_accepts_off_fxaa_smaa() {
    use max_render::render_scale::{AaMode, RenderScale};

    let cli = parse(&[]).expect("пустой список аргументов разбирается");
    assert_eq!(cli.aa, None);

    for (value, expected) in [
        ("off", AaMode::Off),
        ("OFF", AaMode::Off),
        ("fxaa", AaMode::Fxaa),
        ("FXAA", AaMode::Fxaa),
        ("smaa", AaMode::Smaa),
    ] {
        let cli = parse(&["--aa", value]).expect("--aa разбирается");

        assert_eq!(cli.aa, Some(expected), "--aa {value}");
        assert_eq!(cli.mode, Mode::Ui, "the flag keeps the interactive mode");
    }

    // The CLI value replaces the file value (`CLI > file`), and the render
    // scale stays `S` — the mode never multiplies the frame.
    let file = max_app::settings::Settings::parse(r#"{ "display": { "scale": 2, "aa": "fxaa" } }"#)
        .expect("settings parse");
    let cli = parse(&["--aa", "smaa"]).expect("--aa разбирается");
    let resolved = cli.presentation_settings(&file).expect("resolves");

    assert_eq!(resolved.aa, AaMode::Smaa);
    assert_eq!(
        resolved.render_scale,
        RenderScale::Hd2,
        "aa is not a render factor"
    );
    assert_eq!(resolved.render_scale.render_size(), (1280, 960));
}

#[test]
fn aa_flag_rejects_retired_multipliers_and_headless_modes() {
    // The SSAA numbers are a clean break: `2`/`4` are errors, not aliases.
    for value in ["2", "4", "0", "1", "3", "8", "16", "x2", "two"] {
        let error = parse(&["--aa", value]).expect_err("неподдерживаемое значение");

        assert!(error.to_string().contains("--aa"), "{error:#}");
    }

    assert!(parse(&["--aa"]).is_err(), "--aa без значения");

    // Like `--hd`, the switch belongs to the GUI window: the headless modes and
    // the direct `--connect --sdl` window would silently ignore it.
    assert!(parse(&["--demo", "save.cam", "--aa", "fxaa"]).is_err());
    assert!(parse(&["--new-game", "--aa", "fxaa"]).is_err());
    assert!(parse(&["--host", "--aa", "fxaa"]).is_err());
    assert!(parse(&["--connect", "127.0.0.1:8082", "--join", "g", "--aa", "fxaa"]).is_err());
}

/// GPU sprite upscaler switch (`pixelart-upscaling.md` P1):
/// `--gpu-sprites-upscale none|scalefx`, opt-in, default `none`, and only
/// meaningful with the GPU sprite pass in the GUI window.
#[test]
fn gpu_sprites_upscale_flag_is_opt_in_and_gui_only() {
    use max_render::gpu_sprites::SpriteUpscale;

    let cli = parse(&[]).expect("пустой список аргументов разбирается");
    assert_eq!(cli.gpu_sprites_upscale, SpriteUpscale::None);

    let cli = parse(&["--gpu-sprites", "--gpu-sprites-upscale", "scalefx"])
        .expect("--gpu-sprites-upscale scalefx разбирается");
    assert_eq!(cli.gpu_sprites_upscale, SpriteUpscale::ScaleFx);

    let cli = parse(&["--gpu-sprites", "--gpu-sprites-upscale", "none"])
        .expect("--gpu-sprites-upscale none разбирается");
    assert_eq!(cli.gpu_sprites_upscale, SpriteUpscale::None);

    assert!(
        parse(&["--gpu-sprites", "--gpu-sprites-upscale", "xbrz"]).is_err(),
        "an unsupported upscaler must be a launch error"
    );
    assert!(
        parse(&["--gpu-sprites-upscale", "scalefx"]).is_err(),
        "the upscaler is a switch of the GPU sprite pass"
    );
    assert!(parse(&["--demo", "save.cam", "--gpu-sprites-upscale", "scalefx"]).is_err());
    assert!(parse(&["--new-game", "--gpu-sprites-upscale", "scalefx"]).is_err());
}

/// Factory-light glow switch (`bloom-design.md`): `--bloom off|on`,
/// `--bloom-intensity N`, `--bloom-radius N`; presentation-only and GUI-only,
/// like `--aa`.
#[test]
fn bloom_flags_accept_off_on_and_the_documented_ranges() {
    use max_render::bloom::BloomSettings;
    use max_render::render_scale::{AaMode, RenderScale};

    let cli = parse(&[]).expect("пустой список аргументов разбирается");
    assert_eq!(cli.bloom, None);
    assert_eq!(cli.bloom_intensity, None);
    assert_eq!(cli.bloom_radius, None);

    for (value, expected) in [("off", false), ("OFF", false), ("on", true), ("On", true)] {
        let cli = parse(&["--bloom", value]).expect("--bloom разбирается");

        assert_eq!(cli.bloom, Some(expected), "--bloom {value}");
        assert_eq!(cli.mode, Mode::Ui, "the flag keeps the interactive mode");
    }

    // The ranges of `bloom-design.md` §4.1: 0..=100 % and 1..=4 px.
    for percent in [0u8, 1, 25, 50, 75, 100] {
        let cli = parse(&["--bloom-intensity", &percent.to_string()]).expect("in range");
        assert_eq!(cli.bloom_intensity, Some(percent));
    }
    for radius in [1u8, 2, 3, 4] {
        let cli = parse(&["--bloom-radius", &radius.to_string()]).expect("in range");
        assert_eq!(cli.bloom_radius, Some(radius));
    }

    // The per-class flags: the flash (intensive, larger) and the fuel glow.
    for percent in [0u8, 50, 100] {
        let cli = parse(&["--bloom-flash-intensity", &percent.to_string()]).expect("in range");
        assert_eq!(cli.bloom_flash_intensity, Some(percent));
        let cli = parse(&["--bloom-fuel-intensity", &percent.to_string()]).expect("in range");
        assert_eq!(cli.bloom_fuel_intensity, Some(percent));
    }
    for radius in [1u8, 3, 4] {
        let cli = parse(&["--bloom-flash-radius", &radius.to_string()]).expect("in range");
        assert_eq!(cli.bloom_flash_radius, Some(radius));
    }

    // The CLI wins over the file one value at a time.
    let file = max_app::settings::Settings::parse(
        r#"{ "display": { "scale": 2, "bloom": "on", "bloom_intensity": 25,
             "bloom_radius": 1 } }"#,
    )
    .expect("settings parse");
    let cli = parse(&[
        "--bloom",
        "off",
        "--bloom-intensity",
        "75",
        "--bloom-radius",
        "3",
        "--bloom-flash-intensity",
        "100",
        "--bloom-flash-radius",
        "4",
        "--bloom-fuel-intensity",
        "10",
    ])
    .expect("flags parse");
    let resolved = cli.presentation_settings(&file).expect("resolves");

    assert_eq!(
        resolved.bloom,
        BloomSettings::on(75, 3)
            .and_then(|settings| settings.with_flash(100, 4))
            .and_then(|settings| settings.with_fuel(10))
            .expect("in range")
            .with_enabled(false)
    );
    assert_eq!(resolved.aa, AaMode::Off);
    assert_eq!(
        resolved.render_scale,
        RenderScale::Hd2,
        "the glow is not a render factor"
    );
}

#[test]
fn bloom_flags_reject_out_of_range_values_and_headless_modes() {
    for value in ["1", "0", "true", "yes", "glow", ""] {
        let error = parse(&["--bloom", value]).expect_err("неподдерживаемое значение");

        assert!(error.to_string().contains("--bloom"), "{error:#}");
    }

    for value in ["101", "150", "-1", "x"] {
        let error = parse(&["--bloom-intensity", value]).expect_err("вне диапазона");

        assert!(error.to_string().contains("--bloom-intensity"), "{error:#}");
    }

    for value in ["0", "5", "-2", "x"] {
        let error = parse(&["--bloom-radius", value]).expect_err("вне диапазона");

        assert!(error.to_string().contains("--bloom-radius"), "{error:#}");
    }

    for value in ["101", "150", "-1", "x"] {
        let error = parse(&["--bloom-flash-intensity", value]).expect_err("вне диапазона");

        assert!(
            error.to_string().contains("--bloom-flash-intensity"),
            "{error:#}"
        );
        let error = parse(&["--bloom-fuel-intensity", value]).expect_err("вне диапазона");

        assert!(
            error.to_string().contains("--bloom-fuel-intensity"),
            "{error:#}"
        );
    }

    for value in ["0", "5", "-2", "x"] {
        let error = parse(&["--bloom-flash-radius", value]).expect_err("вне диапазона");

        assert!(
            error.to_string().contains("--bloom-flash-radius"),
            "{error:#}"
        );
    }

    assert!(parse(&["--bloom"]).is_err(), "--bloom без значения");
    assert!(parse(&["--bloom-intensity"]).is_err());
    assert!(parse(&["--bloom-radius"]).is_err());
    assert!(parse(&["--bloom-flash-intensity"]).is_err());
    assert!(parse(&["--bloom-flash-radius"]).is_err());
    assert!(parse(&["--bloom-fuel-intensity"]).is_err());

    // Like `--aa`, the switches belong to the GUI window: a headless mode or the
    // direct `--connect --sdl` window would silently ignore them.
    assert!(parse(&["--demo", "save.cam", "--bloom", "on"]).is_err());
    assert!(parse(&["--new-game", "--bloom", "on"]).is_err());
    assert!(parse(&["--host", "--bloom-radius", "2"]).is_err());
    assert!(parse(&[
        "--connect",
        "127.0.0.1:8082",
        "--join",
        "g",
        "--bloom-intensity",
        "25"
    ])
    .is_err());
}

#[test]
fn record_is_rejected_in_headless_modes() {
    let error = parse(&["--demo", "save.cam", "--record", "run.qa"])
        .expect_err("--record с --demo должен отклоняться");

    assert!(error.to_string().contains("--record"), "{error:#}");
}

#[test]
fn sdl_still_requires_connect() {
    let error = parse(&["--sdl"]).expect_err("--sdl без --connect отклоняется");

    assert!(error.to_string().contains("--connect"), "{error:#}");
}

#[test]
fn unknown_flag_is_rejected() {
    let error = parse(&["--bogus"]).expect_err("неизвестный флаг отклоняется");

    assert!(error.to_string().contains("--bogus"), "{error:#}");
}

#[cfg(not(feature = "sdl"))]
#[test]
fn gui_without_sdl_feature_reports_a_build_hint() {
    let cli = parse(&[]).expect("аргументы разбираются без SDL");

    let error = cli
        .ensure_gui_available()
        .expect_err("без feature sdl GUI недоступен");
    let text = format!("{error:#}");

    assert!(text.contains("feature sdl"), "{text}");
    assert!(text.contains("--demo"), "{text}");
    assert!(text.contains("--new-game"), "{text}");
    assert!(text.contains("--connect"), "{text}");
}

#[cfg(feature = "sdl")]
#[test]
fn gui_is_available_with_sdl_feature() {
    parse(&[])
        .expect("аргументы разбираются")
        .ensure_gui_available()
        .expect("с feature sdl GUI доступен");
}

/// Telemetry flags (Ar9): `--debug-trace` turns the request on and
/// `--metrics-endpoint` selects the OTLP HTTP port.
#[test]
fn debug_trace_selects_the_metrics_endpoint() {
    let cli =
        parse(&["--debug-trace", "--metrics-endpoint", "7071"]).expect("telemetry flags parse");

    assert!(cli.debug_trace);
    assert_eq!(cli.metrics_endpoint, 7071);

    let config = cli
        .trace_exporter()
        .expect("--debug-trace requests telemetry");
    assert_eq!(config.level, log_level());
}

#[test]
fn metrics_endpoint_requires_a_valid_port() {
    for value in ["0", "65536", "port"] {
        assert!(
            parse(&["--metrics-endpoint", value]).is_err(),
            "--metrics-endpoint {value} must be rejected"
        );
    }
}

/// UAT (`--uat`): the per-turn autosaves plus the panic backtrace. The flag is
/// mode-agnostic (the GUI session needs it most), `--autosave-every-turn` is the
/// saves alone, and the directory is resolved at parse time.
#[test]
fn uat_enables_the_per_turn_autosave_and_resolves_the_directory() {
    let cli = parse(&["--uat"]).expect("--uat разбирается");

    assert!(cli.uat);
    assert!(cli.config.autosave_every_turn);
    let dir = cli
        .config
        .uat_saves_dir
        .as_ref()
        .expect("the UAT directory resolves");
    assert!(
        dir.ends_with("qa-uat/saves"),
        "the default directory is the UAT subdirectory: {}",
        dir.display()
    );

    // The saves alone: no forced backtrace.
    let cli = parse(&["--autosave-every-turn"]).expect("--autosave-every-turn разбирается");
    assert!(!cli.uat);
    assert!(cli.config.autosave_every_turn);

    // The flag is accepted by the headless modes, where the demo plays turns.
    assert!(parse(&["--demo", "save.cam", "--uat"]).is_ok());

    // Off by default.
    let cli = parse(&[]).expect("пустой список аргументов разбирается");
    assert!(!cli.uat);
    assert!(!cli.config.autosave_every_turn);
    assert_eq!(cli.config.uat_saves_dir, None);
}

/// `--uat-save-dir DIR` overrides the directory; naming it without the feature
/// is a launch error instead of a silent no-op.
#[test]
fn uat_save_dir_overrides_and_requires_the_feature() {
    let cli = parse(&["--uat", "--uat-save-dir", "D:/uat"]).expect("--uat-save-dir разбирается");

    assert_eq!(
        cli.config.uat_saves_dir.as_deref(),
        Some(std::path::Path::new("D:/uat"))
    );

    assert!(
        parse(&["--uat-save-dir", "D:/uat"]).is_err(),
        "the directory alone is a no-op and must be rejected"
    );
    assert!(parse(&["--uat", "--uat-save-dir"]).is_err(), "no value");
}

/// `--user-dir`/`--save-dir` name the player-data root (`distro-installers.md`
/// §B); the data paths keep their own values. Without the flag the working
/// folder is the default when no catalog is resolved (`--data-dir` given).
#[test]
fn user_dir_flag_names_the_player_data_root() {
    let cli = parse(&["--data-dir", "D:/data", "--user-dir", "D:/install"])
        .expect("--user-dir разбирается");
    assert_eq!(
        cli.config.user_dir.as_deref(),
        Some(std::path::Path::new("D:/install"))
    );
    assert_eq!(
        cli.config.max_res,
        std::path::PathBuf::from("D:/data/MAX.RES"),
        "--user-dir does not touch the data paths"
    );

    // `--save-dir` is the short alias of the same root.
    let cli = parse(&["--data-dir", "D:/data", "--save-dir", "D:/install"])
        .expect("--save-dir разбирается");
    assert_eq!(
        cli.config.user_dir.as_deref(),
        Some(std::path::Path::new("D:/install"))
    );
    assert_eq!(
        cli.config.max_res,
        std::path::PathBuf::from("D:/data/MAX.RES")
    );

    // No flag and no catalog: the working folder is the install directory.
    let cli = parse(&["--data-dir", "D:/data"]).expect("default user dir");
    assert_eq!(cli.config.user_dir, std::env::current_dir().ok());

    assert!(parse(&["--user-dir"]).is_err(), "no value");
    assert!(parse(&["--save-dir"]).is_err(), "no value");
}
