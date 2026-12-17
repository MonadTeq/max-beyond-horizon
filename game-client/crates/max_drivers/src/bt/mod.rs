//! The reference **behavior tree** driver (`ai-plugin-design.md` §4.6.8).
//!
//! `playact` is the engine the design names, but the contract does not fix it (N3), and
//! the port takes no new runtime dependency for a reference driver: the small engine
//! here has the same playact shape (`W` = [`AiBlackboard`], `C` = `Command`, a tick per
//! event/phase, no hidden runtime) in ~200 lines that a reviewer can read in one sitting.
//! The parts of the design that are **architecture** — "tick driven by the events and the
//! phases", "no background executor", "a synchronous tick for the WASM tier" — are exactly
//! what this module implements and what `tests/bt_driver.rs` pins.
//!
//! * [`AiBlackboard`] — the world (`W`): the last `PlayerView`, the event journal, the
//!   aggregated history of the resync and the driver's own [`ThreatMap`];
//! * [`tree`] — the node engine ([`tree::Node`], conditions, actions, operation budget);
//! * [`heuristics`] — the Chebyshev metric of the training baseline
//!   (`scripted-ai-training.md` §3): rings, threat rings, site and target scores;
//! * [`profile`] — the ten strategies of the original as **data** (§2.1): clan, unit
//!   multipliers, strategic upgrade orders, plant, mine target, aggression and the
//!   scout screen (cycle 2);
//! * [`driver`] — [`driver::BtDriver`] (the reference engine) and
//!   [`driver::SyncBtDriver`] (the same engine without the adapter, for the WASM tier and
//!   for tests that need the engine alone).

pub mod blackboard;
pub mod driver;
pub mod heuristics;
pub mod profile;
pub mod tree;

pub use blackboard::{
    chebyshev, AiBlackboard, EnemyCensusEntry, SeenEnemy, ThreatEntry, ThreatMap,
    DEFAULT_THREAT_RADIUS, JOURNAL_CAPACITY, STRATEGY_LOG_CAPACITY,
};
pub use driver::{
    bt_manifest, fair_training_manifest, reference_tree, training_manifest, training_tree,
    training_tree_for, BtDriver, SyncBtDriver, BT_DRIVER_ID, BT_DRIVER_VERSION, BT_MAX_OPERATIONS,
    DEMO_ORDERS, REACTIVE_EVENTS,
};
pub use heuristics::{march_cost_half, ring, TargetScore, SITE_SEARCH_RADIUS};
pub use profile::{Aggression, StrategyProfile, UnitWeight, UpgradeOrder, UPGRADE_TARGET_BONUS};
pub use tree::{
    evaluate, execute, Action, BtStatus, Condition, MiningSplit, Node, OperationBudget, UnitRole,
    FACTORY_MATERIAL_FLOOR, MINE_CAPACITY,
};

/// The reference driver as the host sees it: the threaded adapter over [`BtDriver`].
pub type ReferenceDriver = crate::event::EventDriverHost<BtDriver>;

/// A fresh reference driver (the threaded form the application installs).
pub fn reference_driver() -> ReferenceDriver {
    crate::event::EventDriverHost::new(BtDriver::new(), bt_manifest())
}

/// A fresh **training baseline** driver (cycles 1–2 of `scripted-ai-training.md`).
///
/// The same engine and the same `plugin.bt-tree` id, with the baseline [`training_tree`]
/// and the unfair [`training_manifest`]: installable only in a build that carries the
/// dev `dev-unfair-observer` feature (gate G5). The application's production driver
/// factory keeps [`reference_driver`]; the training harness and QA pick this one.
pub fn training_driver() -> ReferenceDriver {
    crate::event::EventDriverHost::new(BtDriver::training(), training_manifest())
}

/// A fresh training driver of one **strategy profile** (cycle 2).
///
/// The tree is built from `profile`; the shipped host no longer re-resolves the profile
/// from `DriverConfig::settings` (the strategic layer selects the starting posture from
/// the match difficulty), so this constructor is the stable harness entry point.
pub fn training_driver_for(profile: StrategyProfile) -> ReferenceDriver {
    crate::event::EventDriverHost::new(BtDriver::training_with(profile), training_manifest())
}

/// A fresh **fair** training driver (cycle 6): the training tree under the honest
/// [`Fairness::Fair`] manifest, installable in a release build (gate G5).
///
/// This is the driver the `Players` screen's `bt-tree` slot installs: the tree reads
/// only the `FogOfWar` projection, so the match is the release-mode behavior
/// (`scripted-ai-training.md` §4.1). The dev [`training_driver`] keeps the unfair
/// manifest for the full-observation grids of cycles 1–3.
pub fn fair_training_driver() -> ReferenceDriver {
    fair_training_driver_with_mode(crate::event::ThreadMode::Threaded)
}

/// A fresh **fair** training driver in an explicit execution mode.
///
/// The engine and the manifest are the same as [`fair_training_driver`]; only the
/// adapter's thread mode differs. The headless QA/golden lane asks for
/// [`crate::event::ThreadMode::Inline`], so a frame is a pure function of the
/// scenario steps instead of the driver thread's scheduling.
pub fn fair_training_driver_with_mode(thread_mode: crate::event::ThreadMode) -> ReferenceDriver {
    let settings = match thread_mode {
        crate::event::ThreadMode::Inline => crate::event::EventDriverSettings::default().inline(),
        crate::event::ThreadMode::Threaded => crate::event::EventDriverSettings::default(),
    };

    crate::event::EventDriverHost::new(BtDriver::training(), fair_training_manifest())
        .with_settings(settings)
}

/// A fresh **fair** training driver of one strategy profile (cycle 6).
pub fn fair_training_driver_for(profile: StrategyProfile) -> ReferenceDriver {
    crate::event::EventDriverHost::new(BtDriver::training_with(profile), fair_training_manifest())
}
