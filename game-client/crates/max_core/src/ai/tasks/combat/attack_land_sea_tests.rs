//! Unit tests for `TaskAttack::EvaluateLandAttack` (`taskattack.cpp:811`)
//! and the `BeginTurn` land/sea switch (`taskattack.cpp:281-289`).

use super::*;
use crate::ai::tasks::{AttackState, KillUnitState};
use crate::enums::{Opponent, PlayMode, Surface, TeamClan};
use crate::game::GameState;
use crate::geo::Point;
use crate::rng::Randomizer;
use crate::team::{TeamId, TeamKind, TeamUnits};

fn state() -> GameState {
    let mut state = GameState::new();
    state.play_mode = PlayMode::TurnBased;
    state.teams[0].team_type = TeamKind::Computer;
    state.teams[1].team_type = TeamKind::Computer;
    state.team_units[0] = TeamUnits::with_clan(TeamClan::Random);
    state.team_units[1] = TeamUnits::with_clan(TeamClan::Random);
    state.ai.settings.opponent = Opponent::Average as u8;
    state.ai.players[0].init(state.ai.settings.opponent);
    state.ai.players[1].init(state.ai.settings.opponent);
    state
}

fn fill_surface(world: &mut GameState, surface: Surface) {
    for y in 0..crate::geo::MAP_HEIGHT {
        for x in 0..crate::geo::MAP_WIDTH {
            world.map.surface.set(x, y, surface);
        }
    }
}

fn set_land_rect(world: &mut GameState, x0: i16, y0: i16, x1: i16, y1: i16) {
    for y in y0..y1 {
        for x in x0..x1 {
            world.map.surface.set(x, y, Surface::LAND);
        }
    }
}

fn spawn(world: &mut GameState, unit_type: UnitType, team: TeamId, grid: Point) -> UnitId {
    world.spawn_unit(unit_type, team, grid, 0).expect("unit")
}

fn spot(world: &mut GameState, unit: UnitId, team: TeamId) {
    let mut info = world.unit(unit).expect("unit").clone();
    info.set_visible_to_team(team, true);
    world.write_unit(unit, info);
    crate::ai::ai_unit_spotted(world, unit, team);
}

/// Builds an attack state that targets `target` and calls
/// `attack_evaluate_land_attack` directly.
fn evaluate(world: &mut GameState, target: UnitId) -> bool {
    let target_info = world.unit(target).expect("target").clone();
    let team = TeamId::RED;

    world.with_task_manager(|tm, world| {
        let mut kill = KillUnitState::default();
        kill.spotted_unit = Some(0);
        kill.target_position = target_info.grid;
        kill.target_type = Some(target_info.unit_type);
        kill.required_damage = 1;

        let kill_id = tm.append_task(
            world,
            crate::ai::Task::new(
                0,
                team,
                None,
                crate::ai::TASK_PRIORITY_ATTACK_DEFAULT,
                TaskKind::KillUnit(Box::new(kill)),
            ),
        );

        let attack_state = AttackState {
            target_team: Some(TeamId::GREEN),
            primary_targets: vec![kill_id],
            secondary_targets: vec![kill_id],
            kill_unit_task: Some(kill_id),
            ..AttackState::default()
        };
        let header = crate::ai::TaskHeader {
            id: 0,
            team,
            base_priority: crate::ai::TASK_PRIORITY_ATTACK_DEFAULT,
            parent: None,
            needs_processing: true,
        };
        let ctx = crate::ai::TaskCtx::new(tm, world);

        attack_evaluate_land_attack(&ctx, header, &attack_state)
    })
}

/// Builds a normal attack task on the first spotted enemy and runs its first
/// `BeginTurn`.
fn begin_attack(world: &mut GameState, site: Point) -> AttackState {
    world.with_task_manager(|tm, world| {
        let attack_id = tm.append_task(
            world,
            crate::ai::Task::new(
                0,
                TeamId::RED,
                None,
                crate::ai::TASK_PRIORITY_ATTACK_DEFAULT,
                TaskKind::attack(TeamId::GREEN, site, Some(0)),
            ),
        );

        tm.task_begin_turn(world, attack_id);

        match &tm.task(attack_id).expect("attack").kind {
            TaskKind::Attack(state) => state.as_ref().clone(),
            _ => panic!("attack"),
        }
    })
}

