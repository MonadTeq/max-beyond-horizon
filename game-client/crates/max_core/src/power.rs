//! Complex power system — a port of the power part of `production_manager.cpp`.
//!
//! # Oracle
//!
//! * `production_manager.cpp:84-160` — `ProductionManager` collects over complex
//!   members `inventory`/`net_production`/`total` and computes active
//!   `POWERSTN`/`POWGEN` (`power_station_active`/`power_generator_active`);
//! * `production_manager.cpp:164-197` — `UpdateUnitPowerConsumption`:
//!   surplus running generators are turned off, missing ones are turned on
//!   (`UnitsManager_SetNewOrder(ORDER_POWER_ON/OFF, ORDER_STATE_INIT)`);
//! * `production_manager.cpp:481-549` — `OptimizePowerProduction`: how many
//!   stations/generators should run at the current power deficit and
//!   fuel reserve;
//! * `production_manager.cpp:551-562` — `OptimizePowerConsumption`: applies
//!   the plan to producer orders;
//! * `production_manager.cpp:642-664` — `CheckPowerNeed`: whether power and
//!   fuel suffice for additional consumption;
//! * `production_manager.cpp:677-727` — `ValidateIndustry`/`OptimizeIndustry`:
//!   when resources are short, factory construction stops
//!   (`ORDER_STATE_BUILD_ABORT`, in the port — a pause without losing the queue);
//! * `production_manager.cpp:729-790` — `OptimizeMiningIndustry`,
//!   `OptimizeAuxilaryIndustry`: the consumer shutdown order
//!   (`RESEARCH` → `GREENHSE` → `COMMTWR`, then constructions, then `MININGST`);
//! * `production_manager.cpp:366-380` — `UpdateUnitLifeConsumption`: when
//!   workers are short, `HABITAT` is turned on (`life = -3`, i.e. +3 workers);
//! * `game_manager.cpp:2058-2076` — `GameManager_ManageEconomy` →
//!   `TeamUnits::OptimizeComplexes` (`teamunits.cpp:170-175`) invokes
//!   optimization of every complex every turn;
//! * `game_manager.cpp:8183-8204` — `GameManager_ProgressBuildState`: after
//!   spawning units, it recomputes the complexes once more and optimizes them;
//! * `game_manager.cpp:2555-2584` — `GameManager_OptimizeProduction`: with a
//!   negative `material/fuel/gold/power/workers` it starts
//!   `ProductionManager_OptimizeProduction`;
//! * `cargo.cpp:70-138` — `Cargo_GetNetProduction` (factory consumption:
//!   raw+power+life) and `Cargo_ApplyUnitConsumption`;
//! * `cargo.cpp:183-271` — fuel/power/workers/gold rates.
//!
//! # Model
//!
//! Power is not a stock but a **balance** of the complex: `POWERSTN` gives +6, `POWGEN`
//! +1, while enabled `RESEARCH`/`GREENHSE`/`COMMTWR`/`MININGST` and a factory
//! under construction consume 1 each (`cargo_power_consumption_rate`). Workers are also
//! a balance: `HABITAT` gives +3, `TRAINHAL`/`GREENHSE`/`RESEARCH` consume 1 each.
//!
//! The port follows the contract of `docs/architecture/client/game-mechanics.md` §3/§5:
//! * a factory order **does not start** if the complex cannot pay for the first turn
//!   (raw, power, life) — [`crate::production::BuildError`];
//! * an already running construction **pauses** on shortage (`build_paused`, the queue
//!   is preserved), rather than cancelled as in C++ (`ValidateIndustry` →
//!   `BUILD_ABORT`); this is an intentional QA requirement (a resource never goes negative);
//! * on a power deficit, buildings are turned off in C++ order:
//!   `RESEARCH` → `GREENHSE` → `COMMTWR` → constructions → `MININGST`;
//! * power producers are turned on/off automatically by balance and
//!   fuel reserve (C++ `OptimizePowerProduction`/`OptimizePowerConsumption`);
//! * before a switched-off power source is given up, the complex tries to
//!   allocate the missing fuel by converting raw/gold mining into fuel mining
//!   (`OptimizeCargoProduction(CARGO_FUEL, …)`, `production_manager.cpp:642-664`,
//!   `:849-861`) — see [`settle_producers`]; every other negative balance is
//!   re-balanced the same way (`OptimizeCargoProduction(CARGO_MATERIALS/-GOLD, …)`,
//!   `production_manager.cpp:851-861`) before a factory is paused or the comm
//!   tower is switched off;
//! * C++ does not turn **consumers** disabled due to a deficit back on itself —
//!   the player (`UnitsManager_Popup_OnClick_PowerOn`) or the AI does that; the port
//!   repeats this rule, while generators recover automatically;
//! * the shortage message — `ComposeIndustryMessage`/`DrawResourceMessage`
//!   (`production_manager.cpp:308-330/465-479/792-804`): «Adjustments made:»,
//!   «More power needed, X turned off.», «Cannot turn X on, power needed.».
//!
//! The plan arithmetic of `OptimizePowerProduction` (the formulas with `count`,
//! including the residual-deficit stage) is ported by
//! [`plan_power_production`]; the only divergence is the `uint16_t` overflow
//! quirk of C++ on a large power surplus (see that function). The fuel
//! redistribution of `OptimizeCargoProduction` is performed by
//! [`crate::alloc::optimize_cargo_production`]; the port keeps its "a resource
//! never goes negative" rule, so a producer whose fuel cannot be covered by
//! reallocation is still not turned on.

use crate::alloc::{cargo_get_inventory, update_resources_total, MiningKind};
use crate::enums::{UnitOrder, UnitOrderState, UnitType};
use crate::game::GameState;
use crate::production::is_factory;
use crate::team::{ComplexId, TeamId};
use crate::unit::{UnitId, UnitInfo, UnitListKind};
use crate::victory::{
    cargo_fuel_consumption_rate, cargo_get_net_production, cargo_power_consumption_rate,
};
mod industry;
mod producers;
mod totals;

pub(crate) use self::industry::optimize_complex;
pub(crate) use self::industry::plan_power_production;
pub(crate) use self::producers::settle_producers;
pub(crate) use self::producers::settle_workers;
pub(crate) use self::totals::complex_has_deficit;
pub(crate) use self::totals::complex_totals;
pub(crate) use self::totals::complex_units;
pub use self::totals::industry_unit_name;
pub(crate) use self::totals::is_active_switchable_consumer;
pub(crate) use self::totals::is_building_factory;
pub use self::totals::is_power_producer;
pub use self::totals::is_switchable_consumer;
pub(crate) use self::totals::producer_fuel;
pub(crate) use self::totals::producer_power;
pub(crate) use self::totals::reset_pauses;
pub use self::totals::shortage_build_error;
pub(crate) use self::totals::Adjustment;
pub use self::totals::EnergyTotals;
pub use self::totals::IndustryOutcome;
pub use self::totals::Shortage;
pub use self::totals::CONSUMER_OFF_ORDER;

#[cfg(test)]
#[path = "power_tests.rs"]
mod tests;
