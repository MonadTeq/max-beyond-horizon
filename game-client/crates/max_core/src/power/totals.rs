//! Complex balance types, the resource tables and the member predicates.
//! Split from `power` under HR-2.2; behaviour-neutral.

use super::*;

/// Resource balance of a complex — C++ `Cargo` in `ProductionManager` (`total`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EnergyTotals {
    /// Materials (stock + production − consumption of factories under construction).
    pub raw: i32,
    /// Fuel (stock + production − fuel of power producers).
    pub fuel: i32,
    /// Gold.
    pub gold: i32,
    /// Power (production − consumption).
    pub power: i32,
    /// Workers (`life`).
    pub life: i32,
}

impl EnergyTotals {
    /// Whether at least one balance is negative (`GameManager_OptimizeProduction`).
    #[inline]
    pub const fn has_deficit(&self) -> bool {
        self.raw < 0 || self.fuel < 0 || self.gold < 0 || self.power < 0 || self.life < 0
    }

    /// The first shortage in `ValidateIndustry`/`Cargo_ApplyUnitConsumption` order:
    /// materials → power → workers → fuel → gold.
    #[inline]
    pub const fn first_shortage(&self) -> Option<Shortage> {
        if self.raw < 0 {
            Some(Shortage::Raw)
        } else if self.power < 0 {
            Some(Shortage::Power)
        } else if self.life < 0 {
            Some(Shortage::Workers)
        } else if self.fuel < 0 {
            Some(Shortage::Fuel)
        } else if self.gold < 0 {
            Some(Shortage::Gold)
        } else {
            None
        }
    }
}

/// Which resource is short (`ComposeIndustryMessage`, `material`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shortage {
    /// `_(9c91)` / `_(2acf)` — raw material.
    Raw,
    /// `_(2162)` / `_(19b2)` — fuel.
    Fuel,
    /// `_(24d7)` / `_(f260)` — gold.
    Gold,
    /// `_(f814)` / `_(7a37)` — power.
    Power,
    /// `_(73f7)` / `_(57f9)` — workers.
    Workers,
}

impl Shortage {
    /// The resource string in the C++ message (`_(...)` from `language.json`).
    pub const fn material(self) -> &'static str {
        match self {
            Self::Raw => "raw material",
            Self::Fuel => "fuel",
            Self::Gold => "gold",
            Self::Power => "power",
            Self::Workers => "workers",
        }
    }
}

/// An optimizer action — for the `ComposeIndustryMessage` message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Adjustment {
    /// Factory construction is paused (`ValidateIndustry`).
    Paused { unit: UnitId, shortage: Shortage },
    /// A consumer is turned off (`OptimizeAuxilaryIndustry`/`OptimizeMiningIndustry`).
    PowerOff { unit: UnitId, shortage: Shortage },
    /// A producer is turned on (`UpdateUnitPowerConsumption` /
    /// `UpdateUnitLifeConsumption`); `shortage` — what exactly was needed
    /// (`power` at a generator, `workers` at `HABITAT`).
    PowerOn { unit: UnitId, shortage: Shortage },
    /// `PowerOn` failed because of fuel (`production_manager.cpp:332-352`):
    /// the "Cannot turn X on, fuel needed." message without changing the order.
    CannotTurnOn { unit: UnitId, shortage: Shortage },
}

/// Result of complex optimization.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IndustryOutcome {
    /// Balance after all actions.
    pub totals: EnergyTotals,
    /// Constructions paused, and the reason.
    pub paused: Vec<(UnitId, Shortage)>,
    /// Consumers turned off.
    pub powered_off: Vec<UnitId>,
    /// Power producers turned on.
    pub powered_on: Vec<UnitId>,
    /// Message for the top map line (`MESSAGE_BOX_NOTICE`) if
    /// `show_messages` and there were actions.
    pub message: Option<String>,
    /// A negative balance remains after all actions (C++ `return` from
    /// `ProductionManager_OptimizeProduction`).
    pub unresolved: bool,
}

impl IndustryOutcome {
    /// `BuildMenu::Build` error for a rejected construction.
    pub fn build_error(&self) -> crate::production::BuildError {
        self.paused
            .first()
            .map(|(_, shortage)| shortage_build_error(*shortage))
            .unwrap_or(crate::production::BuildError::NotEnoughMaterials)
    }
}

