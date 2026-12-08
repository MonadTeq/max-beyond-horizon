//! The reference behavior-tree driver (`ai-plugin-design.md` §4.6.8).
//!
//! `BtDriver` is the **default strategy** the design recommends as the reference
//! algorithmic driver: `W` = [`AiBlackboard`] (the last `PlayerView` + the
//! event journal + the aggregated history + the driver's own threat map),
//! `C` = `Command`, one tick per host poll, no hidden runtime.
//!
//! # What the demo strategy does
//!
//! The tree ([`reference_tree`]) is a `Selector`, highest priority first:
//!
//! 1. **retreat** — an own mobile unit with a visible enemy within
//!    [`DEFAULT_THREAT_RADIUS`] cells steps away from it (three cells, dominant axis,
//!    the driver's die on an exact diagonal);
//! 2. **engage** — every armed unit in range attacks its nearest visible enemy
//!    (`ORDER_MOVE_TO_ATTACK`, the same packet a human click produces);
//! 3. **scout** — the lowest-id idle mobile unit walks to the nearest **visible**
//!    resource cell (a cell the slot has explored; the driver never sees an unsurveyed
//!    one — the very leak the original AI has and the projection closes, §9.6);
//! 4. **hold** — nothing to do; the tree asks the host to close the turn.
//!
//! Every branch is a pure function of the blackboard, so two runs of one match seed
//! produce the same commands (the F2 determinism gate).
//!
//! # Strategies as data
//!
//! `AiStrategy` of the original (Random/Defensive/Missiles/…) is **configuration** of
//! the selector and its subtrees (§4.6.8), not code: [`reference_tree`] is one such
//! configuration, and a different strategy is another value of [`Node`] with the same
//! mechanism. The numbers of a real port (weight tables, horde sizes) come from the
//! oracle and are not invented here — the demo is a contract reference, not a claim of
//! playing strength.

use max_core::enums::{UnitOrder, UnitType};
use max_core::observer::{AiVisibleEventKind, ViewPhaseKind};
use max_core::team::TeamId;

use crate::driver::{DriverConfig, DriverError, DriverPhase, PlayerDriver};
use crate::event::{AiBlackboard, DriverEngine, EngineOutput};
use crate::manifest::DriverManifest;
use crate::manifest::{DriverCaps, DriverKind, Fairness};

use super::profile::StrategyProfile;
use super::tree::{Action, Condition, Node, UnitRole};

/// Id of the reference behavior-tree driver (`LocalSetup::team_drivers` selector).
pub const BT_DRIVER_ID: &str = "plugin.bt-tree";

/// Version of the reference driver.
pub const BT_DRIVER_VERSION: &str = "0.1.0";

/// Default operation budget of one tree tick (§4.6.7).
pub const BT_MAX_OPERATIONS: u32 = 512;

/// The demo strategy: threat response, engagement, scouting, hold (§4.6.8).
pub fn reference_tree() -> Node {
    Node::Selector(vec![
        // 1. Threat: pull the units out of a close enemy's reach.
        Node::Sequence(vec![
            Node::Condition(Condition::ThreatNearOwnUnit {
                radius: DEFAULT_THREAT_RADIUS,
            }),
            Node::Action(Action::RetreatFromThreat {
                radius: DEFAULT_THREAT_RADIUS,
                steps: DEFAULT_RETREAT_STEPS,
            }),
        ]),
        // 2. Reaction to a spotted/visible enemy: engage the nearest one.
        Node::Sequence(vec![
            Node::Condition(Condition::EnemyVisible),
            Node::Condition(Condition::OwnArmyAtLeastOne),
            Node::Action(Action::AttackNearestEnemy {
                max_range: DEFAULT_ENGAGEMENT_RANGE,
            }),
        ]),
        // 3. Scouting: on the slot's turn, walk an idle unit to the nearest resource.
        Node::Sequence(vec![
            Node::Condition(Condition::PhaseIs(ViewPhaseKind::TurnStart)),
            Node::Action(Action::ScoutNearestResource),
        ]),
        // 4. Nothing to do: close the turn.
        Node::Action(Action::EndTurn),
    ])
}

