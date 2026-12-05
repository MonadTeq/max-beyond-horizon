//! The ownership filter — the honesty gate between a driver and the simulation.
//!
//! `ai-plugin-design.md` §4.4. Before anything reaches the command channel, the host
//! runs a driver's orders through a **pure function**: a driver may only command its
//! own slot's units and team, may never send a lockstep barrier or the seed, and is
//! bounded by a per-turn order budget and a chat rate limit (owner decision
//! 2026-12-01: the LLM may talk, so the host sanitizes and rate-limits it).
//!
//! Gate **G4**: a foreign order is dropped and reported, never applied.
//!
//! Everything the filter cannot judge from the ids alone is left to the engine: the
//! existing `events::apply_command` validation (`UnknownUnit`/`Malformed`/`Unsupported`)
//! still decides legality — "the server decides", exactly as for a human.

use max_core::input::{Command, PacketKind};
use max_core::team::TeamId;
use max_core::universe::StateRef;

/// Longest chat line a driver may send (characters, after sanitization).
pub const MAX_CHAT_CHARS: usize = 160;

/// Per-turn budgets of a driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrderLimits {
    /// Maximum accepted commands per turn (`ai-plugin-design.md` §4.4 item 5).
    pub max_orders_per_turn: usize,
    /// Maximum accepted chat lines per turn (owner decision 2026-12-01, §3.4).
    pub max_chat_per_turn: usize,
}

impl Default for OrderLimits {
    fn default() -> Self {
        Self {
            max_orders_per_turn: 512,
            max_chat_per_turn: 2,
        }
    }
}

/// Why the host dropped an order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RejectReason {
    /// The command targets a unit of another team (or of no team).
    ForeignUnit,
    /// The command names an id the state does not know — not the driver's to guess.
    UnknownUnit,
    /// The command targets another team (complex/team/upgrade/rename packets).
    ForeignTeam,
    /// A lockstep barrier (`00`/`01`/`45`/`52`), the seed (`13`) or a UI-only packet
    /// (`57`) — a driver may never send these (`ai-plugin-design.md` §3.4).
    ForbiddenCommand,
    /// The per-turn order budget is exhausted.
    OrderBudgetExceeded,
    /// The per-turn chat budget is exhausted.
    ChatBudgetExceeded,
}

impl RejectReason {
    /// Log/HUD wording.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ForeignUnit => "foreign unit",
            Self::UnknownUnit => "unknown unit",
            Self::ForeignTeam => "foreign team",
            Self::ForbiddenCommand => "forbidden command",
            Self::OrderBudgetExceeded => "order budget exceeded",
            Self::ChatBudgetExceeded => "chat budget exceeded",
        }
    }
}

/// One dropped command with the reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RejectedCommand {
    /// The command the driver tried to send.
    pub command: Command,
    /// Why it was dropped.
    pub reason: RejectReason,
}

impl RejectedCommand {
    /// The packet kind of the dropped command.
    pub fn kind(&self) -> PacketKind {
        self.command.kind()
    }
}

/// The result of one filtering pass.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DriverFilterReport {
    /// Commands that may go to the command channel, in the driver's order.
    pub accepted: Vec<Command>,
    /// Commands that were dropped, with the reasons.
    pub rejected: Vec<RejectedCommand>,
}

impl DriverFilterReport {
    /// Number of accepted commands.
    pub fn accepted_count(&self) -> usize {
        self.accepted.len()
    }

    /// Number of dropped commands.
    pub fn rejected_count(&self) -> usize {
        self.rejected.len()
    }
}

/// Removes control characters and bounds the length of a driver's chat line.
///
/// `ai-plugin-design.md` §4.4 item 4 / §5.5: the string goes into the game's chat log
/// (and, for an LLM adapter, came *from* an API), so it is trimmed, stripped of
/// control characters (including newlines) and truncated to [`MAX_CHAT_CHARS`].
pub fn sanitize_chat(text: &str) -> String {
    let mut out = String::with_capacity(text.len().min(MAX_CHAT_CHARS));

    for character in text.chars() {
        if character.is_control() {
            continue;
        }

        if out.chars().count() >= MAX_CHAT_CHARS {
            break;
        }

        out.push(character);
    }

    out.trim().to_string()
}

