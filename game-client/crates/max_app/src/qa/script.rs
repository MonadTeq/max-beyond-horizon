//! `.qa` script parser (QA layer 2): lines → [`Command`].
//!
//! The format is described in `qa/scripts/README.md` and `qa/plans/qa-plan.md`. A line —
//! one command; `#` starts a comment (inside `"…"` it does not);
//! empty lines are ignored. Coordinates are in **640×480** frame pixels
//! (the original window), so the same point means the same thing on
//! any host and in CI.
//!
//! The parser executes nothing: it only checks syntax and ranges,
//! so that a typo in the script fails with a line number instead of "silently clicking into
//! the void". Execution — [`crate::qa::runner`].

use max_core::team::TeamKind;

use crate::ui::Key;

// The `qa::script` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::qa::script::*` paths are unchanged.
mod assertions;
mod commands;
mod parse;
mod parse_units;
mod parse_util;
mod parse_windows;
mod types;

// Re-exports of the moved items keep the crate paths unchanged.
pub(crate) use self::assertions::parse_assertion;
pub(crate) use self::assertions::parse_landing;
pub(crate) use self::assertions::parse_menu;
pub(crate) use self::assertions::parse_mobilize;
pub(crate) use self::assertions::parse_players;
pub(crate) use self::assertions::parse_setup;
pub use self::commands::AllocateCommand;
pub use self::commands::BuildCommand;
pub use self::commands::CenterTarget;
pub use self::commands::ChatWindowCommand;
pub use self::commands::Command;
pub use self::commands::DesyncCommand;
pub use self::commands::HelpCommand;
pub use self::commands::LandingCommand;
pub use self::commands::LaunchCommand;
pub use self::commands::PrefsCommand;
pub use self::commands::ResearchCommand;
pub use self::commands::SelfDestructCommand;
pub use self::commands::TransferCommand;
pub use self::commands::UnitMenuCommand;
pub use self::commands::UpgradeCommand;
pub use self::parse::parse_script;
pub use self::parse::Step;
pub(crate) use self::parse_units::parse_build;
pub(crate) use self::parse_units::parse_complex;
pub(crate) use self::parse_units::parse_credits;
pub(crate) use self::parse_units::parse_research;
pub(crate) use self::parse_units::parse_selfdestruct;
pub(crate) use self::parse_units::parse_spawn;
pub(crate) use self::parse_units::parse_teamvalues;
pub(crate) use self::parse_units::parse_upgrade;
pub(crate) use self::parse_util::parse_count;
pub(crate) use self::parse_util::parse_grid_pair;
pub(crate) use self::parse_util::parse_i16;
pub(crate) use self::parse_util::parse_i32;
pub(crate) use self::parse_util::parse_key;
pub(crate) use self::parse_util::parse_name;
pub(crate) use self::parse_util::parse_point;
pub(crate) use self::parse_util::parse_research_topic;
pub(crate) use self::parse_util::parse_team;
pub(crate) use self::parse_util::parse_team_kind;
pub(crate) use self::parse_util::parse_text;
pub(crate) use self::parse_util::parse_u32;
pub(crate) use self::parse_util::split_word;
pub(crate) use self::parse_util::strip_comment;
pub(crate) use self::parse_windows::parse_allocate;
pub(crate) use self::parse_windows::parse_burst;
pub(crate) use self::parse_windows::parse_center;
pub(crate) use self::parse_windows::parse_help;
pub(crate) use self::parse_windows::parse_hover;
pub(crate) use self::parse_windows::parse_launch;
pub(crate) use self::parse_windows::parse_move;
pub(crate) use self::parse_windows::parse_nofow;
pub(crate) use self::parse_windows::parse_prefs;
pub(crate) use self::parse_windows::parse_select;
pub(crate) use self::parse_windows::parse_transfer;
pub(crate) use self::parse_windows::parse_unit_menu;
pub(crate) use self::parse_windows::parse_unit_order;
pub use self::types::Assertion;
pub use self::types::Cmp;
pub use self::types::FilterName;
pub use self::types::LobbyControl;
pub use self::types::LobbyControlState;
pub use self::types::MenuTarget;
pub use self::types::MobilizeAction;
pub use self::types::PhaseName;
pub use self::types::ScreenName;
pub use self::types::SetupAction;

/// QA frame width (the original window).
pub const FRAME_WIDTH: i32 = 640;
/// QA frame height.
pub const FRAME_HEIGHT: i32 = 480;

#[cfg(test)]
#[path = "script_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "script_tests_camera.rs"]
mod camera_tests;
