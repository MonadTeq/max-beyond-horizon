//! Phase 5 — AI combat: assault, target census, reserve (area A.4).
//!
//! Scenarios: an AI base with a spotted enemy facility/army + a passive enemy
//! base → rounds through the core turn machine → `TaskAttack`/`TaskKillUnit`,
//! the reserves the AI gathers and the damage it deals.
//!
//! Oracles: `aiattack.cpp` (`AiAttack_EvaluateAssault`, `AiAttack_UnitSpotted`),
//! `taskattack.cpp` (`AssessEnemyUnits`, `ChooseFirstTarget`),
//! `taskkillunit.cpp`, `taskattackreserve.cpp`, `taskdefensereserve.cpp`.
//!
//! # Visibility
//!
//! `Access_UpdateMapStatus` returns early for `ORDER_IDLE` (`access.cpp:762`),
//! so an idle unit scans nothing; the scenarios put the observer on
//! `ORDER_SENTRY` and recompute the coverage as a landing does
//! (`Access_UpdateVisibilityStatus`). The hidden-enemy scenario keeps the
//! default idle orders, so nothing is spotted and no attack may start.

mod support;

use max_core::ai::TaskKind;
use max_core::enums::{AiStrategy, Opponent, UnitType};
use max_core::geo::Point;
use max_core::team::TeamId;
use support::phase5::{
    defense_reserve_goals, defense_reserve_managers, play_rounds_observed, put_ore, red_base,
    refresh_visibility, sentry, spawn, spot, strategy_state, AiObservation, ROUND_TICKS,
};

/// Builds the standard combat scenario: red base at (8, 8), a green facility
/// inside the base tank's scan (4 cells) and a second green tank far away (the
/// enemy team must keep an army, otherwise the victory check closes the match
/// as soon as the forward units die).
fn combat_scenario() -> (max_core::universe::GameUniverse, max_core::UnitId) {
    let mut state = strategy_state(AiStrategy::TankHorde, Opponent::Average);
    let red = red_base(&mut state, Point::new(8, 8), 500);

    let facility = spawn(
        &mut state,
        UnitType::TrainingHall,
        TeamId::GREEN,
        Point::new(11, 12),
    );
    spawn(
        &mut state,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(36, 36),
    );

    sentry(&mut state, red.tank);
    refresh_visibility(&mut state);

    (state, facility)
}

/// A spotted key facility makes the AI create `TaskAttack` + `TaskKillUnit`
/// (with the unit pool) and actually damage it; the base tank works inside
/// `TaskDefenseReserve`.
#[test]
fn spotted_enemy_facility_triggers_an_attack() {
    let (mut state, facility) = combat_scenario();

    assert_eq!(
        state.snapshot().ai().players[TeamId::RED.0 as usize]
            .spotted_units
            .len(),
        1,
        "the sentry/visibility pass must spot the facility"
    );

    let hits_before = state
        .snapshot()
        .unit(facility)
        .map(|unit| unit.hits)
        .expect("facility alive");
    assert!(hits_before > 0);

    let mut observation = AiObservation::default();
    let (_, over) = play_rounds_observed(&mut state, 2, ROUND_TICKS, TeamId::RED, &mut observation);

    assert!(
        observation.saw_attack_task,
        "the spotted facility must create TaskAttack"
    );
    assert!(
        observation.saw_kill_unit_task,
        "TaskAttack must create a TaskKillUnit for the facility"
    );
    assert!(
        observation.saw_attack_reserve_task,
        "TaskAttackReserve must exist as the attack unit pool"
    );
    assert!(
        observation.max_defense_reserve >= 1,
        "the base tank must be registered in TaskDefenseReserve"
    );

    let hits_after = state.snapshot().unit(facility).map(|unit| unit.hits);
    assert!(
        hits_after.map(|hits| hits < hits_before).unwrap_or(true),
        "the facility must be damaged or destroyed (before {hits_before}, after {hits_after:?})"
    );
    assert!(
        !over || hits_after.is_none(),
        "over={over} hits={hits_after:?}"
    );
}