/// Calls `BeginTurn` on an attack whose kill task already exists and whose
/// state was prepared (`op_state`, `access_flags`) by the test. This isolates
/// the 1/21 re-decision from the first-turn `ATTACK_STATE_INIT` path.
fn begin_prepared_attack(
    world: &mut GameState,
    target: UnitId,
    seed: u32,
    flags: u32,
) -> AttackState {
    let target_info = world.unit(target).expect("target").clone();
    let team = TeamId::RED;

    world.with_task_manager(|tm, world| {
        let mut kill = KillUnitState::default();
        kill.spotted_unit = Some(0);
        kill.target_position = target_info.grid;
        kill.target_type = Some(target_info.unit_type);
        kill.required_damage = 1;

        let kill_id = tm.append_task(
            world,
            crate::ai::Task::new(
                0,
                team,
                None,
                crate::ai::TASK_PRIORITY_ATTACK_DEFAULT,
                TaskKind::KillUnit(Box::new(kill)),
            ),
        );

        // Appending runs `TaskAttack::Init`, which sets `access_flags` to all
        // three domains; overwrite the prepared state afterwards.
        let attack_id = tm.append_task(
            world,
            crate::ai::Task::new(
                0,
                team,
                None,
                crate::ai::TASK_PRIORITY_ATTACK_DEFAULT,
                TaskKind::attack(TeamId::GREEN, target_info.grid, Some(0)),
            ),
        );

        if let TaskKind::Attack(state) = &mut tm.task_mut(attack_id).expect("attack").kind {
            state.primary_targets = vec![kill_id];
            state.secondary_targets = vec![kill_id];
            state.kill_unit_task = Some(kill_id);
            state.op_state = attack_state::WAIT;
            state.access_flags = flags;
        }

        world.rng = Randomizer::new(seed);
        tm.task_begin_turn(world, attack_id);

        match &tm.task(attack_id).expect("attack").kind {
            TaskKind::Attack(state) => state.as_ref().clone(),
            _ => panic!("attack"),
        }
    })
}

fn seed_with_roll_zero(want_zero: bool) -> u32 {
    let mut seed = 0u32;

    loop {
        let mut rng = Randomizer::new(seed);

        if (rng.generate_i32(21) == 0) == want_zero {
            return seed;
        }

        seed += 1;
    }
}

/// A target with no positive-weight sea-mobile type is attacked by land
/// without any flood (`EvaluateLandAttack` early return).
#[test]
fn target_without_sea_composition_is_a_land_attack() {
    let mut world = state();
    fill_surface(&mut world, Surface::LAND);
    let target = spawn(
        &mut world,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(10, 10),
    );
    spot(&mut world, target, TeamId::RED);

    assert!(evaluate(&mut world, target));
}

/// A sea target on open water with a recruitable sea unit and no land units
/// yields a sea attack.
#[test]
fn sea_units_without_land_units_are_a_sea_attack() {
    let mut world = state();
    fill_surface(&mut world, Surface::WATER);
    spawn(
        &mut world,
        UnitType::Corvette,
        TeamId::RED,
        Point::new(5, 5),
    );
    let target = spawn(
        &mut world,
        UnitType::Escort,
        TeamId::GREEN,
        Point::new(10, 10),
    );
    spot(&mut world, target, TeamId::RED);

    assert!(
        !evaluate(&mut world, target),
        "a recruitable corvette must outvote the absent land units"
    );
}

/// A land target near the coast has sea composition, but the recruitable land
/// units on the target's land component are worth more than the sea units.
#[test]
fn land_units_outweigh_sea_units_on_a_coastal_target() {
    let mut world = state();
    fill_surface(&mut world, Surface::WATER);
    set_land_rect(&mut world, 0, 0, 15, 40);

    let target = spawn(
        &mut world,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(10, 10),
    );
    for position in [Point::new(5, 5), Point::new(6, 5), Point::new(7, 5)] {
        spawn(&mut world, UnitType::Tank, TeamId::RED, position);
    }
    spawn(
        &mut world,
        UnitType::Gunboat,
        TeamId::RED,
        Point::new(16, 10),
    );
    spot(&mut world, target, TeamId::RED);

    // The fixture relies on the base ATTRIB_TURNS of Tank (4) and Gunboat (8):
    // three tanks are worth 12, one gunboat 8.
    let land_worth: i32 = 3 * 4;
    let sea_worth: i32 = 8;
    assert!(land_worth > sea_worth);

    assert!(evaluate(&mut world, target));
}

/// With no recruitable mobile unit, an own `LANDPLT` on the target's land
/// component decides for land.
#[test]
fn land_plant_on_the_target_component_decides_for_land() {
    let mut world = state();
    fill_surface(&mut world, Surface::WATER);
    set_land_rect(&mut world, 0, 0, 12, 40);

    let target = spawn(
        &mut world,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(10, 10),
    );
    spawn(
        &mut world,
        UnitType::HeavyVehiclePlant,
        TeamId::RED,
        Point::new(5, 5),
    );
    spot(&mut world, target, TeamId::RED);

    assert!(evaluate(&mut world, target));
}

/// A `LANDPLT` on another land component does not decide for land.
#[test]
fn land_plant_off_the_target_component_keeps_the_sea_attack() {
    let mut world = state();
    fill_surface(&mut world, Surface::WATER);
    set_land_rect(&mut world, 0, 0, 12, 40);
    set_land_rect(&mut world, 20, 0, 32, 40);

    let target = spawn(
        &mut world,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(10, 10),
    );
    spawn(
        &mut world,
        UnitType::HeavyVehiclePlant,
        TeamId::RED,
        Point::new(25, 10),
    );
    spot(&mut world, target, TeamId::RED);

    assert!(!evaluate(&mut world, target));
}

