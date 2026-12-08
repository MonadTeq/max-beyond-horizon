use super::*;

use max_core::team::TeamId;

#[test]
fn config_table_matches_the_cpp_oracle() {
    assert_eq!(CONFIG_ITEMS.len(), 71);
    assert_eq!(CONFIG_ITEMS[0].text, "Options Menu");
    assert_eq!(CONFIG_ITEMS[13].rect, PixelRect::new(227, 85, 80, 20));
    assert_eq!(CONFIG_ITEMS[29].text, "Turn Based");
    assert_eq!(CONFIG_ITEMS[30].text, "Simultaneous Moves");
    assert_eq!(CONFIG_ITEMS[70].text, "points");
}

#[test]
fn planet_slots_match_the_cpp_controls() {
    assert_eq!(PLANET_SLOTS[0], PixelRect::new(192, 51, 112, 112));
    assert_eq!(PLANET_SLOTS[5], PixelRect::new(469, 189, 112, 112));
    assert_eq!(PLANET_ARROW_LEFT, PixelRect::new(60, 248, 30, 22));
    assert_eq!(PLANET_BUTTONS[3].0, PixelRect::new(514, 438, 109, 40));
    assert_eq!(PLANET_NAMES[0], "Snowcrab");
    assert_eq!(PLANET_NAMES[23], "Bottleneck");
}

#[test]
fn player_buttons_match_the_cpp_controls() {
    assert_eq!(
        player_type_button_rect(0, 0),
        PixelRect::new(175, 67, 55, 71)
    );
    assert_eq!(
        player_type_button_rect(3, 2),
        PixelRect::new(394, 343, 55, 71)
    );
    assert_eq!(player_banner_rect(0), PixelRect::new(495, 61, 93, 89));
    assert_eq!(PLAYER_BUTTONS[2].0, PixelRect::new(514, 438, 109, 40));
}

#[test]
fn player_driver_badge_reports_the_slot_driver() {
    let mut form = GameSetupForm::default();

    // The single game default: RED — human, GREEN — computer.
    assert_eq!(
        form.driver_badge(1),
        Some(DriverBadge {
            label: "builtin".to_string(),
            external: false,
        })
    );
    assert_eq!(
        form.driver_badge(0),
        None,
        "a human slot has no driver choice"
    );
    assert_eq!(
        form.driver_badge(2),
        None,
        "an empty slot has no driver choice"
    );

    form.cycle_team_driver(1);
    assert_eq!(
        form.driver_badge(1),
        Some(DriverBadge {
            label: "plugin".to_string(),
            external: true,
        })
    );

    // Cycle 6: the next external driver is the training tree, and the badge carries
    // the strategy the match will play.
    form.cycle_team_driver(1);
    assert_eq!(
        form.driver_badge(1),
        Some(DriverBadge {
            label: "bt-tree combined_arms".to_string(),
            external: true,
        })
    );

    form.cycle_team_driver(1);
    assert_eq!(
        form.driver_badge(1),
        Some(DriverBadge {
            label: "builtin".to_string(),
            external: false,
        })
    );
}

/// The training-tree strategy comes from `settings.jsonc` (`drivers.bt_tree`), and the
/// badge reports the profile the match start passes to the driver.
#[test]
fn the_bt_tree_badge_reports_the_configured_strategy() {
    let mut form = GameSetupForm::default();

    form.offer_bt_tree_profile(max_drivers::StrategyProfile::for_strategy(
        max_core::enums::AiStrategy::Air,
    ));

    // builtin -> plugin -> bt-tree.
    form.cycle_team_driver(1);
    form.cycle_team_driver(1);

    assert_eq!(
        form.driver_badge(1),
        Some(DriverBadge {
            label: "bt-tree air".to_string(),
            external: true,
        })
    );
    assert_eq!(
        form.setup.team_drivers[1]
            .as_ref()
            .map(|driver| driver.as_str().to_string()),
        Some(max_drivers::BT_DRIVER_ID.to_string())
    );
    assert!(
        form.driver_status_line().contains("bt-tree air"),
        "the debug status line names the profile: {}",
        form.driver_status_line()
    );
}

