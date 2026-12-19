//! The reference behavior-tree driver (`ai-plugin-design.md` §4.6.8).
//!
//! `BtDriver` is the **default strategy** the design recommends as the reference
//! algorithmic driver: `W` = [`AiBlackboard`] (the last `PlayerView` + the
//! event journal + the aggregated history + the driver's own threat map),
//! `C` = `Command`, one tick per host poll, no hidden runtime. The tree engine is
//! **playact 0.5** (`playact-adoption.md`): the tree is a [`BehaviorTree`] value
//! built by [`crate::bt::reference_tree`] / [`crate::bt::training_tree_for`], the
//! commands land in the typed `Key<CommandBuffer<Command>>` outbox and are drained
//! after the tick.
//!
//! # What the demo strategy does
//!
//! The tree ([`reference_tree`]) is a reactive selector, highest priority first:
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
//! configuration, and a different strategy is another [`BehaviorTree`] built from the
//! same leaves. The numbers of a real port (weight tables, horde sizes) come from the
//! oracle and are not invented here — the demo is a contract reference, not a claim of
//! playing strength.

use max_core::enums::UnitOrder;
use max_core::observer::{AiVisibleEventKind, ViewPhaseKind};
use max_core::team::TeamId;
use playact::{BehaviorTree, Time};

use crate::driver::{DriverConfig, DriverError, DriverPhase, PlayerDriver};
use crate::event::{AiBlackboard, DriverEngine, EngineOutput};
use crate::goal::{decide_task, AuditPhase, Goal, GoalProfile};
use crate::manifest::DriverManifest;
use crate::manifest::{DriverCaps, DriverKind, Fairness};

use super::blackboard::{COMMAND_OUTBOX, JOURNAL_CAPACITY};
use super::builder::training_tree_for;
use super::events::{clear_event_queues, initialize_event_queues, publish_visible_event};
use super::profile::StrategyProfile;

/// Id of the reference behavior-tree driver (`LocalSetup::team_drivers` selector).
pub const BT_DRIVER_ID: &str = "plugin.bt-tree";

/// Version of the reference driver.
pub const BT_DRIVER_VERSION: &str = "0.2.0";

/// Default operation budget of one tree tick (§4.6.7).
pub const BT_MAX_OPERATIONS: u32 = 512;

/// Chebyshev radius of the retreat branch (`ai-plugin-design.md` §4.6.8 demo).
pub const DEFAULT_THREAT_RADIUS: i16 = 3;
/// Cells a threatened unit steps away.
pub const DEFAULT_RETREAT_STEPS: i16 = 3;
/// Chebyshev range of the engagement branch.
pub const DEFAULT_ENGAGEMENT_RANGE: i16 = 8;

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
pub struct BtDriver {
    manifest: DriverManifest,
    tree: BehaviorTree<AiBlackboard>,
    max_operations: u32,
    /// The strategy profile of the training tree (`None` — the demo reference tree,
    /// which is not parameterised by a strategy and ignores the driver settings).
    profile: Option<StrategyProfile>,
    /// The strategic layer's settings (`strategic-layer-design.md` §7.1). Off unless the
    /// slot opts in, so the shipped fixed-profile behavior does not move (§2, §9).
    strategy: crate::strategy::StrategySettings,
    /// The playact `Cooldown` gate of the strategy switch (`min_stable_turns`).
    strategy_cooldown: crate::strategy::SwitchCooldown,
    /// How many canonical strategy log lines the engine has already reported.
    strategy_log_seen: u64,
    /// The journal serial of the first event not yet published to the playact event
    /// queues (`playact-adoption.md` §1.4). The journal keeps the history; this cursor
    /// makes the typed `EventKey<AiVisibleEvent>` queues the tree's event feed.
    event_cursor: u64,
    /// The resync generation whose unread event tail is already cleared.
    event_resync_generation: u64,
}

impl Default for BtDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl BtDriver {
    /// The reference driver with the demo strategy and the default budget.
    pub fn new() -> Self {
        Self::with_tree(super::builder::reference_tree(), BT_MAX_OPERATIONS)
    }

    /// The **training baseline** strategy: the basic practices cut as subtrees in
    /// [`crate::bt::training_tree`], with the default profile (CombinedArms).
    ///
    /// The same engine, the same manifest id, the same determinism contract as
    /// [`Self::new`] — only the tree value differs ("strategies as data", §4.6.8).
    pub fn training() -> Self {
        Self::training_with(StrategyProfile::default())
    }

    /// The training tree of one strategy profile (cycle 2 of `scripted-ai-training.md`).
    ///
    /// The profile is the slot's initial strategy; the strategic layer may replace it at
    /// its first tick from the match difficulty (the difficulty-gated analysis), and a
    /// switch rebuilds the tree through `training_tree_for`.
    pub fn training_with(profile: StrategyProfile) -> Self {
        let mut driver = Self::with_tree(training_tree_for(profile), BT_MAX_OPERATIONS);
        driver.profile = Some(profile);

        driver
    }

