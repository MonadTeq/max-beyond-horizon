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

/// A powered mine next to `site` with `raw_mining` raw points per turn. The mine
/// joins the complex of an adjacent building, so its raw becomes the complex
/// profit (`complex_raw_profit`).
fn raw_mine(state: &mut GameState, site: Point, raw_mining: u8) -> UnitId {
    let id = state
        .spawn_unit(UnitType::MiningStation, TeamId::RED, site, 0)
        .expect("MiningStation");
    let unit = state.unit_mut(id).expect("MiningStation");
    unit.orders = UnitOrder::PowerOn;
    unit.state = UnitOrderState::ExecutingOrder;
    unit.total_mining = raw_mining;
    unit.raw_mining = raw_mining;

    id
}

fn constructor(state: &mut GameState, site: Point, storage: i16) -> UnitId {
    let id = state
        .spawn_unit(UnitType::Constructor, TeamId::RED, site, 0)
        .expect("Constructor");
    state.unit_mut(id).expect("Constructor").storage = storage;

    id
}

/// Owner acceleration (§3.2, §5): the builder's complex is flush (raw stock above
/// the 4× anchor), so the construction starts at 4× and the fetch is computed at
/// that rate — a cargo that would cover the 1× demand is not enough.
#[test]
fn a_builder_accelerates_on_a_large_complex_stock() {
    let mut state = computer_state();
    let _ = raw_dump(&mut state, Point::new(12, 10), 350);
    let builder = constructor(&mut state, Point::new(10, 10), 30);

    let rate = create_building_build_rate(&state, TeamId::RED, builder, UnitType::PowerStation);
    assert_eq!(rate, 4, "stock 380 (complex 350 + cargo 30) > 300 → 4×");

    let info = state.unit(builder).expect("builder");
    let demand = construction_demand(&state, info, UnitType::PowerStation, rate);
    assert_eq!(demand, 56, "12 turns at 4× from a full 60 cargo");
    assert!(
        !check_materials(&state, TeamId::RED, UnitType::PowerStation, builder),
        "30 raw covers the 1× demand (24) but not the 4× fetch (56)"
    );

    state.unit_mut(builder).expect("builder").storage = 56;
    assert!(
        check_materials(&state, TeamId::RED, UnitType::PowerStation, builder),
        "the accelerated fetch target is enough"
    );
}

/// Owner acceleration (§3.2, §5): a high material profit of the complex triggers
/// 4× even when the stock itself is below the stock anchors.
#[test]
fn a_builder_accelerates_on_a_high_complex_profit() {
    let mut state = computer_state();
    let dump = raw_dump(&mut state, Point::new(12, 10), 20);
    let mine = raw_mine(&mut state, Point::new(13, 10), 40);
    assert_eq!(
        complex_of(&state, dump),
        complex_of(&state, mine),
        "the mine joins the dump's complex"
    );
    let builder = constructor(&mut state, Point::new(10, 10), 24);

    assert_eq!(
        create_building_build_rate(&state, TeamId::RED, builder, UnitType::PowerStation),
        4,
        "profit 40 raw/turn ≥ 40 → 4×, stock 44 is below the stock anchors"
    );
}

/// Deficit: low stock, no profit, no surplus → the normal 1× build and the
/// normal 1× fetch demand. The oracle's unconditional triggers (a mining station,
/// a near-full own cargo) no longer accelerate without a surplus.
#[test]
fn a_builder_stays_at_the_normal_rate_without_surplus() {
    let mut state = computer_state();
    let _ = raw_dump(&mut state, Point::new(12, 10), 20);
    let builder = constructor(&mut state, Point::new(10, 10), 24);

    assert_eq!(
        create_building_build_rate(&state, TeamId::RED, builder, UnitType::PowerStation),
        1,
        "stock 44 and profit 0 do not trigger the ladder"
    );
    assert_eq!(
        create_building_build_rate(&state, TeamId::RED, builder, UnitType::MiningStation),
        1,
        "the oracle mining-station trigger no longer accelerates without surplus"
    );

    let info = state.unit(builder).expect("builder");
    assert_eq!(
        construction_demand(&state, info, UnitType::PowerStation, 1),
        24,
        "12 turns at 1×"
    );
    assert!(
        check_materials(&state, TeamId::RED, UnitType::PowerStation, builder),
        "the normal 1× demand is on hand"
    );
}

/// Factory acceleration (§3.2, §5): the complex stock ladder reaches 4× and the
/// profit branch triggers with a small stock; a plain complex stays at 1×, and
/// the old oracle anchor (`> 100` raw) no longer accelerates on its own.
#[test]
fn the_factory_rate_follows_the_profit_or_stock_ladder() {
    let mut state = computer_state();
    let _base = raw_dump(&mut state, Point::new(10, 10), 30);
    let plant = factory(&mut state, Point::new(40, 40));
    let local = raw_dump(&mut state, Point::new(42, 40), 350);

    assert_eq!(
        create_unit_build_rate(&state, TeamId::RED, plant, UnitType::Engineer),
        4,
        "350 raw in the factory complex → 4×"
    );

    state.unit_mut(local).expect("dump").storage = 120;
    assert_eq!(
        create_unit_build_rate(&state, TeamId::RED, plant, UnitType::Engineer),
        1,
        "120 raw, no profit → the old oracle anchor does not accelerate"
    );

    state.unit_mut(local).expect("dump").storage = 50;
    assert_eq!(
        create_unit_build_rate(&state, TeamId::RED, plant, UnitType::Engineer),
        1,
        "50 raw, no profit → the normal rate"
    );

    // A connected mine with a high raw yield: profit triggers 4× with a low stock.
    let mine = raw_mine(&mut state, Point::new(43, 40), 40);
    assert_eq!(
        complex_of(&state, plant),
        complex_of(&state, mine),
        "the mine joins the factory complex"
    );
    assert_eq!(
        create_unit_build_rate(&state, TeamId::RED, plant, UnitType::Engineer),
        4,
        "profit 40 raw/turn ≥ 40 and stock 50 + profit 40 covers the 36 raw turn"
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
        unit.build_rate, 1,
        "120 raw is below the raised 2x threshold: the normal rate"
    );
}
