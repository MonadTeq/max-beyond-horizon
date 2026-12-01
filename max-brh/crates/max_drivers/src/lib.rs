//! `max_drivers` — swappable order sources ("player drivers") for M.A.X. BRH.
//!
//! Design: `max-brh-docs/architecture/ai-plugin-design.md` §4 (contract) and §7
//! (phase Ф1). The crate is the **injection layer** between a match and an order
//! source: the port's own AI (`builtin`) stays inside `max_core`, while a script,
//! a WASM plugin or an LLM agent is a [`PlayerDriver`] here.
//!
//! # The contract in one paragraph
//!
//! A driver sees one thing — [`max_core::observer::PlayerView`], the player-visible
//! projection of the slot (fog of war by default). It produces one thing — the same
//! [`max_core::input::Command`] the human's menus produce, built with the same
//! constructors (`max_core::order_build`), so there is no second order semantics.
//! The **host** ([`DriverHost`]) applies the ownership filter
//! ([`ownership::filter_orders`], gate G4), counts the turn budget, enforces the
//! timeout and walks the fallback ladder. Nothing else in the engine knows a driver
//! exists: the engine only distinguishes "this slot is led from outside"
//! (`SlotDriver::External`) and reports `TurnEvent::Driver`.
//!
//! # Determinism (N2, gates G1/G2)
//!
//! Only the driver's commands are input; the driver's own memory is outside the
//! simulation and never enters the snapshot/CRC. A driver may not touch the game
//! RNG (it does not get it), and a deterministic driver (the [`ScriptedDriver`]) run
//! twice from one seed produces bit-identical `snapshot_bytes`, `state_checksum` and
//! `replay_digest_crc`.
//!
//! # Fairness (N5, gate G5)
//!
//! The default observation is [`max_core::observer::Visibility::FogOfWar`]. A driver
//! that declares [`manifest::Fairness::Unfair`] is refused by [`DriverHost::install`]
//! unless the build carries `max_core`'s `dev-unfair-observer` feature — an unfair
//! driver cannot be installed into a release build at all.
//!
//! # Example
//!
//! ```
//! use max_drivers::{DriverConfig, DriverHost, ScriptedDriver};
//! use max_core::observer::Visibility;
//! use max_core::team::TeamId;
//!
//! let mut host = DriverHost::new();
//! host.install(TeamId::GREEN, Box::new(ScriptedDriver::new()), DriverConfig::for_slot(TeamId::GREEN))
//!     .expect("the scripted demo driver is compatible");
//!
//! assert!(host.has_driver(TeamId::GREEN));
//! assert_eq!(Visibility::FogOfWar, max_core::observer::Visibility::default());
//! ```

#![forbid(unsafe_code)]

pub mod driver;
pub mod host;
pub mod manifest;
pub mod ownership;
pub mod scripted;

pub use driver::{
    DriverConfig, DriverError, DriverId, DriverPhase, DriverSignal, DriverStatus, PlayerDriver,
    BUILTIN_DRIVER_ID, DRIVER_API_VERSION,
};
pub use host::{DriverHost, DriverPoll, DriverSlotState, DriverStats, DriverTurnOutcome};
pub use manifest::{DriverCaps, DriverKind, DriverManifest, Fairness};
pub use ownership::{
    filter_orders, sanitize_chat, DriverFilterReport, OrderLimits, RejectReason, RejectedCommand,
    MAX_CHAT_CHARS,
};
pub use scripted::{ScriptedDriver, SCRIPTED_DRIVER_ID};
