use super::*;
use crate::ai::tasks::create_building_state;
use crate::enums::{Surface, TeamClan, UnitOrderState};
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

pub(super) fn computer_state() -> GameState {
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

pub(super) fn manager_task(state: &mut GameState, site: Point) -> u32 {
    state.ai_append_task(
        TeamId::RED,
        None,
        TASK_PRIORITY_MANAGE_BUILDINGS,
        TaskKind::manage_buildings(site),
    )
}

pub(super) fn with_manager<R>(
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
fn plan_next_build_job_starts_with_the_light_plant() {
    let mut state = computer_state();
    let site = Point::new(10, 10);

    // A base with one building: the C++ `if (units.GetCount())` guard.
    let mine = state
        .spawn_unit(UnitType::MiningStation, TeamId::RED, site, 0)
        .expect("mining station");
    let manager = manager_task(&mut state, site);

    let planned = with_manager(&mut state, manager, |kind, ctx, header| {
        if let TaskKind::ManageBuildings { units, .. } = kind {
            units.push(mine);
        }

        plan_next_build_job(kind, ctx, header)
    });

    assert!(planned, "the light plant must be the first factory");

    let create_types: Vec<UnitType> = state
        .ai
        .task_manager
        .tasks()
        .iter()
        .filter_map(|task| match &task.kind {
            TaskKind::CreateBuilding { unit_type, .. } => Some(*unit_type),
            _ => None,
        })
        .collect();

    assert_eq!(create_types, vec![UnitType::LightVehiclePlant]);
}

#[test]
fn plan_unit_production_rolls_a_factory_type_from_the_weight_table() {
    let mut state = computer_state();
    let site = Point::new(10, 10);

    // Keep the owner's builder floor satisfied: this test isolates the weight-table
    // roll of the factory production branch.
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
    for offset in 0..3 {
        state
            .spawn_unit(
                UnitType::Engineer,
                TeamId::RED,
                Point::new(40 + offset, 41),
                0,
            )
            .expect("engineer");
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

    let obtain: Vec<UnitType> = state
        .ai
        .task_manager
        .tasks()
        .iter()
        .filter_map(|task| match &task.kind {
            TaskKind::ObtainUnits { units, .. } => units.first().copied(),
            _ => None,
        })
        .collect();

    assert_eq!(obtain.len(), 1, "one unit request per factory");
    let requested = obtain[0];
    assert_eq!(
        crate::production::builder_type(requested),
        Some(UnitType::LightVehiclePlant),
        "the rolled type must be buildable by the idle factory"
    );
    assert_eq!(
        crate::access::unit_type_flags(requested) & crate::enums::unit_flags::STATIONARY,
        0,
        "stationary types are filtered out (flags = 3)"
    );
}

#[test]
fn check_needs_orders_a_mining_station_for_a_negative_cargo_demand() {
    let mut state = computer_state();
    let site = Point::new(10, 10);
    // A mining station needs a marked deposit as its anchor (`MarkMiningAreas`,
    // `taskmanagebuildings.cpp:162-197`); without any ore there is no candidate.
    state.map.resources.set(
        11,
        11,
        crate::map::ResourceMapEntry::new(12, Some(crate::map::ResourceKind::Raw), 0x0F),
    );
    let manager = manager_task(&mut state, site);

    // An empty manager: `PlanNextBuildJob` bails out on `units.GetCount()`,
    // and the cargo demand (no builders, no mines) is negative.
    let planned = with_manager(&mut state, manager, |kind, ctx, header| {
        check_needs(kind, ctx, header)
    });

    assert!(planned, "a negative demand must order a mining station");

    let create_types: Vec<UnitType> = state
        .ai
        .task_manager
        .tasks()
        .iter()
        .filter_map(|task| match &task.kind {
            TaskKind::CreateBuilding { unit_type, .. } => Some(*unit_type),
            _ => None,
        })
        .collect();

    assert_eq!(create_types, vec![UnitType::MiningStation]);
}

#[test]
fn plan_unit_production_needs_materials_and_fuel() {
    let mut state = computer_state();
    let site = Point::new(10, 10);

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
    complex.raw = 10;
    complex.fuel = 10;

    let manager = manager_task(&mut state, site);

    with_manager(&mut state, manager, |kind, ctx, header| {
        plan_unit_production(kind, ctx, header);
    });

    assert!(
        !state
            .ai
            .task_manager
            .tasks()
            .iter()
            .any(|task| matches!(task.kind, TaskKind::ObtainUnits { .. })),
        "the C++ threshold is material > 10 and fuel > 10"
    );
}

/// The AI task queue is not serialized (Ai_FileLoad/need_init): after a load a
/// builder that was mid-construction has ORDER_BUILD but no TaskCreateBuilding.
/// `TaskManageBuildings::AddUnit` recreates it from the builder
/// (`taskmanagebuildings.cpp:2180-2186`) so the site still finishes and clears.
#[test]
fn mobile_builder_resumes_an_in_progress_construction() {
    let mut state = computer_state();
    let site = Point::new(12, 12);
    let builder = state
        .spawn_unit(UnitType::Engineer, TeamId::RED, site, 0)
        .expect("engineer");
    let mut info = state.unit(builder).expect("engineer").clone();
    info.orders = UnitOrder::Build;
    info.state = UnitOrderState::BuildInProgress;
    info.build_list = vec![UnitType::PowerGenerator];
    info.build_time = 3;
    state.write_unit(builder, info);

    let manager = manager_task(&mut state, site);
    with_manager(&mut state, manager, |kind, ctx, header| {
        manage_buildings_add_unit(kind, ctx, header, builder);
    });

    let task = state
        .ai
        .task_manager
        .tasks()
        .iter()
        .find(|task| matches!(task.kind, TaskKind::CreateBuilding { .. }))
        .expect("the resumed construction task");
    let task_id = task.id;

    assert_eq!(task.team, TeamId::RED);
    assert_eq!(task.parent, Some(manager));

    match &task.kind {
        TaskKind::CreateBuilding {
            unit_type,
            site: task_site,
            op_state,
            builder: task_builder,
            manager: task_manager,
            ..
        } => {
            assert_eq!(*unit_type, UnitType::PowerGenerator);
            assert_eq!(*task_site, site);
            assert_eq!(*op_state, create_building_state::BUILDING);
            assert_eq!(*task_builder, Some(builder));
            assert_eq!(*task_manager, Some(manager));
        }
        _ => unreachable!("filtered to CreateBuilding"),
    }

    assert_eq!(
        state.ai.task_manager.unit_task(builder),
        Some(task_id),
        "the builder must own the resumed task"
    );
}

/// A builder that finished its building just before the save waits in
/// ORDER_BUILD/UNIT_READY. The recreated task must issue the exit immediately
/// (`TaskCreateBuilding::Activate`), otherwise the builder and the site tape stay
/// there forever.
#[test]
fn mobile_builder_waiting_for_the_exit_leaves_the_finished_site() {
    let mut state = computer_state();
    let site = Point::new(12, 12);
    let builder = state
        .spawn_unit(UnitType::Engineer, TeamId::RED, site, 0)
        .expect("engineer");
    let building = state
        .spawn_unit(UnitType::PowerGenerator, TeamId::RED, site, 0)
        .expect("power generator");

    let mut building_info = state.unit(building).expect("power generator").clone();
    building_info.orders = UnitOrder::Idle;
    building_info.state = UnitOrderState::BuildingReady;
    building_info.parent_unit = Some(builder);
    state.write_unit(building, building_info);

    let mut builder_info = state.unit(builder).expect("engineer").clone();
    builder_info.orders = UnitOrder::Build;
    builder_info.state = UnitOrderState::UnitReady;
    builder_info.parent_unit = Some(building);
    state.write_unit(builder, builder_info);

    let manager = manager_task(&mut state, site);
    with_manager(&mut state, manager, |kind, ctx, header| {
        manage_buildings_add_unit(kind, ctx, header, builder);
    });

    let builder_info = state.unit(builder).expect("engineer").clone();
    assert_eq!(
        (builder_info.orders, builder_info.state),
        (UnitOrder::Activate, UnitOrderState::InTransition),
        "the AI must issue the builder exit for a finished site"
    );
    assert_ne!(
        builder_info.target_grid, site,
        "the exit target must be a neighbouring cell"
    );
    assert!(
        state.ai.task_manager.tasks().iter().any(
            |task| matches!(&task.kind, TaskKind::CreateBuilding { op_state, .. }
                if *op_state == create_building_state::MOVING_OFF_SITE)
        ),
        "the task must wait for the builder to leave the site"
    );
}

/// A mobile unit that is not building is not a construction and gets no task.
#[test]
fn mobile_non_builder_gets_no_construction_task() {
    let mut state = computer_state();
    let site = Point::new(12, 12);
    let tank = state
        .spawn_unit(UnitType::Tank, TeamId::RED, site, 0)
        .expect("tank");

    let manager = manager_task(&mut state, site);
    with_manager(&mut state, manager, |kind, ctx, header| {
        manage_buildings_add_unit(kind, ctx, header, tank);
    });

    assert!(
        !state
            .ai
            .task_manager
            .tasks()
            .iter()
            .any(|task| matches!(task.kind, TaskKind::CreateBuilding { .. })),
        "a non-builder mobile unit must not start a construction task"
    );
}

/// S3: a placed building whose order settled to `ORDER_IDLE` at save time must be
/// registered again by the first `Ai_BeginTurn`. The manager's `units` list is the
/// only way `ReconnectBuildings` sees the building; the old unconditional
/// `ORDER_IDLE` skip left it outside the base for good
/// (`ai-disconnected-base-oracle.md` §3.3, `strategy_turn.rs:215`).
#[test]
fn load_style_begin_turn_registers_an_idle_placed_building() {
    let mut state = computer_state();
    let building = state
        .spawn_unit(UnitType::MiningStation, TeamId::RED, Point::new(10, 10), 0)
        .expect("mining station");
    let mut info = state.unit(building).expect("mining station").clone();
    info.orders = UnitOrder::Idle;
    info.state = UnitOrderState::ExecutingOrder;
    state.write_unit(building, info);

    // A unit in a factory hold stays out: it is not a placed structure.
    let held = state
        .spawn_unit(UnitType::GunTurret, TeamId::RED, Point::new(20, 20), 0)
        .expect("held turret");
    let mut held_info = state.unit(held).expect("held turret").clone();
    held_info.orders = UnitOrder::Idle;
    held_info.state = UnitOrderState::Store;
    state.write_unit(held, held_info);

    crate::ai::ai_file_load(&mut state, crate::enums::Opponent::Average as u8);
    crate::ai::ai_begin_turn(&mut state, TeamId::RED);

    let units = state
        .ai
        .task_manager
        .tasks()
        .iter()
        .find_map(|task| match &task.kind {
            TaskKind::ManageBuildings { units, .. } => Some(units.clone()),
            _ => None,
        })
        .expect("the construction manager task");

    assert!(
        units.contains(&building),
        "a placed idle building must be re-registered after a load"
    );
    assert!(
        !units.contains(&held),
        "a unit in a factory hold is not a placed structure"
    );
}

/// Owner repro `saves/save4.dta` (2026-12-17): after a load an idle constructor
/// still owns the tape of a finished or aborted site and the rebuilt queue has no
/// task for it, so the site stands alone on the map. The first `Ai_BeginTurn`
/// removes the orphan site (tape, cones, slab) while a builder that is still in
/// `ORDER_BUILD` keeps its own site.
#[test]
fn load_removes_a_construction_site_whose_builder_is_idle() {
    let mut state = computer_state();
    let idle_site = Point::new(12, 12);
    let idle_builder = state
        .spawn_unit(UnitType::Constructor, TeamId::RED, Point::new(20, 20), 0)
        .expect("idle constructor");
    let idle_tape = state
        .spawn_unit(UnitType::LargeTape, TeamId::RED, idle_site, 0)
        .expect("orphan tape");
    state.unit_mut(idle_tape).expect("orphan tape").parent_unit = Some(idle_builder);
    state
        .spawn_unit(UnitType::LargeCones, TeamId::RED, idle_site, 0)
        .expect("orphan cones");
    state
        .spawn_unit(UnitType::LargeSlab, TeamId::RED, idle_site, 0)
        .expect("orphan slab");

    let active_site = Point::new(30, 30);
    let active_builder = state
        .spawn_unit(UnitType::Constructor, TeamId::RED, active_site, 0)
        .expect("active constructor");
    {
        let mut info = state
            .unit(active_builder)
            .expect("active constructor")
            .clone();
        info.orders = UnitOrder::Build;
        info.state = UnitOrderState::BuildInProgress;
        info.build_list = vec![UnitType::LightVehiclePlant];
        info.build_time = 3;
        state.write_unit(active_builder, info);
    }
    let active_tape = state
        .spawn_unit(UnitType::LargeTape, TeamId::RED, active_site, 0)
        .expect("active tape");
    state
        .unit_mut(active_tape)
        .expect("active tape")
        .parent_unit = Some(active_builder);
    state
        .spawn_unit(UnitType::LargeCones, TeamId::RED, active_site, 0)
        .expect("active cones");

    crate::ai::ai_file_load(&mut state, crate::enums::Opponent::Average as u8);
    crate::ai::ai_begin_turn(&mut state, TeamId::RED);

    assert!(
        state.units_at(idle_site).is_empty(),
        "the site of an idle builder must be removed (tape, cones and slab): {:?}",
        state
            .units_at(idle_site)
            .iter()
            .filter_map(|id| state.unit(*id).map(|unit| unit.unit_type))
            .collect::<Vec<_>>()
    );
    assert!(
        state.units_at(active_site).iter().any(|id| state
            .unit(*id)
            .is_some_and(|unit| unit.unit_type == UnitType::LargeTape)),
        "a builder still in ORDER_BUILD keeps its site"
    );
}

/// The real load path: `Ai_FileLoad` clears the task queue and sets `need_init`;
/// the first `Ai_BeginTurn` rebuilds it from the simulation state. A builder that
/// was mid-construction must get its `TaskCreateBuilding` back through
/// `TaskManageBuildings::AddUnit`.
#[test]
fn load_style_begin_turn_resumes_the_in_progress_builder() {
    let mut state = computer_state();
    let site = Point::new(12, 12);
    let builder = state
        .spawn_unit(UnitType::Engineer, TeamId::RED, site, 0)
        .expect("engineer");
    let mut info = state.unit(builder).expect("engineer").clone();
    info.orders = UnitOrder::Build;
    info.state = UnitOrderState::BuildInProgress;
    info.build_list = vec![UnitType::PowerGenerator];
    info.build_time = 2;
    state.write_unit(builder, info);

    crate::ai::ai_file_load(&mut state, crate::enums::Opponent::Average as u8);
    crate::ai::ai_begin_turn(&mut state, TeamId::RED);

    assert!(
        state.ai.task_manager.unit_task(builder).is_some(),
        "the rebuilt task queue must resume the in-progress construction"
    );
    assert!(
        state
            .ai
            .task_manager
            .tasks()
            .iter()
            .any(|task| matches!(&task.kind, TaskKind::CreateBuilding { builder: task_builder, unit_type, .. }
                if *task_builder == Some(builder) && *unit_type == UnitType::PowerGenerator)),
        "a TaskCreateBuilding for the site must exist"
    );
}

/// Owner repro `saves/save5.dta` (2026-12-17): the constructor was saved in
/// `Build/BuildInProgress` off its construction tape, with `target_grid`/`move_to`
/// pointing at the drift. The load rebuild must resume the task on the tape cell,
/// re-pin the builder onto its tape and clear the stale movement goal.
#[test]
fn load_style_begin_turn_repins_a_drifted_builder_onto_its_tape() {
    let mut state = computer_state();
    let tape_site = Point::new(12, 12);
    let drifted = Point::new(16, 16);

    let builder = state
        .spawn_unit(UnitType::Constructor, TeamId::RED, drifted, 0)
        .expect("constructor");
    let tape = state
        .spawn_unit(UnitType::LargeTape, TeamId::RED, tape_site, 0)
        .expect("tape");
    state.unit_mut(tape).expect("tape").parent_unit = Some(builder);
    state
        .spawn_unit(UnitType::LargeCones, TeamId::RED, tape_site, 0)
        .expect("cones");
    state
        .spawn_unit(UnitType::LargeSlab, TeamId::RED, tape_site, 0)
        .expect("slab");

    let stale_goal = Point::new(drifted.x, drifted.y - 1);
    {
        let mut info = state.unit(builder).expect("constructor").clone();
        info.orders = UnitOrder::Build;
        info.state = UnitOrderState::BuildInProgress;
        info.build_list = vec![UnitType::MiningStation];
        info.build_time = 4;
        info.target_grid = stale_goal;
        state.write_unit(builder, info);
    }
    {
        let mut data = state.order_data(builder);
        data.move_to = stale_goal;
        state.set_order_data(builder, data);
    }

    crate::ai::ai_file_load(&mut state, crate::enums::Opponent::Average as u8);
    crate::ai::ai_begin_turn(&mut state, TeamId::RED);

    let builder_info = state.unit(builder).expect("constructor").clone();
    assert_eq!(
        builder_info.grid, tape_site,
        "the builder is re-pinned onto the tape"
    );
    assert_eq!(
        builder_info.target_grid, tape_site,
        "the stale movement goal is cleared"
    );
    assert_eq!(state.order_data(builder).move_to, tape_site);

    let site = state
        .ai
        .task_manager
        .tasks()
        .iter()
        .find_map(|task| match &task.kind {
            TaskKind::CreateBuilding {
                site,
                builder: task_builder,
                ..
            } if *task_builder == Some(builder) => Some(*site),
            _ => None,
        })
        .expect("the resumed TaskCreateBuilding");
    assert_eq!(
        site, tape_site,
        "the resumed task is anchored on the tape cell"
    );
}

/// Owner repro `saves/save8.dta` (2026-12-17): a mine was saved on a barren cell
/// while carrying the allocation of the deposit it had been planned on
/// (`raw_mining = 16`, `raw_mining_max = 0`). The load repair re-surveys the mine's
/// own 2×2 footprint through `UnitsManager_SetInitialMining`
/// (`units_manager.cpp:1484`) so the allocation can never exceed the deposit.
#[test]
fn load_style_begin_turn_clamps_a_displaced_mine_to_its_footprint() {
    let mut state = computer_state();
    let barren = Point::new(24, 24);
    let mine = state
        .spawn_unit(UnitType::MiningStation, TeamId::RED, barren, 0)
        .expect("mining station");
    {
        let mut info = state.unit(mine).expect("mining station").clone();
        info.raw_mining = 16;
        info.raw_mining_max = 16;
        info.fuel_mining = 0;
        info.fuel_mining_max = 0;
        info.gold_mining = 0;
        info.gold_mining_max = 0;
        info.total_mining = 16;
        state.write_unit(mine, info);
    }

    crate::ai::ai_file_load(&mut state, crate::enums::Opponent::Average as u8);
    crate::ai::ai_begin_turn(&mut state, TeamId::RED);

    let info = state.unit(mine).expect("mining station").clone();
    assert_eq!(
        info.raw_mining, 0,
        "the allocation of a barren footprint is re-surveyed to zero"
    );
    assert_eq!(info.raw_mining_max, 0);
    assert_eq!(info.total_mining, 0);
}

/// The same repair keeps a mine that already matches its footprint untouched: the
/// surveyed deposit supports the allocation, so nothing is recomputed.
#[test]
fn load_style_begin_turn_keeps_an_on_deposit_mine() {
    let mut state = computer_state();
    let site = Point::new(24, 24);
    let mine = state
        .spawn_unit(UnitType::MiningStation, TeamId::RED, site, 0)
        .expect("mining station");
    state.map.resources.set(
        24,
        24,
        crate::map::ResourceMapEntry::new(16, Some(crate::map::ResourceKind::Raw), 0x0F),
    );
    {
        let mut info = state.unit(mine).expect("mining station").clone();
        info.raw_mining = 14;
        info.raw_mining_max = 16;
        info.total_mining = 14;
        state.write_unit(mine, info);
    }

    crate::ai::ai_file_load(&mut state, crate::enums::Opponent::Average as u8);
    crate::ai::ai_begin_turn(&mut state, TeamId::RED);

    let info = state.unit(mine).expect("mining station").clone();
    assert_eq!(
        info.raw_mining, 14,
        "an on-deposit allocation within the survey is preserved"
    );
    assert_eq!(info.raw_mining_max, 16);
}

/// Owner repro `saves/save8.dta` (2026-12-17): a human engineer (`ENGINEER 135`)
/// stands idle on its 1×1 `SMLTAPE` after the build was interrupted. The load
/// repair runs for human teams too and removes the orphan site; a builder still in
/// `ORDER_BUILD` keeps its site.
#[test]
fn load_removes_an_orphaned_small_tape_of_an_idle_engineer() {
    let mut state = computer_state();
    let site = Point::new(14, 14);
    let engineer = state
        .spawn_unit(UnitType::Engineer, TeamId::RED, site, 0)
        .expect("engineer");
    let tape = state
        .spawn_unit(UnitType::SmallTape, TeamId::RED, site, 0)
        .expect("small tape");
    state.unit_mut(tape).expect("small tape").parent_unit = Some(engineer);
    state
        .spawn_unit(UnitType::SmallCones, TeamId::RED, site, 0)
        .expect("small cones");
    state
        .spawn_unit(UnitType::SmallSlab, TeamId::RED, site, 0)
        .expect("small slab");

    crate::production::clear_orphaned_construction_sites(&mut state, TeamId::RED);

    assert!(
        !state
            .units_at(site)
            .iter()
            .any(|id| state.unit(*id).is_some_and(|unit| {
                matches!(
                    unit.unit_type,
                    UnitType::SmallTape | UnitType::SmallCones | UnitType::SmallSlab
                )
            })),
        "the idle engineer's orphan 1×1 site is removed"
    );

    let active_site = Point::new(20, 20);
    let active_engineer = state
        .spawn_unit(UnitType::Engineer, TeamId::RED, active_site, 0)
        .expect("active engineer");
    {
        let mut info = state.unit(active_engineer).expect("engineer").clone();
        info.orders = UnitOrder::Build;
        info.state = UnitOrderState::BuildInProgress;
        info.build_list = vec![UnitType::Radar];
        state.write_unit(active_engineer, info);
    }
    let active_tape = state
        .spawn_unit(UnitType::SmallTape, TeamId::RED, active_site, 0)
        .expect("active small tape");
    state
        .unit_mut(active_tape)
        .expect("active small tape")
        .parent_unit = Some(active_engineer);

    crate::production::clear_orphaned_construction_sites(&mut state, TeamId::RED);

    assert!(
        state.units_at(active_site).iter().any(|id| state
            .unit(*id)
            .is_some_and(|unit| unit.unit_type == UnitType::SmallTape)),
        "an engineer still building keeps its 1×1 site"
    );
}