#[test]
fn player_driver_badge_sits_under_the_computer_button() {
    for row in 0..LOCAL_TEAM_COUNT {
        let button = player_type_button_rect(row, 1);
        let badge = player_driver_badge_rect(row);

        assert_eq!(badge.ulx, button.ulx);
        assert_eq!(badge.width, button.width);
        assert!(badge.uly > button.uly + button.height, "row {row}");

        if row + 1 < LOCAL_TEAM_COUNT {
            // In the free strip between two rows of type buttons.
            assert!(
                badge.uly + badge.height < player_type_button_rect(row + 1, 1).uly,
                "row {row}"
            );
        } else {
            // The last row: above the bottom button row.
            assert!(badge.uly + badge.height < PLAYER_BUTTONS[0].0.uly);
        }
    }
}

/// The right click hit area covers the `Computer` button and the badge under it, so
/// a click on the visible state label cycles the driver as well.
#[test]
fn player_driver_right_click_covers_the_badge() {
    use crate::ui::InputEvent;

    let mut form = GameSetupForm::default();
    form.screen = SetupScreen::Players;

    for row in 0..LOCAL_TEAM_COUNT {
        let click = player_driver_click_rect(row);
        let button = player_type_button_rect(row, 1);
        let badge = player_driver_badge_rect(row);

        assert_eq!(click.ulx, button.ulx);
        assert_eq!(click.width, button.width);
        // The badge strip is inside the hit area.
        assert!(click.contains(badge.ulx + 1, badge.uly + 1), "row {row}");
    }

    let badge = player_driver_badge_rect(1);
    form.handle_input(
        InputEvent::RightClick(badge.ulx + badge.width / 2, badge.uly + badge.height / 2),
        640,
        480,
    );
    assert_eq!(
        form.driver_badge(1).map(|badge| badge.label),
        Some("plugin".to_string())
    );
}

#[test]
fn radio_indices_map_settings_to_cpp_rows() {
    let mut form = GameSetupForm::default();
    assert_eq!(form.timer_index(), 3); // 180 → the string "180"
    assert_eq!(form.endturn_index(), 3); // 45 → the string "45"
    assert_eq!(form.credit_index(), 3); // 150 → "150"

    form.setup.timer = 0;
    assert_eq!(form.timer_index(), 0, "No Limit");
    form.setup.timer = 90;
    assert_eq!(form.timer_index(), 1, "60 seconds");

    form.setup.victory_type = VictoryType::Score;
    form.setup.victory_limit = 400;
    assert_eq!(form.score_index(), 1);
}

#[test]
fn default_game_mode_is_turn_based_and_simultaneous_stays_selectable() {
    use crate::ui::InputEvent;

    let mut form = GameSetupForm::default();
    assert_eq!(
        form.setup.play_mode,
        PlayMode::TurnBased,
        "a fresh match is turn-based (owner decision 2026-12-03)"
    );
    assert_eq!(form.setup.effective_play_mode(), PlayMode::TurnBased);
    assert_eq!(
        LocalSetup::default().play_mode,
        PlayMode::TurnBased,
        "LocalSetup::default is the single default of the match mode"
    );

    // The Setup dialog still offers `Simultaneous Moves`: the radio group keeps both
    // C++ rows (`gameconfigmenu.cpp`, `CONFIG_ITEMS[29..30]`).
    let simultaneous = CONFIG_ITEMS[30].rect;
    form.handle_input(
        InputEvent::MouseClick(simultaneous.ulx + 5, simultaneous.uly + 5),
        640,
        480,
    );
    assert_eq!(
        form.setup.play_mode,
        PlayMode::SimultaneousMoves,
        "Simultaneous Moves remains selectable"
    );
    assert_eq!(
        form.setup.effective_play_mode(),
        PlayMode::SimultaneousMoves,
        "a single-player match keeps the chosen mode"
    );

    let turn_based = CONFIG_ITEMS[29].rect;
    form.handle_input(
        InputEvent::MouseClick(turn_based.ulx + 5, turn_based.uly + 5),
        640,
        480,
    );
    assert_eq!(form.setup.play_mode, PlayMode::TurnBased);
}

#[test]
fn single_player_human_selection_moves_the_flag() {
    let mut form = GameSetupForm::default();
    form.setup.team_types = [
        TeamKind::Player,
        TeamKind::Computer,
        TeamKind::None,
        TeamKind::None,
    ];

    form.select_team_type(1, TeamKind::Player);

    assert_eq!(form.setup.team_types[1], TeamKind::Player);
    assert_eq!(
        form.setup.team_types[0],
        TeamKind::Computer,
        "прежний человек получает тип нового слота"
    );
    assert_eq!(form.setup.human_team(), Some(TeamId(1)));
}

