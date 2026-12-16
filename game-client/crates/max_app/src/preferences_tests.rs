use super::*;

use max_render::render_scale::AaMode;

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

/// The `PREFSPIC` variant keeps the oracle columns: `Auto-Save Enabled` stays in
/// the left column (`ulx = 25`, `optionsmenu.hpp:82`) and `Video` in the volume
/// block (`y = 133`, `optionsmenu.hpp:80`). The Setup deviations do not leak in.
#[test]
fn in_game_preferences_keeps_the_oracle_columns() {
    let dialog = dialog(PreferencesVariant::InGame);
    let auto_save = dialog.row(PrefKey::AutoSave).expect("auto save");
    let video = dialog.row(PrefKey::MovieLevel).expect("video slider");

    assert_eq!(auto_save.x, 25);
    assert_eq!(auto_save.rect.ulx, 25);
    assert_eq!(auto_save.label.ulx, 50);
    assert_eq!(auto_save.y, 153);
    assert_eq!(video.x, 25);
    assert_eq!(video.y, 133);
}

/// `SETUPPIC`: `Init` ends at the `preferences` section.
#[test]
fn setup_layout_stops_at_the_preferences_section() {
    let dialog = dialog(PreferencesVariant::Setup);
    let y = |key| dialog.row(key).map(|row| row.y);

    // The owner moved the `Volume:` caption onto the collapsed row (53), sharing
    // the Y of the `Enhanced graphics` caption.
    assert_eq!(y(PrefKey::MusicVolumeLabel), Some(53));
    assert_eq!(y(PrefKey::EnhancedGraphics), Some(53));
    assert_eq!(y(PrefKey::HostAddress), Some(173));
    assert_eq!(y(PrefKey::HostPort), Some(193));
    assert_eq!(y(PrefKey::PlayerName), Some(213));
    assert!(dialog.row(PrefKey::Effects).is_none());
    assert_eq!(dialog.rows().len(), 14);
}