/// `Shortage` → `BuildError` (for refusing to start an order).
pub fn shortage_build_error(shortage: Shortage) -> crate::production::BuildError {
    use crate::production::BuildError;

    match shortage {
        Shortage::Power => BuildError::NotEnoughPower,
        Shortage::Fuel => BuildError::NotEnoughFuel,
        Shortage::Workers => BuildError::NotEnoughWorkers,
        Shortage::Gold => BuildError::NotEnoughGold,
        Shortage::Raw => BuildError::NotEnoughMaterials,
    }
}

// ---------------------------------------------------------------------------
// Tables
// ---------------------------------------------------------------------------

/// `Cargo_GetPowerConsumptionRate(...) < 0` — a power producer.
#[inline]
pub fn is_power_producer(unit_type: UnitType) -> bool {
    matches!(unit_type, UnitType::PowerStation | UnitType::PowerGenerator)
}

/// A building that has a C++ `power on/off` entry and that the optimizer
/// may turn off on a power deficit (`OptimizeAuxilaryIndustry` +
/// `OptimizeMiningIndustry`).
#[inline]
pub fn is_switchable_consumer(unit_type: UnitType) -> bool {
    matches!(
        unit_type,
        UnitType::ResearchCentre
            | UnitType::EcoSphere
            | UnitType::GoldRefinery
            | UnitType::MiningStation
    )
}

/// Order of forced consumer shutdown
/// (`ProductionManager_OptimizeProduction`, `production_manager.cpp:877-881`):
/// `RESEARCH` → `GREENHSE` → `COMMTWR`, then constructions (`OptimizeIndustry`) and
/// only then `MININGST` (`OptimizeMiningIndustry`).
pub const CONSUMER_OFF_ORDER: [UnitType; 3] = [
    UnitType::ResearchCentre,
    UnitType::EcoSphere,
    UnitType::GoldRefinery,
];

/// Positive output of a producer (`-Cargo_GetPowerConsumptionRate`).
#[inline]
pub(crate) fn producer_power(unit_type: UnitType) -> i32 {
    -cargo_power_consumption_rate(unit_type)
}

/// Fuel consumption of a producer (`Cargo_GetFuelConsumptionRate`).
#[inline]
pub(crate) fn producer_fuel(unit_type: UnitType) -> i32 {
    cargo_fuel_consumption_rate(unit_type)
}

/// Unit name for a message — `ResourceManager_GetUnit(type).GetSingularName()`.
///
/// In C++ the names live in `language.json`; `max_core` has no name table
/// (`max_app::buildmenu::unit_name`), so only the types that occur in
/// power messages are listed here.
pub fn industry_unit_name(unit_type: UnitType) -> &'static str {
    match unit_type {
        UnitType::ResearchCentre => "Research Center",
        UnitType::EcoSphere => "Greenhouse",
        UnitType::GoldRefinery => "Comm Tower",
        UnitType::MiningStation => "Mining Station",
        UnitType::PowerStation => "Power Station",
        UnitType::PowerGenerator => "Power Generator",
        UnitType::Habitat => "Habitat",
        UnitType::TrainingHall => "Training Hall",
        UnitType::LightVehiclePlant => "Light Vehicle Plant",
        UnitType::HeavyVehiclePlant => "Heavy Vehicle Plant",
        UnitType::AirUnitsPlant => "Air Units Plant",
        UnitType::Shipyard => "Shipyard",
        _ => "building",
    }
}

// ---------------------------------------------------------------------------
// Complex members and balance
// ---------------------------------------------------------------------------

/// Stationary members of the complex in `UnitsManager_StationaryUnits` order.
///
/// C++ `ProductionManager` compares `complex == (*it).GetComplex()`;
/// team ownership follows from the complex itself, but in `max_core`
/// `ComplexId` is unique only within a team, so the team is checked
/// explicitly.
///
/// A completed building that still waits for its builder to leave the site
/// (`ORDER_IDLE`/`ORDER_STATE_BUILDING_READY`) is excluded: C++ connects it to the
/// complex only when its growth animation ends, so the economy must not see it either.
/// Otherwise the power pass switches a fresh Power Generator to `ORDER_POWER_ON` while
/// the builder is still on the site and the cleanup never runs
/// ([`crate::production::is_awaiting_builder_exit`]).
pub(crate) fn complex_units(state: &GameState, team: TeamId, complex: ComplexId) -> Vec<UnitId> {
    state
        .unit_list(UnitListKind::Stationary)
        .iter()
        .copied()
        .filter(|id| {
            state.unit(*id).is_some_and(|unit| {
                unit.team == team
                    && unit.complex == Some(complex)
                    && !crate::production::is_awaiting_builder_exit(unit)
            })
        })
        .collect()
}

