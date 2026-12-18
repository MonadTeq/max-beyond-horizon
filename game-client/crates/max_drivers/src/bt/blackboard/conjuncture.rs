//! The conjuncture layer's state on the blackboard
//! (`docs/ai/defense-conjuncture-strategy.md` §2.2, D3).
//!
//! Split from `blackboard.rs` under HR-2.2; behavior-neutral. The momentary threat
//! posture lives as a typed playact slot (`Key<ThreatConjuncture>`). This module
//! holds the read accessor, the pure per-type view projections — the anchor
//! threat, the ring pressure and the countermeasure absence — the event-fold
//! writer that accumulates the posture from the journal (§6), and the alarm record
//! the strategic pass stamps when it consumes a signal (§7). The goal arbiter
//! reads the defense projection through these accessors (§8.1).

use max_core::observer::{AiVisibleEvent, ViewEnemyUnit};

use crate::conjuncture::{defense_weights, dominant, AlarmSignal, ThreatConjuncture, ThreatType};

use super::{AiBlackboard, AiBlackboardState};

impl AiBlackboard {
    /// The momentary threat posture of the conjuncture layer (§2.2).
    ///
    /// Owned driver data, outside the snapshot (N2). A slot whose fold has not
    /// run yet holds the zeroed default.
    pub fn threat_conjuncture(&self) -> &ThreatConjuncture {
        self.state(&AiBlackboardState::CONJUNCTURE)
    }

    /// Records the alarm the strategic pass consumed (§7, the log/report anchor).
    ///
    /// The signal also carries the turn that rate-limits the next alarm
    /// (`ALARM_COOLDOWN_TURNS`); the fold preserves it across the event decay.
    pub fn record_alarm(&mut self, signal: AlarmSignal) {
        self.state_mut(&AiBlackboardState::CONJUNCTURE).alarm = Some(signal);
    }

    /// The fast per-type ring pressure at the hub, projected from the view (§8.2).
    ///
    /// A missing view is zero pressure. Pure; the goal arbiter reads it on the
    /// tick path (§8.1).
    pub fn per_type_pressure(&self) -> [i32; ThreatType::COUNT] {
        self.view().map_or([0i32; ThreatType::COUNT], |view| {
            crate::conjuncture::per_type_pressure(view, self.hub())
        })
    }

    /// The per-type defense weights of the current conjuncture (§5, §8.1).
    ///
    /// `defense_weight(T) = threat(T) + pressure(T) + counter-absence`; the goal
    /// arbiter and the tree's defense branch read this same projection, so the
    /// chosen task and the dispatched countermeasure cannot disagree.
    pub fn defense_weights(&self) -> [i32; ThreatType::COUNT] {
        defense_weights(
            self.threat_conjuncture(),
            &self.per_type_pressure(),
            &self.countermeasure_absent(),
        )
    }