/// Chebyshev radius of the retreat branch (`ai-plugin-design.md` §4.6.8 demo).
pub const DEFAULT_THREAT_RADIUS: i16 = 3;
/// Cells a threatened unit steps away.
pub const DEFAULT_RETREAT_STEPS: i16 = 3;
/// Chebyshev range of the engagement branch.
pub const DEFAULT_ENGAGEMENT_RANGE: i16 = 8;

/// The **training baseline** tree (cycles 1–2 of `scripted-ai-training.md`): the basic
/// practices of the game as subtrees ordered by priority, parameterised by the
/// [strategy profile](StrategyProfile) of the slot.
///
/// [`training_tree_for`] builds the same value for one of the ten strategies;
/// [`training_tree`] is the default (CombinedArms, the owner-decided default).
///
/// ```text
/// Selector
/// ├─ combat      Sequence[ ThreatenedOwnUnit, RetreatByRings(profile) ]
/// ├─ combat      Sequence[ CanEngage(profile.range, profile.demand), EngagePriorityTarget(profile) ]
/// ├─ combat      Sequence[ FinishOff(profile.ratio), FinishOff(profile.ratio) ]  (cycle 4)
/// ├─ combat      Sequence[ CanAdvance(profile.range, profile.fog_memory), AdvanceOnEnemy(…) ]
/// ├─ build_order Sequence[ FinishedWorkReady, ReleaseFinishedWork(profile.surface_exit) ]
/// ├─ eco         Sequence[ MineNeedsAllocation(profile.fog_survey), AllocateMining(…) ]
/// ├─ expand      Sequence[ MinesBelow(profile.mines), BuildBuilding(MiningStation) ]
/// ├─ build_order Sequence[ FactoryNeedsUnit, ArmedUnitsBelow(profile.army),
/// │                        ProduceUnit(Combat, profile) ]
/// ├─ build_order Sequence[ FactoryNeedsUnit, ProduceUnit(Economy, profile) ]
/// ├─ eco         Sequence[ FactoryMissing, BuildBuilding(profile.main_plant) ]
/// ├─ expansion   Sequence[ BuildingCountBelow(plant, 1), BuildBuilding(plant) ]  × profile.plants
/// ├─ eco         Sequence[ PowerShortage, BuildBuilding(PowerGenerator) ]
/// ├─ eco         Sequence[ PowerShortage, BuildBuilding(PowerStation) ]
/// ├─ defence     Sequence[ BuildingCountBelow(structure, 1), BuildBuilding(structure) ]
/// │                                                                × profile.defense
/// ├─ scout       Sequence[ SurveyorIdle(profile.fog_survey), SurveyResource(…) ]
/// ├─ scout       Sequence[ ScoutsIdle, ScoutResources ]           (profile.scout_screen)
/// └─ Action(EndTurn)
/// ```
///
/// The priority is the analyst's §1.1–§1.5 cut: survival first (a unit on a lethal cell
/// withdraws, a group engages only when the oracle's `hits × 5/4` demand is met), then the
/// approach to an enemy that stays out of range (cycle-3 fix 1, the oracle's `ADVANCE`
/// phase), then the construction that blocks the base (a finished site/factory is
/// released), then the income (mining allocation before new mines), then expansion,
/// production, the first factory, the strategy's own plant, power, defence, and finally
/// reconnaissance. Every branch is a pure function of the blackboard, the strategy
/// profile carried by the node, and the driver's own seeded die.
pub fn training_tree() -> Node {
    training_tree_for(StrategyProfile::default())
}