#[test]
fn clan_selection_screen_applies_to_team() {
    use crate::ui::InputEvent;

    let mut form = GameSetupForm::default();
    form.screen = SetupScreen::Players;
    let banner = player_banner_rect(1);
    form.handle_input(
        InputEvent::MouseClick(
            banner.ulx + banner.width / 2,
            banner.uly + banner.height / 2,
        ),
        640,
        480,
    );
    assert_eq!(form.screen, SetupScreen::Clan);
    assert_eq!(form.clan_team, 1);

    let card = CLAN_SLOTS[4];
    form.handle_input(
        InputEvent::MouseClick(card.ulx + card.width / 2, card.uly + card.height / 2),
        640,
        480,
    );
    assert_eq!(
        form.clan_selection,
        max_core::enums::TeamClan::Musashi,
        "карточка 5 — Musashi"
    );

    let done = CLAN_BUTTONS[3].0;
    form.handle_input(
        InputEvent::MouseClick(done.ulx + done.width / 2, done.uly + done.height / 2),
        640,
        480,
    );

    assert_eq!(form.screen, SetupScreen::Players);
    assert_eq!(
        form.setup.team_clans[1],
        max_core::enums::TeamClan::Musashi,
        "клан применён к команде GREEN"
    );
    assert_eq!(
        form.setup.team_clans[0],
        max_core::enums::TeamClan::Random,
        "другие команды не тронуты"
    );
    assert_eq!(
        form.setup.new_game_config().clans[1],
        max_core::enums::TeamClan::Musashi,
        "кланы уходят в NewGameConfig"
    );
}

#[test]
fn clan_cancel_and_random_are_mechanics() {
    use crate::ui::InputEvent;

    let mut form = GameSetupForm::default();
    form.setup.team_clans[0] = max_core::enums::TeamClan::TheChosen;
    form.screen = SetupScreen::Players;
    let banner = player_banner_rect(0);
    form.handle_input(
        InputEvent::MouseClick(
            banner.ulx + banner.width / 2,
            banner.uly + banner.height / 2,
        ),
        640,
        480,
    );
    let card = CLAN_SLOTS[7];
    form.handle_input(
        InputEvent::MouseClick(card.ulx + card.width / 2, card.uly + card.height / 2),
        640,
        480,
    );
    let cancel = CLAN_BUTTONS[1].0;
    form.handle_input(
        InputEvent::MouseClick(
            cancel.ulx + cancel.width / 2,
            cancel.uly + cancel.height / 2,
        ),
        640,
        480,
    );
    assert_eq!(
        form.setup.team_clans[0],
        max_core::enums::TeamClan::TheChosen,
        "Cancel не меняет клан"
    );

    let banner = player_banner_rect(0);
    form.handle_input(
        InputEvent::MouseClick(
            banner.ulx + banner.width / 2,
            banner.uly + banner.height / 2,
        ),
        640,
        480,
    );
    let random = CLAN_BUTTONS[0].0;
    form.handle_input(
        InputEvent::MouseClick(
            random.ulx + random.width / 2,
            random.uly + random.height / 2,
        ),
        640,
        480,
    );
    assert_eq!(
        form.setup.team_clans[0],
        max_core::enums::TeamClan::Random,
        "Random сбрасывает клан"
    );
}

/// The clan screen controls follow `clan_select_menu_controls`
/// (`clanselectmenu.cpp:105-109`): eight cards, then `Random`/`Cancel`/`?`/`Done`.
#[test]
fn clan_controls_match_the_cpp_layout() {
    for (index, rect) in CLAN_SLOTS.iter().enumerate() {
        assert_eq!(
            clan_control_at(rect.ulx + 1, rect.uly + 1),
            Some(ClanControl::Card(index))
        );
        assert_eq!(clan_control_index(ClanControl::Card(index)), index);
    }

    let bottom = [
        (0, ClanControl::Random),
        (1, ClanControl::Cancel),
        (2, ClanControl::Help),
        (3, ClanControl::Done),
    ];

    for (index, control) in bottom {
        let rect = CLAN_BUTTONS[index].0;
        assert_eq!(
            clan_control_at(rect.ulx + rect.width / 2, rect.uly + rect.height / 2),
            Some(control)
        );
        assert_eq!(clan_control_index(control), 8 + index);
    }

    assert_eq!(clan_control_at(0, 0), None);
}