    /// The dominant threat type when at least one type carries a positive defense
    /// weight; `None` while the conjuncture is quiet. Ties keep the declaration
    /// order of [`ThreatType`] through [`dominant`].
    pub fn dominant_threat(&self) -> Option<ThreatType> {
        let weights = self.defense_weights();

        weights
            .iter()
            .any(|weight| *weight > 0)
            .then(|| dominant(&weights))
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
    /// absent. Pure; the goal arbiter reads it on the tick path (§8.1).
    pub fn countermeasure_absent(&self) -> [bool; ThreatType::COUNT] {
        self.view().map_or(
            [true; ThreatType::COUNT],
            crate::conjuncture::countermeasure_absent,
        )
    }

    /// Folds the journal events observed since the last folded serial into the
    /// threat posture (§6, §9).
    ///
    /// A resync generation not yet repaired rebuilds the posture from the
    /// aggregated history and the retained journal tail; otherwise the events
    /// after the serial anchor are folded in journal order, exactly as the goal
    /// fold does. An own attack or loss is attributed to the nearest visible
    /// combat anchor of the current snapshot, or to the blind hit when none is
    /// visible (§6). The serial is re-stamped to the journal serial, so the anchor
    /// names the last consumed event even after a dropped window. The driver tick
    /// calls this writer before the strategic pass, so the alarm reads the current
    /// posture; the goal arbiter reads the conjuncture state read-only (§8.1).
    pub fn fold_conjuncture_events(&mut self) {
        let generation = self.resync_generation();
        let repaired = *self.state(&AiBlackboardState::CONJUNCTURE_REPAIR);

        if generation != repaired {
            self.rebuild_conjuncture_state();
            *self.state_mut(&AiBlackboardState::CONJUNCTURE_REPAIR) = generation;

            return;
        }

        let serial = self.threat_conjuncture().serial;
        let events = self.events_since(serial);
        let empty: &[ViewEnemyUnit] = &[];
        let visible = self
            .view()
            .map_or(empty, |view| view.visible_units.as_slice());
        let mut state = *self.threat_conjuncture();

        for event in &events {
            let attacker = match event {
                AiVisibleEvent::UnitAttacked {
                    unit_type, grid, ..
                }
                | AiVisibleEvent::UnitDestroyed {
                    unit_type, grid, ..
                } => crate::conjuncture::infer_attacker(*grid, *unit_type, visible),
                _ => None,
            };

            crate::conjuncture::apply_event_attributed(&mut state, event, attacker);
        }

        state.serial = self.journal_serial();
        self.board.set(&AiBlackboardState::CONJUNCTURE, state);
    }

    /// Rebuilds the threat posture after a resync from the aggregated history and
    /// the retained journal tail (§6, §9 item 4).
    fn rebuild_conjuncture_state(&mut self) {
        let tail: Vec<AiVisibleEvent> = self.journal().iter().cloned().collect();
        let last_decay_turn = self.threat_conjuncture().last_decay_turn;
        let turn = self
            .view()
            .map_or(last_decay_turn, |view| view.phase.turn_counter);
        let state = crate::conjuncture::rebuild_from_history(
            ThreatConjuncture::default(),
            self.history(),
            &tail,
            self.journal_serial(),
            turn,
        );

        self.board.set(&AiBlackboardState::CONJUNCTURE, state);
    }
}

#[cfg(test)]
mod tests {
    use max_core::enums::UnitType;
    use max_core::geo::Point;
    use max_core::observer::AiVisibleEvent;
    use max_core::team::TeamId;
    use max_core::unit::UnitId;

    use crate::conjuncture::{
        AlarmLevel, AlarmSignal, AlarmTrigger, ThreatConjuncture, ThreatType,
    };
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

    fn enemy_spotted(unit_type: UnitType) -> AiVisibleEvent {
        AiVisibleEvent::EnemySpotted {
            seq: 1,
            unit: UnitId(1),
            unit_type,
            team: TeamId::GREEN,
            grid: Point::new(2, 3),
            hits: Some(10),
            order: None,
        }
    }

    /// The fold writer accumulates the journal into the threat posture slot and
    /// re-stamps the serial; a second pass over the same journal is a no-op.
    #[test]
    fn the_fold_writer_accumulates_the_threat_posture() {
        let mut blackboard = board();

        blackboard.push_event(enemy_spotted(UnitType::Tank));
        blackboard.push_event(AiVisibleEvent::Sabotage {
            seq: 1,
            unit: UnitId(1),
            unit_type: UnitType::Tank,
            captured: false,
            turns: 1,
        });
        blackboard.fold_conjuncture_events();

        let state = *blackboard.threat_conjuncture();

        assert_eq!(state.threat, [0, 0, 2, 4]);
        assert_eq!(state.suspicion, [0, 0, 1, 1]);
        assert_eq!(state.serial, 2);
        assert_eq!(blackboard.journal_serial(), 2);

        blackboard.fold_conjuncture_events();

        assert_eq!(
            blackboard.threat_conjuncture(),
            &state,
            "a second pass over the same journal folds no event twice"
        );
    }

    /// The strategic pass records the consumed alarm on the posture; the event
    /// fold preserves the record (the cooldown anchor and the log/report field).
    #[test]
    fn the_recorded_alarm_is_the_cooldown_anchor() {
        let mut blackboard = board();
        let signal = AlarmSignal {
            level: AlarmLevel::Evaluate,
            trigger: AlarmTrigger::MultiType,
            types: [Some(ThreatType::Naval), Some(ThreatType::Air), None, None],
            types_len: 2,
            turn: 12,
        };

        blackboard.record_alarm(signal);

        assert_eq!(blackboard.threat_conjuncture().alarm, Some(signal));

        blackboard.push_event(enemy_spotted(UnitType::Tank));
        blackboard.fold_conjuncture_events();

        assert_eq!(
            blackboard.threat_conjuncture().alarm,
            Some(signal),
            "the event fold preserves the alarm record"
        );
    }
}
