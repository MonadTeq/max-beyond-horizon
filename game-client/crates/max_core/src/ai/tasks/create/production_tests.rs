//! `TaskCreateUnit::WaitForMaterials` — the factory pays from **its own**
//! complex (`taskcreateunit.cpp:212-340`, `QA-4AI-01`).

use super::*;
use crate::ai::tasks::create::create_unit::create_unit_wait_for_materials;
use crate::ai::tasks::create_unit_state;
use crate::enums::{Surface, TeamClan, UnitOrder, UnitOrderState};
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

    state.ai.settings.opponent = crate::enums::Opponent::Average as u8;

    state
}

/// A raw-material dump at `site` with `storage` units in it.
fn raw_dump(state: &mut GameState, site: Point, storage: i16) -> UnitId {
    let id = state
        .spawn_unit(UnitType::MaterialStorage, TeamId::RED, site, 0)
        .expect("MaterialStorage");

    state.unit_mut(id).expect("MaterialStorage").storage = storage;

    id
}

fn factory(state: &mut GameState, site: Point) -> UnitId {
    state
        .spawn_unit(UnitType::LightVehiclePlant, TeamId::RED, site, 0)
        .expect("LightVehiclePlant")
}

fn complex_of(state: &GameState, unit: UnitId) -> crate::team::ComplexId {
    state.unit(unit).expect("unit").complex.expect("complex")
}

/// The base complex holds raw material; the factory stands in a separate
/// 1-member complex without any. `WaitForMaterials` must look at the factory's
/// complex — the previous team-wide sum started the order and left the factory
/// paused forever (`QA-4AI-01`).
#[test]
fn a_factory_without_its_own_materials_does_not_start_the_order() {
    let mut state = computer_state();
    let base = raw_dump(&mut state, Point::new(10, 10), 37);
    let plant = factory(&mut state, Point::new(40, 40));

    assert_ne!(
        complex_of(&state, base),
        complex_of(&state, plant),
        "the dump and the factory are separate complexes"
    );
    assert_eq!(
        builder_complex_raw_materials(&state, TeamId::RED, plant),
        Some(0),
        "the factory complex has no raw material"
    );

    assert!(
        !check_unit_materials(&state, TeamId::RED, UnitType::Engineer, plant),
        "the team total (37) must not fund the detached factory"
    );

    // A dump next to the factory joins its complex and pays.
    let local = raw_dump(&mut state, Point::new(42, 40), 10);
    assert_eq!(
        complex_of(&state, plant),
        complex_of(&state, local),
        "the adjacent dump joins the factory complex"
    );
    assert!(
        check_unit_materials(&state, TeamId::RED, UnitType::Engineer, plant),
        "10 raw in the factory complex is enough"
    );
}

/// The wait is a real pause: the order is not started while the factory complex
/// is empty, and it starts (with the C++ rate) as soon as materials arrive.
#[test]
fn wait_for_materials_pauses_and_resumes_the_order() {
    let mut state = computer_state();
    let _base = raw_dump(&mut state, Point::new(10, 10), 37);
    let plant = factory(&mut state, Point::new(40, 40));

    let mut task_manager = TaskManager::new();
    let header = TaskHeader {
        id: 1,
        team: TeamId::RED,
        base_priority: 0,
        parent: None,
        needs_processing: false,
    };
    let mut op_state = create_unit_state::WAITING_FOR_MATERIALS;

    {
        let mut ctx = TaskCtx::new(&mut task_manager, &mut state);
        create_unit_wait_for_materials(&mut ctx, header, UnitType::Engineer, plant, &mut op_state);
    }

    assert_eq!(op_state, create_unit_state::WAITING_FOR_MATERIALS);
    let unit = state.unit(plant).expect("factory");
    assert_ne!(unit.orders, UnitOrder::Build, "the order must not start");
    assert_eq!(unit.build_time, 0, "no build time is stored while waiting");
    assert!(unit.build_list.is_empty(), "no queue while waiting");

    // Materials arrive in the factory's own complex: the order starts now.
    let _local = raw_dump(&mut state, Point::new(42, 40), 120);

    {
        let mut ctx = TaskCtx::new(&mut task_manager, &mut state);
        create_unit_wait_for_materials(&mut ctx, header, UnitType::Engineer, plant, &mut op_state);
    }

    assert_eq!(op_state, create_unit_state::BUILDING);
    let unit = state.unit(plant).expect("factory");
    assert_eq!(unit.orders, UnitOrder::Build);
    assert_eq!(unit.state, UnitOrderState::Init);
    assert_eq!(
        i32::from(unit.build_time),
        turns_to_build(&state, TeamId::RED, UnitType::Engineer),
        "the whole build time is committed"
    );
    assert_eq!(unit.build_list, vec![UnitType::Engineer]);
    assert_eq!(
        unit.build_rate, 2,
        "the factory complex holds more than 100 raw: the C++ x2 rate"
    );
}