/// The training tree of one strategy profile (strategies as data, §2.1/§4.6.8).
pub fn training_tree_for(profile: StrategyProfile) -> Node {
    let aggression = profile.aggression;

    let mut branches = vec![
        // 1. Combat, safety: a unit standing on a lethal cell withdraws to the best
        //    Chebyshev ring cell (analyst §3.3).
        Node::Sequence(vec![
            Node::Condition(Condition::ThreatenedOwnUnit),
            Node::Action(Action::RetreatByRings {
                radius: aggression.threat_radius,
                steps: aggression.retreat_steps,
            }),
        ]),
        // 2. Combat, offence: the group engages only a target its projected damage can
        //    kill within the oracle's demand margin (§3.5).
        Node::Sequence(vec![
            Node::Condition(Condition::CanEngage {
                max_range: aggression.engagement_range,
                demand_quarters: aggression.demand_quarters,
                euclidean: profile.release_stale_targets,
            }),
            Node::Action(Action::EngagePriorityTarget {
                max_range: aggression.engagement_range,
                demand_quarters: aggression.demand_quarters,
                euclidean: profile.release_stale_targets,
            }),
        ]),
    ];

    // 1b. Cycle 6: a dead `MoveToAttack` (target gone, or out of reach with no route)
    //     parks the unit for the rest of the match — the long soak's army stood still for
    //     ninety rounds with this order. Clear it with `ORDER_SENTRY` before the combat
    //     branches, so this tick's or the next tick's engagement/advance can order the
    //     unit again. The branch is data: the cycle-6 before-cut turns it off.
    if profile.release_stale_targets {
        branches.insert(
            1,
            Node::Sequence(vec![
                Node::Condition(Condition::StaleAttackOrder),
                Node::Action(Action::ReleaseStaleAttacks),
            ]),
        );
    }

    // 2b. Combat, the endgame (cycle 4): with the army clearly stronger, stop trading and
    //     concentrate on the enemy complex — buildings and key units by `P(t)` (§3.5).
    if aggression.finish_off {
        branches.push(Node::Sequence(vec![
            Node::Condition(Condition::FinishOff {
                ratio: aggression.finish_off_ratio,
                euclidean: profile.release_stale_targets,
            }),
            Node::Action(Action::FinishOff {
                ratio: aggression.finish_off_ratio,
                euclidean: profile.release_stale_targets,
            }),
        ]));
    }

    // 3. Combat, approach: with nothing inside the engagement bound the group marches to
    //    the nearest visible enemy (cycle-3 fix 1; the oracle's `TaskAttack` `ADVANCE`
    //    phase, `combat.rs:1490-1654`). The branch is data: the cycle-3 before-cut turns
    //    it off. Cycle 4: when the enemy leaves the fog the group keeps marching to its
    //    last sighting (`fog_memory`); when nothing was ever seen it sweeps the map, but
    //    only once the group has gathered (`army_target`, clamped to 3..=4: a group of
    //    three is a formation, and the ten-round CLOSE must still be able to form it).
    if aggression.advance {
        let gather = aggression.army_target.clamp(3, 4);

        branches.push(Node::Sequence(vec![
            Node::Condition(Condition::CanAdvance {
                max_range: aggression.engagement_range,
                demand_quarters: aggression.demand_quarters,
                remember: aggression.fog_memory,
                search: aggression.fog_search,
                gather,
                release: profile.release_stale_targets,
            }),
            Node::Action(Action::AdvanceOnEnemy {
                max_range: aggression.engagement_range,
                remember: aggression.fog_memory,
                search: aggression.fog_search,
                gather,
                release: profile.release_stale_targets,
            }),
        ]));
    }

    // 2c. Cycle 5: spend earned gold on the strategy's attribute upgrades (the upgrade
    //     screen's packet 10 + 09). The oracle buys at `BeginTurn`, before the base
    //     manager plans production; the branch sits after combat (a fight is never
    //     postponed for a purchase) and before the construction/economy branches so the
    //     gold is not silently absorbed by a long turn of production.
    if profile.upgrades_enabled {
        branches.push(Node::Sequence(vec![
            Node::Condition(Condition::UpgradeAvailable),
            Node::Action(Action::BuyUpgrade { profile }),
        ]));
    }

    branches.extend([
        // 4. Build order: free what the base is waiting on (a factory holding a unit, a
        //    constructor standing on a completed site).
        Node::Sequence(vec![
            Node::Condition(Condition::FinishedWorkReady),
            Node::Action(Action::ReleaseFinishedWork {
                surface_exit: profile.surface_exit,
            }),
        ]),
        // 5. Eco: keep the extraction split right on the mines that already stand.
        Node::Sequence(vec![
            Node::Condition(Condition::MineNeedsAllocation {
                fallback: aggression.fog_survey,
            }),
            Node::Action(Action::AllocateMining {
                fallback: aggression.fog_survey,
            }),
        ]),
        // 6. Expand: a new mine next to an unmined resource (the primary practice),
        //    down to the strategy's own expansion depth.
        Node::Sequence(vec![
            Node::Condition(Condition::MinesBelow {
                target: profile.mines,
            }),
            Node::Action(Action::BuildBuilding {
                unit_type: UnitType::MiningStation,
            }),
        ]),
        // 6b. Cycle 5: with gold ore in reach, raise the **GoldRefinery** that turns it
        //     into the team's credit balance (the `COMMTWR` of §1.1, +5 credits per turn).
        //     The mine allocation then keeps the refinery's gold share (fix 2 of cycle 5);
        //     without the tower the earned-gold upgrade branch has nothing to spend.
        Node::Sequence(vec![
            Node::Condition(Condition::Feature {
                enabled: profile.upgrades_enabled,
            }),
            Node::Condition(Condition::GoldOreKnown),
            Node::Condition(Condition::BuildingCountBelow {
                unit_type: UnitType::GoldRefinery,
                count: 1,
            }),
            Node::Action(Action::BuildBuilding {
                unit_type: UnitType::GoldRefinery,
            }),
        ]),
        // 7. Build order: the factory fills the army, then the economy. The type it
        //    queues is the strategy's preference among the factory's own menu.
        //    Cycle 5: a defensive profile first produces the Engineer that can raise its
        //    turrets — the starting Constructor builds the economy but not the
        //    `GunTurret`/`MissileLauncher`/`AntiAir` line (`production::BUILDABLE`), so
        //    without this the declared defence was never built. `Feature` keeps the
        //    branch inert for every other profile.
        Node::Sequence(vec![
            Node::Condition(Condition::Feature {
                enabled: profile.defense_builder,
            }),
            Node::Condition(Condition::BuildingCountBelow {
                unit_type: UnitType::Engineer,
                count: 1,
            }),
            Node::Condition(Condition::FactoryNeedsUnit),
            Node::Action(Action::ProduceUnit {
                role: UnitRole::Economy,
                profile,
            }),
        ]),
        Node::Sequence(vec![
            Node::Condition(Condition::FactoryNeedsUnit),
            Node::Condition(Condition::ArmedUnitsBelow {
                count: aggression.army_target,
            }),
            Node::Action(Action::ProduceUnit {
                role: UnitRole::Combat,
                profile,
            }),
        ]),
        // 7b. Defense reserve (B5 of `build-strategy-oracle.md` §1): once the army is
        //     formed, the factory of a strategy with a reserve composition queues its
        //     reserve type while the home defense is thinner than `GoalPercent` of the
        //     threat visible around the hub (`Condition::ReserveBelowQuota`, the
        //     driver's fair-play form of `TaskDefenseReserve::EndTurn`,
        //     `taskdefensereserve.cpp:350-415`). A quiet base has no visible threat, so
        //     the branch is inert until an enemy approaches.
        Node::Sequence(vec![
            Node::Condition(Condition::Feature {
                enabled: !profile.reserve().is_empty(),
            }),
            Node::Condition(Condition::FactoryNeedsUnit),
            Node::Invert(Box::new(Node::Condition(Condition::ArmedUnitsBelow {
                count: aggression.army_target,
            }))),
            Node::Condition(Condition::ReserveBelowQuota {
                radius: aggression.threat_radius + 2,
                goal_percent: profile.reserve_goal_percent(),
            }),
            Node::Action(Action::ProduceUnit {
                role: UnitRole::DefenseReserve,
                profile,
            }),
        ]),
        Node::Sequence(vec![
            Node::Condition(Condition::FactoryNeedsUnit),
            Node::Action(Action::ProduceUnit {
                role: UnitRole::Economy,
                profile,
            }),
        ]),
        // 8. Eco, the first factory of every base. The oracle raises `LIGHTPLT` first
        //    (`taskmanagebuildings.cpp:1015-1021`); the profile carries the factory the
        //    strategy actually fields — `AIRPLT` for Air, `SHIPYARD` for Sea,
        //    `LANDPLT` for Missiles/TankHorde, `TRAINHAL` for Espionage — and
        //    `CombinedArms` keeps the oracle's `LIGHTPLT` first (A1, the default
        //    profile the training gates pin; `docs/ai/build-strategy-oracle.md` §2 B3).
        //    The strategy's own expansion plants stay in the branch list below.
        Node::Sequence(vec![
            Node::Condition(Condition::FactoryMissing),
            Node::Action(Action::BuildBuilding {
                unit_type: profile.main_plant,
            }),
        ]),
    ]);

    // 9. Expansion, the strategy's own plant (§2.1: `AIRPLT` for Air, `SHIPYARD` for
    //    Sea, `LANDPLT` for the tank/combined-arms strategies, `TRAINHAL` for
    //    Espionage, `LIGHTPLT` for Defensive/ScoutHorde).
    for plant in profile.plants {
        branches.push(Node::Sequence(vec![
            Node::Condition(Condition::BuildingCountBelow {
                unit_type: *plant,
                count: 1,
            }),
            Node::Action(Action::BuildBuilding { unit_type: *plant }),
        ]));
    }

    // 10. Eco, power: the generators first (2 fuel → 1 power), a station when the
    //    builder cannot raise generators.
    branches.push(Node::Sequence(vec![
        Node::Condition(Condition::PowerShortage),
        Node::Action(Action::BuildBuilding {
            unit_type: UnitType::PowerGenerator,
        }),
    ]));
    branches.push(Node::Sequence(vec![
        Node::Condition(Condition::PowerShortage),
        Node::Action(Action::BuildBuilding {
            unit_type: UnitType::PowerStation,
        }),
    ]));

    // 11. Defence: the defensive strategy raises its turrets (§2.1 Defensive orders).
    for structure in profile.defense {
        branches.push(Node::Sequence(vec![
            Node::Condition(Condition::BuildingCountBelow {
                unit_type: *structure,
                count: 1,
            }),
            Node::Action(Action::BuildBuilding {
                unit_type: *structure,
            }),
        ]));
    }

    // 12. Reconnaissance: the surveyor marks the resources no mine covers yet.
    branches.push(Node::Sequence(vec![
        Node::Condition(Condition::SurveyorIdle {
            explore: aggression.fog_survey,
        }),
        Node::Action(Action::SurveyResource {
            explore: aggression.fog_survey,
        }),
    ]));

    // 13b. Reconnaissance of a scout strategy: the idle scouts walk out to the resources
    //      no mine covers yet (§1.3; cycle-2 fix 1 turned this on for the horde).
    if profile.scout_screen {
        branches.push(Node::Sequence(vec![
            Node::Condition(Condition::ScoutsIdle),
            Node::Action(Action::ScoutResources),
        ]));
    }

    // 13. Nothing left this turn.
    branches.push(Node::Action(Action::EndTurn));

    Node::Selector(branches)
}

