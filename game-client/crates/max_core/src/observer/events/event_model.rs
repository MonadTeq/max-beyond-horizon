//! The AI-visible event vocabulary and its derivability checks (N12).
//! Split from `observer::events` under HR-2.2; behaviour-neutral.

use super::*;

/// One fact the slot is allowed to know, with the `seq` of the state it came from.
///
/// The twelve variants of `ai-plugin-design.md` §4.6.2 plus two **aggregates** that
/// carry the aggregated history of the resync (owner decision 2026-12-02). Every
/// variant carries `seq: u64`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum AiVisibleEvent {
    /// A phase/turn boundary of the slot.
    Phase {
        /// State version of the observation.
        seq: u64,
        /// The phase the slot is in.
        phase: ViewPhaseKind,
        /// `GameManager_TurnCounter`.
        turn_counter: i32,
        /// `GameManager_ActiveTurnTeam`.
        active_turn_team: TeamId,
    },
    /// An enemy unit became visible to the slot (§4.6.2 `EnemySpotted`).
    EnemySpotted {
        /// State version.
        seq: u64,
        /// The enemy unit.
        unit: UnitId,
        /// Its type.
        unit_type: UnitType,
        /// Its team.
        team: TeamId,
        /// Where the slot sees it.
        grid: Point,
        /// Hits — only once the unit is **spotted** (`spotted_by_team`), like the HUD.
        hits: Option<u16>,
        /// Current order — only once the unit is spotted.
        order: Option<UnitOrder>,
    },
    /// An enemy unit left the slot's visibility (§4.6.2 `EnemyLost`).
    EnemyLost {
        /// State version.
        seq: u64,
        /// The unit.
        unit: UnitId,
        /// Its type (as last seen).
        unit_type: UnitType,
        /// Where it was last seen.
        grid: Point,
    },
    /// One of the slot's own units was hit (§4.6.2 `UnitAttacked`).
    ///
    /// Only own units: the attacker is not part of the event — the slot infers it from
    /// its blackboard and the next snapshot, exactly as the design says. The other
    /// direction (attacks **on** a visible enemy) is covered by
    /// [`Self::AttackAggregate`].
    UnitAttacked {
        /// State version.
        seq: u64,
        /// The victim (own unit).
        unit: UnitId,
        /// Its type.
        unit_type: UnitType,
        /// Where it was hit.
        grid: Point,
        /// Hits left after the hit (matches the view at `seq`).
        hits: u16,
        /// Hits lost since the previous observation.
        damage: u16,
    },
    /// One of the slot's own units was destroyed (§4.6.2 `UnitDestroyed`).
    ///
    /// An enemy that leaves the visibility is reported as [`Self::EnemyLost`], never as
    /// a destruction: its death is not visible to the slot unless the next snapshot
    /// shows the aftermath — the §4.6.2 rule "a foreign unit — only if it was
    /// visible to the slot in the death `seq`".
    UnitDestroyed {
        /// State version.
        seq: u64,
        /// The unit.
        unit: UnitId,
        /// Its type.
        unit_type: UnitType,
        /// Where it was destroyed.
        grid: Point,
    },
    /// A sabotage action against the slot (§4.6.2 `Sabotage`).
    ///
    /// Both outcomes are derivable from the visible delta: a **capture** shows up as
    /// the same unit (its id, or its type and cell) now standing on the enemy side, a
    /// **disable** as `disabled_turns_remaining` going up on an own unit.
    Sabotage {
        /// State version.
        seq: u64,
        /// The affected own unit (for a capture — the id it had while it was ours).
        unit: UnitId,
        /// The affected type.
        unit_type: UnitType,
        /// `true` — captured, `false` — disabled for `turns` turns.
        captured: bool,
        /// `disabled_turns_remaining` of a disable (0 for a capture).
        turns: u8,
    },
    /// The slot's own production spawned a unit (§4.6.2 `Production`).
    Production {
        /// State version.
        seq: u64,
        /// The unit that appeared.
        spawned: UnitId,
        /// Its type.
        unit_type: UnitType,
        /// The parent (factory/mobile builder) when the simulation records one.
        builder: Option<UnitId>,
        /// The step the projection can observe — a spawn.
        kind: ProductionEventKind,
    },
    /// The slot's research level of a topic advanced (§4.6.2 `Research`).
    Research {
        /// State version.
        seq: u64,
        /// The topic.
        topic: ResearchTopic,
        /// The new level.
        level: u32,
    },
    /// A complex of the slot entered or left a shortage (§4.6.2 `Industry`).
    ///
    /// The wording of the HUD message is a presentation concern; the projection
    /// synthesizes a stable line from the visible complex fields, so the event stays
    /// derivable from the view (N12).
    Industry {
        /// State version.
        seq: u64,
        /// The complex id within the team.
        complex: i16,
        /// Synthesized line: `power`/`workers` of the complex at `seq`.
        message: String,
    },
    /// An own or enemy minefield became visible to the slot (§4.6.2 `MinefieldSpotted`).
    MinefieldSpotted {
        /// State version.
        seq: u64,
        /// The mine cell.
        grid: Point,
        /// `LandMine`/`SeaMine`.
        mine_type: UnitType,
    },
    /// A chat line the host delivered to the slot (§4.6.2 `Chat`).
    Chat {
        /// State version.
        seq: u64,
        /// The sender.
        team: TeamId,
        /// Sanitized text (the host enforces §4.4 item 4).
        text: String,
    },
    /// The host dropped one of the driver's commands (§4.6.2 `OrderRejected`).
    ///
    /// Feedback, not state: it tells the driver that its own order did not go through.
    OrderRejected {
        /// State version.
        seq: u64,
        /// The packet the driver tried to send.
        kind: crate::input::PacketKind,
        /// The unit the packet named, when it named one.
        unit: Option<UnitId>,
        /// Why it was dropped.
        reason: OrderRejectReason,
    },
    /// Aggregate: a visible enemy was attacked N times inside the aggregation window.
    ///
    /// An **aggregate** (owner decision 2026-12-02, §4.6.4 item 3): the counter is
    /// accumulated from the visible hit-bar decreases of a spotted enemy, so it is
    /// derivable from the visible history (N12) and survives event loss.
    AttackAggregate {
        /// State version.
        seq: u64,
        /// The attacked enemy.
        enemy: UnitId,
        /// Its type.
        unit_type: UnitType,
        /// Attacks counted inside the window.
        attacks: u16,
        /// Length of the window, in ticks.
        window_ticks: u32,
        /// `seq` of the first attack of the window.
        first_seq: u64,
        /// `seq` of the last attack of the window.
        last_seq: u64,
    },
    /// Aggregate: a resource cell was opened (became visible) at `opened_seq`.
    ///
    /// Resource knowledge is cumulative (a surveyor's `Survey_SurveyArea` marks cells
    /// for the team), so the aggregate is the "what resources exist for me and since
    /// when" summary of the resync.
    ResourceOpenAggregate {
        /// State version.
        seq: u64,
        /// The cell.
        grid: Point,
        /// `Raw`/`Fuel`/`Gold`.
        kind: ResourceKind,
        /// Amount level (`ResourceMapEntry::amount`, 0..=31).
        amount: u8,
        /// `seq` the cell became visible to the slot.
        opened_seq: u64,
    },
    /// CG-2 aggregate: the visible **enemy census of one type** grew or was refreshed.
    ///
    /// The strategic layer's hard dependency (`docs/ai/strategic-layer-gaps.md` §2
    /// CG-2): the "the enemy went air" trigger needs a per-type census that survives
    /// the per-id fog memory, and the built-in AI's own spotted-unit census is not part
    /// of the observation. The aggregate is derivable from the visible units (N12) and
    /// its running totals live in [`super::ViewHistory::enemy_composition`], so a lost
    /// event does not lose the history. Additive (N10): an event consumer that does not
    /// know the variant ignores it, and [`AiVisibleEventKind`] keeps the old values.
    EnemyCompositionAggregate {
        /// State version.
        seq: u64,
        /// The type the census counts.
        unit_type: UnitType,
        /// The team that fields it.
        team: TeamId,
        /// Units of the type the slot has ever seen (cumulative).
        seen: u16,
        /// `seq` of the last observation that showed a unit of the type.
        last_seen_seq: u64,
    },
}

