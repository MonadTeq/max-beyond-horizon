//! Clan data: names, descriptions, bonuses and the hot-seat default teams.
//!
//! Split from `setup` under HR-2.2; behaviour-neutral.

use super::*;

/// Clan by card index `0..8` (`CLN1`…`CLN8`).
pub fn clan_from_index(index: usize) -> max_core::enums::TeamClan {
    max_core::enums::TeamClan::try_from((index + 1).min(8) as u8)
        .unwrap_or(max_core::enums::TeamClan::Random)
}

/// Clan name for the label (`Random` — «No clan chosen»).
pub fn clan_name(clan: max_core::enums::TeamClan) -> &'static str {
    let index = clan as usize;
    if index == 0 {
        "Random"
    } else {
        CLAN_NAMES[(index - 1).min(CLAN_NAMES.len() - 1)]
    }
}

/// Archetype description of a clan — `Clans::GetDescription` (`SC_CLANS`).
///
/// `TeamClan::Random` has no clan entry: the oracle does not draw the upgrade
/// text at all then (`ClanSelectMenu::SelectMenuItems` calls
/// `DrawClanUpgrades` only `if (team_clan_selection)`), the port explains the
/// random pick instead (`_(7f53)`).
pub fn clan_description(clan: max_core::enums::TeamClan) -> &'static str {
    let index = clan as usize;
    if index == 0 {
        MSG_NO_CLAN_CHOSEN
    } else {
        CLAN_DESCRIPTIONS[(index - 1).min(CLAN_DESCRIPTIONS.len() - 1)]
    }
}

/// The clan's unit bonuses as one line — `ClanSelectMenu::DrawClanUpgrades`
/// (`clanselectmenu.cpp:165-220`).
///
/// The oracle walks `UNIT_START..UNIT_END` in resource order and, for every
/// unit, `ATTRIB_TURNS_TO_BUILD..ATTRIB_COUNT`, appending
/// `" {+delta}\u{a0}{attribute}"` for every non-zero `Clans::GetUnitTradeoff`
/// value, then `" {unit}: {bonuses}."`. The port has the same table
/// (`CLAN_TRADEOFFS`, generated from `SC_CLANS`), so the text matches the
/// original screen (a non-breaking space is a plain space here: the GNW font
/// has no `\u{a0}` glyph and the port's text engine does not merge spaces).
///
/// `TeamClan::Random` — an empty string (the oracle draws nothing).
pub fn clan_bonus_text(clan: max_core::enums::TeamClan) -> String {
    if clan == max_core::enums::TeamClan::Random {
        return String::new();
    }

    let mut text = String::new();

    for index in 0..max_core::unit_values::UNIT_COUNT {
        let Ok(unit) = max_core::enums::UnitType::try_from(index as u16) else {
            continue;
        };
        let mut bonuses: Vec<String> = Vec::new();

        for (attribute, name) in CLAN_ATTRIB_DISPLAY {
            let value = max_core::unit_values::clan_tradeoff(clan, unit, attribute);

            if value != 0 {
                bonuses.push(format!("{value:+} {name}"));
            }
        }

        if !bonuses.is_empty() {
            text.push_str(&format!(
                " {}: {}.",
                crate::unit_names::unit_user_friendly_name(unit),
                bonuses.join(", ")
            ));
        }
    }

    text.trim_start().to_string()
}

/// Hot-seat initial team types (`menu_choose_player_menu_loop`, `menu.cpp:1883`):
/// `menu_custom_game_menu(false)` sets RED and GREEN as humans, BLUE/GRAY — as empty.
pub fn hot_seat_default_teams() -> [TeamKind; LOCAL_TEAM_COUNT] {
    [
        TeamKind::Player,
        TeamKind::Player,
        TeamKind::None,
        TeamKind::None,
    ]
}