/// `Cargo_GetNetProduction` + `Cargo_GetInventory`, summed over
/// the complex — `total` from `ProductionManager::ProductionManager`
/// (`production_manager.cpp:97-157`) and `Access_UpdateResourcesTotal`
/// (`access.cpp:912-934`).
///
/// For a pause (`build_paused`) the consumption of the factory under construction is already excluded by
/// [`cargo_get_net_production`] itself, so no separate filtering is needed.
pub(crate) fn complex_totals(state: &GameState, team: TeamId, complex: ComplexId) -> EnergyTotals {
    let mut totals = EnergyTotals::default();

    for id in complex_units(state, team, complex) {
        let Some(unit) = state.unit(id) else {
            continue;
        };

        let net = cargo_get_net_production(state, unit, true);
        let inventory = cargo_get_inventory(unit);

        totals.raw += net.raw + inventory.raw;
        totals.fuel += net.fuel + inventory.fuel;
        totals.gold += net.gold + inventory.gold;
        totals.power += net.power;
        totals.life += net.life;
    }

    totals
}

/// A factory under construction that is not paused yet (`ValidateIndustry`).
#[inline]
pub(crate) fn is_building_factory(unit: &UnitInfo) -> bool {
    is_factory(unit.unit_type)
        && unit.orders == UnitOrder::Build
        && unit.state != UnitOrderState::UnitReady
        && !unit.build_paused
}

/// A consumer C++ may turn off: it is **on** and consumes
/// power (for `RESEARCH`/`GREENHSE`/`COMMTWR` that is `ORDER_POWER_ON`, for
/// a mine also `ORDER_NEW_ALLOCATE`).
#[inline]
pub(crate) fn is_active_switchable_consumer(unit: &UnitInfo) -> bool {
    if !is_switchable_consumer(unit.unit_type) {
        return false;
    }

    match unit.unit_type {
        UnitType::MiningStation => {
            matches!(unit.orders, UnitOrder::PowerOn | UnitOrder::NewAllocate)
        }
        _ => unit.orders == UnitOrder::PowerOn,
    }
}

/// `GameManager_OptimizeProduction`'s shortage test (`game_manager.cpp:2558-2560`)
/// over the complex's **current** balance — [`complex_totals`], the same numbers the
/// optimizer itself decides on.
///
/// The turn-close gate ([`crate::game::GameState::refresh_orders`]) uses this instead
/// of the cached `Complex::raw/fuel/gold/power/workers` fields, because those are
/// computed with `Cargo_GetNetProduction(..., false)`, which reads the **prior**
/// order of an `ORDER_STATE_INIT` unit (`cargo.cpp:78-80`). The turn start leaves
/// every order the economy just wrote in `INIT` (`ManageEconomy` →
/// `OptimizeProduction`), and the game loop's first input pass of a turn runs before
/// its first order pass (`GameManager_ProgressTurn`: `ProcessInput` then
/// `ProcessTick`, `game_manager.cpp:2586-2593`): a close delivered there would read
/// the previous order of every building the economy just switched, report a shortage
/// of a complex that is already balanced and interrupt the turn with no message at
/// all. The shortage itself is still judged **before** optimization — no action of
/// the optimizer can erase it (a mine it switches off or a station it switches on
/// still interrupts, exactly the oracle's rule).
pub(crate) fn complex_has_deficit(state: &GameState, team: TeamId, complex: ComplexId) -> bool {
    complex_totals(state, team, complex).has_deficit()
}

/// Resets the pause of the complex's factories under construction: the decision is made anew
/// on the current stocks.
pub(crate) fn reset_pauses(state: &mut GameState, units: &[UnitId]) {
    for id in units {
        if state
            .unit(*id)
            .is_some_and(|unit| is_factory(unit.unit_type) && unit.build_paused)
        {
            if let Some(target) = state.unit_mut(*id) {
                target.build_paused = false;
            }
        }
    }
}