/// The manifest of the training baseline: the same `plugin.bt-tree` script, configured
/// for the **dev** full-observation training run (`scripted-ai-training.md` §4.1).
///
/// The baseline itself reads only the `PlayerView`; the unfair manifest is the honest
/// declaration of the *training* harness that hands it `Visibility::Full`. A release
/// build refuses to install it (gate G5).
pub fn training_manifest() -> DriverManifest {
    let mut manifest = bt_manifest();
    manifest.name = "Behavior tree (training baseline)".to_string();
    manifest.fairness = Fairness::Unfair;
    manifest
}

/// The manifest of the training tree under the **honest** observation (cycle 4).
///
/// The same `plugin.bt-tree` training tree, declared [`Fairness::Fair`]: it reads only
/// the `FogOfWar` `PlayerView` and therefore installs in a release build (no
/// `dev-unfair-observer` feature, gate G5). This is the manifest the cycle-4 `FoW` grid
/// runs; the cycle-1/2/3 grids keep the unfair one because they hand the tree the dev
/// full projection on purpose.
pub fn fair_training_manifest() -> DriverManifest {
    let mut manifest = bt_manifest();
    manifest.name = "Behavior tree (training, fair observation)".to_string();
    manifest
}

/// The manifest of the reference driver.
pub fn bt_manifest() -> DriverManifest {
    DriverManifest {
        id: BT_DRIVER_ID.to_string(),
        name: "Behavior tree (reference)".to_string(),
        version: BT_DRIVER_VERSION.to_string(),
        api_min: crate::DRIVER_API_VERSION,
        api_max: crate::DRIVER_API_VERSION,
        kind: DriverKind::Script,
        fairness: Fairness::Fair,
        capabilities: DriverCaps {
            phases: vec![
                DriverPhase::MatchStart,
                DriverPhase::TurnStart,
                DriverPhase::TurnTick,
                DriverPhase::TurnEnd,
            ],
            commands: vec![
                max_core::input::PacketKind::OrderUnit,
                max_core::input::PacketKind::FinishedTurn,
            ],
            max_orders_per_turn: 256,
        },
    }
}

