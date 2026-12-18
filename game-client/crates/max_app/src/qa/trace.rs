//! QA driver trace for the all-AI observation lane.
//!
//! The order trace is application state, not simulation state: it records the
//! external driver's accepted commands (and its diagnostic lines) with the turn and
//! slot they belong to. Only the QA driver enables it, so a normal match pays no
//! allocation cost and the snapshot/CRC never sees it.

use max_core::input::Command;
use max_core::team::TeamId;

/// One accepted driver command.
#[derive(Debug, Clone)]
pub(crate) struct DriverOrder {
    /// Match turn counter at the poll.
    pub turn: i32,
    /// Slot that issued the command.
    pub team: TeamId,
    /// The command, exactly as the driver produced it.
    pub command: Command,
}

/// One driver diagnostic line (strategy switch/override, fallback, ...).
#[derive(Debug, Clone)]
pub(crate) struct DriverNote {
    /// Match turn counter at the poll.
    pub turn: i32,
    /// Slot that produced the line.
    pub team: TeamId,
    /// The line itself.
    pub text: String,
}

/// All driver observations of one QA match.
#[derive(Debug, Default)]
pub(crate) struct DriverTrace {
    /// Accepted commands in arrival order.
    pub orders: Vec<DriverOrder>,
    /// Diagnostic lines in arrival order.
    pub notes: Vec<DriverNote>,
}
