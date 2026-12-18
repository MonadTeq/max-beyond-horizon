//! Focused tests for the owner's economy placement rules in the built-in AI
//! (`docs/analysis/economy-placement-rules.md`, rules 4-5, owner task 2026-12-18).
//!
//! Split from `build_tests.rs` under HR-2.2 / Ar8: the base file stays below the
//! 800-line test-file limit.

use super::*;
use crate::enums::{Surface, TeamClan};
use crate::game::GameState;
use crate::map::Map;
use crate::team::TeamKind;

fn land_map() -> Map {
    let mut map = Map::new();

    for y in 0..crate::geo::MAP_HEIGHT {
        for x in 0..crate::geo::MAP_WIDTH {
            map.surface.set(x, y, Surface::LAND);
        }
    }

    map
}

fn computer_state() -> GameState {
    let mut state = GameState::with_setup(
        land_map(),
        [
            TeamKind::Computer,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    for team in 0..2 {
        state.teams[team].team_type = TeamKind::Computer;
        state.teams[team].team_clan = TeamClan::Musashi;
    }
    crate::ai::ai_init(&mut state);
    state.ai.settings.opponent = crate::enums::Opponent::Expert as u8;

    state
}

fn manager_task(state: &mut GameState, site: Point) -> u32 {
    state.ai_append_task(
        TeamId::RED,
        None,
        TASK_PRIORITY_MANAGE_BUILDINGS,
        TaskKind::manage_buildings(site),
    )
}

fn with_manager<R>(
    state: &mut GameState,
    task_id: u32,
    f: impl FnOnce(&mut TaskKind, &mut TaskCtx<'_>, TaskHeader) -> R,
) -> R {
    state.with_task_manager(|task_manager, world| {
        let header = task_manager.task(task_id).expect("manager task").header();
        let mut kind = task_manager
            .task(task_id)
            .expect("manager task")
            .kind
            .clone();

        let result = {
            let mut ctx = TaskCtx::new(task_manager, world);
            f(&mut kind, &mut ctx, header)
        };

        task_manager.task_mut(task_id).expect("manager task").kind = kind;

        result
    })
}

#[test]
fn plan_unit_production_reproduces_a_missing_constructor() {
    let mut state = computer_state();
    let site = Point::new(10, 10);

    let factory = state
        .spawn_unit(
            UnitType::HeavyVehiclePlant,
            TeamId::RED,
            Point::new(8, 8),
            0,
        )
        .expect("heavy plant");
    let mut unit = state.unit(factory).expect("heavy plant").clone();
    unit.orders = UnitOrder::PowerOn;
    state.write_unit(factory, unit);

    let complex = state
        .unit(factory)
        .and_then(|unit| unit.complex)
        .expect("factory complex");
    let complex = state.team_units[TeamId::RED.0 as usize]
        .get_complex_mut(complex)
        .expect("factory complex");
    complex.raw = 100;
    complex.fuel = 100;

    let manager = manager_task(&mut state, site);

    with_manager(&mut state, manager, |kind, ctx, header| {
        plan_unit_production(kind, ctx, header);
    });

    assert!(
        state.ai.task_manager.tasks().iter().any(|task| matches!(
            task.kind,
            TaskKind::CreateUnit {
                unit_type: UnitType::Constructor,
                ..
            }
        )),
        "the owner's builder floor must request a Constructor"
    );
}

#[test]
fn plan_unit_production_reproduces_a_missing_engineer() {
    let mut state = computer_state();
    let site = Point::new(10, 10);

    for offset in 0..2 {
        state
            .spawn_unit(
                UnitType::Constructor,
                TeamId::RED,
                Point::new(40 + offset, 40),
                0,
            )
            .expect("constructor");
    }

    let factory = state
        .spawn_unit(
            UnitType::LightVehiclePlant,
            TeamId::RED,
            Point::new(8, 8),
            0,
        )
        .expect("light plant");
    let mut unit = state.unit(factory).expect("light plant").clone();
    unit.orders = UnitOrder::PowerOn;
    state.write_unit(factory, unit);

    let complex = state
        .unit(factory)
        .and_then(|unit| unit.complex)
        .expect("factory complex");
    let complex = state.team_units[TeamId::RED.0 as usize]
        .get_complex_mut(complex)
        .expect("factory complex");
    complex.raw = 100;
    complex.fuel = 100;

    let manager = manager_task(&mut state, site);

    with_manager(&mut state, manager, |kind, ctx, header| {
        plan_unit_production(kind, ctx, header);
    });

    assert!(
        state.ai.task_manager.tasks().iter().any(|task| matches!(
            task.kind,
            TaskKind::CreateUnit {
                unit_type: UnitType::Engineer,
                ..
            }
        )),
        "the owner's builder floor must request an Engineer"
    );
}

#[test]
fn the_storage_threshold_is_eighty_percent() {
    let mut state = computer_state();
    let site = Point::new(10, 10);

    let first = state
        .spawn_unit(UnitType::FuelStorage, TeamId::RED, Point::new(8, 8), 0)
        .expect("fuel storage");
    let second = state
        .spawn_unit(UnitType::FuelStorage, TeamId::RED, Point::new(9, 8), 0)
        .expect("fuel storage");
    let mine = state
        .spawn_unit(UnitType::MiningStation, TeamId::RED, Point::new(11, 11), 0)
        .expect("mine");
    state.unit_mut(mine).expect("mine").fuel_mining_max = 16;

    let capacity: i32 = [first, second]
        .into_iter()
        .map(|id| {
            state
                .unit(id)
                .expect("fuel storage")
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_STORAGE)
        })
        .sum();
    let threshold = (capacity * 4) / 5;
    assert!(threshold > 0, "the storage carries a capacity: {capacity}");

    let manager = manager_task(&mut state, site);

    let run_end_turn = |state: &mut GameState| {
        with_manager(state, manager, |kind, ctx, header| {
            if let TaskKind::ManageBuildings { units, .. } = kind {
                for id in [mine, first, second] {
                    if !units.contains(&id) {
                        units.push(id);
                    }
                }
            }

            manage_buildings_end_turn(kind, ctx, header);
        });
    };

    state.unit_mut(first).expect("fuel storage").storage = (threshold - 1) as i16;
    run_end_turn(&mut state);

    assert!(
        !state.ai.task_manager.tasks().iter().any(|task| matches!(
            task.kind,
            TaskKind::CreateBuilding {
                unit_type: UnitType::FuelStorage,
                ..
            }
        )),
        "79% of the fuel capacity must not order another storage"
    );

    state.unit_mut(first).expect("fuel storage").storage = threshold as i16;
    run_end_turn(&mut state);

    assert!(
        state.ai.task_manager.tasks().iter().any(|task| matches!(
            task.kind,
            TaskKind::CreateBuilding {
                unit_type: UnitType::FuelStorage,
                ..
            }
        )),
        "80% of the fuel capacity must order another storage"
    );
}