/// The `TaskAttack` targets the spotted enemy team.
#[test]
fn attack_task_targets_the_enemy_team() {
    use max_core::game::TurnEvent;

    let (mut state, _) = combat_scenario();
    let mut target_team = None;

    for _ in 0..3 {
        state.begin_round();

        while let TurnEvent::Computer(team) | TurnEvent::Human(team) | TurnEvent::Driver(team) =
            state.next_team()
        {
            for _ in 0..ROUND_TICKS {
                state.tick();

                if let Some(task) = state
                    .snapshot()
                    .ai()
                    .task_manager
                    .tasks()
                    .iter()
                    .find(|task| {
                        task.team == TeamId::RED && matches!(task.kind, TaskKind::Attack(_))
                    })
                {
                    if let TaskKind::Attack(attack) = &task.kind {
                        target_team = Some(attack.target_team);
                    }
                }
            }

            support::phase5::close_team_turn(&mut state, team);
        }

        if target_team.is_some() {
            break;
        }
    }

    assert_eq!(
        target_team,
        Some(Some(TeamId::GREEN)),
        "TaskAttack must target the spotted enemy team"
    );
}

/// A spotted sea-side target makes `TaskAttack` narrow `access_flags` to
/// `AIR | SEA` (`TaskAttack::EvaluateLandAttack` → `BeginTurn`,
/// `taskattack.cpp:281-289,811-937`) and request the sea spotter `Escort`
/// instead of the land `Scout` (`TaskAttack::UpdateReconUnit`, `:1157-1200`).
#[test]
fn a_spotted_sea_target_creates_a_sea_attack() {
    use max_core::enums::unit_flags;
    use max_core::game::TurnEvent;

    let mut state = strategy_state(AiStrategy::TankHorde, Opponent::Average);
    let red = red_base(&mut state, Point::new(8, 8), 500);

    // A red naval sentry spots a green facility standing on open water (the
    // water starts outside the 40×40 land square).
    let ship = spawn(
        &mut state,
        UnitType::Corvette,
        TeamId::RED,
        Point::new(45, 45),
    );
    sentry(&mut state, ship);
    sentry(&mut state, red.tank);
    let target = spawn(
        &mut state,
        UnitType::TrainingHall,
        TeamId::GREEN,
        Point::new(48, 45),
    );
    spawn(
        &mut state,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(36, 36),
    );
    refresh_visibility(&mut state);

    assert!(
        state.snapshot().ai().players[TeamId::RED.0 as usize]
            .spotted_units
            .iter()
            .any(|spotted| spotted.unit == Some(target)),
        "the naval sentry must spot the sea-side facility"
    );

    let mut flags = None;
    let mut managed = Vec::new();

    for _ in 0..3 {
        state.begin_round();

        while let TurnEvent::Computer(team) | TurnEvent::Human(team) | TurnEvent::Driver(team) =
            state.next_team()
        {
            for _ in 0..ROUND_TICKS {
                state.tick();

                for task in state.snapshot().ai().task_manager.tasks() {
                    if task.team == TeamId::RED {
                        if let TaskKind::Attack(attack) = &task.kind {
                            flags = Some(attack.access_flags);
                            managed = attack.managed_unit_types.clone();
                        }
                    }
                }
            }

            support::phase5::close_team_turn(&mut state, team);
        }

        if flags.is_some() {
            break;
        }
    }

    assert_eq!(
        flags,
        Some(unit_flags::MOBILE_AIR_UNIT | unit_flags::MOBILE_SEA_UNIT),
        "the sea-side target must narrow the attack to AIR | SEA"
    );
    assert!(
        managed.contains(&UnitType::Escort),
        "the sea branch must request Escort, got {managed:?}"
    );
    assert!(
        !managed.contains(&UnitType::Scout),
        "the sea branch must not request the land spotter"
    );
}