/// The reference engine: the demo tree over the blackboard (`W` → `C`).
#[derive(Debug, Clone)]
pub struct BtDriver {
    manifest: DriverManifest,
    tree: Node,
    max_operations: u32,
    /// The strategy profile of the training tree (`None` — the demo reference tree,
    /// which is not parameterised by a strategy and ignores the driver settings).
    profile: Option<StrategyProfile>,
    /// The strategic layer's settings (`strategic-layer-design.md` §7.1). Off unless the
    /// slot opts in, so the shipped fixed-profile behavior does not move (§2, §9).
    strategy: crate::strategy::StrategySettings,
    /// How many canonical strategy log lines the engine has already reported.
    strategy_log_seen: u64,
}

impl Default for BtDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl BtDriver {
    /// The reference driver with the demo strategy and the default budget.
    pub fn new() -> Self {
        Self::with_tree(reference_tree(), BT_MAX_OPERATIONS)
    }

    /// The **training baseline** strategy: the basic practices cut as subtrees in
    /// [`training_tree`], with the default profile (CombinedArms).
    ///
    /// The same engine, the same manifest id, the same determinism contract as
    /// [`Self::new`] — only the tree value differs ("strategies as data", §4.6.8).
    pub fn training() -> Self {
        Self::training_with(StrategyProfile::default())
    }

