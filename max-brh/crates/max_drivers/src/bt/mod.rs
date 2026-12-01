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
//! * [`driver`] — [`driver::BtDriver`] (the reference engine) and
//!   [`driver::SyncBtDriver`] (the same engine without the adapter, for the WASM tier and
//!   for tests that need the engine alone).

pub mod blackboard;
pub mod driver;
pub mod tree;

pub use blackboard::{chebyshev, AiBlackboard, ThreatMap, DEFAULT_THREAT_RADIUS, JOURNAL_CAPACITY};
pub use driver::{
    bt_manifest, reference_tree, BtDriver, SyncBtDriver, BT_DRIVER_ID, BT_DRIVER_VERSION,
    BT_MAX_OPERATIONS, DEMO_ORDERS, REACTIVE_EVENTS,
};
pub use tree::{evaluate, execute, Action, BtStatus, Condition, Node, OperationBudget};

/// The reference driver as the host sees it: the threaded adapter over [`BtDriver`].
pub type ReferenceDriver = crate::event::EventDriverHost<BtDriver>;

/// A fresh reference driver (the threaded form the application installs).
pub fn reference_driver() -> ReferenceDriver {
    crate::event::EventDriverHost::new(BtDriver::new(), bt_manifest())
}
