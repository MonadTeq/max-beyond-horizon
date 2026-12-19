//! Buildable sets, builder lookup, build cost/turn tables, errors and events.
//! Split from `production` under HR-2.2; behaviour-neutral.

use super::*;

/// `max_builder_capability_list` table (`default.game_rules.lua`) — 1:1.
///
/// Row and element order match the Lua file: the order of
/// rows in `BuildMenu` depends on it (C++ `Builder_GetBuildableUnits`).
pub const BUILDABLE: [(UnitType, &[UnitType]); 7] = [
    (
        UnitType::Constructor,
        &[
            UnitType::MiningStation,
            UnitType::PowerStation,
            UnitType::LightVehiclePlant,
            UnitType::HeavyVehiclePlant,
            UnitType::AirUnitsPlant,
            UnitType::Shipyard,
            UnitType::GoldRefinery,
            UnitType::Depot,
            UnitType::Hangar,
            UnitType::Dock,
            UnitType::Habitat,
            UnitType::ResearchCentre,
            UnitType::EcoSphere,
            UnitType::TrainingHall,
            UnitType::Barracks,
        ],
    ),
    (
        UnitType::Engineer,
        &[
            UnitType::MaterialStorage,
            UnitType::FuelStorage,
            UnitType::GoldVault,
            UnitType::PowerGenerator,
            UnitType::Connector,
            UnitType::Radar,
            UnitType::GunTurret,
            UnitType::AntiAir,
            UnitType::Artillery,
            UnitType::MissileLauncher,
            UnitType::LandingPad,
            UnitType::Bridge,
            UnitType::WaterPlatform,
            UnitType::ConcreteBlock,
            UnitType::Road,
        ],
    ),
    (
        UnitType::LightVehiclePlant,
        &[
            UnitType::Scout,
            UnitType::Surveyor,
            UnitType::Engineer,
            UnitType::RepairUnit,
            UnitType::SupplyTruck,
            UnitType::FuelTruck,
            UnitType::GoldTruck,
            UnitType::MobileAntiAir,
            UnitType::MineLayer,
            UnitType::Bulldozer,
            UnitType::ArmouredPersonnelCarrier,
        ],
    ),
    (
        UnitType::HeavyVehiclePlant,
        &[
            UnitType::Constructor,
            UnitType::Scanner,
            UnitType::Tank,
            UnitType::AssaultGun,
            UnitType::RocketLauncher,
            UnitType::MissileCrawler,
        ],
    ),
    (
        UnitType::AirUnitsPlant,
        &[
            UnitType::Fighter,
            UnitType::Bomber,
            UnitType::AirTransport,
            UnitType::Awac,
        ],
    ),
    (
        UnitType::Shipyard,
        &[
            UnitType::Escort,
            UnitType::Corvette,
            UnitType::Gunboat,
            UnitType::Submarine,
            UnitType::SeaTransport,
            UnitType::MissileCruiser,
            UnitType::SeaMineLayer,
            UnitType::CargoShip,
        ],
    ),
    (
        UnitType::TrainingHall,
        &[UnitType::Infiltrator, UnitType::Infantry],
    ),
];

/// Producing factories (stationary, `Cargo_GetPowerConsumptionRate == 1`).
pub const FACTORIES: [UnitType; 5] = [
    UnitType::Shipyard,
    UnitType::LightVehiclePlant,
    UnitType::HeavyVehiclePlant,
    UnitType::AirUnitsPlant,
    UnitType::TrainingHall,
];

/// Mobile builders (`CONSTRCT`/`ENGINEER`).
pub const MOBILE_BUILDERS: [UnitType; 2] = [UnitType::Constructor, UnitType::Engineer];

/// List traversal order in `GameManager_ProgressBuildState` (C++): spawning
/// GroundCover → MobileLandSea → Stationary → MobileAir.
pub const PROGRESS_LIST_ORDER: [UnitListKind; 4] = [
    UnitListKind::GroundCover,
    UnitListKind::MobileLandSea,
    UnitListKind::Stationary,
    UnitListKind::MobileAir,
];