/// Without a `LANDPLT`, any own stationary unit on the target's land component
/// decides for land.
#[test]
fn own_stationary_unit_on_the_target_component_decides_for_land() {
    let mut world = state();
    fill_surface(&mut world, Surface::WATER);
    set_land_rect(&mut world, 0, 0, 12, 40);

    let target = spawn(
        &mut world,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(10, 10),
    );
    spawn(
        &mut world,
        UnitType::PowerStation,
        TeamId::RED,
        Point::new(5, 5),
    );
    spot(&mut world, target, TeamId::RED);

    assert!(evaluate(&mut world, target));
}

/// Without any primary target the oracle defaults to a land attack.
#[test]
fn no_primary_target_is_a_land_attack() {
    let mut world = state();
    let state = AttackState::default();

    let result = world.with_task_manager(|tm, world| {
        let header = crate::ai::TaskHeader {
            id: 0,
            team: TeamId::RED,
            base_priority: crate::ai::TASK_PRIORITY_ATTACK_DEFAULT,
            parent: None,
            needs_processing: true,
        };
        let ctx = crate::ai::TaskCtx::new(tm, world);

        attack_evaluate_land_attack(&ctx, header, &state)
    });

    assert!(result);
}

/// `BeginTurn` narrows `access_flags` to `AIR | LAND` for a ground target and
/// keeps air in the mask; the ground branch then requests a land spotter.
#[test]
fn begin_turn_narrows_a_ground_attack_to_air_and_land() {
    let mut world = state();
    fill_surface(&mut world, Surface::LAND);
    let target = spawn(
        &mut world,
        UnitType::TrainingHall,
        TeamId::GREEN,
        Point::new(10, 10),
    );
    spot(&mut world, target, TeamId::RED);

    let attack = begin_attack(&mut world, Point::new(10, 10));

    assert_eq!(
        attack.access_flags,
        unit_flags::MOBILE_AIR_UNIT | unit_flags::MOBILE_LAND_UNIT
    );
    assert!(
        attack.managed_unit_types.contains(&UnitType::Scout),
        "the ground branch must request Scout/Scanner/AWAC, got {:?}",
        attack.managed_unit_types
    );
}

/// `BeginTurn` narrows `access_flags` to `AIR | SEA` for a sea target (a
/// water-side stationary target has sea composition) and requests the sea
/// spotter `Escort`.
#[test]
fn begin_turn_narrows_a_sea_attack_to_air_and_sea() {
    let mut world = state();
    fill_surface(&mut world, Surface::WATER);
    let target = spawn(
        &mut world,
        UnitType::TrainingHall,
        TeamId::GREEN,
        Point::new(10, 10),
    );
    spot(&mut world, target, TeamId::RED);

    let attack = begin_attack(&mut world, Point::new(10, 10));

    assert_eq!(
        attack.access_flags,
        unit_flags::MOBILE_AIR_UNIT | unit_flags::MOBILE_SEA_UNIT
    );
    assert!(
        attack.managed_unit_types.contains(&UnitType::Escort),
        "the sea branch must request Escort/AWAC, got {:?}",
        attack.managed_unit_types
    );
    assert!(
        !attack.managed_unit_types.contains(&UnitType::Scout),
        "the sea branch must not request the land spotter"
    );
}

/// A later turn keeps `access_flags` when the 1/21 roll is non-zero, and
/// re-decides when it is zero (`taskattack.cpp:282`).
#[test]
fn begin_turn_redecides_the_domain_only_on_the_oracle_roll() {
    let mut world = state();
    fill_surface(&mut world, Surface::WATER);
    let target = spawn(
        &mut world,
        UnitType::TrainingHall,
        TeamId::GREEN,
        Point::new(10, 10),
    );
    spot(&mut world, target, TeamId::RED);

    let keep_seed = seed_with_roll_zero(false);
    let attack = begin_prepared_attack(
        &mut world,
        target,
        keep_seed,
        unit_flags::MOBILE_AIR_UNIT | unit_flags::MOBILE_LAND_UNIT,
    );
    assert_eq!(
        attack.access_flags,
        unit_flags::MOBILE_AIR_UNIT | unit_flags::MOBILE_LAND_UNIT,
        "a non-zero roll must not re-decide the domain"
    );

    // The same spotted target is still index 0; reset the spotted state so the
    // second attack starts from the same target list.
    world.ai.players[TeamId::RED.0 as usize]
        .spotted_units
        .clear();
    spot(&mut world, target, TeamId::RED);

    let redecide_seed = seed_with_roll_zero(true);
    let attack = begin_prepared_attack(
        &mut world,
        target,
        redecide_seed,
        unit_flags::MOBILE_AIR_UNIT | unit_flags::MOBILE_LAND_UNIT,
    );
    assert_eq!(
        attack.access_flags,
        unit_flags::MOBILE_AIR_UNIT | unit_flags::MOBILE_SEA_UNIT,
        "a zero roll must re-evaluate the sea target"
    );
}