/// Without spotting the AI never attacks: no `TaskAttack`, no
/// `TaskKillUnit`, no damage.
#[test]
fn unspotted_enemy_is_not_attacked() {
    let mut state = strategy_state(AiStrategy::TankHorde, Opponent::Average);
    red_base(&mut state, Point::new(8, 8), 500);

    // Deployed outside every red scan radius (the base tank at (8,13) scans 4
    // cells): `Access_UpdateMapStatus` cannot spot it, and there is no sentry or
    // visibility refresh, so the AI must never see the facility.
    let facility = spawn(
        &mut state,
        UnitType::TrainingHall,
        TeamId::GREEN,
        Point::new(35, 36),
    );
    spawn(
        &mut state,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(36, 36),
    );
    let hits_before = state
        .snapshot()
        .unit(facility)
        .map(|unit| unit.hits)
        .expect("facility alive");

    let mut observation = AiObservation::default();
    let (_, over) = play_rounds_observed(&mut state, 6, ROUND_TICKS, TeamId::RED, &mut observation);

    assert_eq!(observation.max_spotted, 0, "nothing may be spotted");
    assert!(
        !observation.saw_attack_task,
        "an unseen enemy must not create TaskAttack"
    );
    assert!(
        !observation.saw_kill_unit_task,
        "an unseen enemy must not create TaskKillUnit"
    );
    assert_eq!(
        state.snapshot().unit(facility).map(|unit| unit.hits),
        Some(hits_before),
        "the facility must stay undamaged, over={over}"
    );
}

/// A **standing enemy engineer** (an unarmed builder) inside a tank's weapon range is
/// an ordinary target of the built-in AI: `RemindAttack`
/// (`aiplayer.cpp:2550`, `:2563`) → `AiAttack_EvaluateAttack` (`aiattack.cpp:701`) →
/// `AiAttack_SelectTargetToAttack` — and the oracle's kill-task class is any unit,
/// not only an armed one (`TaskKillUnit::TaskKillUnit`, `taskkillunit.cpp:40-55`:
/// an unarmed target keeps `required_damage = 1` and `hits` is not doubled;
/// `AiAttack_GetTargetValue`, `aiattack.cpp:46-66`, reads a type, not a weapon).
///
/// The attack must land in the AI's own turn: the tank is a boxer next to a
/// stationary builder, so the first damage tick is what the owner sees.
#[test]
fn a_standing_enemy_engineer_in_range_is_attacked_in_the_ai_turn() {
    use max_core::enums::{GameStateType, UnitOrder};

    let mut state = strategy_state(AiStrategy::TankHorde, Opponent::Average);
    state.set_game_state(GameStateType::InGame);
    state.set_turn_counter(1);
    state.set_active_turn_team(TeamId::GREEN);

    let tank = spawn(&mut state, UnitType::Tank, TeamId::RED, Point::new(12, 12));
    sentry(&mut state, tank);
    let engineer = spawn(
        &mut state,
        UnitType::Engineer,
        TeamId::GREEN,
        Point::new(15, 12),
    );
    // The enemy team keeps a combat unit (the victory check is not the subject here).
    spawn(
        &mut state,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(36, 36),
    );
    refresh_visibility(&mut state);

    assert!(
        state.snapshot().ai().players[TeamId::RED.0 as usize]
            .spotted_units
            .iter()
            .any(|spotted| spotted.unit == Some(engineer)),
        "the sentry/visibility pass must spot the standing engineer"
    );

    let hits_before = state
        .snapshot()
        .unit(engineer)
        .map(|unit| unit.hits)
        .expect("engineer alive");
    assert!(hits_before > 0);

    // RED's turn, driven exactly as `GameManager_TeamTurnTurnBased` drives it.
    state.set_active_turn_team(TeamId::RED);
    state.ai_begin_turn(TeamId::RED);

    let mut attacked = false;
    let mut hits_after = Some(hits_before);

    for _ in 0..200 {
        state.tick();

        let tank_info = state.snapshot().unit(tank).cloned();
        attacked |= tank_info
            .as_ref()
            .is_some_and(|unit| unit.orders == UnitOrder::MoveToAttack);

        hits_after = state.snapshot().unit(engineer).map(|unit| unit.hits);

        if hits_after.map(|hits| hits < hits_before).unwrap_or(true) {
            break;
        }
    }

    assert!(
        attacked,
        "the AI must put the tank on ORDER_MOVE_TO_ATTACK against the standing engineer"
    );
    assert!(
        hits_after.map(|hits| hits < hits_before).unwrap_or(true),
        "the standing engineer must take damage in the AI's turn (before {hits_before}, \
         after {hits_after:?})"
    );
}

