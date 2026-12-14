use super::*;

/// The main-menu `Options` window shows the default match mode of a fresh game:
/// turn-based (owner decision 2026-12-03), like `LocalSetup::default`.
#[test]
fn preferences_show_the_default_match_mode() {
    let info = PreferencesInfo::default();

    assert_eq!(info.play_mode, PlayMode::TurnBased);
    assert_eq!(info.play_mode_text(), "Play Mode: Turn Based");
}

fn dialog(variant: PreferencesVariant) -> PreferencesDialog {
    PreferencesDialog::new(variant, Preferences::default(), PreferencesInfo::default())
}

/// `OptionsMenu::Init` layout for `PREFSPIC` (without the debug section).
///
/// `window_uly` = 20; section +20; each option with `ulx == 25` +20; label
/// after drawing `−7` (`20 − (10 + 3)`).
#[test]
fn in_game_layout_matches_the_cpp_window_uly_algorithm() {
    let dialog = dialog(PreferencesVariant::InGame);
    let y = |key| dialog.row(key).map(|row| row.y);

    assert_eq!(y(PrefKey::MusicVolumeLabel), Some(60));
    assert_eq!(y(PrefKey::MusicLevel), Some(73));
    assert_eq!(y(PrefKey::DisableMusic), Some(73));
    assert_eq!(y(PrefKey::FxSoundLevel), Some(93));
    assert_eq!(y(PrefKey::DisableFx), Some(93));
    assert_eq!(y(PrefKey::VoiceLevel), Some(113));
    assert_eq!(y(PrefKey::MovieLevel), Some(133));
    assert_eq!(y(PrefKey::AutoSave), Some(153));
    assert_eq!(y(PrefKey::PlayerName), Some(173));
    assert_eq!(y(PrefKey::Effects), Some(213));
    assert_eq!(y(PrefKey::ClickScroll), Some(213));
    assert_eq!(y(PrefKey::FastMovement), Some(233));
    assert_eq!(y(PrefKey::EnemyHalt), Some(253));
    assert_eq!(y(PrefKey::QuickScroll), Some(273));
    assert_eq!(y(PrefKey::TurnTimer), Some(313));
    assert_eq!(y(PrefKey::EndTurn), Some(313));
    assert_eq!(y(PrefKey::PlayModeLabel), Some(333));
    assert_eq!(y(PrefKey::OpponentLabel), Some(346));
    assert_eq!(y(PrefKey::VictoryLabel), Some(359));

    // `enhanced_graphics`/`host_address`/`host_port` — only `SETUPPIC`.
    assert!(dialog.row(PrefKey::EnhancedGraphics).is_none());
    assert!(dialog.row(PrefKey::HostAddress).is_none());
    assert!(dialog.row(PrefKey::HostPort).is_none());
    assert_eq!(dialog.rows().len(), 23);
}

/// `SETUPPIC`: `Init` ends at the `preferences` section.
#[test]
fn setup_layout_stops_at_the_preferences_section() {
    let dialog = dialog(PreferencesVariant::Setup);
    let y = |key| dialog.row(key).map(|row| row.y);

    assert_eq!(y(PrefKey::MusicVolumeLabel), Some(60));
    // Label subtracts 7: the checkbox on the right is drawn at 53.
    assert_eq!(y(PrefKey::EnhancedGraphics), Some(53));
    assert_eq!(y(PrefKey::HostAddress), Some(173));
    assert_eq!(y(PrefKey::HostPort), Some(193));
    assert_eq!(y(PrefKey::PlayerName), Some(213));
    assert!(dialog.row(PrefKey::Effects).is_none());
    assert_eq!(dialog.rows().len(), 14);
}

/// The debug section (`invalid`) follows the C++ `Init` exactly: the in-game
/// list starts at `-20`, the three read-only `options` labels are dropped and the
/// six debug controls land at 313/313/333/333/353/353 — above the 383 button row.
#[cfg(debug_assertions)]
#[test]
fn debug_layout_matches_the_cpp_window_uly_algorithm() {
    let prefs = Preferences {
        debug: true,
        ..Preferences::default()
    };
    let dialog = PreferencesDialog::new(
        PreferencesVariant::InGame,
        prefs,
        PreferencesInfo::default(),
    );
    let y = |key| dialog.row(key).map(|row| row.y);

    assert!(dialog.has_debug_section());

    // `window_uly = -20`: the whole shared block is 40 px higher than usual.
    assert_eq!(y(PrefKey::MusicVolumeLabel), Some(20));
    assert_eq!(y(PrefKey::TurnTimer), Some(273));
    // The three labels the debug section replaces.
    assert!(dialog.row(PrefKey::PlayModeLabel).is_none());
    assert!(dialog.row(PrefKey::OpponentLabel).is_none());
    assert!(dialog.row(PrefKey::VictoryLabel).is_none());
    // Six debug controls: `disable_fire`/`real_time`, then four team fields.
    assert_eq!(y(PrefKey::DisableFire), Some(313));
    assert_eq!(y(PrefKey::RealTime), Some(313));
    assert_eq!(y(PrefKey::RedTeamPlayer), Some(333));
    assert_eq!(y(PrefKey::GreenTeamPlayer), Some(333));
    assert_eq!(y(PrefKey::BlueTeamPlayer), Some(353));
    assert_eq!(y(PrefKey::GrayTeamPlayer), Some(353));
    assert_eq!(dialog.rows().len(), 26);

    let last = dialog.rows().last().expect("debug row");
    assert!(
        last.y + 20 <= 383,
        "debug section ends above the dialog buttons: y = {}",
        last.y
    );

    // `SETUPPIC` still stops at `preferences`: no debug controls in the menu.
    let setup = PreferencesDialog::new(
        PreferencesVariant::Setup,
        Preferences {
            debug: true,
            ..Preferences::default()
        },
        PreferencesInfo::default(),
    );
    assert!(setup.rows().iter().all(|row| row.key.team_slot().is_none()));
    assert_eq!(setup.rows().len(), 14);
}

