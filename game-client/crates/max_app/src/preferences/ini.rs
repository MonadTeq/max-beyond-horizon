//! Preferences INI values: booleans, team kinds and numbers.
//!
//! Split from `preferences` under HR-2.2; behaviour-neutral.

use super::*;

pub(crate) fn push_bool(out: &mut String, name: &str, value: bool) {
    out.push_str(&format!("{name}={}\n", i32::from(value)));
}

/// The debug edit value of a team-control slot (`TEAM_TYPE_*`, `0..=3`).
pub(crate) const fn team_kind_value(kind: TeamKind) -> i32 {
    kind as i32
}

/// `TeamKind` by the value typed into `red_team_player` … `gray_team_player`.
///
/// C++ stores the raw number and the range is `0..=3`, so `Eliminated` (4) is not
/// reachable from the dialog; anything else falls back to `None` like the empty slot.
pub(crate) const fn team_kind_from_value(value: i32) -> TeamKind {
    match value {
        1 => TeamKind::Player,
        2 => TeamKind::Computer,
        3 => TeamKind::Remote,
        _ => TeamKind::None,
    }
}

/// Parses the settings-file value of a team-control slot; `0..=3`, otherwise the fallback.
pub(crate) fn parse_team_kind(text: &str, fallback: TeamKind) -> TeamKind {
    match parse_int(text) {
        Some(value @ 0..=3) => team_kind_from_value(value),
        _ => fallback,
    }
}

pub(crate) fn parse_bool(text: &str, fallback: bool) -> bool {
    match text.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "on" | "yes" => true,
        "0" | "false" | "off" | "no" => false,
        _ => fallback,
    }
}

pub(crate) fn parse_int(text: &str) -> Option<i32> {
    text.trim().parse::<i32>().ok()
}