/// List traversal order in `GameManager_ManageEconomy` (C++ `UpdateProductions`):
/// MobileLandSea → Stationary → MobileAir (GroundCover does not consume).
pub const CHARGE_LIST_ORDER: [UnitListKind; 3] = [
    UnitListKind::MobileLandSea,
    UnitListKind::Stationary,
    UnitListKind::MobileAir,
];

/// Build-site search radius (`TaskCreateBuilding::FindBuildSite`).
pub const SITE_SEARCH_RADIUS: i16 = 8;

// ---------------------------------------------------------------------------
// "Who builds what" tables
// ---------------------------------------------------------------------------

/// `Builder_GetBuildableUnits(team, builder)` — the list of available builds.
///
/// An empty slice — the builder cannot build (an ordinary unit).
pub fn buildable_units(builder: UnitType) -> &'static [UnitType] {
    for (unit_type, units) in BUILDABLE {
        if unit_type == builder {
            return units;
        }
    }

    &[]
}

/// `Builder_GetBuildableUnits(team, unit_type)` — whether the builder suffices.
pub fn can_build(builder: UnitType, unit_type: UnitType) -> bool {
    buildable_units(builder).contains(&unit_type)
}

/// `Builder_GetBuilderType(team, unit_type)` — who builds this type (the first in
/// the table, like the Lua `pairs` loop over the fixed table order).
pub fn builder_type(unit_type: UnitType) -> Option<UnitType> {
    for (builder, units) in BUILDABLE {
        if units.contains(&unit_type) {
            return Some(builder);
        }
    }

    None
}

/// A stationary producing factory (`SpawnNewUnit` branch `flags & STATIONARY`).
pub fn is_factory(unit_type: UnitType) -> bool {
    FACTORIES.contains(&unit_type)
}

/// Whether the unit's construction is **running** this turn — the oracle's charge
/// condition (`UnitInfo::UpdateProduction`, `unitinfo.cpp:2905`;
/// `Cargo_GetNetProduction`, `cargo.cpp:88-91`): `ORDER_BUILD`, not
/// `ORDER_STATE_UNIT_READY`, not switched off and not paused.
///
/// The port stops a construction **without** leaving `ORDER_BUILD`: on a shortage the
/// power optimizer sets `build_paused` (C++ `ProductionManager::ValidateIndustry`,
/// `production_manager.cpp:677-711`). A unit may also be switched off explicitly
/// (`ORDER_POWER_OFF`/`ORDER_DISABLE`/`ORDER_HALT_BUILDING*`). Such a turn spends no
/// raw material and does not advance (`GameManager_SpawnNewUnits`,
/// `game_manager.cpp:8078`, advances only the construction that was paid for).
///
/// This one predicate is shared by the per-turn charge ([`ProductionManager::charge_units`]),
/// the spawn step ([`ProductionManager::spawn_units`]) and the `USAGE` row of the
/// info panel, so "the factory is off" means the same everywhere.
pub fn is_construction_running(unit: &UnitInfo) -> bool {
    unit.orders == UnitOrder::Build
        && unit.state != UnitOrderState::UnitReady
        && !unit.build_paused
        && unit.build_time > 0
        && !unit.build_list.is_empty()
}

/// A mobile builder (`CONSTRCT`/`ENGINEER`).
pub fn is_mobile_builder(unit_type: UnitType) -> bool {
    MOBILE_BUILDERS.contains(&unit_type)
}

/// Whether the type has a build queue (factory or mobile builder).
pub fn is_builder(unit_type: UnitType) -> bool {
    !buildable_units(unit_type).is_empty()
}

// ---------------------------------------------------------------------------
// AI construction acceleration policy (owner decision, non-oracle)
// ---------------------------------------------------------------------------

