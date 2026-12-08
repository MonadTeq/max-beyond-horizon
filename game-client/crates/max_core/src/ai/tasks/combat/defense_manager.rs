//! `DefenseManager` — one pool of `TaskDefenseReserve` and the per-strategy
//! `AddRule` table of the eight pools.
//!
//! Oracle: `defense_manager.hpp/.cpp` — `IsUnitUsable` (`:51`), `AddUnit` (`:69`),
//! `RemoveUnit` (`:92`), `AddRule` (`:108`), `EvaluateNeeds` (`:139`) and
//! `PlanDefenses` (`:151`) — and the ctor of `TaskDefenseReserve`
//! (`taskdefensereserve.cpp:184-264`), which is the `AddRule` table of the eight
//! managers. The weight roll is [`crate::ai::weight::WeightTable::roll_unit_type`]
//! (`weighttable.cpp:84`).
//!
//! Split from `defense_reserve` under HR-2.2; behaviour-neutral.

use super::*;
use crate::ai::weight::WeightTable;
use crate::enums::AiStrategy;
use crate::game::GameState;

/// `TASK_DEFENSE_MANAGER_COUNT` — the eight `DefenseManager`s of the oracle.
pub const TASK_DEFENSE_MANAGER_COUNT: usize = 8;

/// `DEFENSE_TYPE_BASIC_LAND`.
pub const DEFENSE_TYPE_BASIC_LAND: usize = 0;
/// `DEFENSE_TYPE_ADVANCED_LAND`.
pub const DEFENSE_TYPE_ADVANCED_LAND: usize = 1;
/// `DEFENSE_TYPE_LAND_ANTIAIR`.
pub const DEFENSE_TYPE_LAND_ANTIAIR: usize = 2;
/// `DEFENSE_TYPE_LAND_STEALTH`.
pub const DEFENSE_TYPE_LAND_STEALTH: usize = 3;
/// `DEFENSE_TYPE_SEA_STEALTH`.
pub const DEFENSE_TYPE_SEA_STEALTH: usize = 4;
/// `DEFENSE_TYPE_BASIC_SEA`.
pub const DEFENSE_TYPE_BASIC_SEA: usize = 5;
/// `DEFENSE_TYPE_ADVANCED_SEA`.
pub const DEFENSE_TYPE_ADVANCED_SEA: usize = 6;
/// `DEFENSE_TYPE_SEA_ANTIAIR`.
pub const DEFENSE_TYPE_SEA_ANTIAIR: usize = 7;

/// `TaskDefenseReserve::GoalPercent` (`taskdefensereserve.hpp:30`): the reserve
/// aims for this percentage of the spotted threat's build value.
pub const GOAL_PERCENT: i32 = 50;

/// One `DefenseManager` (`defense_manager.hpp`) — a unit pool, its per-strategy
/// weight rules and the asset budget it is filled to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefenseManager {
    /// `units` — the units assigned to this manager.
    pub units: Vec<UnitId>,
    /// `weight_table` — the `AddRule` table of the strategy.
    pub weight_table: WeightTable,
    /// `unit_types` — planned types that have not arrived yet (`EvaluateNeeds`
    /// reserves production capacity for them, `AddUnit` clears them).
    pub unit_types: Vec<UnitType>,
    /// `asset_value` — build value of `units`.
    pub asset_value: i32,
    /// `asset_value_goal` — the value `PlanDefenses` fills the pool to.
    pub asset_value_goal: i32,
}

impl DefenseManager {
    /// `DefenseManager::DefenseManager` (`defense_manager.cpp:36`): an empty pool
    /// with `asset_value_goal = 1`.
    pub fn new() -> Self {
        Self {
            units: Vec::new(),
            weight_table: WeightTable::new(0),
            unit_types: Vec::new(),
            asset_value: 0,
            asset_value_goal: 1,
        }
    }

    /// `DefenseManager::AddRule` (`defense_manager.cpp:108`): `SetTeam` followed by
    /// `WeightTable::Add`, which drops a type the build menu cannot build.
    pub fn add_rule(&mut self, team: TeamId, unit_type: UnitType, weight: u16) {
        self.weight_table.set_team(team.0);

        let buildable = crate::production::builder_type(unit_type).is_some();

        self.weight_table
            .add_buildable(unit_type, weight, buildable);
    }

    /// `DefenseManager::IsUnitUsable` (`defense_manager.cpp:51`): the type must be
    /// in the rule table and the pool must still be under its budget (a stationary
    /// unit is always accepted — it cannot walk away from the defense).
    pub fn is_unit_usable(&self, unit: &UnitInfo) -> bool {
        self.weight_table.get_weight(unit.unit_type) != 0
            && (self.asset_value < self.asset_value_goal || unit.speed == 0)
    }

    /// `DefenseManager::AddUnit` (`defense_manager.cpp:69`).
    pub fn add_unit(&mut self, unit: &UnitInfo) -> bool {
        if !self.is_unit_usable(unit) {
            return false;
        }

        if let Some(index) = self
            .unit_types
            .iter()
            .position(|candidate| *candidate == unit.unit_type)
        {
            self.unit_types.remove(index);
        }

        self.units.push(unit.id);
        self.asset_value += crate::get_normal_rate_build_cost(unit);

        true
    }

