//! Unit tests of the defense reserve: the per-strategy rule table, the base
//! distance transform, the water-adjacency ring and the quota of `PlanDefenses`.
//!
//! The scenarios that drive the reserve through the turn machine are the
//! integration tests (`tests/phase5_ai_combat.rs`); these tests cover the pure
//! functions of the module, exactly as `taskdefensereserve.cpp:184-264,301-418`
//! defines them.

use super::*;
use crate::enums::{AiStrategy, Surface, TeamClan};

/// A red computer state with the strategy under test.
fn state(strategy: AiStrategy) -> GameState {
    let mut state = GameState::new();
    state.play_mode = crate::enums::PlayMode::TurnBased;
    state.teams[0].team_type = crate::team::TeamKind::Computer;
    state.team_units[0] = crate::team::TeamUnits::with_clan(TeamClan::Random);
    state.ai.settings.opponent = Opponent::Average as u8;
    state.ai.players[0].init(state.ai.settings.opponent);
    state.ai.players[0].strategy = strategy;

    state
}

/// The `(unit_type, weight)` rules of one manager, in `AddRule` order.
fn rules(managers: &[DefenseManager], index: usize) -> Vec<(UnitType, i32)> {
    managers[index]
        .weight_table
        .entries()
        .iter()
        .filter_map(|entry| {
            entry
                .unit_type
                .map(|unit_type| (unit_type, i32::from(entry.weight)))
        })
        .collect()
}

/// The rules of one manager of the strategy.
fn rules_of(strategy: AiStrategy, index: usize) -> Vec<(UnitType, i32)> {
    let state = state(strategy);

    rules(&defense_reserve_new(&state, TeamId::RED), index)
}

fn weight_of(rules: &[(UnitType, i32)], unit_type: UnitType) -> i32 {
    rules
        .iter()
        .find(|(candidate, _)| *candidate == unit_type)
        .map(|(_, weight)| *weight)
        .unwrap_or(0)
}

/// `taskdefensereserve.cpp:184-264`: the `Missiles` strategy keeps the missile
/// line in the advanced land reserve — `MissileCrawler` ×10 (its signature unit),
/// `RocketLauncher` ×5 and the stationary `MissileLauncher` ×1 — and it is the one
/// strategy that drops the `AssaultGun` ×4.
#[test]
fn missiles_reserve_keeps_the_missile_line() {
    let advanced = rules_of(AiStrategy::Missiles, DEFENSE_TYPE_ADVANCED_LAND);

    assert_eq!(weight_of(&advanced, UnitType::MissileCrawler), 10);
    assert_eq!(weight_of(&advanced, UnitType::RocketLauncher), 5);
    assert_eq!(weight_of(&advanced, UnitType::MissileLauncher), 1);
    assert_eq!(
        weight_of(&advanced, UnitType::AssaultGun),
        0,
        "the oracle adds AssaultGun x4 only for a strategy other than Missiles"
    );

    // The basic land pool is untouched by the missile strategy: the tank x12 and
    // the bomber x6 are still there.
    let basic = rules_of(AiStrategy::Missiles, DEFENSE_TYPE_BASIC_LAND);
    assert_eq!(weight_of(&basic, UnitType::Tank), 12);
    assert_eq!(weight_of(&basic, UnitType::Bomber), 6);
}

/// Every other strategy keeps the `AssaultGun` ×4 of `taskdefensereserve.cpp:209-211`.
#[test]
fn every_other_strategy_keeps_the_assault_gun() {
    for strategy in [
        AiStrategy::Defensive,
        AiStrategy::Air,
        AiStrategy::Sea,
        AiStrategy::ScoutHorde,
        AiStrategy::TankHorde,
        AiStrategy::FastAttack,
        AiStrategy::CombinedArms,
        AiStrategy::Espionage,
    ] {
        let advanced = rules_of(strategy, DEFENSE_TYPE_ADVANCED_LAND);

        assert_eq!(
            weight_of(&advanced, UnitType::AssaultGun),
            4,
            "{strategy:?} must keep AssaultGun x4"
        );
    }
}