/// Owner-policy threshold: complex net raw profit per turn from which the AI
/// starts building at 2×.
///
/// Raised above the first acceleration cut (`10`): acceleration is reserved for a
/// real surplus so the raw stays available for the later base plans
/// (`docs/analysis/construction-acceleration.md` §5).
pub const ACCELERATION_PROFIT_2X: i32 = 20;
/// Owner-policy threshold: complex net raw profit per turn from which the AI
/// starts building at 4×.
pub const ACCELERATION_PROFIT_4X: i32 = 40;
/// Owner-policy threshold: complex raw stock above which the AI builds at 2×.
///
/// Raised above the oracle factory anchor `materials.raw > 100`
/// (`taskcreateunit.cpp:322-328`) so the base does not spend its reserve on a
/// merely comfortable stock (`docs/analysis/construction-acceleration.md` §5).
pub const ACCELERATION_STOCK_2X: i32 = 200;
/// Owner-policy threshold: complex raw stock above which the AI builds at 4×.
pub const ACCELERATION_STOCK_4X: i32 = 300;
/// Owner policy: the rate a countermeasure is built at under a critical threat —
/// the "need the gun/AA now" level, even without a material surplus
/// (`docs/analysis/construction-acceleration.md` §5).
pub const COUNTERMEASURE_THREAT_RATE: u16 = 2;

/// The AI construction-acceleration ladder (`docs/analysis/construction-acceleration.md`
/// §3.2, §5): 4× when the complex net raw profit per turn is high or the raw
/// stock is large, 2× on the lower step, otherwise 1×.
///
/// This is a deliberate, owner-requested deviation from the oracle: the oracle
/// never picks 4× and has no profit trigger. Both the built-in AI and the
/// reference tree use this single ladder; the callers apply the guards
/// (`opponent >= Average`, the raw reserve where the oracle has one) and clamp
/// the result by `max_possible_build_rate` / the complex's ability to pay.
///
/// The oracle's unconditional triggers (a mining station, a near-full own cargo,
/// a factory complex above `100`) are deliberately **not** part of this ladder:
/// the owner restricted acceleration to a material surplus or a critical threat.
pub fn construction_acceleration_rate(profit_raw: i32, stock_raw: i32) -> u16 {
    if profit_raw >= ACCELERATION_PROFIT_4X || stock_raw > ACCELERATION_STOCK_4X {
        4
    } else if profit_raw >= ACCELERATION_PROFIT_2X || stock_raw > ACCELERATION_STOCK_2X {
        2
    } else {
        1
    }
}

/// Raises an overabundance-ladder rate to the countermeasure level under a
/// critical threat (`docs/analysis/construction-acceleration.md` §5).
///
/// The threat is an independent acceleration source: it needs no material
/// surplus. A surplus still selects 4× when its own thresholds are met.
pub fn with_critical_threat(rate: u16, critical_threat: bool) -> u16 {
    if critical_threat {
        rate.max(COUNTERMEASURE_THREAT_RATE)
    } else {
        rate
    }
}

// ---------------------------------------------------------------------------
// Cost and time
// ---------------------------------------------------------------------------

/// `BuildMenu_GetTurnsToBuild(unit_type, team)` (`buildmenu.cpp:688`).
///
/// For a computer the difficulty multiplier applies (`opponent`), as in C++.
/// `quick_build` (training missions) is not modeled in the port.
pub(crate) fn turns_to_build(state: &GameState, team: TeamId, unit_type: UnitType) -> i32 {
    let turns = state
        .team_units
        .get(team.0 as usize)
        .map(|units| {
            units
                .current_unit_values(unit_type as u16)
                .get_attribute(crate::unit_values::ATTRIB_TURNS)
        })
        .unwrap_or(0);

    if state.teams.get(team.0 as usize).map(|info| info.team_type) != Some(TeamKind::Computer) {
        return turns;
    }

    match state.ai.settings.opponent {
        opponent if opponent == crate::enums::Opponent::Master as u8 => (turns * 4 + 2) / 5,
        opponent if opponent == crate::enums::Opponent::God as u8 => (turns * 2 + 1) / 3,
        opponent if opponent == crate::enums::Opponent::Clueless as u8 => (turns * 5) / 4,
        _ => turns,
    }
}

/// `UnitInfo::GetTurnsToBuild` (`unitinfo.cpp:3398-3403`): the builder already
/// works on `unit_type` as its queue head, so `build_time` is its remaining work.
fn builds_its_head(builder: &UnitInfo, unit_type: UnitType) -> bool {
    builder.build_time > 0 && builder.build_list.first().copied() == Some(unit_type)
}