/// `TaskDefenseReserve` accumulates the mobile army of the base, but only up to its
/// **asset budget**: `DefenseManager::IsUnitUsable` accepts a mobile unit only while
/// `asset_value < asset_value_goal` (`defense_manager.cpp:51-67`) and the ctor starts
/// the goal at 1, so the first armed unit joins and the rest wait for
/// `PlanDefenses`. This test pins the oracle rule: without a spotted threat the
/// budget stays 0 and the reserve keeps the single unit it accepted.
#[test]
fn defense_reserve_accumulates_the_base_army() {
    let (mut state, _) = combat_scenario();

    for site in [Point::new(8, 15), Point::new(10, 16)] {
        spawn(&mut state, UnitType::Tank, TeamId::RED, site);
        let tank = state
            .snapshot()
            .unit_ids_in_order()
            .into_iter()
            .find(|id| {
                state
                    .snapshot()
                    .unit(*id)
                    .is_some_and(|unit| unit.team == TeamId::RED && unit.grid == site)
            })
            .expect("new tank");
        sentry(&mut state, tank);
    }

    let mut observation = AiObservation::default();
    let (_, over) = play_rounds_observed(&mut state, 2, ROUND_TICKS, TeamId::RED, &mut observation);
    assert!(!over);

    assert!(
        observation.max_defense_reserve >= 1,
        "the reserve must hold the unit it accepted under its budget, got {}",
        observation.max_defense_reserve
    );

    // The spotted facility is unarmed, so `PlanDefenses` sizes nothing: the land
    // managers are filled to a goal of 0. A manager whose rule table is empty
    // (`LAND_STEALTH`) or that is not planned at all — the base has no building, so
    // the air/sea budget is not computed — keeps the ctor value of 1.
    let goals = defense_reserve_goals(&state, TeamId::RED);
    assert_eq!(
        (goals[0], goals[1]),
        (0, 0),
        "an unarmed sighting must not size the land reserve, got {goals:?}"
    );
}

/// The `Missiles` strategy keeps its missile line in the defense reserve
/// (`taskdefensereserve.cpp:205-216`): the missile units are the advanced-land
/// rules and the `AssaultGun` ×4 is the one rule the strategy drops, so a missile
/// unit joins `DEFENSE_TYPE_ADVANCED_LAND`.
#[test]
fn the_missiles_reserve_holds_a_missile_unit() {
    let mut state = strategy_state(AiStrategy::Missiles, Opponent::Average);

    // A bare red base: the constructor (the builder the AI needs) and one missile
    // crawler — the signature unit of the strategy.
    put_ore(&mut state, Point::new(10, 9), 20);
    let constructor = spawn(
        &mut state,
        UnitType::Constructor,
        TeamId::RED,
        Point::new(8, 8),
    );
    state.unit_mut(constructor).expect("constructor").storage = 60;
    let crawler = spawn(
        &mut state,
        UnitType::MissileCrawler,
        TeamId::RED,
        Point::new(8, 13),
    );
    sentry(&mut state, crawler);
    state
        .team_units_mut(TeamId::RED)
        .expect("RED economy")
        .set_gold(500);

    // The enemy keeps an armed unit, so the victory check does not close the match.
    spawn(
        &mut state,
        UnitType::TrainingHall,
        TeamId::GREEN,
        Point::new(35, 36),
    );
    spawn(
        &mut state,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(36, 36),
    );
    refresh_visibility(&mut state);

    let mut observation = AiObservation::default();
    let (_, over) = play_rounds_observed(&mut state, 1, ROUND_TICKS, TeamId::RED, &mut observation);
    assert!(!over);

    let managers = defense_reserve_managers(&state, TeamId::RED);
    assert_eq!(managers.len(), 8, "the reserve has the eight managers");

    let advanced_land = &managers[1];
    assert!(
        advanced_land.0.contains(&crawler),
        "the missile crawler must join the advanced land reserve, got {:?}",
        managers
            .iter()
            .map(|manager| manager.0.clone())
            .collect::<Vec<_>>()
    );

    assert!(
        !managers[0].0.contains(&crawler),
        "the missile units do not belong to the basic land manager"
    );
}