/// The per-strategy exclusions of `taskdefensereserve.cpp:192-261`.
#[test]
fn the_strategy_exclusions_match_the_oracle() {
    // Air: no tank, no mobile anti-air, no submarine/gunboat, no escort.
    let air_basic = rules_of(AiStrategy::Air, DEFENSE_TYPE_BASIC_LAND);
    let air_antiair = rules_of(AiStrategy::Air, DEFENSE_TYPE_LAND_ANTIAIR);
    let air_sea = rules_of(AiStrategy::Air, DEFENSE_TYPE_BASIC_SEA);
    let air_sea_antiair = rules_of(AiStrategy::Air, DEFENSE_TYPE_SEA_ANTIAIR);

    assert_eq!(weight_of(&air_basic, UnitType::Tank), 0);
    assert_eq!(weight_of(&air_basic, UnitType::Bomber), 6);
    assert_eq!(weight_of(&air_antiair, UnitType::Fighter), 12);
    assert_eq!(weight_of(&air_antiair, UnitType::MobileAntiAir), 0);
    assert_eq!(weight_of(&air_sea, UnitType::Submarine), 0);
    assert_eq!(weight_of(&air_sea, UnitType::Gunboat), 0);
    assert_eq!(weight_of(&air_sea, UnitType::Bomber), 6);
    assert_eq!(weight_of(&air_sea_antiair, UnitType::Escort), 0);
    assert_eq!(weight_of(&air_sea_antiair, UnitType::Fighter), 12);

    // FastAttack: no tank, no rocket launcher/missile crawler, no fighter in
    // either anti-air pool, no submarine/gunboat.
    let fast_basic = rules_of(AiStrategy::FastAttack, DEFENSE_TYPE_BASIC_LAND);
    let fast_advanced = rules_of(AiStrategy::FastAttack, DEFENSE_TYPE_ADVANCED_LAND);
    let fast_antiair = rules_of(AiStrategy::FastAttack, DEFENSE_TYPE_LAND_ANTIAIR);
    let fast_sea_antiair = rules_of(AiStrategy::FastAttack, DEFENSE_TYPE_SEA_ANTIAIR);

    assert_eq!(weight_of(&fast_basic, UnitType::Tank), 0);
    assert_eq!(weight_of(&fast_advanced, UnitType::RocketLauncher), 0);
    assert_eq!(weight_of(&fast_advanced, UnitType::MissileCrawler), 0);
    assert_eq!(weight_of(&fast_advanced, UnitType::AssaultGun), 4);
    assert_eq!(weight_of(&fast_antiair, UnitType::Fighter), 0);
    assert_eq!(weight_of(&fast_antiair, UnitType::MobileAntiAir), 6);
    assert_eq!(weight_of(&fast_sea_antiair, UnitType::Fighter), 0);

    // TankHorde: no bomber in the land pool, no submarine; the gunboat stays.
    let tank_basic = rules_of(AiStrategy::TankHorde, DEFENSE_TYPE_BASIC_LAND);
    let tank_sea = rules_of(AiStrategy::TankHorde, DEFENSE_TYPE_BASIC_SEA);

    assert_eq!(weight_of(&tank_basic, UnitType::Tank), 12);
    assert_eq!(weight_of(&tank_basic, UnitType::Bomber), 0);
    assert_eq!(weight_of(&tank_sea, UnitType::Submarine), 0);
    assert_eq!(weight_of(&tank_sea, UnitType::Gunboat), 6);
    assert_eq!(weight_of(&tank_sea, UnitType::Bomber), 0);

    // Sea: no bomber in the basic sea pool, no fighter in the sea anti-air pool.
    let sea = rules_of(AiStrategy::Sea, DEFENSE_TYPE_BASIC_SEA);
    let sea_antiair = rules_of(AiStrategy::Sea, DEFENSE_TYPE_SEA_ANTIAIR);

    assert_eq!(weight_of(&sea, UnitType::Bomber), 0);
    assert_eq!(weight_of(&sea, UnitType::Submarine), 6);
    assert_eq!(weight_of(&sea_antiair, UnitType::Fighter), 0);
    assert_eq!(weight_of(&sea_antiair, UnitType::Escort), 6);

    // Espionage: the infiltrator x4 joins the basic land pool.
    let espionage = rules_of(AiStrategy::Espionage, DEFENSE_TYPE_BASIC_LAND);
    assert_eq!(weight_of(&espionage, UnitType::Infiltrator), 4);

    // ScoutHorde: the same exclusions as FastAttack minus the fighter rule.
    let scout_antiair = rules_of(AiStrategy::ScoutHorde, DEFENSE_TYPE_LAND_ANTIAIR);
    assert_eq!(weight_of(&scout_antiair, UnitType::Fighter), 12);
    assert_eq!(weight_of(&scout_antiair, UnitType::MobileAntiAir), 6);
}