/// The `build_time` a new order fixes (`UnitInfo::GetTurnsToBuild`,
/// `unitinfo.cpp:3398-3403`): the remaining work when the queue head is unchanged,
/// otherwise the full `ATTRIB_TURNS`.
///
/// A speed change re-issues `ORDER_BUILD` with the same queue head
/// (`FactoryBuildMenu::Build`, `buildmenu.cpp:1189-1199`); the oracle keeps the
/// invested progress in that case (`FactoryBuildMenu::GetTurnsToBuild`,
/// `buildmenu.cpp:1158-1169`) and changes only the per-turn decrement —
/// `SetBuildRate`, `game_manager.cpp:8080-8090`. Both the menu order
/// (`build_order_command`) and [`ProductionManager::commit`] go through here, so the
/// order and the `Turns` column cannot diverge again.
pub(crate) fn order_build_time(state: &GameState, builder: &UnitInfo, unit_type: UnitType) -> i32 {
    if builds_its_head(builder, unit_type) {
        i32::from(builder.build_time)
    } else {
        turns_to_build(state, builder.team, unit_type).max(1)
    }
}

/// Cost of one construction turn — `Cargo_GetRawConsumptionRate`.
///
/// A mobile builder pays it in raw materials from its storage, a factory — in materials
/// of its complex; team gold is not spent (see the module header). For
/// `rate = 1` the total cost equals
/// `Cargo_GetRawConsumptionRate(builder, 1) * turns` — the C++ construction cost.
pub fn cost_per_turn(builder: UnitType, build_rate: i32) -> i32 {
    cargo_raw_consumption_rate(builder, build_rate)
}

/// The full construction cost at 1× rate — the C++ formula
/// `GetNormalRateBuildCost` for the unit that `builder` builds.
pub fn total_cost(builder: UnitType, turns: i32) -> i32 {
    cost_per_turn(builder, 1) * turns.max(0)
}

/// `UnitInfo::GetTurnsToBuild` (`unitinfo.cpp:3393`) — how many turns the
/// construction takes and how much raw material it charges in total at
/// `build_speed_multiplier` (`1/2/4`).
///
/// Returns `(turns, total consumption)` — exactly what C++
/// `AbstractBuildMenu::Draw` prints in the `Turns`/`Cost` columns.
///
/// * the base is `build_time` if the builder already builds this type (queue head,
///   `build_time > 0`), otherwise the type's current `ATTRIB_TURNS` (which already includes
///   the `SC_CLANS` clan modifiers and research — C++
///   `UnitsManager_GetCurrentUnitValues`);
/// * every turn the rate is limited by
///   [`max_possible_build_rate`] by the **remaining** turns and the builder's storage
///   (`INT16_MAX` for stationary ones): `min(build_speed_multiplier, limit)`;
/// * consumption — `Cargo_GetRawConsumptionRate(builder, effective_rate)`, the storage
///   decreases by it (at a mobile builder, like C++ `storage -= ...`).
pub(crate) fn turns_and_consumption(
    state: &GameState,
    builder: &UnitInfo,
    unit_type: UnitType,
    build_speed_multiplier: i32,
) -> (i32, i32) {
    let mut turns = if builds_its_head(builder, unit_type) {
        i32::from(builder.build_time)
    } else {
        state
            .team_units
            .get(builder.team.0 as usize)
            .map(|units| {
                units
                    .current_unit_values(unit_type as u16)
                    .get_attribute(ATTRIB_TURNS)
            })
            .unwrap_or(0)
    };

    let mut local_storage = if builder.is_ground() || builder.is_amphibious() {
        i32::from(builder.storage)
    } else {
        i32::from(i16::MAX)
    };

    let mut multiplier = build_speed_multiplier.max(1);
    let mut turns_to_build = 0;
    let mut consumption = 0;

    while turns > 0 {
        let limit = max_possible_build_rate(builder.unit_type, turns, local_storage);
        multiplier = multiplier.min(limit);

        let cost = cargo_raw_consumption_rate(builder.unit_type, multiplier);
        consumption += cost;
        turns_to_build += 1;
        local_storage -= cost;
        turns -= multiplier;
    }

    (turns_to_build, consumption)
}