    /// A driver with an explicit playact tree and operation budget (strategies as data).
    pub fn with_tree(mut tree: BehaviorTree<AiBlackboard>, max_operations: u32) -> Self {
        let max_operations = max_operations.max(1);
        tree.set_step_budget(usize::try_from(max_operations).unwrap_or(usize::MAX));
        initialize_tree_events(&mut tree);

        Self {
            manifest: bt_manifest(),
            tree,
            max_operations,
            profile: None,
            strategy: crate::strategy::StrategySettings::disabled(),
            strategy_cooldown: crate::strategy::SwitchCooldown::new(
                crate::strategy::DEFAULT_MIN_STABLE_TURNS,
            ),
            strategy_log_seen: 0,
            event_cursor: 0,
            event_resync_generation: 0,
        }
    }

    /// The playact tree this driver ticks.
    pub const fn tree(&self) -> &BehaviorTree<AiBlackboard> {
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
        // The strategic layer is always on for a `bt-tree` slot: the host passes
        // `"strategy":"auto"` together with the match difficulty, and the layer picks
        // the starting posture from that difficulty (`strategy/types.rs`, CG-4 closed).
        self.strategy = crate::strategy::StrategySettings::from_settings(&config.settings);
        self.strategy_cooldown =
            crate::strategy::SwitchCooldown::new(self.strategy.min_stable_turns);

        // `playact-adoption.md` §5: a slot override of the value weights reaches the
        // standing profile even before/without a strategic evaluation; the weights are
        // baked into the profile tree's root node, so a change rebuilds that tree. The
        // strategy layer applies the same override to every directive it commits.
        if let Some(value) = self.strategy.value_override() {
            if let Some(profile) = self.profile {
                if profile.value != value {
                    let mut tuned = profile;

                    tuned.value = value;
                    self.profile = Some(tuned);
                    self.tree = training_tree_for(tuned);
                    self.tree.set_step_budget(
                        usize::try_from(self.max_operations).unwrap_or(usize::MAX),
                    );
                    initialize_tree_events(&mut self.tree);
                    self.event_cursor = 0;
                }
            }
        }

        // Strategies as data: the profile is the layer's directive. The constructed
        // profile is the placeholder for the first tick (the Start baseline), and
        // `configure` no longer accepts a strategy name from the settings: the
        // difficulty, not `settings.jsonc` or the clan, selects the starting strategy.
        // The demo reference tree has no profile and is untouched.
    }

    fn tick(&mut self, blackboard: &mut AiBlackboard) -> EngineOutput {
        blackboard.begin_tick();
        // The match difficulty class gates construction acceleration, as in the
        // built-in AI (`opponent >= Average`, `docs/analysis/construction-acceleration.md`
        // §3.2).
        blackboard.set_opponent(u8::from(self.strategy.opponent));

        // Phase 6: the conjuncture fold accumulates the per-type threat from the journal
        // before the strategic layer reads the alarm (`defense-conjuncture-strategy.md`
        // §7, §10); the goal fold below follows the same writer pattern.
        blackboard.fold_conjuncture_events();

        // The strategic layer runs before the tree tick, only for the strategy-parameterised
        // training tree (`strategic-layer-design.md` §4.1): the demo reference tree has no
        // profile to rebuild and ignores the layer.
        let mut strategy_log = Vec::new();

        if self.profile.is_some() {
            crate::strategy::tick_with_gate(
                blackboard,
                &self.strategy,
                &mut self.strategy_cooldown,
            );

            // A switch is a profile rebuild, not a new driver (`strategy-triggers.md` §2):
            // the trees read the directive through their own profile data.
            self.adopt_directive(blackboard);

            strategy_log = self.take_strategy_log(blackboard);
        }

        // Phase 5: the goal layer folds its journal events and selects `current_task`
        // before the tree tick (`ai-goal-weight-architecture.md` §7.2). The tree reads
        // the decision as a read-only indicator; it issues no command of its own, so the
        // command stream, the CRC and the golden stay unchanged.
        self.tick_goal(blackboard);

        // The outbox lives in the tree's typed playact blackboard and holds exactly one
        // tick of commands (`playact-adoption.md` §1.1). The virtual time comes from the
        // host's state sequence, never from a wall clock (HR-3.4).
        self.tree.blackboard_mut().clear_key(&COMMAND_OUTBOX);

        let time = Time::from_millis(blackboard.seq(), 1);

        // Phase 4: the events observed since the previous tick enter the typed playact
        // queues in journal order before the tree runs. A resync clears the unread tail
        // with the journal (the aggregates in the view history are the repair).
        self.publish_pending_events(blackboard, time);
        self.tree.tick(blackboard, time);

        let orders = self
            .tree
            .blackboard()
            .get(&COMMAND_OUTBOX)
            .map(|outbox| outbox.as_slice().to_vec())
            .unwrap_or_default();
        let signal = blackboard.signal();

        EngineOutput {
            orders,
            signal,
            operations: blackboard.operations(),
            strategy_log,
        }
    }
}

