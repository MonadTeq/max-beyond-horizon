//! The defense-reserve composition of the ten strategies.
//!
//! Oracle: `TaskDefenseReserve::TaskDefenseReserve` (`taskdefensereserve.cpp:184-264`)
//! — the eight `DefenseManager` rule tables (`AddRule(team, type, weight)`) and
//! `TaskDefenseReserve::GoalPercent` (`taskdefensereserve.hpp:30`), the share of the
//! spotted threat's build value the reserve aims for.
//!
//! # Why the driver carries this table
//!
//! `build-strategy-oracle.md` §1 lists the reserve composition as channel **B5** of
//! the strategy: the builtin port plays it (`max_core/src/ai/tasks/combat/defense_reserve.rs`,
//! a bit-for-bit port of the ctor), and a driver that wants the same defense needs the
//! same data. The rules are therefore reduced here to the **flattened** `AddRule`
//! table, in the order the oracle adds them (the order of `WeightTable::RollUnitType`,
//! `weighttable.cpp:84`): a type the build menu cannot build is dropped like
//! `WeightTable::Add`'s `Builder_IsBuildable` test drops it — `ALNTANK`, `ALNASGUN`,
//! `ALNPLANE` and `JUGGRNT` never reach the table.
//!
//! The driver reads the weights as a **production order** (the factory queues the
//! reserve type of the strategy, the weights break the tie) and the share as the
//! quota of the home defense — never the builtin's per-turn `PlanDefenses` roll, which
//! belongs to the builtin's own RNG path.

use max_core::enums::{AiStrategy, UnitType};

/// `TaskDefenseReserve::GoalPercent` (`taskdefensereserve.hpp:30`): the reserve aims
/// for this percentage of the build value of the armed enemies it has spotted within
/// its reach of the base.
pub const RESERVE_GOAL_PERCENT: i32 = 50;

/// One rule of a `DefenseManager` — an `AddRule(team, unit_type, weight)` call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReserveRule {
    /// The unit type the manager keeps in reserve.
    pub unit_type: UnitType,
    /// The `RollUnitType` weight of the type.
    pub weight: u16,
}

/// The flattened reserve table of `strategy`, in `AddRule` order.
///
/// `Random` has no arm of its own — the strategy is resolved from the clan before the
/// first turn (`aiplayer.cpp:2249-2275`) — so it returns an empty table.
pub fn rules_for(strategy: AiStrategy) -> Vec<ReserveRule> {
    let mut rules = Vec::new();

    if strategy == AiStrategy::Random {
        return rules;
    }

    let mut add = |unit_type: UnitType, weight: u16| {
        if max_core::production::builder_type(unit_type).is_some() {
            rules.push(ReserveRule { unit_type, weight });
        }
    };

    // DEFENSE_TYPE_BASIC_LAND (`taskdefensereserve.cpp:189-203`).
    add(UnitType::AlienTank, 1);
    add(UnitType::GunTurret, 1);

    if !matches!(
        strategy,
        AiStrategy::Air | AiStrategy::FastAttack | AiStrategy::ScoutHorde
    ) {
        add(UnitType::Tank, 12);
    }

    if strategy == AiStrategy::Espionage {
        add(UnitType::Infiltrator, 4);
    }

    if strategy != AiStrategy::TankHorde {
        add(UnitType::Bomber, 6);
    }

    // DEFENSE_TYPE_ADVANCED_LAND (`:205-216`).
    add(UnitType::AlienAssaultGun, 1);
    add(UnitType::Artillery, 1);
    add(UnitType::MissileLauncher, 1);

    if strategy != AiStrategy::Missiles {
        add(UnitType::AssaultGun, 4);
    }

    if !matches!(strategy, AiStrategy::FastAttack | AiStrategy::ScoutHorde) {
        add(UnitType::RocketLauncher, 5);
        add(UnitType::MissileCrawler, 10);
    }

    // DEFENSE_TYPE_LAND_ANTIAIR (`:218-228`).
    add(UnitType::AntiAir, 1);

    if strategy != AiStrategy::FastAttack {
        add(UnitType::Fighter, 12);
    }

    if strategy != AiStrategy::Air {
        add(UnitType::MobileAntiAir, 6);
    }

    add(UnitType::AlienPlane, 1);

    // DEFENSE_TYPE_SEA_STEALTH (`:230`).
    add(UnitType::Corvette, 12);

    // DEFENSE_TYPE_BASIC_SEA (`:232-246`).
    if !matches!(
        strategy,
        AiStrategy::Air | AiStrategy::FastAttack | AiStrategy::ScoutHorde
    ) {
        if strategy != AiStrategy::TankHorde {
            add(UnitType::Submarine, 6);
        }

        add(UnitType::Gunboat, 6);
    }

    add(UnitType::GunTurret, 1);
    add(UnitType::Juggernaut, 1);

    if !matches!(strategy, AiStrategy::Sea | AiStrategy::TankHorde) {
        add(UnitType::Bomber, 6);
    }

    // DEFENSE_TYPE_ADVANCED_SEA (`:248-250`).
    add(UnitType::MissileCruiser, 20);
    add(UnitType::Artillery, 1);
    add(UnitType::MissileLauncher, 1);

    // DEFENSE_TYPE_SEA_ANTIAIR (`:252-263`).
    add(UnitType::AntiAir, 1);

    if strategy != AiStrategy::Air {
        add(UnitType::Escort, 6);
    }

    if !matches!(
        strategy,
        AiStrategy::Sea | AiStrategy::FastAttack | AiStrategy::ScoutHorde
    ) {
        add(UnitType::Fighter, 12);
    }

    add(UnitType::AlienPlane, 1);

    rules
}
