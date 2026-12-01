//! The scripted demo driver — a deterministic, dependency-free [`PlayerDriver`].
//!
//! Phase Ф1 of `ai-plugin-design.md` §7: a demonstration order source that proves the
//! contract end to end without an LLM, a network or a plugin runtime. It is the
//! reference implementation of "orders are built with the **same** `Command`
//! constructors as the menus" (`max_core::order_build`) and of the determinism gate
//! **G2**: two runs from one seed produce bit-identical snapshots.
//!
//! # Behaviour
//!
//! On `TurnStart` the driver plans one batch, deterministically:
//!
//! * every **own mobile unit** (not `STATIONARY`, `hits > 0`) that is not already
//!   walking gets `ORDER_MOVE`/`INIT` to the next cell towards the map centre
//!   (`max_core::order_build::move_order_from_source`) — the simulation builds the
//!   route, so the driver never runs pathfinding and never sees the whole map;
//! * then it signals `EndTurn`.
//!
//! There is **no randomness**: the plan is a pure function of the observation, so a
//! replay of the same seed and the same driver repeats the same orders.
//!
//! # Fairness
//!
//! The manifest declares [`Fairness::Fair`]: the driver works from
//! `PlayerView` in fog-of-war mode and would not use more if it had it.

use max_core::enums::{unit_flags, UnitOrder};
use max_core::input::PacketKind;
use max_core::observer::PlayerView;
use max_core::order_build::{move_order_from_source, OrderSource};
use max_core::team::TeamId;
use max_core::{UnitId, MAP_HEIGHT, MAP_WIDTH};

use crate::driver::{
    DriverConfig, DriverError, DriverPhase, DriverSignal, DriverStatus, PlayerDriver,
    DRIVER_API_VERSION,
};
use crate::manifest::{DriverCaps, DriverKind, DriverManifest, Fairness};

/// Id of the scripted demo driver (`LocalSetup::team_drivers` selector).
pub const SCRIPTED_DRIVER_ID: &str = "plugin.scripted-demo";

/// Version of the scripted driver (the demo does not change often).
pub const SCRIPTED_DRIVER_VERSION: &str = "0.1.0";

/// The deterministic demo driver.
#[derive(Debug)]
pub struct ScriptedDriver {
    manifest: DriverManifest,
    slot: TeamId,
    status: DriverStatus,
    /// The batch of this turn was already produced.
    planned: bool,
    /// The end-of-turn signal of this turn was already given.
    signalled: bool,
    /// Phases the driver has seen (diagnostics).
    phases: Vec<DriverPhase>,
}

impl Default for ScriptedDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl ScriptedDriver {
    /// A fresh driver for `slot` (`TeamId::RED` until [`PlayerDriver::configure`]).
    pub fn new() -> Self {
        Self {
            manifest: DriverManifest {
                id: SCRIPTED_DRIVER_ID.to_string(),
                name: "Scripted demo".to_string(),
                version: SCRIPTED_DRIVER_VERSION.to_string(),
                api_min: DRIVER_API_VERSION,
                api_max: DRIVER_API_VERSION,
                kind: DriverKind::Script,
                fairness: Fairness::Fair,
                capabilities: DriverCaps {
                    phases: vec![
                        DriverPhase::TurnStart,
                        DriverPhase::TurnTick,
                        DriverPhase::TurnEnd,
                    ],
                    commands: vec![PacketKind::OrderUnit, PacketKind::FinishedTurn],
                    max_orders_per_turn: 256,
                },
            },
            slot: TeamId::RED,
            status: DriverStatus::Ready,
            planned: false,
            signalled: false,
            phases: Vec::new(),
        }
    }

    /// The slot the driver was configured for.
    pub fn slot(&self) -> TeamId {
        self.slot
    }

    /// The phases the driver has been told about (diagnostics/tests).
    pub fn phases(&self) -> &[DriverPhase] {
        &self.phases
    }

    /// The destination of one own unit — the next cell towards the map centre.
    ///
    /// Pure and integer-only: the same observation always produces the same target,
    /// which is what makes the driver's match reproducible (gate G2).
    fn destination(unit: &max_core::observer::ViewUnit) -> Option<max_core::geo::Point> {
        if unit.hits == 0 || unit.flags & unit_flags::STATIONARY != 0 {
            return None;
        }

        if matches!(
            unit.orders,
            UnitOrder::Move | UnitOrder::MoveToUnit | UnitOrder::MoveToAttack
        ) {
            return None;
        }

        let centre_x = MAP_WIDTH / 2;
        let centre_y = MAP_HEIGHT / 2;

        let x = unit.grid.x + (centre_x - unit.grid.x).signum();
        let y = unit.grid.y + (centre_y - unit.grid.y).signum();

        if (x, y) == (unit.grid.x, unit.grid.y) {
            return None;
        }

        Some(max_core::geo::Point::new(x, y))
    }

    /// Builds the whole batch of this turn from one observation.
    fn plan(&self, view: &PlayerView) -> Vec<max_core::input::Command> {
        let mut orders = Vec::new();

        for unit in &view.own_units {
            let Some(destination) = Self::destination(unit) else {
                continue;
            };

            let source = OrderSource::from_view(unit);

            if let Some(command) = move_order_from_source(&source, UnitId(unit.id), destination) {
                orders.push(command);
            }
        }

        orders
    }
}

impl PlayerDriver for ScriptedDriver {
    fn manifest(&self) -> &DriverManifest {
        &self.manifest
    }

    fn configure(&mut self, config: &DriverConfig) -> Result<(), DriverError> {
        self.slot = config.slot;
        self.status = DriverStatus::Ready;
        self.planned = false;
        self.signalled = false;
        self.phases.clear();

        Ok(())
    }

    fn on_phase(&mut self, phase: DriverPhase, _view: &PlayerView) {
        self.phases.push(phase);

        if phase == DriverPhase::TurnStart {
            self.planned = false;
            self.signalled = false;
        }
    }

    fn poll(&mut self, view: &PlayerView) -> Vec<max_core::input::Command> {
        if self.planned {
            return Vec::new();
        }

        self.planned = true;

        self.plan(view)
    }

    fn signal(&mut self) -> Option<DriverSignal> {
        if !self.planned || self.signalled {
            return None;
        }

        self.signalled = true;

        Some(DriverSignal::EndTurn)
    }

    fn status(&self) -> DriverStatus {
        self.status.clone()
    }

    fn shutdown(&mut self) {
        self.status = DriverStatus::Ready;
        self.planned = false;
        self.signalled = false;
    }
}

#[cfg(test)]
#[path = "scripted_tests.rs"]
mod tests;