impl BtDriver {
    /// Rebuilds the tree when the layer wrote a different profile — the switch semantics
    /// of `strategy-triggers.md` §2: `StrategyProfile` → `training_tree_for`, with the
    /// blackboard's owned memory preserved.
    fn adopt_directive(&mut self, blackboard: &AiBlackboard) {
        let Some(directive) = blackboard.current_strategy().copied() else {
            return;
        };

        if self.profile == Some(directive.profile) {
            return;
        }

        self.profile = Some(directive.profile);
        self.tree = training_tree_for(directive.profile);
        self.tree
            .set_step_budget(usize::try_from(self.max_operations).unwrap_or(usize::MAX));
        initialize_tree_events(&mut self.tree);

        // The rebuilt tree has a fresh blackboard; re-seed its event queues from the
        // retained journal window so a switch does not lose the events of the turn.
        self.event_cursor = blackboard.journal_window_start();
    }

    /// Phase 5: folds the goal layer's journal events and selects `current_task`.
    ///
    /// The goal comes from the observation's victory type and selects the base weight
    /// profile (`GoalProfile::for_goal`), which is written only when it changes so a
    /// tick never resets the fold. The arbiter runs at the audit phase of the turn
    /// boundary the observation carries (Begin at the turn start, End at the turn end)
    /// and writes `last_task`/`current_task`. The layer consumes no RNG.
    fn tick_goal(&mut self, blackboard: &mut AiBlackboard) {
        let Some(goal) = blackboard.view().map(Goal::of_view) else {
            return;
        };

        // The training tree installs the profile's value block at its root; install it
        // here too so the arbiter's value-function urgency reads the active block even
        // on the tick before the tree has run its first leaf.
        if let Some(profile) = self.profile {
            if blackboard.value_weights() != profile.value {
                blackboard.set_value_weights(profile.value);
            }
        }

        let base = GoalProfile::for_goal(goal, self.strategy.opponent).base;

        if blackboard.weight_state().base != base {
            blackboard.set_goal_base(base);
        }

        blackboard.fold_goal_events();

        let phase = match blackboard.phase() {
            ViewPhaseKind::TurnEnd => AuditPhase::End,
            _ => AuditPhase::Begin,
        };
        let decision = decide_task(blackboard, phase);

        blackboard.apply_task(decision);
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

    /// Publishes the journal events observed since the previous tick into the tree's
    /// typed playact queues, in journal order (`playact-adoption.md` §1.4).
    fn publish_pending_events(&mut self, blackboard: &AiBlackboard, time: Time) {
        if blackboard.resynced() {
            let generation = blackboard.resync_generation();

            if self.event_resync_generation != generation {
                let mut scratch = ();
                let mut context =
                    playact::Context::new(&mut scratch, self.tree.blackboard_mut(), time);

                clear_event_queues(&mut context);
                self.event_resync_generation = generation;
            }
        }

        let events = blackboard.events_since(self.event_cursor);
        self.event_cursor = blackboard.journal_serial();

        if events.is_empty() {
            return;
        }

        let mut scratch = ();
        let mut context = playact::Context::new(&mut scratch, self.tree.blackboard_mut(), time);

        for event in events {
            publish_visible_event(&mut context, event);
        }
    }
}

/// Creates the bounded playact event queues on a fresh tree blackboard.
fn initialize_tree_events(tree: &mut BehaviorTree<AiBlackboard>) {
    let mut scratch = ();
    let mut context = playact::Context::new(&mut scratch, tree.blackboard_mut(), Time::ZERO);

    initialize_event_queues(&mut context, JOURNAL_CAPACITY);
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

/// Event kinds the trees react to (documentation of the reactive surface).
pub const REACTIVE_EVENTS: &[AiVisibleEventKind] = &[
    AiVisibleEventKind::EnemySpotted,
    AiVisibleEventKind::UnitAttacked,
    AiVisibleEventKind::UnitDestroyed,
    AiVisibleEventKind::Production,
    AiVisibleEventKind::Phase,
];

/// The `ORDER_*` of the demo (`ORDER_MOVE` by the scout, `ORDER_MOVE_TO_ATTACK` by the
/// engagement branch) — used by the tests to assert what the tree actually produced.
pub const DEMO_ORDERS: &[UnitOrder] = &[UnitOrder::Move, UnitOrder::MoveToAttack];