/// A type the build menu cannot build is not added (`WeightTable::Add`'s
/// `Builder_IsBuildable` test): the alien types of the rule table never show up.
#[test]
fn unbuildable_types_are_not_added() {
    let managers = defense_reserve_new(&state(AiStrategy::CombinedArms), TeamId::RED);

    for index in 0..TASK_DEFENSE_MANAGER_COUNT {
        for (unit_type, _) in rules(&managers, index) {
            assert!(
                crate::production::builder_type(unit_type).is_some(),
                "{unit_type:?} has no builder but was added to manager {index}"
            );
        }
    }

    assert_eq!(
        weight_of(
            &rules(&managers, DEFENSE_TYPE_BASIC_LAND),
            UnitType::AlienTank
        ),
        0
    );
}

/// `TaskDefenseReserve_GetBaseDistances` (`taskdefensereserve.cpp:49`): zero on the
/// team's stationary units, an orthogonal step costs 2 and a diagonal one 3.
#[test]
fn base_distance_transform_uses_the_oracle_steps() {
    let mut state = state(AiStrategy::CombinedArms);
    let building = state
        .spawn_unit(UnitType::MiningStation, TeamId::RED, Point::new(10, 10), 0)
        .expect("building");
    assert!(state.unit(building).is_some());

    let distances = base_distances(&state, TeamId::RED);

    let at = |x: i32, y: i32| distances[(x * i32::from(MAP_HEIGHT) + y) as usize];

    assert_eq!(at(10, 10), 0);
    assert_eq!(at(11, 10), 2);
    assert_eq!(at(10, 9), 2);
    assert_eq!(at(11, 11), 3);
    assert_eq!(at(17, 10), 14);
}

/// `TaskDefenseReserve::IsAdjacentToWater` (`taskdefensereserve.cpp:128`): the ring
/// around a 2×2 building footprint and around a single mobile unit.
#[test]
fn water_adjacency_traces_the_footprint_ring() {
    let mut state = state(AiStrategy::CombinedArms);
    // Land everywhere, one water cell east of the building's footprint.
    for y in 0..12 {
        for x in 0..16 {
            state.map.surface.set(x, y, Surface::LAND);
        }
    }
    state.map.surface.set(12, 10, Surface::WATER);

    let building = state
        .spawn_unit(UnitType::MiningStation, TeamId::RED, Point::new(10, 10), 0)
        .expect("building");
    let building = state.unit(building).expect("building").clone();

    assert!(is_adjacent_to_water(&state, &building));

    // A mobile unit at the same cell has a 1×1 ring: the water cell at (12,10) is
    // two cells away, so the east neighbour (11,10) is land.
    let mobile = state
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("tank");
    let mobile = state.unit(mobile).expect("tank").clone();

    assert!(!is_adjacent_to_water(&state, &mobile));

    // Water next to the single-cell ring is seen.
    state.map.surface.set(11, 10, Surface::WATER);
    assert!(is_adjacent_to_water(&state, &mobile));
}

/// `DefenseManager::PlanDefenses` (`defense_manager.cpp:151`): a bigger asset goal
/// plans more units. This is the quota rule the owner asked to test: the threat
/// value (`GoalPercent` of the spotted enemy build value) is the goal, so a bigger
/// threat must grow the reserve quota.
#[test]
fn the_planned_quota_grows_with_the_asset_goal() {
    let mut world = state(AiStrategy::CombinedArms);
    world.rng.set_seed(0x5EED);

    // One production slot per plant type, freely available.
    let mut counts = vec![100i32; UNIT_END as usize];

    let mut small = DefenseManager::new();
    small.add_rule(TeamId::RED, UnitType::Tank, 12);

    let mut large = DefenseManager::new();
    large.add_rule(TeamId::RED, UnitType::Tank, 12);

    let mut small_requested = Vec::new();
    plan_defenses(
        &mut small,
        100,
        TeamId::RED,
        &mut world,
        &mut counts,
        &mut small_requested,
    );

    let mut large_requested = Vec::new();
    plan_defenses(
        &mut large,
        400,
        TeamId::RED,
        &mut world,
        &mut counts,
        &mut large_requested,
    );

    assert!(
        !small_requested.is_empty(),
        "a threat must plan at least one unit"
    );
    assert!(
        large_requested.len() > small_requested.len(),
        "the reserve quota must grow with the threat: {} vs {}",
        small_requested.len(),
        large_requested.len()
    );

    for unit_type in small_requested.iter().chain(large_requested.iter()) {
        assert_eq!(*unit_type, UnitType::Tank);
    }

    // The goal of the manager is the goal it was planned to, and the planned types
    // are its outstanding needs (they are drained by `AddUnit`).
    assert_eq!(small.asset_value_goal, 100);
    assert_eq!(large.asset_value_goal, 400);
    assert_eq!(small.unit_types.len(), small_requested.len());
}

