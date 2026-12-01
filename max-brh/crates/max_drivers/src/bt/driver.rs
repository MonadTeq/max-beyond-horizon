//! The reference behavior-tree driver (`ai-plugin-design.md` §4.6.8).
//!
//! `BtDriver` is the **default strategy** the design recommends as the reference
//! algorithmic driver: `W` = [`AiBlackboard`] (the last `PlayerView` + the event journal
//! + the aggregated history + the driver's own threat map), `C` = `Command`, one tick
//! per host poll, no hidden runtime.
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
//! produce the same commands (the Ф2 determinism gate).
//!
//! # Strategies as data
//!
//! `AiStrategy` of the original (Random/Defensive/Missiles/…) is **configuration** of
//! the selector and its subtrees (§4.6.8), not code: [`reference_tree`] is one such
//! configuration, and a different strategy is another value of [`Node`] with the same
//! mechanism. The numbers of a real port (weight tables, horde sizes) come from the
//! oracle and are not invented here — the demo is a contract reference, not a claim of
//! playing strength.

use max_core::enums::UnitOrder;
use max_core::observer::{AiVisibleEventKind, ViewPhaseKind};
use max_core::team::TeamId;

use crate::driver::{DriverConfig, DriverError, DriverPhase, PlayerDriver};
use crate::event::{AiBlackboard, DriverEngine, EngineOutput};
use crate::manifest::DriverManifest;
use crate::manifest::{DriverCaps, DriverKind, Fairness};

use super::tree::{Action, Condition, Node};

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

    /// A driver with an explicit tree and operation budget (strategies as data).
    pub fn with_tree(tree: Node, max_operations: u32) -> Self {
        Self {
            manifest: bt_manifest(),
            tree,
            max_operations: max_operations.max(1),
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
}

impl DriverEngine for BtDriver {
    fn tick(&mut self, blackboard: &mut AiBlackboard) -> EngineOutput {
        blackboard.begin_tick();

        let mut budget = crate::bt::tree::OperationBudget::new(self.max_operations);
        self.tree.tick(blackboard, &mut budget);

        let orders = blackboard.outbox().to_vec();
        let signal = blackboard.signal();

        EngineOutput {
            orders,
            signal,
            operations: budget.spent(),
        }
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
/// dependency — the WASM tier (Ф4) and a host without threads use this form, and the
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
}

impl Default for SyncBtDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl SyncBtDriver {
    /// A fresh synchronous reference driver.
    pub fn new() -> Self {
        let inner = BtDriver::new();

        Self {
            manifest: inner.manifest().clone(),
            inner,
            slot: TeamId::RED,
            blackboard: None,
            pending: Vec::new(),
            signal: None,
            status: crate::DriverStatus::Ready,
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

    fn shutdown(&mut self) {
        self.blackboard = None;
        self.pending.clear();
        self.signal = None;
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