    /// The training tree of one strategy profile (cycle 2 of `scripted-ai-training.md`).
    ///
    /// The profile is the slot's initial strategy; [`DriverEngine::configure`] re-reads
    /// it from `DriverConfig::settings` and rebuilds the tree when the settings name a
    /// different one, so the match setup stays the only source of truth.
    pub fn training_with(profile: StrategyProfile) -> Self {
        let mut driver = Self::with_tree(training_tree_for(profile), BT_MAX_OPERATIONS);
        driver.profile = Some(profile);

        driver
    }

    /// A driver with an explicit tree and operation budget (strategies as data).
    pub fn with_tree(tree: Node, max_operations: u32) -> Self {
        Self {
            manifest: bt_manifest(),
            tree,
            max_operations: max_operations.max(1),
            profile: None,
            strategy: crate::strategy::StrategySettings::disabled(),
            strategy_log_seen: 0,
        }
    }

    /// The tree this driver ticks.
    pub const fn tree(&self) -> &Node {
        &self.tree
    }

    /// The per-tick operation budget.
    pub const fn max_operations(&self) -> u32 {
        self.max_operations
    }

    /// The strategy profile of a training driver (`None` for the demo reference tree).
    pub const fn profile(&self) -> Option<StrategyProfile> {
        self.profile
    }
}

