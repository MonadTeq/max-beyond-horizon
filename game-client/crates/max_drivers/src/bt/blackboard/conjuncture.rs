//! The conjuncture layer's state on the blackboard
//! (`docs/ai/defense-conjuncture-strategy.md` §2.2, D3).
//!
//! Split from `blackboard.rs` under HR-2.2; behavior-neutral. The momentary threat
//! posture lives as a typed playact slot (`Key<ThreatConjuncture>`). This phase
//! adds the pure per-type view projections — the anchor threat, the ring pressure
//! and the countermeasure absence — next to the read accessor. The event fold, the
//! alarm wiring and the goal integration land in later phases and stay off the
//! tick path until then.

use crate::conjuncture::{ThreatConjuncture, ThreatType};

use super::{AiBlackboard, AiBlackboardState};

impl AiBlackboard {
    /// The momentary threat posture of the conjuncture layer (§2.2).
    ///
    /// Owned driver data, outside the snapshot (N2). With the layer off (this
    /// phase) the slot is the zeroed default.
    pub fn threat_conjuncture(&self) -> &ThreatConjuncture {
        self.state(&AiBlackboardState::CONJUNCTURE)
    }

    /// The fast per-type ring pressure at the hub, projected from the view (§8.2).
    ///
    /// A missing view is zero pressure. Pure and not part of the tick path.
    pub fn per_type_pressure(&self) -> [i32; ThreatType::COUNT] {
        self.view().map_or([0i32; ThreatType::COUNT], |view| {
            crate::conjuncture::per_type_pressure(view, self.hub())
        })
    }

    /// The slow per-type anchor weight, projected from the visible anchors (§5).
    ///
    /// This is the view fallback of the future `ThreatMemory` anchors; a missing
    /// view is zero threat. Pure and not part of the tick path.
    pub fn per_type_threat(&self) -> [i32; ThreatType::COUNT] {
        self.view().map_or(
            [0i32; ThreatType::COUNT],
            crate::conjuncture::per_type_threat,
        )
    }

    /// Which threat types have no own countermeasure unit (§5).
    ///
    /// A missing view owns nothing tracked, so every countermeasure counts as
    /// absent. Pure and not part of the tick path.
    pub fn countermeasure_absent(&self) -> [bool; ThreatType::COUNT] {
        self.view().map_or(
            [true; ThreatType::COUNT],
            crate::conjuncture::countermeasure_absent,
        )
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

    /// A blackboard without a view has no projected threat, no pressure and no
    /// countermeasure in sight, so every type counts as un-countered.
    #[test]
    fn a_fresh_blackboard_projects_no_threat_and_no_countermeasure() {
        let blackboard = board();

        assert_eq!(
            blackboard.per_type_pressure(),
            [0; ThreatType::COUNT],
            "no view means no ring pressure"
        );
        assert_eq!(
            blackboard.per_type_threat(),
            [0; ThreatType::COUNT],
            "no view means no anchor threat"
        );
        assert_eq!(
            blackboard.countermeasure_absent(),
            [true; ThreatType::COUNT],
            "no view means no own countermeasure in sight"
        );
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