/// The reserve quota follows the spotted threat: `GoalPercent` (50) of the build
/// value of the armed enemies within reach of the team's buildings, split in
/// halves between the basic and the advanced manager
/// (`taskdefensereserve.cpp:350-415`). Three spotted tanks must size a bigger
/// reserve than one.
#[test]
fn the_reserve_quota_grows_with_the_spotted_threat() {
    fn basic_land_goal(tanks: usize) -> (i32, i32) {
        let mut state = strategy_state(AiStrategy::CombinedArms, Opponent::Average);

        // The red base: a factory (the stationary cell the threat is measured
        // from), a constructor, a sentry tank and the treasury.
        spawn(
            &mut state,
            UnitType::HeavyVehiclePlant,
            TeamId::RED,
            Point::new(8, 8),
        );
        let constructor = spawn(
            &mut state,
            UnitType::Constructor,
            TeamId::RED,
            Point::new(8, 12),
        );
        state.unit_mut(constructor).expect("constructor").storage = 60;
        let sentry_tank = spawn(&mut state, UnitType::Tank, TeamId::RED, Point::new(8, 13));
        sentry(&mut state, sentry_tank);
        state
            .team_units_mut(TeamId::RED)
            .expect("RED economy")
            .set_gold(500);

        // The enemy: a key facility far away plus the threat tanks next to the base.
        spawn(
            &mut state,
            UnitType::TrainingHall,
            TeamId::GREEN,
            Point::new(35, 36),
        );
        spawn(
            &mut state,
            UnitType::Tank,
            TeamId::GREEN,
            Point::new(36, 36),
        );

        for index in 0..tanks {
            // Inside `2 * AiAttack_GetReach` of the factory: the threat radius of
            // `TaskDefenseReserve_GetBaseThreat` (`taskdefensereserve.cpp:120`).
            let site = [Point::new(10, 9), Point::new(11, 9), Point::new(10, 10)][index];
            let threat = spawn(&mut state, UnitType::Tank, TeamId::GREEN, site);
            spot(&mut state, threat, TeamId::RED);
        }

        refresh_visibility(&mut state);

        let mut observation = AiObservation::default();
        let (_, over) =
            play_rounds_observed(&mut state, 1, ROUND_TICKS, TeamId::RED, &mut observation);
        assert!(!over);

        let spotted = state.snapshot().ai().players[TeamId::RED.0 as usize]
            .spotted_units
            .len();

        let goals = defense_reserve_goals(&state, TeamId::RED);
        assert_eq!(
            goals.len(),
            8,
            "the reserve has the eight managers; goals {goals:?}, spotted {spotted}"
        );
        assert_eq!(
            spotted, tanks,
            "every threat tank must be spotted before the reserve sizes itself"
        );

        (goals[0], goals[1])
    }

    let (one_basic, one_advanced) = basic_land_goal(1);
    let (three_basic, three_advanced) = basic_land_goal(3);

    assert!(
        one_basic > 0 && one_advanced > 0,
        "a spotted tank must size the land reserve: basic {one_basic}, advanced {one_advanced}"
    );
    assert!(
        three_basic > one_basic && three_advanced > one_advanced,
        "the quota must grow with the threat: basic {one_basic} -> {three_basic}, \
         advanced {one_advanced} -> {three_advanced}"
    );
}
