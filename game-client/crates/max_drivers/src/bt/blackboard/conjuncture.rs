//! The conjuncture layer's state on the blackboard
//! (`docs/ai/defense-conjuncture-strategy.md` §2.2, D3).
//!
//! Split from `blackboard.rs` under HR-2.2; behavior-neutral. The momentary threat
//! posture lives as a typed playact slot (`Key<ThreatConjuncture>`). This phase
//! ships the slot and its read accessor only: the event fold, the per-type
//! projection and the alarm wiring land in later phases and stay off the tick path
//! until then.

use crate::conjuncture::ThreatConjuncture;

use super::{AiBlackboard, AiBlackboardState};

impl AiBlackboard {
    /// The momentary threat posture of the conjuncture layer (§2.2).
    ///
    /// Owned driver data, outside the snapshot (N2). With the layer off (this
    /// phase) the slot is the zeroed default.
    pub fn threat_conjuncture(&self) -> &ThreatConjuncture {
        self.state(&AiBlackboardState::CONJUNCTURE)
    }
}

#[cfg(test)]
mod tests {
    use max_core::team::TeamId;

    use crate::conjuncture::{ThreatConjuncture, ThreatType};
    use crate::rng::DriverRng;

    use super::super::{AiBlackboard, AiBlackboardState};

    fn board() -> AiBlackboard {
        AiBlackboard::new(TeamId::RED, DriverRng::from_seed(7), 32)
    }

    /// A fresh blackboard carries the zeroed threat posture and no alarm.
    #[test]
    fn a_fresh_blackboard_has_the_default_conjuncture() {
        let blackboard = board();

        assert_eq!(
            blackboard.threat_conjuncture(),
            &ThreatConjuncture::default()
        );
        assert_eq!(
            blackboard.threat_conjuncture().threat,
            [0; ThreatType::COUNT]
        );
        assert!(blackboard.threat_conjuncture().alarm.is_none());
    }

    /// The accessor reads the typed slot the schema generates.
    #[test]
    fn the_conjuncture_accessor_reads_the_slot() {
        let mut blackboard = board();
        let state = ThreatConjuncture {
            threat: [1, 2, 3, 4],
            suspicion: [5, 6, 7, 8],
            turn_delta: [9, 10, 11, 12],
            serial: 13,
            last_decay_turn: 14,
            alarm: None,
        };

        *blackboard.state_mut(&AiBlackboardState::CONJUNCTURE) = state;

        assert_eq!(blackboard.threat_conjuncture(), &state);
        assert_eq!(
            blackboard.threat_conjuncture().threat[ThreatType::Naval.index()],
            1
        );
        assert_eq!(
            blackboard.threat_conjuncture().suspicion[ThreatType::Air.index()],
            6
        );
    }

    /// The new slot keeps the blackboard's diagnostic traits.
    #[test]
    fn the_conjuncture_slot_keeps_clone_debug_and_partial_eq() {
        let blackboard = board();
        let clone = blackboard.clone();
        let debug = format!("{blackboard:?}");

        assert_eq!(blackboard, clone);
        assert!(debug.contains("conjuncture"));
    }
}
