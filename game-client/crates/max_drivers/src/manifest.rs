//! The driver manifest: identity, version, contract range, capabilities, fairness.
//!
//! `ai-plugin-design.md` §6.2. The host reads it **before** the first call: an
//! incompatible API range or an unfair driver in a release build is refused there,
//! with the reason, and the slot falls back to the port's own AI.

use max_core::input::PacketKind;
use max_core::observer::full_visibility_available;

use crate::driver::{DriverError, DriverPhase, DRIVER_API_VERSION};

/// What kind of adapter a driver is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DriverKind {
    /// The port's own AI (not installed as a driver in this crate).
    Builtin,
    /// A deterministic script / algorithmic plugin.
    Script,
    /// An LLM agent (adapter around an OpenAI-compatible API).
    Llm,
}

/// How honestly the driver observes the match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Fairness {
    /// Player-visible projection only (`Visibility::FogOfWar`) — the default and
    /// the only mode a release build allows.
    #[default]
    Fair,
    /// The driver needs the full state (`Visibility::Full`); installable only under
    /// the `dev-unfair-observer` build flag (owner decision 2026-12-01, N5).
    Unfair,
}

/// What a driver can handle — advertised, not enforced: the host uses it to pick a
/// driver for a slot and the UI to explain a refusal.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DriverCaps {
    /// Phases the driver reacts to.
    pub phases: Vec<DriverPhase>,
    /// Command packets the driver may emit (the ownership filter is the hard gate).
    pub commands: Vec<PacketKind>,
    /// Largest batch the driver intends to produce in one turn.
    pub max_orders_per_turn: usize,
}

/// The driver manifest (`DriverManifest` in the design).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverManifest {
    /// Stable id (`"plugin.scripted-demo"`).
    pub id: String,
    /// Human-readable name (may be the model name for an LLM driver, §6.3).
    pub name: String,
    /// Semver of the driver itself.
    pub version: String,
    /// Lowest contract version the driver supports.
    pub api_min: u16,
    /// Highest contract version the driver supports.
    pub api_max: u16,
    /// Adapter kind.
    pub kind: DriverKind,
    /// Observation fairness the driver needs.
    pub fairness: Fairness,
    /// Advertised capabilities.
    pub capabilities: DriverCaps,
}

impl DriverManifest {
    /// This build's contract version is inside `api_min..=api_max`.
    pub fn is_api_compatible(&self) -> bool {
        (self.api_min..=self.api_max).contains(&DRIVER_API_VERSION)
    }

    /// The manifest may be installed in this build.
    ///
    /// * the contract version must match ([`Self::is_api_compatible`]);
    /// * an [`Fairness::Unfair`] driver needs the `dev-unfair-observer` feature of
    ///   `max_core` — in a release build the mode does not exist, so an unfair driver
    ///   cannot be installed at all (N5, gate G5).
    pub fn check(&self) -> Result<(), DriverError> {
        if !self.is_api_compatible() {
            return Err(DriverError::ApiVersion {
                api_min: self.api_min,
                api_max: self.api_max,
            });
        }

        if self.fairness == Fairness::Unfair && !full_visibility_available() {
            return Err(DriverError::UnfairModeUnavailable);
        }

        Ok(())
    }
}