/// The discriminator of [`AiVisibleEvent`] (journals, tests, blackboard queries).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiVisibleEventKind {
    /// [`AiVisibleEvent::Phase`].
    Phase,
    /// [`AiVisibleEvent::EnemySpotted`].
    EnemySpotted,
    /// [`AiVisibleEvent::EnemyLost`].
    EnemyLost,
    /// [`AiVisibleEvent::UnitAttacked`].
    UnitAttacked,
    /// [`AiVisibleEvent::UnitDestroyed`].
    UnitDestroyed,
    /// [`AiVisibleEvent::Sabotage`].
    Sabotage,
    /// [`AiVisibleEvent::Production`].
    Production,
    /// [`AiVisibleEvent::Research`].
    Research,
    /// [`AiVisibleEvent::Industry`].
    Industry,
    /// [`AiVisibleEvent::MinefieldSpotted`].
    MinefieldSpotted,
    /// [`AiVisibleEvent::Chat`].
    Chat,
    /// [`AiVisibleEvent::OrderRejected`].
    OrderRejected,
    /// [`AiVisibleEvent::AttackAggregate`].
    AttackAggregate,
    /// [`AiVisibleEvent::ResourceOpenAggregate`].
    ResourceOpenAggregate,
    /// [`AiVisibleEvent::EnemyCompositionAggregate`] (CG-2).
    EnemyCompositionAggregate,
}