/// `BuildMenu_GetMaxPossibleBuildRate(unit_type, build_time, storage)`
/// (`buildmenu.cpp:729`) — 1:1.
///
/// `unit_type` — the **builder's** type (C++ passes `unit->GetUnitType()`), and
/// `storage` — its storage (for buildings C++ passes `INT16_MAX`).
pub fn max_possible_build_rate(unit_type: UnitType, build_time: i32, storage: i32) -> i32 {
    const RATE_1X: i32 = 1;
    const RATE_2X: i32 = 2;
    const RATE_4X: i32 = 4;

    if build_time <= RATE_1X {
        return RATE_1X;
    }

    let mut build_speed_multiplier = if build_time > RATE_2X {
        RATE_4X
    } else {
        RATE_2X
    };

    if unit_type.is_ground() || unit_type.is_amphibious() {
        let cost_1x = cargo_raw_consumption_rate(unit_type, 1);
        let cost_2x = cargo_raw_consumption_rate(unit_type, 2);
        let cost_4x = cargo_raw_consumption_rate(unit_type, 4);
        let mut turns_1x = build_time / RATE_1X;
        let mut turns_2x = 0;
        let mut turns_4x = 0;

        let const_change_2x = cost_2x - cost_1x * (RATE_2X / RATE_1X);
        let mut cost = turns_1x * cost_1x + const_change_2x;

        while cost <= storage {
            if turns_1x >= RATE_2X / RATE_1X {
                turns_2x += 1;
                turns_1x -= RATE_2X / RATE_1X;
                cost += const_change_2x;
            } else {
                break;
            }
        }

        let const_change_4x = cost_4x - cost_2x * (RATE_4X / RATE_2X);
        cost = turns_1x * cost_1x + turns_2x * cost_2x + const_change_4x;

        while cost <= storage {
            if turns_2x >= RATE_4X / RATE_2X {
                turns_4x += 1;
                turns_2x -= RATE_4X / RATE_2X;
                cost += const_change_4x;
            } else {
                if turns_2x > 0 && turns_1x == 1 && cost - RATE_2X - RATE_1X + RATE_4X <= storage {
                    turns_4x += 1;
                }

                break;
            }
        }

        build_speed_multiplier = if turns_4x != 0 {
            RATE_4X
        } else if turns_2x != 0 {
            RATE_2X
        } else {
            RATE_1X
        };
    }

    build_speed_multiplier
}

// ---------------------------------------------------------------------------
// Errors and reports
// ---------------------------------------------------------------------------

/// Why a build order was rejected (`BuildMenu::Build` in C++).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildError {
    /// The unit is not a builder (no build queue).
    NotABuilder,
    /// `Builder_IsBuildable` is false: the builder cannot build this type.
    NotBuildable,
    /// The queue is empty (`FactoryBuildMenu::Build` without selected units).
    EmptyQueue,
    /// No site (`UnitsManager_IssueBuildOrder` == false).
    NoSite,
    /// The team was not found in the state.
    InvalidTeam,
    /// `BuildMenu::Build` refused: at `build_rate == 1` a mobile builder
    /// lacks raw material for the whole construction (`buildmenu.cpp:903-906`, message
    /// `_(c529)`). C++ does not issue the order — otherwise the build would stall forever.
    NotEnoughMaterials,
    /// The factory cannot pay for the first turn: the complex lacks power
    /// (`Cargo_GetPowerConsumptionRate` → `Cargo_ApplyUnitConsumption`,
    /// `production_manager.cpp:677-711`; the port refuses instead of `BUILD_ABORT`
    /// so as not to lose the queue).
    NotEnoughPower,
    /// The factory lacks fuel for its complex's power producers
    /// (`PowerOn`/`OptimizePowerProduction`, `production_manager.cpp:332-364`).
    NotEnoughFuel,
    /// The factory lacks workers (`TRAINHAL`/`GREENHSE`/`RESEARCH`:
    /// `Cargo_GetLifeConsumptionRate = 1`, `production_manager.cpp:366-380`).
    NotEnoughWorkers,
    /// The factory lacks gold (`COMMTWR`: `Cargo_GetGoldConsumptionRate = 5`).
    NotEnoughGold,
}

