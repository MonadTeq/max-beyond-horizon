//! The strategy switch cooldown on playact's [`playact::Cooldown`] decorator
//! (`playact-adoption.md` §1.2/§2.6, `strategy-triggers.md` §2).
//!
//! The cooldown is the turn-based `min_stable_turns` between two real switches. The
//! gate is a playact `BehaviorTree` with a `Cooldown` decorator around a constant-success
//! leaf: an allowed tick lets the child succeed and starts the timer at the current
//! turn, a blocked tick fails without touching the switch. The virtual clock is the turn
//! counter (one turn is one millisecond of virtual time), so the decorator replaces the
//! hand-rolled `turn - last_switch_turn >= min_stable_turns` comparison. The tree never
//! reads the world; `W` is `()`.

use std::time::Duration;

use playact::{BehaviorTree, BoxedNode, Cooldown, Status, Succeed, Time};

use crate::bt::AiBlackboard;

/// The strategy switch cooldown: the playact `Cooldown` gate and its length in turns.
pub struct SwitchCooldown {
    tree: BehaviorTree<()>,
    turns: i32,
}

impl SwitchCooldown {
    /// A fresh gate: no switch has happened yet, so the first switch is allowed.
    pub fn new(min_stable_turns: i32) -> Self {
        let turns = min_stable_turns.max(0);
        let duration = Duration::from_millis(u64::try_from(turns).unwrap_or(u64::MAX));
        let gate: BoxedNode<()> = Box::new(Cooldown::new(duration, Box::new(Succeed::<()>::new())));

        Self {
            tree: BehaviorTree::new(gate).with_name("StrategyCooldown"),
            turns,
        }
    }

    /// A gate primed at the blackboard's cooldown anchor (the turn of the last real
    /// switch).
    ///
    /// The pure [`super::tick`]/[`super::choose`] entry points do not own a persistent
    /// tree; they rebuild the gate and prime it at the anchor, which reproduces the
    /// runtime state of the driver's persistent gate.
    pub(crate) fn from_anchor(blackboard: &AiBlackboard, min_stable_turns: i32) -> Self {
        let mut gate = Self::new(min_stable_turns);

        if let Some(last) = blackboard.last_strategy_switch_turn() {
            let _ = gate.admit(last);
        }

        gate
    }

    /// Ticks the gate for a switch at `turn`: `true` when the cooldown admits it.
    ///
    /// An admitted tick starts the cooldown at `turn`; a blocked tick changes nothing.
    pub fn admit(&mut self, turn: i32) -> bool {
        let now = u64::try_from(turn.max(0)).unwrap_or(0);
        let mut world = ();

        self.tree.tick(&mut world, Time::from_millis(now, 1)) == Status::Success
    }

    /// Restarts the cooldown at `turn` (the R3 override bypasses and resets it).
    pub fn restart(&mut self, turn: i32) {
        self.tree.reset();
        let _ = self.admit(turn);
    }

    /// The configured cooldown length, in turns.
    pub const fn turns(&self) -> i32 {
        self.turns
    }
}

#[cfg(test)]
mod tests {
    use super::SwitchCooldown;

    #[test]
    fn the_first_switch_is_allowed() {
        let mut gate = SwitchCooldown::new(10);

        assert!(gate.admit(1));
    }

    #[test]
    fn the_cooldown_blocks_inside_the_window() {
        let mut gate = SwitchCooldown::new(10);

        assert!(gate.admit(1));
        assert!(!gate.admit(10));
        assert!(gate.admit(11), "ten turns after the switch the gate opens");
        assert!(
            !gate.admit(20),
            "the admitted tick restarts the ten-turn window"
        );
    }

    #[test]
    fn restart_reopens_and_rearms_the_gate() {
        let mut gate = SwitchCooldown::new(10);

        assert!(gate.admit(1));
        assert!(!gate.admit(5));

        gate.restart(5);

        assert!(!gate.admit(10));
        assert!(gate.admit(15), "ten turns after the override switch");
    }

    #[test]
    fn a_zero_length_cooldown_never_blocks() {
        let mut gate = SwitchCooldown::new(0);

        assert!(gate.admit(1));
        assert!(gate.admit(1));
        assert!(gate.admit(2));
    }
}