/// Owner layout of `SETUPPIC`: the field boxes share the left edge of `Host
/// Address`, the FX/Voice sliders share the right edge of `Music`, the `Video`
/// slider stays in the oracle volume block under `Voice`, and `Auto-Save
/// Enabled` sits in the right column under `Disable Video`.
#[test]
fn setup_fields_sliders_and_autosave_follow_the_owner_layout() {
    let dialog = dialog(PreferencesVariant::Setup);

    let host = dialog.row(PrefKey::HostAddress).expect("host address");
    let host_field = host.field.expect("host address field");

    for key in [PrefKey::HostPort, PrefKey::PlayerName] {
        let row = dialog.row(key).expect("aligned field");
        let field = row.field.expect("field");
        assert_eq!(field.ulx, host_field.ulx, "{key:?} field X");
        assert_eq!(row.label.ulx, host.label.ulx, "{key:?} caption stays");
    }
    assert_eq!(dialog.row(PrefKey::HostPort).expect("port").label.ulx, 25);
    assert_eq!(dialog.row(PrefKey::PlayerName).expect("name").label.ulx, 25);

    let music = dialog.row(PrefKey::MusicLevel).expect("music");
    let music_right = music.slider.expect("music groove");
    let music_right = music_right.ulx + music_right.width;
    for key in [PrefKey::FxSoundLevel, PrefKey::VoiceLevel] {
        let row = dialog.row(key).expect("aligned slider");
        let slider = row.slider.expect("groove");
        assert_eq!(slider.ulx + slider.width, music_right, "{key:?} right");
        // The click area still wraps the groove with the oracle's 10 px margin.
        assert_eq!(row.rect.ulx, slider.ulx - 10, "{key:?} click area");
        assert_eq!(row.label.ulx, 25, "{key:?} caption stays");
    }

    // The `Volume:` caption and `Enhanced graphics` caption share the row.
    let volume = dialog.row(PrefKey::MusicVolumeLabel).expect("volume");
    let enhanced = dialog.row(PrefKey::EnhancedGraphics).expect("enhanced");
    assert_eq!(volume.y, enhanced.y);

    // `Video` is the fourth volume slider in the oracle block (`y = 133`), next
    // to its `Disable Video` checkbox (`optionsmenu.hpp:80-81`).
    let voice = dialog.row(PrefKey::VoiceLevel).expect("voice slider");
    let video = dialog.row(PrefKey::MovieLevel).expect("video slider");
    let disable_video = dialog.row(PrefKey::DisableMovie).expect("disable video");
    assert_eq!(video.y, voice.y + 20, "Video follows Voice in the block");
    assert_eq!(video.y, 133, "oracle optionsmenu.hpp:80");
    assert_eq!(video.x, 25, "Video stays in the left column");
    assert_eq!(video.label.ulx, 25);
    assert_eq!(video.y, disable_video.y, "same row as Disable Video");
    assert!(video.slider.is_some(), "Video keeps its slider groove");
    assert!(
        video.y + 20 <= 383,
        "the row stays above the dialog buttons"
    );

    // `Auto-Save Enabled` moves right under `Disable Video`; its oracle row
    // still advances the roll, so it keeps `y = 153` and the fields below keep
    // their oracle positions.
    let auto_save = dialog.row(PrefKey::AutoSave).expect("auto save");
    assert_eq!(auto_save.y, 153);
    assert_eq!(auto_save.y, disable_video.y + 20);
    assert_eq!(auto_save.x, 210, "owner: right column");
    assert_eq!(auto_save.rect.ulx, disable_video.rect.ulx);
    assert_eq!(auto_save.label.ulx, 235);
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

/// A click on the cyclic `Resolution` button through the real dialog hit test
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

/// A click on the cyclic `Filter` button through the real dialog hit test.
fn click_filter(dialog: &mut PreferencesDialog) -> PreferencesAction {
    let rect = dialog
        .video_option_screen_rect(VideoRow::Filter, 0)
        .expect("the Setup dialog has video rows");

    dialog.input(InputEvent::MouseClick(
        rect.ulx + rect.width / 2,
        rect.uly + rect.height / 2,
    ))
}

/// A click on the cyclic `GPU adapter` button through the real dialog hit test.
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

    // A click advances the cyclic button to the first adapter.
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

/// Clicks the cyclic button until the target is the running one.
fn cycle_to_resolution(dialog: &mut PreferencesDialog, target: TargetResolution) {
    for _ in 0..VIDEO_RESOLUTIONS.len() {
        if dialog.video().resolution == target {
            return;
        }

        let action = click_resolution(dialog);
        assert!(
            matches!(action, PreferencesAction::Video(_)),
            "the button must report a choice while cycling to {target:?}"
        );
    }

    panic!("the cycle did not reach {target:?}");
}

/// The video block has exactly the three remaining rows: the glow rows of
/// `bloom-design.md` §4.2 are gone from the dialog.
#[test]
fn the_video_block_has_no_glow_rows() {
    assert_eq!(
        VideoRow::ALL,
        [VideoRow::Resolution, VideoRow::Filter, VideoRow::GpuAdapter,]
    );
    assert!(!VideoRow::ALL.iter().any(|row| row.label().contains("Glow")));
    assert!(
        !VideoRow::ALL
            .iter()
            .any(|row| row.label().contains("Antialiasing")),
        "the anti-aliasing row was replaced by Filter"
    );
}

/// The video block sits in the free `SETUPPIC` area: the three rows fit their
/// captions, do not overlap, and the whole block is inside the panel above the
/// `Done`/`Cancel` row. All three rows are the standard 200×29 game buttons.
#[test]
fn setup_video_rows_fit_the_free_block() {
    let dialog = dialog(PreferencesVariant::Setup);
    assert!(dialog.has_video_rows());
    let font = LABEL_FONT.font();

    assert_eq!(
        VideoRow::ALL,
        [VideoRow::Resolution, VideoRow::Filter, VideoRow::GpuAdapter,]
    );
    assert_eq!(VideoRow::ALL.len(), 3);
    assert_eq!(VIDEO_ROW_STEP, 32, "the three rows fit the 150 px block");
    assert!(
        VIDEO_TOP + (VideoRow::ALL.len() as i32 - 1) * VIDEO_ROW_STEP + VIDEO_BUTTON_HEIGHT < 383,
        "the last row must end above the Done/Cancel row"
    );

    // Every row caption fits its label and stays inside the panel.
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

    // The Resolution button is the standard game button (200×29) and fits every
    // one of the nine captions.
    let resolution = video_resolution_rect();
    assert_eq!(resolution.ulx, VIDEO_OPTIONS_X);
    assert_eq!(resolution.uly, VIDEO_TOP);
    assert_eq!(resolution.width, VIDEO_BUTTON_WIDTH);
    assert_eq!(resolution.height, VIDEO_BUTTON_HEIGHT);
    for target in TargetResolution::ALL {
        assert!(
            font.text_width(target.label()) <= resolution.width,
            "the button does not fit {}",
            target.label()
        );
    }
    assert!(resolution.ulx + resolution.width <= WINDOW_WIDTH - 25);
    assert_eq!(
        resolution,
        video_option_rect(VideoRow::Resolution, 8),
        "the Resolution row is one cyclic button: every index is the same button"
    );

    // The GPU adapter button is the same standard game button on the last row.
    let adapter = video_adapter_rect();
    assert_eq!(adapter, video_option_rect(VideoRow::GpuAdapter, 0));
    assert_eq!(adapter.ulx, VIDEO_OPTIONS_X);
    assert_eq!(
        adapter.uly,
        VIDEO_TOP + VideoRow::GpuAdapter.index() as i32 * VIDEO_ROW_STEP
    );
    assert_eq!(adapter.width, VIDEO_BUTTON_WIDTH);
    assert_eq!(adapter.height, VIDEO_BUTTON_HEIGHT);
    assert!(adapter.ulx + adapter.width <= WINDOW_WIDTH - 25);

    // `Filter` is the same standard game button on the middle row.
    let filter = video_filter_rect();
    assert_eq!(filter, video_option_rect(VideoRow::Filter, 0));
    assert_eq!(filter, video_option_rect(VideoRow::Filter, 1));
    assert_eq!(filter.ulx, VIDEO_OPTIONS_X);
    assert_eq!(
        filter.uly,
        VIDEO_TOP + VideoRow::Filter.index() as i32 * VIDEO_ROW_STEP
    );
    assert_eq!(filter.width, VIDEO_BUTTON_WIDTH);
    assert_eq!(filter.height, VIDEO_BUTTON_HEIGHT);
    for label in ["nearest", "linear"] {
        assert!(
            font.text_width(label) <= filter.width,
            "the Filter button does not fit {label}"
        );
    }
    assert!(filter.ulx + filter.width <= WINDOW_WIDTH - 25);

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

/// A click on the cyclic `Resolution` button advances through the nine standard
/// targets in dialog order and wraps back to 640x480.
#[test]
fn clicking_the_resolution_button_cycles_the_nine_targets() {
    let mut dialog = dialog(PreferencesVariant::Setup);
    // The default is now the 1:1 target (the first button); the cycle still
    // covers all nine positions and wraps.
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
/// `Resolution` button, `Left` goes back and the hidden legacy alias is a
/// non-positional starting point.
#[test]
fn space_and_left_right_cycle_the_focused_resolution_button() {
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

    // A legacy 2560x1920 window is not one of the nine positions: the next click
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

/// `Tab` reaches the video rows after the preference rows, so the cyclic
/// buttons are keyboard-operable without a click.
#[test]
fn the_tab_order_reaches_the_video_rows() {
    let mut dialog = dialog(PreferencesVariant::Setup);

    // Walk the whole order twice: the focus must visit all video rows.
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
        "all video rows are reachable"
    );
}

/// The `Filter` row is a cyclic `nearest`/`linear` button: a click toggles the
/// caption, the keyboard cycles it both ways, and a resolution change keeps the
/// running filter.
#[test]
fn the_filter_button_cycles_nearest_and_linear() {
    let mut dialog = dialog(PreferencesVariant::Setup);
    dialog.set_video(VideoChoice::default());
    assert_eq!(dialog.video().filter, PresentationFilter::Nearest);
    assert_eq!(
        VideoRow::Filter.current_caption(dialog.video()),
        "nearest",
        "the button shows the default filter"
    );

    let linear =
        PreferencesAction::Video(VideoChoice::default().with_filter(PresentationFilter::Linear));
    assert_eq!(click_filter(&mut dialog), linear);
    assert_eq!(dialog.video().filter, PresentationFilter::Linear);
    assert_eq!(
        VideoRow::Filter.current_caption(dialog.video()),
        "linear",
        "the button shows the running filter"
    );

    // The focused button cycles with `Space`/`Right` and goes back with `Left`.
    dialog.focus_video(VideoRow::Filter);
    assert_eq!(
        dialog.input(InputEvent::Key(Key::Char(' '))),
        PreferencesAction::Video(VideoChoice::default().with_filter(PresentationFilter::Nearest))
    );
    assert_eq!(dialog.input(InputEvent::Key(Key::Right)), linear);
    assert_eq!(
        dialog.input(InputEvent::Key(Key::Left)),
        PreferencesAction::Video(VideoChoice::default().with_filter(PresentationFilter::Nearest))
    );

    // A resolution change keeps the filter: the target cycle preserves it.
    dialog.set_video(VideoChoice::default().with_filter(PresentationFilter::Linear));
    cycle_to_resolution(&mut dialog, TargetResolution::R1280x720);
    assert_eq!(dialog.video().filter, PresentationFilter::Linear);
    assert_eq!(dialog.video().resolution, TargetResolution::R1280x720);

    // The filter is independent of the render scale, including `S = 1`.
    assert!(VideoRow::Filter.is_enabled(dialog.video()));
    dialog.set_video(VideoChoice::new_target(
        TargetResolution::R640x480,
        AaMode::Off,
    ));
    assert!(VideoRow::Filter.is_enabled(dialog.video()));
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

/// The option captions are exactly the nine standard window targets and the two
/// filters; the button captions follow the running value.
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

    let filters: Vec<String> = (0..VIDEO_FILTERS.len())
        .map(|index| VideoRow::Filter.option_caption(index))
        .collect();
    assert_eq!(filters, ["nearest", "linear"]);

    let hd = VideoChoice::new_target(TargetResolution::R1920x1440, AaMode::Smaa);
    assert_eq!(VideoRow::Resolution.selected(hd), Some(8));
    assert_eq!(
        VideoRow::Filter.selected(hd),
        Some(0),
        "the default filter is the nearest position"
    );
    assert_eq!(
        VideoRow::Filter.selected(hd.with_filter(PresentationFilter::Linear)),
        Some(1)
    );
    assert_eq!(
        VideoRow::Resolution.selected(VideoChoice::default()),
        Some(0),
        "the 1:1 default is the 640x480 button position"
    );
    assert_eq!(
        VideoRow::Resolution.current_caption(VideoChoice::default()),
        "640x480",
        "the button shows the default target"
    );
    assert_eq!(
        VideoRow::Filter.current_caption(VideoChoice::default()),
        "nearest",
        "the Filter button shows the default filter"
    );
    assert_eq!(
        VideoRow::Resolution.current_caption(hd),
        "1920x1440",
        "the cyclic button shows the running target"
    );
    assert_eq!(
        VideoRow::GpuAdapter.current_caption(hd),
        VIDEO_ADAPTER_AUTO,
        "the adapter button falls back to Auto without probe data"
    );

    // The hidden legacy alias is displayed but has no button position.
    let legacy = VideoChoice::new_target(TargetResolution::Legacy2560x1920, AaMode::Off);
    assert_eq!(VideoRow::Resolution.selected(legacy), None);
    assert_eq!(VideoRow::Resolution.current_caption(legacy), "2560x1920");
}