impl AiVisibleEvent {
    /// The state version the fact belongs to.
    pub const fn seq(&self) -> u64 {
        match self {
            Self::Phase { seq, .. }
            | Self::EnemySpotted { seq, .. }
            | Self::EnemyLost { seq, .. }
            | Self::UnitAttacked { seq, .. }
            | Self::UnitDestroyed { seq, .. }
            | Self::Sabotage { seq, .. }
            | Self::Production { seq, .. }
            | Self::Research { seq, .. }
            | Self::Industry { seq, .. }
            | Self::MinefieldSpotted { seq, .. }
            | Self::Chat { seq, .. }
            | Self::OrderRejected { seq, .. }
            | Self::AttackAggregate { seq, .. }
            | Self::ResourceOpenAggregate { seq, .. }
            | Self::EnemyCompositionAggregate { seq, .. } => *seq,
        }
    }
    /// The discriminator of this event.
    pub const fn kind(&self) -> AiVisibleEventKind {
        match self {
            Self::Phase { .. } => AiVisibleEventKind::Phase,
            Self::EnemySpotted { .. } => AiVisibleEventKind::EnemySpotted,
            Self::EnemyLost { .. } => AiVisibleEventKind::EnemyLost,
            Self::UnitAttacked { .. } => AiVisibleEventKind::UnitAttacked,
            Self::UnitDestroyed { .. } => AiVisibleEventKind::UnitDestroyed,
            Self::Sabotage { .. } => AiVisibleEventKind::Sabotage,
            Self::Production { .. } => AiVisibleEventKind::Production,
            Self::Research { .. } => AiVisibleEventKind::Research,
            Self::Industry { .. } => AiVisibleEventKind::Industry,
            Self::MinefieldSpotted { .. } => AiVisibleEventKind::MinefieldSpotted,
            Self::Chat { .. } => AiVisibleEventKind::Chat,
            Self::OrderRejected { .. } => AiVisibleEventKind::OrderRejected,
            Self::AttackAggregate { .. } => AiVisibleEventKind::AttackAggregate,
            Self::ResourceOpenAggregate { .. } => AiVisibleEventKind::ResourceOpenAggregate,
            Self::EnemyCompositionAggregate { .. } => AiVisibleEventKind::EnemyCompositionAggregate,
        }
    }
    /// Whether the fact is a **host** fact rather than a projection fact.
    ///
    /// [`Self::Chat`] (a packet 18 the host delivered) and [`Self::OrderRejected`] (the
    /// host's own feedback about the driver's commands) do not describe the world, so
    /// N12 — "derivable from the view" — does not constrain them; everything else must
    /// be derivable from the view at the same `seq`.
    pub const fn is_host_fact(&self) -> bool {
        matches!(self, Self::Chat { .. } | Self::OrderRejected { .. })
    }
    /// Whether `self` is derivable from `view` (N12) — `Ok` or the violated clause.
    ///
    /// This is the single implementation behind [`filter_for_ai`]; it is deliberately
    /// strict: an event that claims something the view does not show is an N12
    /// violation, not a warning.
    pub fn derivable_from(&self, view: &PlayerView) -> Result<(), &'static str> {
        // Host facts (chat/rejections) are not world facts: nothing to verify.
        if self.is_host_fact() {
            return Ok(());
        }

        if self.seq() > 0 && view.phase.turn_counter < 0 {
            return Err("the view's turn counter is invalid");
        }