    /// `DefenseManager::RemoveUnit` (`defense_manager.cpp:92`).
    pub fn remove_unit(&mut self, unit: &UnitInfo) -> bool {
        let Some(index) = self.units.iter().position(|id| *id == unit.id) else {
            return false;
        };

        self.asset_value -= crate::get_normal_rate_build_cost(unit);
        self.units.remove(index);

        true
    }
}

impl Default for DefenseManager {
    fn default() -> Self {
        Self::new()
    }
}

/// The eight managers of a new reserve — `TaskDefenseReserve::TaskDefenseReserve`
/// (`taskdefensereserve.cpp:184-264`).
///
/// The rule order is the oracle's `AddRule` order because it is the roll order of
/// [`WeightTable::roll_unit_type`]; a type the build menu cannot build
/// (`ALNTANK`, `ALNASGUN`, `ALNPLANE`, `JUGGRNT`) is not added, exactly like
/// `WeightTable::Add`'s `Builder_IsBuildable` test.
pub(crate) fn defense_reserve_new(world: &GameState, team: TeamId) -> Vec<DefenseManager> {
    let mut managers: Vec<DefenseManager> = (0..TASK_DEFENSE_MANAGER_COUNT)
        .map(|_| DefenseManager::new())
        .collect();

    let strategy = world.ai.players[team.0 as usize].strategy;

    let basic_land = &mut managers[DEFENSE_TYPE_BASIC_LAND];
    basic_land.add_rule(team, UnitType::AlienTank, 1);
    basic_land.add_rule(team, UnitType::GunTurret, 1);

    if strategy != AiStrategy::Air
        && strategy != AiStrategy::FastAttack
        && strategy != AiStrategy::ScoutHorde
    {
        basic_land.add_rule(team, UnitType::Tank, 12);
    }

    if strategy == AiStrategy::Espionage {
        basic_land.add_rule(team, UnitType::Infiltrator, 4);
    }

    if strategy != AiStrategy::TankHorde {
        basic_land.add_rule(team, UnitType::Bomber, 6);
    }

    let advanced_land = &mut managers[DEFENSE_TYPE_ADVANCED_LAND];
    advanced_land.add_rule(team, UnitType::AlienAssaultGun, 1);
    advanced_land.add_rule(team, UnitType::Artillery, 1);
    advanced_land.add_rule(team, UnitType::MissileLauncher, 1);

    if strategy != AiStrategy::Missiles {
        advanced_land.add_rule(team, UnitType::AssaultGun, 4);
    }

    if strategy != AiStrategy::FastAttack && strategy != AiStrategy::ScoutHorde {
        advanced_land.add_rule(team, UnitType::RocketLauncher, 5);
        advanced_land.add_rule(team, UnitType::MissileCrawler, 10);
    }

    let land_antiair = &mut managers[DEFENSE_TYPE_LAND_ANTIAIR];
    land_antiair.add_rule(team, UnitType::AntiAir, 1);

    if strategy != AiStrategy::FastAttack {
        land_antiair.add_rule(team, UnitType::Fighter, 12);
    }

    if strategy != AiStrategy::Air {
        land_antiair.add_rule(team, UnitType::MobileAntiAir, 6);
    }

    land_antiair.add_rule(team, UnitType::AlienPlane, 1);

    managers[DEFENSE_TYPE_SEA_STEALTH].add_rule(team, UnitType::Corvette, 12);

    let basic_sea = &mut managers[DEFENSE_TYPE_BASIC_SEA];

    if strategy != AiStrategy::Air
        && strategy != AiStrategy::FastAttack
        && strategy != AiStrategy::ScoutHorde
    {
        if strategy != AiStrategy::TankHorde {
            basic_sea.add_rule(team, UnitType::Submarine, 6);
        }

        basic_sea.add_rule(team, UnitType::Gunboat, 6);
    }

    basic_sea.add_rule(team, UnitType::GunTurret, 1);
    basic_sea.add_rule(team, UnitType::Juggernaut, 1);

    if strategy != AiStrategy::Sea && strategy != AiStrategy::TankHorde {
        basic_sea.add_rule(team, UnitType::Bomber, 6);
    }

    let advanced_sea = &mut managers[DEFENSE_TYPE_ADVANCED_SEA];
    advanced_sea.add_rule(team, UnitType::MissileCruiser, 20);
    advanced_sea.add_rule(team, UnitType::Artillery, 1);
    advanced_sea.add_rule(team, UnitType::MissileLauncher, 1);

    let sea_antiair = &mut managers[DEFENSE_TYPE_SEA_ANTIAIR];
    sea_antiair.add_rule(team, UnitType::AntiAir, 1);

    if strategy != AiStrategy::Air {
        sea_antiair.add_rule(team, UnitType::Escort, 6);
    }

    if strategy != AiStrategy::Sea
        && strategy != AiStrategy::FastAttack
        && strategy != AiStrategy::ScoutHorde
    {
        sea_antiair.add_rule(team, UnitType::Fighter, 12);
    }

    sea_antiair.add_rule(team, UnitType::AlienPlane, 1);

    managers
}