impl BuildError {
    /// Text for the UI/log.
    pub const fn message(self) -> &'static str {
        match self {
            Self::NotABuilder => "unit cannot build",
            Self::NotBuildable => "unit is not buildable here",
            Self::EmptyQueue => "build queue is empty",
            Self::NoSite => "no valid build site nearby",
            Self::InvalidTeam => "unknown team",
            Self::NotEnoughMaterials => "not enough raw materials on hand",
            Self::NotEnoughPower => "not enough power in the complex",
            Self::NotEnoughFuel => "not enough fuel for the power plants",
            Self::NotEnoughWorkers => "not enough workers in the complex",
            Self::NotEnoughGold => "not enough gold in the complex",
        }
    }
}

/// `Build` result (C++ `BuildMenu_EventStrings_Available*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildReport {
    /// What will be built (queue head).
    pub unit_type: UnitType,
    /// Build turns (`GET_TURNS`).
    pub turns: i32,
    /// Rate (1/2/4).
    pub build_rate: u16,
    /// Cost of one turn in gold.
    pub cost_per_turn: i32,
    /// Site (for a mobile builder).
    pub site: Point,
}

/// Production event type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProductionEventKind {
    /// The factory spawned a unit (`SpawnNewUnit`).
    Spawned,
    /// The mobile builder completed the building.
    BuildingDone,
    /// Construction paused: the mobile builder lacks **raw material** in
    /// storage (`storage < Cargo_GetRawConsumptionRate`) — C++
    /// `UnitInfo::UpdateProduction` goes negative in this case, while the port does not
    /// advance the construction (see [`UnitInfo::build_paused`]).
    PausedNoResources,
    /// Construction paused: the team lacks **materials** for
    /// the factory's current turn (`Cargo_GetRawConsumptionRate` → base materials).
    /// C++ `ProductionManager::ValidateIndustry` interrupts the construction
    /// (`ORDER_STATE_BUILD_ABORT`) and resumes it later; the port keeps the order
    /// in the queue on pause.
    PausedNoMaterials,
    /// Spawn deferred: there is no free adjacent cell (the unit stays in the queue).
    NoSpawnCell,
    /// The bulldozer cleared rubble (`UnitInfo::SpawnNewUnit`, BULLDOZR branch).
    RubbleCleared,
    /// Factory construction paused: the complex lacks **power**
    /// (`Cargo_GetPowerConsumptionRate` → `Cargo_ApplyUnitConsumption`;
    /// C++ `ValidateIndustry` turns the construction off, the port pauses it).
    PausedNoPower,
    /// Factory construction paused: there is not enough **fuel** for the
    /// power producers (`CalculatePowerConsumption`/`CheckPowerNeed`).
    PausedNoFuel,
    /// Factory construction paused: the complex lacks **workers**
    /// (`Cargo_GetLifeConsumptionRate`, `production_manager.cpp:366-380`).
    PausedNoWorkers,
    /// Factory construction paused: there is not enough **gold** (`COMMTWR`).
    PausedNoGold,
}

/// A production event — for the HUD log and QA assertions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProductionEvent {
    /// Builder/factory.
    pub builder: UnitId,
    /// What was being built.
    pub unit_type: UnitType,
    /// What appeared (if anything).
    pub spawned: Option<UnitId>,
    /// Step outcome.
    pub kind: ProductionEventKind,
}

/// Pause event for a resource from [`crate::power::Shortage`].
pub(crate) fn pause_event_kind(shortage: crate::power::Shortage) -> ProductionEventKind {
    use crate::power::Shortage;

    match shortage {
        Shortage::Power => ProductionEventKind::PausedNoPower,
        Shortage::Fuel => ProductionEventKind::PausedNoFuel,
        Shortage::Workers => ProductionEventKind::PausedNoWorkers,
        Shortage::Gold => ProductionEventKind::PausedNoGold,
        Shortage::Raw => ProductionEventKind::PausedNoMaterials,
    }
}