impl DriverEngine for BtDriver {
    fn configure(&mut self, config: &DriverConfig) {
        // The strategic layer is opt-in (`strategic-layer-design.md` §7.1): the settings
        // text carries `"strategy":"auto"` and/or a `strategic` block; anything else keeps
        // today's fixed profile.
        self.strategy = crate::strategy::StrategySettings::from_settings(&config.settings);

        // Strategies as data: the settings of the slot select the profile, and the tree
        // is rebuilt from it. Settings without a `strategy` key keep the constructed
        // profile (the before/after cut of the harness); the demo reference tree has no
        // profile and is untouched.
        let Some(current) = self.profile else {
            return;
        };

        let Some(requested) = StrategyProfile::requested(&config.settings) else {
            return;
        };

        if requested != current {
            self.profile = Some(requested);
            self.tree = training_tree_for(requested);
        }
    }

    fn tick(&mut self, blackboard: &mut AiBlackboard) -> EngineOutput {
        blackboard.begin_tick();

        // The strategic layer runs before the tree tick, only for the strategy-parameterised
        // training tree (`strategic-layer-design.md` §4.1): the demo reference tree has no
        // profile to rebuild and ignores the layer.
        let mut strategy_log = Vec::new();

        if self.profile.is_some() {
            crate::strategy::tick(blackboard, &self.strategy);

            // A switch is a profile rebuild, not a new driver (`strategy-triggers.md` §2):
            // the trees read the directive through their own profile data.
            self.adopt_directive(blackboard);

            strategy_log = self.take_strategy_log(blackboard);
        }

        let mut budget = crate::bt::tree::OperationBudget::new(self.max_operations);
        self.tree.tick(blackboard, &mut budget);

        let orders = blackboard.outbox().to_vec();
        let signal = blackboard.signal();

        EngineOutput {
            orders,
            signal,
            operations: budget.spent(),
            strategy_log,
        }
    }
}

impl BtDriver {
    /// Rebuilds the tree when the layer wrote a different profile — the switch semantics
    /// of `strategy-triggers.md` §2: `StrategyProfile` → `training_tree_for`, the existing
    /// `configure` path, with the blackboard's owned memory preserved.
    fn adopt_directive(&mut self, blackboard: &AiBlackboard) {
        let Some(directive) = blackboard.current_strategy().copied() else {
            return;
        };

        if self.profile == Some(directive.profile) {
            return;
        }

        self.profile = Some(directive.profile);
        self.tree = training_tree_for(directive.profile);
    }

    /// The canonical strategy log lines written since the previous tick (the HUD/report
    /// drain of `docs/ai/strategic-layer-risks.md` §4).
    fn take_strategy_log(&mut self, blackboard: &AiBlackboard) -> Vec<String> {
        let total = blackboard.strategy_log_serial();
        let fresh = total.saturating_sub(self.strategy_log_seen);

        self.strategy_log_seen = total;

        let ring = blackboard.strategy_log();
        let count = usize::try_from(fresh).unwrap_or(usize::MAX).min(ring.len());

        ring.iter().skip(ring.len() - count).cloned().collect()
    }
}

impl BtDriver {
    /// The manifest this engine is installed with.
    pub const fn manifest(&self) -> &DriverManifest {
        &self.manifest
    }
}

/// The synchronous form of the reference driver: the same engine without a thread.
///
/// `ai-plugin-design.md` §4.6.4 item 5: the thread is an acceleration, never a
/// dependency — the WASM tier (F4) and a host without threads use this form, and the
/// engine behaves identically (the tests pin that).
#[derive(Debug, Clone)]
pub struct SyncBtDriver {
    inner: BtDriver,
    manifest: DriverManifest,
    slot: TeamId,
    blackboard: Option<AiBlackboard>,
    pending: Vec<max_core::input::Command>,
    signal: Option<crate::DriverSignal>,
    status: crate::DriverStatus,
    /// The canonical strategic-layer log lines of the last ticks (diagnostics/HUD).
    strategy_log: Vec<String>,
}