/// The gate needs both a debug build (`#if !defined(NDEBUG)`) and `settings["debug"]`.
#[test]
fn debug_section_is_gated_by_the_build_and_the_setting() {
    let enabled = Preferences {
        debug: true,
        ..Preferences::default()
    };

    assert_eq!(debug_section_enabled(&enabled), DEBUG_SECTION_BUILT);
    assert!(!debug_section_enabled(&Preferences::default()));
    assert!(
        !dialog(PreferencesVariant::InGame).has_debug_section(),
        "`debug = 0` (settings.cpp default) keeps the section out"
    );
}

/// The QA/`preferences.ini` names of the debug controls and their C++ ranges.
#[test]
fn debug_keys_parse_and_carry_the_cpp_ranges() {
    for (key, name) in [
        (PrefKey::DisableFire, "disable_fire"),
        (PrefKey::RealTime, "real_time"),
        (PrefKey::RedTeamPlayer, "red_team_player"),
        (PrefKey::GreenTeamPlayer, "green_team_player"),
        (PrefKey::BlueTeamPlayer, "blue_team_player"),
        (PrefKey::GrayTeamPlayer, "gray_team_player"),
    ] {
        assert_eq!(key.name(), name);
        assert_eq!(PrefKey::parse(name), Some(key));
    }

    assert_eq!(PrefKey::parse("red_team"), Some(PrefKey::RedTeamPlayer));
    assert!(PrefKey::DisableFire.is_checkbox());
    assert!(PrefKey::RealTime.is_checkbox());
    assert!(!PrefKey::DisableFire.is_edit());
    assert!(PrefKey::RedTeamPlayer.is_edit());
    assert!(!PrefKey::RedTeamPlayer.is_checkbox());
    assert_eq!(PrefKey::range(PrefKey::RedTeamPlayer), (0, 3));
    assert_eq!(PrefKey::range(PrefKey::GrayTeamPlayer), (0, 3));
    assert_eq!(PrefKey::RedTeamPlayer.team_slot(), Some(0));
    assert_eq!(PrefKey::GrayTeamPlayer.team_slot(), Some(3));
    assert_eq!(PrefKey::RealTime.team_slot(), None);
}

/// The team slots are `0..=3` (`TEAM_TYPE_NONE..=TEAM_TYPE_REMOTE`) and clamp.
#[test]
fn team_slots_roundtrip_and_clamp_like_the_edit_fields() {
    let mut prefs = Preferences::default();
    assert_eq!(
        prefs.team_players,
        [
            TeamKind::Player,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None
        ]
    );
    assert_eq!(prefs.int_value(PrefKey::RedTeamPlayer), Some(1));
    assert_eq!(prefs.int_value(PrefKey::GreenTeamPlayer), Some(2));

    assert!(prefs.set_int(PrefKey::RedTeamPlayer, 3));
    assert_eq!(prefs.team_players[0], TeamKind::Remote);

    // Clamped: `Eliminated` (4) is not reachable from the dialog.
    assert!(prefs.set_int(PrefKey::BlueTeamPlayer, 9));
    assert_eq!(prefs.team_players[2], TeamKind::Remote);
    assert!(prefs.set_int(PrefKey::BlueTeamPlayer, -1));
    assert_eq!(prefs.team_players[2], TeamKind::None);

    // Checkbox accessors.
    assert!(!prefs.bool_value(PrefKey::DisableFire).unwrap_or(true));
    assert!(prefs.set_bool(PrefKey::DisableFire, true));
    assert!(prefs.disable_fire);
    assert!(prefs.set_bool(PrefKey::RealTime, true));
    assert!(prefs.real_time);
}