        match self {
            Self::Phase {
                phase,
                turn_counter,
                active_turn_team,
                ..
            } => {
                if *phase != ViewPhaseKind::of_view(view) {
                    return Err("the phase does not match the view");
                }
                if *turn_counter != view.phase.turn_counter {
                    return Err("the turn counter does not match the view");
                }
                if *active_turn_team != view.phase.active_turn_team {
                    return Err("the active team does not match the view");
                }

                Ok(())
            }
            Self::EnemySpotted {
                unit,
                unit_type,
                team,
                grid,
                hits,
                order,
                ..
            } => {
                let Some(seen) = view.visible_units.iter().find(|seen| seen.id == unit.0) else {
                    return Err("the spotted unit is not visible in the view");
                };

                if seen.unit_type != *unit_type || seen.team != *team || seen.grid != *grid {
                    return Err("the spotted unit does not match the view");
                }
                if seen.hits != *hits {
                    return Err("the carried hits are not what the view shows");
                }
                if seen.orders != *order {
                    return Err("the carried order is not what the view shows");
                }
                if hits.is_some() && !seen.spotted {
                    return Err("hits of a unit the view has not spotted");
                }

                Ok(())
            }
            Self::EnemyLost { unit, .. } => {
                if view.visible_units.iter().any(|seen| seen.id == unit.0) {
                    return Err("the lost unit is still visible in the view");
                }

                Ok(())
            }
            Self::UnitAttacked {
                unit, hits, grid, ..
            } => {
                let Some(own) = view.own_unit(*unit) else {
                    return Err("the attacked unit is not an own unit of the view");
                };

                if own.hits != *hits {
                    return Err("the carried hits are not what the view shows");
                }
                if own.grid != *grid {
                    return Err("the attacked unit is not on the reported cell");
                }

                Ok(())
            }
            Self::UnitDestroyed { unit, .. } | Self::Sabotage { unit, .. } => {
                if view.own_unit(*unit).is_some() {
                    return Err("the lost unit is still an own unit of the view");
                }

                Ok(())
            }
            Self::Production { spawned, .. } => {
                if view.own_unit(*spawned).is_none() {
                    return Err("the spawned unit is not an own unit of the view");
                }

                Ok(())
            }
            Self::Research { topic, level, .. } => {
                let Some(index) = ResearchTopic::ALL.iter().position(|entry| entry == topic) else {
                    return Err("unknown research topic");
                };
                let Some(current) = view.economy.research.get(index) else {
                    return Err("the view carries no such research topic");
                };

                if *level > current.research_level {
                    return Err("the research level exceeds what the view shows");
                }

                Ok(())
            }
            Self::Industry { complex, .. } => {
                if !view
                    .economy
                    .complexes
                    .iter()
                    .any(|entry| entry.id == *complex)
                {
                    return Err("the complex is not one of the view's complexes");
                }

                Ok(())
            }
            Self::MinefieldSpotted {
                grid, mine_type, ..
            } => {
                let visible = view
                    .visible_units
                    .iter()
                    .any(|seen| seen.grid == *grid && seen.unit_type == *mine_type);

                if !visible {
                    return Err("the minefield is not visible in the view");
                }

                Ok(())
            }
            Self::AttackAggregate {
                enemy, unit_type, ..
            } => {
                let Some(seen) = view.visible_units.iter().find(|seen| seen.id == enemy.0) else {
                    return Err("the attacked enemy is not visible in the view");
                };

                if seen.unit_type != *unit_type {
                    return Err("the attacked enemy type does not match the view");
                }
                if seen.hits.is_none() {
                    return Err("the attacked enemy is not spotted in the view");
                }

                Ok(())
            }
            Self::ResourceOpenAggregate { grid, kind, .. } => {
                let visible = view.map.resources.iter().any(|resource| {
                    resource.x == grid.x && resource.y == grid.y && resource.kind == *kind
                });

                if !visible {
                    return Err("the opened resource is not visible in the view");
                }

                Ok(())
            }
            Self::EnemyCompositionAggregate {
                unit_type,
                team,
                seen,
                last_seen_seq,
                seq,
                ..
            } => {
                if *seen == 0 {
                    return Err("the census aggregate counts no unit");
                }
                if *last_seen_seq > *seq {
                    return Err("the census aggregate is fresher than its own seq");
                }

                let visible = view.visible_units.iter().any(|unit| {
                    unit.team == *team && unit.unit_type == *unit_type && !is_mine(unit.unit_type)
                });

                if !visible {
                    return Err("the census type is not visible in the view");
                }

                Ok(())
            }
            Self::Chat { .. } | Self::OrderRejected { .. } => Ok(()),
        }
    }
}
