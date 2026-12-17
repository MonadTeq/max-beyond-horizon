//! The driver's visible enemy census (CG-2) — the blackboard half.
//!
//! Split from `blackboard.rs` under HR-2.2; behaviour-neutral. The census is the
//! blackboard-side projection of `ViewHistory::enemy_composition`: the driver's hard
//! dependency for the strategic layer's `enemy_pressure`
//! (`docs/ai/strategic-layer-gaps.md` §2 CG-2, `docs/ai/glossary.md`).

use max_core::enums::UnitType;
use max_core::observer::PlayerView;
use max_core::team::TeamId;

use super::{AiBlackboard, AiBlackboardState};

/// One `(team, unit type)` record of the driver's **visible enemy census** (CG-2,
/// `docs/ai/strategic-layer-gaps.md` §2).
///
/// The blackboard-side projection of the resync aggregate: `seen` counts the units of the
/// type the slot has ever observed (a unit once), `last_seen_turn` is the turn freshness
/// of the record (the strategic layer time-decays by it, `strategy-triggers.md` §3) and
/// `last_seen_seq` is the state version of the last observation that showed it. The
/// census is the hard dependency of `enemy_pressure` (glossary) and the driver's
/// substitute for the built-in AI's own spotted-unit census, which is not part of the
/// observation (§4.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnemyCensusEntry {
    /// The unit type.
    pub unit_type: UnitType,
    /// The team that fields it.
    pub team: TeamId,
    /// How many units of this type the slot has ever seen.
    pub seen: u16,
    /// `seq` of the last observation that showed a unit of this type.
    pub last_seen_seq: u64,
    /// `turn_counter` of the last observation that showed a unit of this type.
    pub last_seen_turn: i32,
}

impl AiBlackboard {
    /// CG-2: the visible enemy census, ascending by `(team, unit type)`.
    pub fn enemy_census(&self) -> &[EnemyCensusEntry] {
        self.state::<Vec<EnemyCensusEntry>>(&AiBlackboardState::ENEMY_CENSUS)
    }

    /// CG-2: the census record of `(team, unit_type)`, if any.
    pub fn enemy_census_of(&self, team: TeamId, unit_type: UnitType) -> Option<&EnemyCensusEntry> {
        self.enemy_census()
            .iter()
            .find(|entry| entry.team == team && entry.unit_type == unit_type)
    }

    /// Merges the resync census history and the currently visible units into the
    /// census (CG-2).
    ///
    /// The history is the repair of a lost event window: `seen` takes the larger count
    /// (the view's history may be ahead of the driver's memory) and a fresher
    /// `last_seen_seq` re-stamps the record with the current turn — the history carries
    /// no turn, so the resync turn is the conservative freshness of a record it repairs.
    pub(crate) fn merge_enemy_census(&mut self, view: &PlayerView, seq: u64, turn: i32) {
        for record in &view.history.enemy_composition {
            let entry = self.census_entry(record.unit_type, record.team);

            if entry.seen < record.seen {
                entry.seen = record.seen;
            }

            if entry.last_seen_seq < record.last_seen_seq {
                entry.last_seen_seq = record.last_seen_seq;
                entry.last_seen_turn = turn;
            }
        }

        for enemy in &view.visible_units {
            if max_core::observer::events::is_mine(enemy.unit_type) {
                continue;
            }

            let newly_seen = !self.state(&AiBlackboardState::SEEN).contains_key(&enemy.id);
            let entry = self.census_entry(enemy.unit_type, enemy.team);

            entry.last_seen_seq = seq;
            entry.last_seen_turn = turn;

            if newly_seen {
                entry.seen = entry.seen.saturating_add(1);
            }
        }
    }

    /// The census record of `(team, unit_type)`, created empty if absent (sorted).
    fn census_entry(&mut self, unit_type: UnitType, team: TeamId) -> &mut EnemyCensusEntry {
        let census = self.state_mut(&AiBlackboardState::ENEMY_CENSUS);
        let index = match census
            .iter()
            .position(|entry| entry.team == team && entry.unit_type == unit_type)
        {
            Some(index) => index,
            None => {
                census.push(EnemyCensusEntry {
                    unit_type,
                    team,
                    seen: 0,
                    last_seen_seq: 0,
                    last_seen_turn: 0,
                });

                census.sort_by_key(|entry| (entry.team.0, entry.unit_type as u8));

                census
                    .iter()
                    .position(|entry| entry.team == team && entry.unit_type == unit_type)
                    .expect("the entry was just inserted")
            }
        };

        &mut census[index]
    }
}