/// The reserve's recruitment is the oracle's indirect handover: `BeginTurn`
/// schedules only the turn-end pass (`taskdefensereserve.cpp:295-299`), and an
/// available unit reaches the pool through `TaskManager::FindTaskForUnit`
/// (`task_manager.cpp:430`) because its type is in a manager weight table and
/// the pool is under budget (`defense_manager.cpp:51-67`). A type outside every
/// weight table is not recruited by the same handover.
#[test]
fn begin_turn_does_not_recruit_and_the_handover_enforces_the_weight_table() {
    let mut world = state(AiStrategy::CombinedArms);
    let tank = world
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("tank");
    let scout = world
        .spawn_unit(UnitType::Scout, TeamId::RED, Point::new(11, 10), 0)
        .expect("scout");

    // Full ammo: `FindTaskForUnit` would otherwise divert the units to a reload
    // task before it offers them to the reserve.
    for unit_id in [tank, scout] {
        let rounds = world
            .unit(unit_id)
            .expect("unit")
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_ROUNDS);
        world.unit_mut(unit_id).expect("unit").ammo = rounds as u8;
    }

    world.with_task_manager(|tm, world| {
        let kind = TaskKind::DefenseReserve {
            managers: defense_reserve_new(world, TeamId::RED),
            site: Point::new(10, 10),
        };
        let task_id = tm.append_task(
            world,
            crate::ai::task::Task::new(
                0,
                TeamId::RED,
                None,
                crate::ai::task::TASK_PRIORITY_DEFENSE_RESERVE,
                kind,
            ),
        );

        // `TaskDefenseReserve::BeginTurn`: only `RemindTurnEnd`, no direct recruit.
        tm.task_begin_turn(world, task_id);
        let reserved = match &tm.task(task_id).expect("reserve").kind {
            kind @ TaskKind::DefenseReserve { .. } => defense_reserve_units(kind),
            _ => panic!("reserve"),
        };
        assert!(
            reserved.is_empty(),
            "BeginTurn must not recruit by scanning units, got {reserved:?}"
        );

        // The oracle handover: `RemindAvailable` → `FindTaskForUnit` →
        // `TaskDefenseReserve::AddUnit` through `DefenseManager::IsUnitUsable`.
        tm.find_task_for_unit(world, tank);
        assert_eq!(tm.unit_task(tank), Some(task_id));
        let reserved = match &tm.task(task_id).expect("reserve").kind {
            kind @ TaskKind::DefenseReserve { .. } => defense_reserve_units(kind),
            _ => panic!("reserve"),
        };
        assert!(reserved.contains(&tank), "the handover must place the tank");

        // `Scout` is in no `DefenseManager` weight table of the strategy.
        tm.find_task_for_unit(world, scout);
        assert_eq!(tm.unit_task(scout), None);
        let reserved = match &tm.task(task_id).expect("reserve").kind {
            kind @ TaskKind::DefenseReserve { .. } => defense_reserve_units(kind),
            _ => panic!("reserve"),
        };
        assert!(
            !reserved.contains(&scout),
            "a type outside the weight table must not join the reserve"
        );
    });
}

/// `DefenseManager::IsUnitUsable` (`defense_manager.cpp:51`): a type outside the
/// rule table is rejected, a full pool rejects a mobile unit but still takes a
/// stationary one.
#[test]
fn the_pool_filter_follows_the_weight_and_the_budget() {
    let mut manager = DefenseManager::new();
    manager.add_rule(TeamId::RED, UnitType::Tank, 12);
    manager.add_rule(TeamId::RED, UnitType::GunTurret, 1);

    let mut tank = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(1));
    tank.speed = 4;
    let mut scout = UnitInfo::new(UnitType::Scout, TeamId::RED, UnitId(2));
    scout.speed = 6;
    let turret = UnitInfo::new(UnitType::GunTurret, TeamId::RED, UnitId(3));

    assert!(manager.is_unit_usable(&tank));
    assert!(!manager.is_unit_usable(&scout), "the scout has no rule");
    assert!(manager.is_unit_usable(&turret));

    manager.asset_value_goal = 1;
    manager.asset_value = 10;

    assert!(
        !manager.is_unit_usable(&tank),
        "a mobile unit does not join a full pool"
    );
    assert!(
        manager.is_unit_usable(&turret),
        "a stationary unit always joins the defense"
    );
}
