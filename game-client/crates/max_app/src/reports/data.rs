//! Report values: ecosphere counts, score, team names and status lines.
//!
//! Split from `reports` under HR-2.2; behaviour-neutral.

use super::*;

/// `GetWorkingEcoSphereCount` (`reportmenu.cpp:1086-1101`): powered `GREENHSE`
/// buildings of a non-eliminated team.
pub fn ecosphere_count(state: StateRef<'_>, team: TeamId) -> i32 {
    let eliminated = state
        .team(team)
        .is_some_and(|info| info.team_type == TeamKind::Eliminated);

    if eliminated {
        return 0;
    }

    state
        .unit_ids_in_order()
        .into_iter()
        .filter(|id| {
            state.unit(*id).is_some_and(|unit| {
                unit.team == team
                    && unit.unit_type == UnitType::EcoSphere
                    && unit.orders == UnitOrder::PowerOn
            })
        })
        .count() as i32
}

/// `score_graph` value of a turn (`score_graph[i + 49 - turn]`, newest at 49).
pub(crate) fn score_value(info: &max_core::team::TeamInfo, turn: i32, current: i32) -> Option<i16> {
    if turn == current {
        return None;
    }

    let index = turn + 49 - current;

    if index < 0 {
        return None;
    }

    info.score_graph.get(index as usize).copied()
}

/// `ReportMenu_TeamNames[team]` (`_(a18e)`/`_(f3cd)`/`_(2b0e)`/`_(7e3b)`).
pub fn team_name(team: TeamId) -> &'static str {
    match team.0 {
        0 => "Red Team",
        1 => "Green Team",
        2 => "Blue Team",
        3 => "Gray Team",
        _ => "Alien",
    }
}

/// `ReportStats_DrawNumber`: `> 1e6` → `%.1fM`, `> 1000` → `%.1fk`, else integer.
pub fn report_number(value: i64) -> String {
    if value > 1_000_000 {
        format!("{:.1}M", value as f64 / 1_000_000.0)
    } else if value > 1_000 {
        format!("{:.1}k", value as f64 / 1_000.0)
    } else {
        value.to_string()
    }
}

/// Base attribute of a unit (`GetBaseValues()->GetAttribute(...)`).
pub(crate) fn base_attribute(unit: &UnitInfo, attribute: u8) -> i32 {
    unit.base_values.get_attribute(attribute)
}

/// The status column of the `Units` report — a compact
/// `GameManager_GetUnitStatusMessage` (`reportmenu.cpp:1103-1146`).
pub fn status_line(state: StateRef<'_>, unit: &UnitInfo) -> String {
    if let Some(message) = crate::panels::builder_status_message(state, unit) {
        if let Some(first) = message.lines().next() {
            return first.to_string();
        }
    }

    match unit.orders {
        UnitOrder::Idle | UnitOrder::Await => "Idle".to_string(),
        UnitOrder::Sentry => "Sentry".to_string(),
        UnitOrder::Move | UnitOrder::MoveToAttack | UnitOrder::MoveToUnit => "Moving".to_string(),
        UnitOrder::Build | UnitOrder::HaltBuilding | UnitOrder::HaltBuilding2 => {
            "Building".to_string()
        }
        UnitOrder::PowerOn => "Power On".to_string(),
        UnitOrder::PowerOff => "Power Off".to_string(),
        UnitOrder::Fire => "Firing".to_string(),
        UnitOrder::Land => "Landing".to_string(),
        UnitOrder::TakeOff => "Taking off".to_string(),
        UnitOrder::Load => "Loading".to_string(),
        UnitOrder::Unload => "Unloading".to_string(),
        UnitOrder::Repair => "Repairing".to_string(),
        UnitOrder::Reload => "Reloading".to_string(),
        UnitOrder::Transfer => "Transferring".to_string(),
        UnitOrder::Upgrade => "Upgrading".to_string(),
        UnitOrder::Disable => "Disabled".to_string(),
        UnitOrder::Explode => "Exploding".to_string(),
        UnitOrder::NewAllocate => "Allocating".to_string(),
        UnitOrder::Clear => "Clearing".to_string(),
        UnitOrder::Activate => "Activating".to_string(),
        other => format!("{other:?}"),
    }
}