/// Settings file: the debug section survives write → read.
#[test]
fn debug_preferences_file_roundtrip() {
    let dir = std::env::temp_dir().join(format!(
        "max-brh-prefs-debug-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|time| time.as_nanos())
            .unwrap_or(0)
    ));
    let path = preferences_path_for(&dir);
    let prefs = Preferences {
        debug: true,
        disable_fire: true,
        real_time: true,
        team_players: [
            TeamKind::Remote,
            TeamKind::None,
            TeamKind::Player,
            TeamKind::Computer,
        ],
        ..Preferences::default()
    };

    prefs.save_file(&path).expect("save");
    let loaded = Preferences::load_file(&path).expect("load");
    assert_eq!(loaded, prefs);

    let text = std::fs::read_to_string(&path).expect("file");
    assert!(text.contains("debug=1"), "{text}");
    assert!(text.contains("disable_fire=1"), "{text}");
    assert!(text.contains("red_team_player=3"), "{text}");
    assert!(text.contains("gray_team_player=2"), "{text}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// A click on a checkbox toggles the value (like `win_button_down` in C++),
/// `Enter` — `Done`, `Esc` — `Cancel`.
#[test]
fn checkbox_click_toggles_and_enter_is_done() {
    let mut dialog = dialog(PreferencesVariant::InGame);
    let rect = dialog.screen_rect(PrefKey::Effects).expect("effects");
    let center = (rect.ulx + rect.width / 2, rect.uly + rect.height / 2);

    assert!(dialog.draft.effects);
    assert_eq!(
        dialog.input(InputEvent::MouseClick(center.0, center.1)),
        PreferencesAction::Changed
    );
    assert!(!dialog.draft.effects);

    // `Tab`/`Space`: focus starts from the first control (`Volume:` label),
    // the second `Tab` — the `Music` slider; `Space` on a slider does nothing.
    dialog.focus = None;
    assert_eq!(
        dialog.input(InputEvent::Key(Key::Tab)),
        PreferencesAction::None
    );
    assert_eq!(
        dialog.input(InputEvent::Key(Key::Tab)),
        PreferencesAction::None
    );
    let focus = dialog.focus.expect("focus");
    assert_eq!(dialog.rows()[focus].key, PrefKey::MusicLevel);
    assert_eq!(
        dialog.input(InputEvent::Key(Key::Char(' '))),
        PreferencesAction::None,
        "Space на слайдере ничего не делает"
    );

    assert_eq!(
        dialog.input(InputEvent::Key(Key::Enter)),
        PreferencesAction::Done
    );
    assert_eq!(
        dialog.input(InputEvent::Key(Key::Escape)),
        PreferencesAction::Cancel
    );
}

/// A click on a slider sets the value by the `UpdateSlider` formula.
#[test]
fn slider_click_sets_the_value_by_track_position() {
    let mut dialog = dialog(PreferencesVariant::InGame);
    let x = dialog
        .slider_screen_x(PrefKey::QuickScroll, 36)
        .expect("slider");
    let expected = dialog.slider_value_at(PrefKey::QuickScroll, x).unwrap();
    let rect = dialog.screen_rect(PrefKey::QuickScroll).expect("row");
    let y = rect.uly + rect.height / 2;

    assert_eq!(
        dialog.input(InputEvent::MouseClick(x, y)),
        PreferencesAction::Changed
    );
    assert_eq!(dialog.draft.quick_scroll, expected);
    assert!((expected - 36).abs() <= 1, "квантование жёлоба: {expected}");

    // Keyboard: Right/Left move the focused slider.
    dialog.focus = dialog
        .rows()
        .iter()
        .position(|row| row.key == PrefKey::QuickScroll);
    dialog.input(InputEvent::Key(Key::Right));
    assert_eq!(dialog.draft.quick_scroll, expected + 4);
}

/// The slider is **dragged**: a press starts the value, every pointer move while the
/// left button is held re-points it (C++ `OptionsMenu::ProcessKeyPress` calls
/// `UpdateSlider` on each frame with `MOUSE_PRESS_LEFT`, `optionsmenu.cpp:486-498`),
/// and the release ends the drag — the pointer no longer changes the value.
#[test]
fn slider_drag_follows_the_pointer_while_the_button_is_held() {
    let mut dialog = dialog(PreferencesVariant::InGame);
    let rect = dialog.screen_rect(PrefKey::MusicLevel).expect("row");
    let y = rect.uly + rect.height / 2;
    let start = dialog.slider_screen_x(PrefKey::MusicLevel, 20).expect("x");
    let far = dialog.slider_screen_x(PrefKey::MusicLevel, 80).expect("x");
    let at_start = dialog.slider_value_at(PrefKey::MusicLevel, start).unwrap();
    let at_far = dialog.slider_value_at(PrefKey::MusicLevel, far).unwrap();

    // A press over the slider: the value appears at the press point.
    crate::press::arm(start, y);
    assert_eq!(
        dialog.input(InputEvent::MouseClick(start, y)),
        PreferencesAction::Changed
    );
    assert_eq!(
        dialog.draft.music_level, at_start,
        "value at the press point (57 px quantization)"
    );

    // The pointer moves: the value follows it.
    crate::press::track(far, y);
    assert_eq!(
        dialog.input(InputEvent::MouseMove(far, y)),
        PreferencesAction::Changed
    );
    assert_eq!(
        dialog.draft.music_level, at_far,
        "value follows the pointer (57 px quantization)"
    );
    assert!(at_far > at_start, "the drag moved the value up");

    // Outside the groove the value saturates at the range end (`DrawSlider`,
    // `optionsmenu.cpp:274-275`), the drag is not lost.
    let past = rect.lrx() + 200;
    crate::press::track(past, y);
    assert_eq!(
        dialog.input(InputEvent::MouseMove(past, y)),
        PreferencesAction::Changed
    );
    assert_eq!(
        dialog.draft.music_level,
        PrefKey::MusicLevel.range().1,
        "clamped to range_max"
    );

    // A move without a held button changes nothing: no drag is active.
    crate::press::release(past, y);
    let (min, max) = PrefKey::MusicLevel.range();
    assert!((min..=max).contains(&dialog.draft.music_level));
    assert_eq!(
        dialog.input(InputEvent::MouseMove(far, y)),
        PreferencesAction::None,
        "the released slider does not follow the pointer"
    );
    assert_eq!(
        dialog.draft.music_level, max,
        "the value stays where the release left it"
    );

    crate::press::clear();
}

/// A drag that began on a checkbox or an edit field does not touch a slider, and a
/// pointer move over a slider without a press does nothing.
#[test]
fn only_a_press_on_the_slider_starts_the_drag() {
    let mut dialog = dialog(PreferencesVariant::InGame);
    let effects = dialog.screen_rect(PrefKey::Effects).expect("checkbox");
    let before = dialog.draft.music_level;
    let slider_y = dialog
        .screen_rect(PrefKey::MusicLevel)
        .expect("slider row")
        .uly
        + 10;

    crate::press::arm(effects.ulx + 4, effects.uly + 4);
    assert_eq!(
        dialog.input(InputEvent::MouseMove(effects.lrx() + 400, slider_y)),
        PreferencesAction::None,
        "the drag belongs to the pressed control"
    );
    assert_eq!(dialog.draft.music_level, before);

    crate::press::release(effects.ulx + 4, effects.uly + 4);
    crate::press::clear();
}

/// Name field: click, input, `Enter` — the value into the draft (C++ `TextEdit`).
#[test]
fn player_name_edit_accepts_typing_and_enter() {
    let mut dialog = dialog(PreferencesVariant::Setup);
    let rect = dialog.screen_rect(PrefKey::PlayerName).expect("name");
    let (x, y) = (rect.ulx + 4, rect.uly + rect.height / 2);

    dialog.input(InputEvent::MouseClick(x, y));
    assert!(dialog.editing().is_some());

    for _ in 0..16 {
        dialog.input(InputEvent::Key(Key::Backspace));
    }
    for character in "Commander".chars() {
        dialog.input(InputEvent::Key(Key::Char(character)));
    }
    dialog.input(InputEvent::Key(Key::Enter));

    assert_eq!(dialog.draft.player_name, "Commander");
    assert!(dialog.editing().is_none());
}

/// Non-ASCII input in the `Preferences` name field is rejected without a panic:
/// the name lives here now (the setup `OPTNFRM` screen has no field), and the
/// TGN font has no glyphs for it. TC-1111's name half.
#[test]
fn player_name_edit_rejects_non_ascii_without_panicking() {
    let mut dialog = dialog(PreferencesVariant::Setup);
    let rect = dialog.screen_rect(PrefKey::PlayerName).expect("name");
    let (x, y) = (rect.ulx + 4, rect.uly + rect.height / 2);

    dialog.input(InputEvent::MouseClick(x, y));
    assert!(dialog.editing().is_some());

    let before = dialog.draft.player_name.clone();

    for character in "Командир 汉字".chars() {
        dialog.input(InputEvent::Key(Key::Char(character)));
    }

    assert_eq!(
        dialog.draft.player_name, before,
        "non-ASCII characters are rejected by the text edit"
    );

    dialog.input(InputEvent::Key(Key::Enter));
    assert_eq!(dialog.draft.player_name, before);
    assert!(dialog.editing().is_none());
}

/// `IniPreferences` — exactly 7 V70 fields.
#[test]
fn ini_preferences_roundtrip() {
    let mut prefs = Preferences::default();
    prefs.effects = false;
    prefs.click_scroll = false;
    prefs.quick_scroll = 40;
    prefs.fast_movement = false;
    prefs.follow_unit = true;
    prefs.auto_select = true;
    prefs.enemy_halt = false;

    let ini = prefs.to_ini();
    assert_eq!(
        ini,
        IniPreferences {
            effects: 0,
            click_scroll: 0,
            quick_scroll: 40,
            fast_movement: 0,
            follow_unit: 1,
            auto_select: 1,
            enemy_halt: 0,
        }
    );

    let mut restored = Preferences::default();
    restored.apply_ini(ini);
    assert_eq!(
        (
            restored.effects,
            restored.click_scroll,
            restored.quick_scroll,
            restored.fast_movement,
            restored.follow_unit,
            restored.auto_select,
            restored.enemy_halt,
        ),
        (false, false, 40, false, true, true, false)
    );
}

/// The settings file survives write/read (C++ `settings.json`).
#[test]
fn preferences_file_roundtrip() {
    let dir = std::env::temp_dir().join(format!(
        "max-brh-prefs-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|time| time.as_nanos())
            .unwrap_or(0)
    ));
    let path = preferences_path_for(&dir);
    let mut prefs = Preferences::default();
    prefs.effects = false;
    prefs.quick_scroll = 40;
    prefs.disable_fx = true;
    prefs.player_name = "Cmdr".to_string();
    // Debug observation mode: the value survives the file round trip.
    prefs.no_fow = true;

    prefs.save_file(&path).expect("save");
    let loaded = Preferences::load_file(&path).expect("load");

    assert_eq!(loaded, prefs);
    assert!(
        loaded.no_fow,
        "no_fow must be read back from preferences.ini"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Campaign progression is persistent user state (`settings.cpp:102/105`,
/// plan M5): `last_campaign`/`game_file_number` are written to and read from
/// `preferences.ini` **byte for byte** — no rounding, clamping or defaults on
/// the way through the file.
#[test]
fn campaign_progress_roundtrips_the_settings_file_byte_for_byte() {
    let dir = std::env::temp_dir().join(format!(
        "max-brh-prefs-campaign-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|time| time.as_nanos())
            .unwrap_or(0)
    ));
    let path = preferences_path_for(&dir);
    let second = dir.join("preferences-copy.ini");
    let mut prefs = Preferences::default();
    prefs.last_campaign = 4;
    prefs.game_file_number = 3;

    prefs.save_file(&path).expect("save");
    let bytes = std::fs::read(&path).expect("the settings file exists");

    let loaded = Preferences::load_file(&path).expect("load");
    assert_eq!(loaded, prefs, "the values survive write → read");
    assert_eq!(loaded.last_campaign, 4);
    assert_eq!(loaded.game_file_number, 3);

    // A second write of the loaded values produces the same bytes.
    loaded.save_file(&second).expect("second save");
    assert_eq!(
        std::fs::read(&second).expect("the copy exists"),
        bytes,
        "preferences.ini must round-trip byte for byte"
    );

    // `settings.cpp` defaults: 1/1 for a file without the keys (an old
    // `preferences.ini` of a client without the campaign stage).
    std::fs::write(&path, "player_name=Cmdr\n").expect("legacy file");
    let legacy = Preferences::load_file(&path).expect("legacy load");
    assert_eq!(legacy.last_campaign, 1);
    assert_eq!(legacy.game_file_number, 1);
    assert_eq!(legacy.player_name, "Cmdr");

    let _ = std::fs::remove_dir_all(&dir);
}

/// By default effects and sound are on (`settings.cpp`: `effects = 1`,
/// `disable_fx = 0`).
#[test]
fn defaults_match_settings_cpp() {
    let prefs = Preferences::default();
    assert!(prefs.effects);
    assert!(prefs.sound_enabled());
    assert!((prefs.sound_volume() - 1.0).abs() < f32::EPSILON);
    assert_eq!(prefs.quick_scroll, 16);
    assert!(prefs.auto_save);
    assert_eq!(prefs.turn_timer, 180);
    assert_eq!(prefs.endturn, 45);
}

/// `PrefKey::parse` understands the QA command names.
#[test]
fn prefs_key_names_roundtrip() {
    for key in [
        PrefKey::Effects,
        PrefKey::DisableFx,
        PrefKey::ClickScroll,
        PrefKey::QuickScroll,
        PrefKey::PlayerName,
        PrefKey::TurnTimer,
        PrefKey::EndTurn,
    ] {
        assert_eq!(PrefKey::parse(key.name()), Some(key), "{}", key.name());
    }
    assert_eq!(PrefKey::parse("sound"), Some(PrefKey::DisableFx));
    assert_eq!(PrefKey::parse("track_unit"), Some(PrefKey::FollowUnit));
    assert_eq!(PrefKey::parse("bogus"), None);
}

/// A click on the cyclic `Resolution` cell through the real dialog hit test
/// (local -> screen).
fn click_resolution(dialog: &mut PreferencesDialog) -> PreferencesAction {
    let rect = dialog
        .video_option_screen_rect(VideoRow::Resolution, 0)
        .expect("the Setup dialog has video rows");

    dialog.input(InputEvent::MouseClick(
        rect.ulx + rect.width / 2,
        rect.uly + rect.height / 2,
    ))
}

/// A click on an anti-aliasing cell through the real dialog hit test.
fn click_aa(dialog: &mut PreferencesDialog, index: usize) -> PreferencesAction {
    let rect = dialog
        .video_option_screen_rect(VideoRow::AntiAliasing, index)
        .expect("the Setup dialog has video rows");

    dialog.input(InputEvent::MouseClick(
        rect.ulx + rect.width / 2,
        rect.uly + rect.height / 2,
    ))
}

/// A click on the cyclic `GPU adapter` cell through the real dialog hit test.
fn click_adapter(dialog: &mut PreferencesDialog) -> PreferencesAction {
    let rect = dialog
        .adapter_option_screen_rect()
        .expect("the Setup dialog has video rows");

    dialog.input(InputEvent::MouseClick(
        rect.ulx + rect.width / 2,
        rect.uly + rect.height / 2,
    ))
}

/// The adapters a two-GPU machine reports, in dialog order.
fn two_adapters() -> Vec<String> {
    vec![
        "NVIDIA GeForce RTX 3080 Ti".to_string(),
        "Intel(R) UHD Graphics 630".to_string(),
    ]
}

/// The `GPU adapter` row cycles `Auto` -> the probed adapters -> `Auto`, by click
/// and by the keyboard, and every change is reported to the driver.
#[test]
fn the_gpu_adapter_row_cycles_the_probed_adapters() {
    let mut dialog = dialog(PreferencesVariant::Setup).with_adapters(two_adapters(), None);

    assert_eq!(dialog.adapters(), two_adapters());
    assert_eq!(dialog.adapter_caption(), VIDEO_ADAPTER_AUTO);
    assert_eq!(dialog.adapter(), None);

    // A click advances the cyclic cell to the first adapter.
    assert_eq!(
        click_adapter(&mut dialog),
        PreferencesAction::GpuAdapter(Some("NVIDIA GeForce RTX 3080 Ti".to_string()))
    );
    assert_eq!(dialog.adapter_caption(), "NVIDIA GeForce RTX 3080 Ti");

    // The keyboard reaches the row through the `Tab` order and cycles it
    // (`Space`/`Right` forward, `Left` back).
    dialog.focus_video(VideoRow::GpuAdapter);
    assert_eq!(
        dialog.input(InputEvent::Key(Key::Char(' '))),
        PreferencesAction::GpuAdapter(Some("Intel(R) UHD Graphics 630".to_string()))
    );
    assert_eq!(
        dialog.input(InputEvent::Key(Key::Right)),
        PreferencesAction::GpuAdapter(None),
        "the cycle wraps back to Auto"
    );
    assert_eq!(
        dialog.input(InputEvent::Key(Key::Left)),
        PreferencesAction::GpuAdapter(Some("Intel(R) UHD Graphics 630".to_string())),
        "Left goes back to the last adapter"
    );

    // A name the driver reported is kept verbatim (the device probe matches it).
    assert_eq!(
        dialog.adapter(),
        Some("Intel(R) UHD Graphics 630"),
        "the dialog keeps showing the applied adapter"
    );
}

/// Without a probe (no Vulkan device) the row offers `Auto` only: cycling is a
/// no-op, so the dialog cannot select an adapter that does not exist.
#[test]
fn the_gpu_adapter_row_offers_auto_only_without_a_probe() {
    let mut dialog = dialog(PreferencesVariant::Setup).with_adapters(Vec::new(), None);

    assert_eq!(dialog.adapter_caption(), VIDEO_ADAPTER_AUTO);
    assert_eq!(click_adapter(&mut dialog), PreferencesAction::None);
    assert_eq!(dialog.adapter(), None);

    dialog.focus_video(VideoRow::GpuAdapter);
    assert_eq!(
        dialog.input(InputEvent::Key(Key::Right)),
        PreferencesAction::None
    );
}

/// The `PREFSPIC` variant has no video rows, so it has no adapter row either.
#[test]
fn the_in_game_dialog_has_no_gpu_adapter_row() {
    let dialog = dialog(PreferencesVariant::InGame).with_adapters(two_adapters(), None);

    assert!(!dialog.has_video_rows());
    assert_eq!(dialog.adapter_option_screen_rect(), None);
}

/// Clicks the cyclic cell until the target is the running one.
fn cycle_to_resolution(dialog: &mut PreferencesDialog, target: TargetResolution) {
    for _ in 0..VIDEO_RESOLUTIONS.len() {
        if dialog.video().resolution == target {
            return;
        }

        let action = click_resolution(dialog);
        assert!(
            matches!(action, PreferencesAction::Video(_)),
            "the cell must report a choice while cycling to {target:?}"
        );
    }

    panic!("the cycle did not reach {target:?}");
}

/// The video block sits in the free `SETUPPIC` area: the six rows of
/// `bloom-design.md` §4.2 fit their captions, do not overlap, and the whole block
/// is inside the panel above the `Done`/`Cancel` row.
#[test]
fn setup_video_rows_fit_the_free_block() {
    let dialog = dialog(PreferencesVariant::Setup);
    assert!(dialog.has_video_rows());
    let font = LABEL_FONT.font();

    // The block is six rows at the 22 px step of `bloom-design.md` §4.2: the
    // last box ends above the button row, and the first label stays below the
    // last C++ row.
    assert_eq!(VideoRow::ALL.len(), 6);
    assert_eq!(VIDEO_ROW_STEP, 22, "six rows fit the 150 px block");
    assert!(
        VIDEO_TOP + (VideoRow::ALL.len() as i32 - 1) * VIDEO_ROW_STEP + VIDEO_ROW_HEIGHT < 383,
        "the last row must end above the Done/Cancel row"
    );

    // Every row caption fits its label cell.
    for row in VideoRow::ALL {
        let label = video_label_rect(row);
        assert_eq!(label.ulx, VIDEO_LABEL_X);
        assert!(label.ulx + label.width < VIDEO_OPTIONS_X);
        assert!(
            font.text_width(row.label()) <= label.width,
            "caption {:?} is {} px wide, the label cell is {}",
            row.label(),
            font.text_width(row.label()),
            label.width
        );
        assert!(label.uly >= 233, "below the last C++ row");
        assert!(label.uly + label.height <= 383, "above the button row");
    }

    // The cyclic Resolution cell fits every one of the nine captions.
    let resolution = video_resolution_rect();
    assert_eq!(resolution.ulx, VIDEO_OPTIONS_X);
    assert_eq!(resolution.uly, VIDEO_TOP);
    for target in TargetResolution::ALL {
        assert!(
            font.text_width(target.label()) <= resolution.width,
            "the cyclic cell does not fit {}",
            target.label()
        );
    }
    assert!(resolution.ulx + resolution.width <= WINDOW_WIDTH - 25);
    assert_eq!(
        resolution,
        video_option_rect(VideoRow::Resolution, 8),
        "the Resolution row is one cyclic cell: every index is the same cell"
    );

    // The option cells of every multi-cell row follow each other, stay on their
    // own row and fit their captions.
    for row in [
        VideoRow::AntiAliasing,
        VideoRow::Bloom,
        VideoRow::BloomIntensity,
        VideoRow::BloomRadius,
    ] {
        let mut right = VIDEO_OPTIONS_X;

        for index in 0..row.option_count() {
            let rect = video_option_rect(row, index);

            assert_eq!(rect.ulx, right, "{row:?} cells follow each other");
            assert_eq!(
                rect.uly,
                VIDEO_TOP + row.index() as i32 * VIDEO_ROW_STEP,
                "{row:?} stays on its row"
            );
            assert_eq!(rect.height, VIDEO_ROW_HEIGHT);
            assert!(
                font.text_width(&row.option_caption(index)) <= rect.width,
                "{row:?} option {index} does not fit"
            );

            right = rect.ulx + rect.width + VIDEO_OPTION_GAP;
        }

        assert!(
            right - VIDEO_OPTION_GAP <= WINDOW_WIDTH - 25,
            "{row:?} runs off the panel"
        );
    }

    // The rows do not overlap each other.
    for pair in VideoRow::ALL.windows(2) {
        let upper = video_label_rect(pair[0]);
        let lower = video_label_rect(pair[1]);

        assert!(
            upper.uly + upper.height <= lower.uly,
            "{:?} overlaps {:?}",
            pair[0],
            pair[1]
        );
    }
}

/// A click on the cyclic `Resolution` cell advances through the nine standard
/// targets in dialog order and wraps back to 640x480.
#[test]
fn clicking_the_resolution_cell_cycles_the_nine_targets() {
    let mut dialog = dialog(PreferencesVariant::Setup);
    // The default is now the 1:1 target (the first cell); the cycle still covers
    // all nine positions and wraps.
    assert!(!VideoChoice::default().is_hd());
    dialog.set_video(VideoChoice::new_target(
        TargetResolution::R640x480,
        AaMode::Off,
    ));

    for step in 1..=TargetResolution::COUNT {
        let expected = VIDEO_RESOLUTIONS[step % TargetResolution::COUNT];
        let action = click_resolution(&mut dialog);

        assert_eq!(
            action,
            PreferencesAction::Video(VideoChoice::new_target(expected, AaMode::Off)),
            "click {step}"
        );
        assert_eq!(dialog.video().resolution, expected, "click {step}");
        assert_eq!(
            dialog.video(),
            VideoChoice::new_target(expected, AaMode::Off),
            "the dialog keeps showing the applied value"
        );
    }

    assert_eq!(dialog.video().resolution, TargetResolution::R640x480);
}

/// The same cycle from the keyboard: `Space`/`Right` advance the focused
/// `Resolution` cell, `Left` goes back and the hidden legacy alias is a
/// non-positional starting point.
#[test]
fn space_and_left_right_cycle_the_focused_resolution_cell() {
    let mut dialog = dialog(PreferencesVariant::Setup);
    dialog.set_video(VideoChoice::new_target(
        TargetResolution::R640x480,
        AaMode::Off,
    ));
    dialog.focus_video(VideoRow::Resolution);

    assert_eq!(
        dialog.input(InputEvent::Key(Key::Char(' '))),
        PreferencesAction::Video(VideoChoice::new_target(
            TargetResolution::R800x600,
            AaMode::Off
        ))
    );
    assert_eq!(
        dialog.input(InputEvent::Key(Key::Right)),
        PreferencesAction::Video(VideoChoice::new_target(
            TargetResolution::R1024x768,
            AaMode::Off
        ))
    );
    assert_eq!(
        dialog.input(InputEvent::Key(Key::Left)),
        PreferencesAction::Video(VideoChoice::new_target(
            TargetResolution::R800x600,
            AaMode::Off
        ))
    );

    // Wrap-around both ways.
    dialog.set_video(VideoChoice::new_target(
        TargetResolution::R1920x1440,
        AaMode::Off,
    ));
    assert_eq!(
        dialog.input(InputEvent::Key(Key::Right)),
        PreferencesAction::Video(VideoChoice::new_target(
            TargetResolution::R640x480,
            AaMode::Off
        ))
    );
    assert_eq!(
        dialog.input(InputEvent::Key(Key::Left)),
        PreferencesAction::Video(VideoChoice::new_target(
            TargetResolution::R1920x1440,
            AaMode::Off
        ))
    );

    // A legacy 2560x1920 window is not one of the nine cells: the next click
    // starts the cycle at 640x480, Left selects the last target.
    dialog.set_video(VideoChoice::new_target(
        TargetResolution::Legacy2560x1920,
        AaMode::Off,
    ));
    assert_eq!(VideoRow::Resolution.selected(dialog.video()), None);
    assert_eq!(
        dialog.input(InputEvent::Key(Key::Right)),
        PreferencesAction::Video(VideoChoice::new_target(
            TargetResolution::R640x480,
            AaMode::Off
        ))
    );
    dialog.set_video(VideoChoice::new_target(
        TargetResolution::Legacy2560x1920,
        AaMode::Off,
    ));
    assert_eq!(
        dialog.input(InputEvent::Key(Key::Left)),
        PreferencesAction::Video(VideoChoice::new_target(
            TargetResolution::R1920x1440,
            AaMode::Off
        ))
    );
}

/// `Tab` reaches the video rows after the preference rows, so the cyclic cell is
/// keyboard-operable without a click.
#[test]
fn the_tab_order_reaches_the_video_rows() {
    let mut dialog = dialog(PreferencesVariant::Setup);

    // Walk the whole order twice: the focus must visit both video rows.
    let mut seen = std::collections::HashSet::new();

    for _ in 0..64 {
        dialog.input(InputEvent::Key(Key::Tab));

        let Some(focus) = dialog.focus else {
            continue;
        };
        if focus >= dialog.rows().len() {
            seen.insert(focus - dialog.rows().len());
        }
    }

    assert_eq!(
        seen.len(),
        VideoRow::ALL.len(),
        "both video rows are reachable"
    );
}

/// Anti-aliasing needs HD geometry: the row is inert at `S = 1` and reports the
/// mode in HD; going back to a pixel-perfect target drops it.
#[test]
fn antialiasing_needs_hd_and_reports_the_choice() {
    // The launch default is pixel-perfect, so the AA row starts disabled; the
    // HD target enables it (the pixel-perfect frame has no HD geometry to smooth).
    assert!(!VideoChoice::default().is_hd());
    assert!(!VideoRow::AntiAliasing.is_enabled(VideoChoice::default()));

    let mut dialog = dialog(PreferencesVariant::Setup);
    dialog.set_video(VideoChoice::new_target(
        TargetResolution::R640x480,
        AaMode::Off,
    ));
    assert!(!VideoRow::AntiAliasing.is_enabled(dialog.video()));
    assert_eq!(click_aa(&mut dialog, 1), PreferencesAction::None);
    assert_eq!(dialog.video().aa, AaMode::Off);

    cycle_to_resolution(&mut dialog, TargetResolution::R1280x960);
    assert!(dialog.video().is_hd());
    assert_eq!(
        click_aa(&mut dialog, 1),
        PreferencesAction::Video(VideoChoice::new_target(
            TargetResolution::R1280x960,
            AaMode::Fxaa
        ))
    );
    assert_eq!(dialog.video().aa, AaMode::Fxaa);
    assert_eq!(
        click_aa(&mut dialog, 2),
        PreferencesAction::Video(VideoChoice::new_target(
            TargetResolution::R1280x960,
            AaMode::Smaa
        ))
    );
    assert_eq!(dialog.video().aa, AaMode::Smaa);

    // The AA row is keyboard-operable too.
    dialog.focus_video(VideoRow::AntiAliasing);
    assert_eq!(
        dialog.input(InputEvent::Key(Key::Char(' '))),
        PreferencesAction::Video(VideoChoice::new_target(
            TargetResolution::R1280x960,
            AaMode::Off
        ))
    );

    cycle_to_resolution(&mut dialog, TargetResolution::R640x480);
    assert_eq!(
        dialog.video(),
        VideoChoice::new_target(TargetResolution::R640x480, AaMode::Off)
    );
}

/// The in-game `PREFSPIC` dialog has no video block (its free space is filled by
/// the `preferences` section), and a click where `SETUPPIC` would have one never
/// reports a video choice.
#[test]
fn the_in_game_dialog_has_no_video_rows() {
    let mut dialog = dialog(PreferencesVariant::InGame);
    assert!(!dialog.has_video_rows());
    assert_eq!(
        dialog.video_option_screen_rect(VideoRow::Resolution, 0),
        None
    );

    let rect = video_resolution_rect();
    let action = dialog.input(InputEvent::MouseClick(
        WINDOW_ULX + rect.ulx + 1,
        WINDOW_ULY + rect.uly + rect.height / 2,
    ));
    assert!(!matches!(action, PreferencesAction::Video(_)));
}

/// Clicks a cell of one of the multi-cell video rows through the real dialog hit
/// test (local -> screen).
fn click_video_cell(
    dialog: &mut PreferencesDialog,
    row: VideoRow,
    index: usize,
) -> PreferencesAction {
    let rect = dialog
        .video_option_screen_rect(row, index)
        .expect("the Setup dialog has video rows");

    dialog.input(InputEvent::MouseClick(
        rect.ulx + rect.width / 2,
        rect.uly + rect.height / 2,
    ))
}

/// The `Glow*` rows of `bloom-design.md` §4.2 are inert at `S = 1` and report the
/// chosen strength and radius in HD.
#[test]
fn the_bloom_rows_are_inert_at_pixel_perfect_and_report_the_choice() {
    let mut dialog = dialog(PreferencesVariant::Setup);
    dialog.set_video(VideoChoice::new_target(
        TargetResolution::R640x480,
        AaMode::Off,
    ));

    // `S = 1`: the pixel-perfect frame must stay byte-for-byte, so every glow
    // cell is inert and reports nothing.
    for row in [
        VideoRow::Bloom,
        VideoRow::BloomIntensity,
        VideoRow::BloomRadius,
    ] {
        assert!(
            !row.is_enabled(dialog.video()),
            "{row:?} must be inert at S = 1"
        );
        assert_eq!(
            click_video_cell(&mut dialog, row, 1),
            PreferencesAction::None,
            "{row:?} must not change the choice at S = 1"
        );
    }
    assert!(!dialog.video().bloom.enabled);

    // HD: the switch, the strength and the radius are applied from the cells.
    cycle_to_resolution(&mut dialog, TargetResolution::R1280x960);
    let hd = TargetResolution::R1280x960;

    assert_eq!(
        click_video_cell(&mut dialog, VideoRow::Bloom, 1),
        PreferencesAction::Video(
            VideoChoice::new_target(hd, AaMode::Off)
                .with_bloom(max_render::BloomSettings::on(50, 2).expect("in range"))
                .expect("HD carries the glow")
        )
    );
    assert!(dialog.video().bloom.enabled);

    assert_eq!(
        click_video_cell(&mut dialog, VideoRow::BloomIntensity, 2),
        PreferencesAction::Video(
            VideoChoice::new_target(hd, AaMode::Off)
                .with_bloom(max_render::BloomSettings::on(75, 2).expect("in range"))
                .expect("HD carries the glow")
        )
    );
    assert_eq!(dialog.video().bloom.intensity_percent, 75);

    assert_eq!(
        click_video_cell(&mut dialog, VideoRow::BloomRadius, 3),
        PreferencesAction::Video(
            VideoChoice::new_target(hd, AaMode::Off)
                .with_bloom(max_render::BloomSettings::on(75, 4).expect("in range"))
                .expect("HD carries the glow")
        )
    );
    assert_eq!(dialog.video().bloom.radius, 4);

    // The rows are keyboard-operable too (`Space` cycles the focused cell).
    dialog.focus_video(VideoRow::Bloom);
    assert_eq!(
        dialog.input(InputEvent::Key(Key::Char(' '))),
        PreferencesAction::Video(
            VideoChoice::new_target(hd, AaMode::Off)
                .with_bloom(
                    max_render::BloomSettings::on(75, 4)
                        .expect("in range")
                        .with_enabled(false)
                )
                .expect("HD carries the glow")
        )
    );
    assert!(!dialog.video().bloom.enabled);
    assert_eq!(
        dialog.video().bloom.intensity_percent,
        75,
        "turning the switch off keeps the configured strength"
    );

    // Going back to a pixel-perfect target drops the glow with the HD frame.
    cycle_to_resolution(&mut dialog, TargetResolution::R640x480);
    assert!(
        !dialog.video().bloom.enabled,
        "S = 1 must not keep the effect on"
    );
}

/// The option captions are exactly the nine standard window targets and the
/// three anti-aliasing modes; the current cell/box follows the running value.
#[test]
fn setup_video_captions_cover_the_shipped_settings() {
    let resolutions: Vec<String> = (0..VIDEO_RESOLUTIONS.len())
        .map(|index| VideoRow::Resolution.option_caption(index))
        .collect();
    assert_eq!(
        resolutions,
        [
            "640x480",
            "800x600",
            "1024x768",
            "1280x960",
            "1280x720",
            "1366x768",
            "1600x900",
            "1920x1080",
            "1920x1440"
        ]
    );

    let modes: Vec<String> = (0..3)
        .map(|index| VideoRow::AntiAliasing.option_caption(index))
        .collect();
    assert_eq!(modes, ["Off", "FXAA", "SMAA"]);

    let hd = VideoChoice::new_target(TargetResolution::R1920x1440, AaMode::Smaa);
    assert_eq!(VideoRow::Resolution.selected(hd), Some(8));
    assert_eq!(VideoRow::AntiAliasing.selected(hd), Some(2));
    assert_eq!(
        VideoRow::Resolution.selected(VideoChoice::default()),
        Some(0),
        "the 1:1 default is the 640x480 cell"
    );
    assert_eq!(
        VideoRow::Resolution.current_caption(hd),
        "1920x1440",
        "the cyclic cell shows the running target"
    );

    // The `Glow*` rows of `bloom-design.md` §4.2: the switch, the four
    // percentages and the four radii, in dialog order.
    let glow: Vec<String> = (0..VideoRow::Bloom.option_count())
        .map(|index| VideoRow::Bloom.option_caption(index))
        .collect();
    assert_eq!(glow, ["Off", "On"]);

    let intensity: Vec<String> = (0..VideoRow::BloomIntensity.option_count())
        .map(|index| VideoRow::BloomIntensity.option_caption(index))
        .collect();
    assert_eq!(intensity, ["25%", "50%", "75%", "100%"]);

    let radius: Vec<String> = (0..VideoRow::BloomRadius.option_count())
        .map(|index| VideoRow::BloomRadius.option_caption(index))
        .collect();
    assert_eq!(radius, ["1", "2", "3", "4"]);

    // The hidden legacy alias is displayed but has no cell position.
    let legacy = VideoChoice::new_target(TargetResolution::Legacy2560x1920, AaMode::Off);
    assert_eq!(VideoRow::Resolution.selected(legacy), None);
    assert_eq!(VideoRow::Resolution.current_caption(legacy), "2560x1920");
}

/// The `Glow*` rows report the running glow and write the chosen value back into
/// the [`VideoChoice`]; the three rows are one preference group.
#[test]
fn the_glow_rows_report_and_change_the_running_settings() {
    let glow = max_render::BloomSettings::on(75, 3).expect("in range");
    let mut choice = VideoChoice::new_target(TargetResolution::R1280x960, AaMode::Off)
        .with_bloom(glow)
        .expect("HD carries the glow");

    // The captions and the boxed cells follow the running value.
    assert_eq!(VideoRow::Bloom.selected(choice), Some(1), "On");
    assert_eq!(VideoRow::Bloom.current_caption(choice), "On");
    assert_eq!(VideoRow::BloomIntensity.selected(choice), Some(2), "75%");
    assert_eq!(VideoRow::BloomIntensity.current_caption(choice), "75%");
    assert_eq!(VideoRow::BloomRadius.selected(choice), Some(2), "3 px");
    assert_eq!(VideoRow::BloomRadius.current_caption(choice), "3");

    // A cell click changes exactly that field and keeps the other two.
    choice = VideoRow::BloomIntensity.apply(choice, 3).expect("HD");
    assert_eq!(choice.bloom.intensity_percent, 100);
    assert_eq!(choice.bloom.radius, 3);
    assert!(choice.bloom.enabled);

    choice = VideoRow::BloomRadius.apply(choice, 0).expect("HD");
    assert_eq!(choice.bloom.radius, 1);
    assert_eq!(choice.bloom.intensity_percent, 100);

    choice = VideoRow::Bloom.apply(choice, 0).expect("HD");
    assert!(!choice.bloom.enabled, "the Off cell turns the effect off");
    assert_eq!(
        choice.bloom.intensity_percent, 100,
        "the switch keeps the configured strength"
    );
    assert_eq!(choice.bloom.radius, 1);

    // A strength the CLI/file named outside the four cells has no position; the
    // cycle starts at the first (or last) cell instead of guessing.
    let odd = VideoChoice::new_target(TargetResolution::R1280x960, AaMode::Off)
        .with_bloom(max_render::BloomSettings::on(60, 2).expect("in range"))
        .expect("HD");
    assert_eq!(VideoRow::BloomIntensity.selected(odd), None);
    assert_eq!(
        VideoRow::BloomIntensity
            .cycle(odd, 1)
            .map(|c| c.bloom.intensity_percent),
        Some(25)
    );
    assert_eq!(
        VideoRow::BloomIntensity
            .cycle(odd, -1)
            .map(|c| c.bloom.intensity_percent),
        Some(100)
    );
}