/// Filters one batch of driver commands against the ownership rules.
///
/// `slot` is the team the driver leads; `state` is the live (read-only) state it is
/// judging against. The returned report is what the host submits: `accepted` in the
/// driver's own order (order matters — commands apply in receive order,
/// `events.rs:226`), plus the log of what was dropped.
pub fn filter_orders(
    state: StateRef<'_>,
    slot: TeamId,
    commands: Vec<Command>,
    limits: &OrderLimits,
) -> DriverFilterReport {
    let mut report = DriverFilterReport::default();
    let mut chat_left = limits.max_chat_per_turn;

    for command in commands {
        if report.accepted.len() >= limits.max_orders_per_turn {
            report.rejected.push(RejectedCommand {
                command,
                reason: RejectReason::OrderBudgetExceeded,
            });
            continue;
        }

        match ownership(state, slot, &command) {
            Ok(()) => {}
            Err(reason) => {
                report.rejected.push(RejectedCommand { command, reason });
                continue;
            }
        }

        if let Command::Chat(chat) = &command {
            if chat_left == 0 {
                report.rejected.push(RejectedCommand {
                    command,
                    reason: RejectReason::ChatBudgetExceeded,
                });
                continue;
            }

            chat_left -= 1;

            let text = sanitize_chat(&chat.message);
            let mut chat = chat.clone();
            chat.message = text;
            report.accepted.push(Command::Chat(chat));
            continue;
        }

        report.accepted.push(command);
    }

    report
}

/// Whether `command` is `slot`'s to send.
fn ownership(state: StateRef<'_>, slot: TeamId, command: &Command) -> Result<(), RejectReason> {
    match command {
        // Unit-scoped packets: the unit must exist and belong to the driver's slot.
        Command::Order(packet) => require_unit(state, slot, packet.unit),
        Command::Move(packet) => require_unit(state, slot, packet.unit),
        Command::MoveFinished(packet) => require_unit(state, slot, packet.unit),
        Command::Stop(packet) => require_unit(state, slot, packet.unit),
        Command::UpgradeUnit(packet) => require_unit(state, slot, packet.unit),
        Command::Rename(packet) => require_unit(state, slot, packet.unit),

        // Team-scoped packets.
        Command::FinishedTurn(packet) => require_team(slot, packet.team),
        Command::ComplexOrder(packet) => require_team(slot, packet.team),
        Command::ComplexSummary(packet) => require_team(slot, packet.team),
        Command::TeamState(packet) => require_team(slot, packet.team),
        Command::UpgradeUnitType(packet) => require_team(slot, packet.team),
        Command::Chat(packet) => require_team(slot, packet.sender),
        Command::MissionSupply(packet) => require_team(slot, packet.team),
        Command::Deploy(packet) => require_team(slot, packet.team),

        // Lockstep infrastructure and UI-only inputs: never a driver's to send.
        Command::EndTurnBarrier(_)
        | Command::CrcBarrier(_)
        | Command::TurnBarrier(_)
        | Command::FrameBarrier(_)
        | Command::Seed(_)
        | Command::GroupSelect(_) => Err(RejectReason::ForbiddenCommand),
    }
}

fn require_unit(
    state: StateRef<'_>,
    slot: TeamId,
    unit: max_core::UnitId,
) -> Result<(), RejectReason> {
    match state.unit(unit) {
        None => Err(RejectReason::UnknownUnit),
        Some(info) if info.team != slot => Err(RejectReason::ForeignUnit),
        Some(_) => Ok(()),
    }
}

fn require_team(slot: TeamId, team: TeamId) -> Result<(), RejectReason> {
    if team == slot {
        Ok(())
    } else {
        Err(RejectReason::ForeignTeam)
    }
}

#[cfg(test)]
#[path = "ownership_tests.rs"]
mod tests;