impl Default for SyncBtDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl SyncBtDriver {
    /// A fresh synchronous reference driver.
    pub fn new() -> Self {
        Self::with_inner(BtDriver::new())
    }

    /// A synchronous training driver of one strategy profile (cycle 2).
    pub fn training_with(profile: StrategyProfile) -> Self {
        Self::with_inner(BtDriver::training_with(profile))
    }

    /// The synchronous form of an explicit engine (strategies as data).
    fn with_inner(inner: BtDriver) -> Self {
        Self {
            manifest: inner.manifest().clone(),
            inner,
            slot: TeamId::RED,
            blackboard: None,
            pending: Vec::new(),
            signal: None,
            status: crate::DriverStatus::Ready,
            strategy_log: Vec::new(),
        }
    }

    /// The blackboard of the last observation (diagnostics/tests).
    pub const fn blackboard(&self) -> Option<&AiBlackboard> {
        self.blackboard.as_ref()
    }
}

impl PlayerDriver for SyncBtDriver {
    fn manifest(&self) -> &DriverManifest {
        &self.manifest
    }

    fn configure(&mut self, config: &DriverConfig) -> Result<(), DriverError> {
        self.slot = config.slot;
        self.inner.configure(config);
        let seed = crate::rng::driver_seed(
            config.match_seed,
            self.manifest.id.as_str(),
            config.slot,
            crate::DRIVER_API_VERSION,
        );

        self.blackboard = Some(AiBlackboard::new(
            config.slot,
            crate::rng::DriverRng::from_seed(seed),
            max_core::observer::events::DEFAULT_HISTORY_WINDOW_TICKS,
        ));
        self.pending.clear();
        self.signal = None;
        self.status = crate::DriverStatus::Ready;

        Ok(())
    }

    fn on_phase(&mut self, _phase: DriverPhase, view: &max_core::observer::PlayerView) {
        if let Some(blackboard) = self.blackboard.as_mut() {
            blackboard.observe(view.clone(), false, 0, blackboard.seq() + 1);
        }
    }

    fn poll(&mut self, view: &max_core::observer::PlayerView) -> Vec<max_core::input::Command> {
        let Some(blackboard) = self.blackboard.as_mut() else {
            return Vec::new();
        };

        blackboard.observe(view.clone(), false, 0, blackboard.seq() + 1);

        let output = self.inner.tick(blackboard);

        self.pending.extend(output.orders);
        self.strategy_log.extend(output.strategy_log);

        if self.strategy_log.len() > crate::bt::STRATEGY_LOG_CAPACITY {
            let excess = self.strategy_log.len() - crate::bt::STRATEGY_LOG_CAPACITY;

            self.strategy_log.drain(0..excess);
        }

        if output.signal.is_some() {
            self.signal = output.signal;
        }

        std::mem::take(&mut self.pending)
    }

    fn signal(&mut self) -> Option<crate::DriverSignal> {
        self.signal.take()
    }

    fn status(&self) -> crate::DriverStatus {
        self.status.clone()
    }

    fn take_strategy_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.strategy_log)
    }

    fn shutdown(&mut self) {
        self.blackboard = None;
        self.pending.clear();
        self.signal = None;
        self.strategy_log.clear();
        self.status = crate::DriverStatus::Ready;
    }
}

/// Event kinds the demo strategy reacts to (documentation of the reactive surface).
pub const REACTIVE_EVENTS: &[AiVisibleEventKind] = &[
    AiVisibleEventKind::EnemySpotted,
    AiVisibleEventKind::UnitAttacked,
    AiVisibleEventKind::Phase,
];

/// The `ORDER_*` of the demo (`ORDER_MOVE` by the scout, `ORDER_MOVE_TO_ATTACK` by the
/// engagement branch) — used by the tests to assert what the tree actually produced.
pub const DEMO_ORDERS: &[UnitOrder] = &[UnitOrder::Move, UnitOrder::MoveToAttack];