/// `ClanSelectMenu::DrawClanUpgrades` (`clanselectmenu.cpp:165-220`): the
/// archetype line is `Clans::GetDescription` of the `SC_CLANS` entry, and the
/// bonus list walks `UNIT_START..UNIT_END` in resource order with the
/// `ATTRIB_TURNS_TO_BUILD..ATTRIB_COUNT` attributes.
#[test]
fn clan_bonuses_are_the_sc_clans_tradeoffs_in_oracle_order() {
    use max_core::enums::TeamClan;

    assert_eq!(clan_description(TeamClan::TheChosen), "Better Air Units:");
    assert_eq!(clan_description(TeamClan::CrimsonPath), "Better Sea Units:");
    assert_eq!(
        clan_description(TeamClan::VonGriffin),
        "Improved Espionage:"
    );
    assert_eq!(
        clan_description(TeamClan::AyersHand),
        "Better Missile Units:"
    );
    assert_eq!(
        clan_description(TeamClan::Musashi),
        "Better Armored Vehicles:"
    );
    assert_eq!(
        clan_description(TeamClan::SacredEight),
        "Better Fast Units:"
    );
    assert_eq!(clan_description(TeamClan::SevenKnights), "Better Defense:");
    assert_eq!(
        clan_description(TeamClan::AxisInc),
        "Extra constructors and engineers (depends on budget):"
    );

    // `TeamClan::Random` has no `SC_CLANS` entry: the oracle draws no upgrade
    // text; the port explains the random pick instead.
    assert_eq!(clan_description(TeamClan::Random), MSG_NO_CLAN_CHOSEN);
    assert!(clan_bonus_text(TeamClan::Random).is_empty());

    // The Chosen: `AIRPLT` (0x1B) first, then the aircraft (`FIGHTER` 0x4C …).
    // The attribute order is `Clans::ATTRIB_TURNS_TO_BUILD..ATTRIB_COUNT`
    // (`clanselectmenu.cpp:179`), i.e. turns before range/attack.
    assert_eq!(
        clan_bonus_text(TeamClan::TheChosen),
        "Air Units Plant: -5 turns. \
         Fighter: -1 turns, +1 range. \
         Ground Attack Plane: -1 turns, +4 attack. \
         Air Transport: +4 speed. \
         AWAC: +2 scan."
    );

    // Axis Inc. — production plants only.
    assert_eq!(
        clan_bonus_text(TeamClan::AxisInc),
        "Light Vehicle Plant: -2 turns. Heavy Vehicle Plant: -4 turns."
    );

    // Musashi — heavy armour: `GUNTURRT` (0x22), `TANK` (0x33),
    // `CLNTRANS` (0x41), `BATTLSHP` (0x46); hits → armor → attack (the
    // `Clans::ATTRIB_*` order), speed and range last.
    let musashi = clan_bonus_text(TeamClan::Musashi);
    assert_eq!(
        musashi,
        "Gun Turret: +4 hits, +2 armor, +4 attack. \
         Tank: +4 hits, +2 armor, +4 attack, +1 speed. \
         Armoured Personnel Carrier: +4 hits, +2 armor, +1 speed. \
         Gunboat: +8 hits, +2 armor, +4 attack, +1 range."
    );

    // Every bonus line fits the three-line block of the screen area.
    let lines = crate::menu::wrap_gnw_text(&clan_bonus_text(TeamClan::VonGriffin), CLAN_TEXT_WIDTH);
    assert!(!lines.is_empty());
    assert!(
        lines.iter().all(|line| line.len() > 1),
        "no empty wrap lines: {lines:?}"
    );
}

/// Owner item 3 (`docs/analysis/owner-bugs-2026-12-07.md` §3): every "Start"
/// creates a **fresh** match seed — C++ `Remote_RngSeed = time(nullptr)` at
/// `GameManager_InitGame` (`game_manager.cpp:2983`). The setup used to keep the
/// constant `0`, so every match generated the same ore/gold/fuel layout.
///
/// The two calls are separate `done()` transitions of fresh forms; the clock
/// resolution of `SystemTime` (100 ns on Windows) makes the low 32 bits differ.
#[test]
fn starting_a_match_draws_a_fresh_seed() {
    fn start_seed() -> u32 {
        match GameSetupForm::default().done() {
            SetupTransition::Start(setup) => setup.seed,
            other => panic!("expected Start, got {other:?}"),
        }
    }

    let first = start_seed();
    let second = start_seed();

    assert_ne!(
        first, second,
        "two new matches must not share the constant seed 0"
    );
}
