//! `TaskManageBuildings` lifecycle: begin/end turn, unit registration and usability.
//! Split from `build` under HR-2.2; behaviour-neutral.

use super::*;
use crate::classification::UnitTypeClassify;
use crate::enums::UnitOrderState;

// ---------------------------------------------------------------------------
// TaskManageBuildings — lifecycle
// ---------------------------------------------------------------------------

pub(crate) fn manage_buildings_begin_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let (units, tasks, initialized) = match kind {
        TaskKind::ManageBuildings {
            units,
            tasks,
            initialized,
            ..
        } => (units, tasks, initialized),
        _ => return,
    };

    units.retain(|unit| ctx.unit(*unit).map(|info| info.hits > 0).unwrap_or(false));
    tasks.retain(|task| ctx.tm.has_task(*task));

    if !*initialized {
        *initialized = true;

        // Child assistants (`Task*Assistant`) — as in C++ `Init`.
        let manager = Some(header.id);
        let team = header.team;
        let priority = TASK_PRIORITY_MANAGE_BUILDINGS;

        ctx.append_task(
            team,
            manager,
            priority,
            TaskKind::PowerAssistant { manager },
        );
        ctx.append_task(
            team,
            manager,
            priority,
            TaskKind::HabitatAssistant { manager },
        );
        ctx.append_task(
            team,
            manager,
            priority,
            TaskKind::RadarAssistant { manager },
        );
        ctx.append_task(
            team,
            manager,
            priority,
            TaskKind::ConnectionAssistant { manager },
        );
        ctx.append_task(
            team,
            manager,
            priority,
            TaskKind::DefenseAssistant {
                manager,
                unit_type: UnitType::GunTurret,
            },
        );
    }

    check_needs(kind, ctx, header);

    // Unit production from the weight tables (see `plan_unit_production`).
    plan_unit_production(kind, ctx, header);
}

/// `TaskManageBuildings::EndTurn` (`taskmanagebuildings.cpp:2258`) — the storage
/// upkeep: a dump is added when a mine fills it.
pub(crate) fn manage_buildings_end_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let team = header.team;
    let mut cargo = Cargo::init();
    let mut capacity = Cargo::init();
    let mut raw_mining_max = 0;
    let mut fuel_mining_max = 0;
    let mut gold_mining_max = 0;

    for unit_id in manager_units(kind) {
        let Some(unit) = ctx.unit(unit_id) else {
            continue;
        };

        if unit.unit_type == UnitType::MiningStation {
            raw_mining_max += i32::from(unit.raw_mining_max);
            fuel_mining_max += i32::from(unit.fuel_mining_max);
            gold_mining_max += i32::from(unit.gold_mining_max);
        }

        match cargo_type_of(unit.unit_type) {
            CargoType::Raw => {
                cargo.raw += i32::from(unit.storage);
                capacity.raw += unit.base_values.get_attribute(ATTRIB_STORAGE);
            }
            CargoType::Fuel => {
                cargo.fuel += i32::from(unit.storage);
                capacity.fuel += unit.base_values.get_attribute(ATTRIB_STORAGE);
            }
            CargoType::Gold => {
                cargo.gold += i32::from(unit.storage);
                capacity.gold += unit.base_values.get_attribute(ATTRIB_STORAGE);
            }
            _ => {}
        }
    }

    let team_units = &ctx.world.team_units[team.0 as usize];
    let adump_capacity = team_units
        .base_unit_values(UnitType::MaterialStorage as u16)
        .get_attribute(ATTRIB_STORAGE);

    for task_id in manager_tasks(kind) {
        let Some(task) = ctx.tm.task(task_id) else {
            continue;
        };

        let Some(unit_type) = task.kind.create_unit_type() else {
            continue;
        };

        if unit_type == UnitType::MiningStation && task.kind.is_actively_building() {
            let bounds = ctx.tm.task_get_bounds(ctx.world, task_id);

            // `Survey_GetTotalResourcesInArea(bounds.ulx, bounds.uly, 1, …)`.
            let (raw, gold, fuel) = crate::deploy::survey_resources_in_area(
                ctx.world,
                Point::new(bounds.ulx as i16, bounds.uly as i16),
                1,
            );

            raw_mining_max += raw;
            fuel_mining_max += fuel;
            gold_mining_max += gold;

            // Do not count the mediocre storage capacity of planned mining
            // stations under a given capacity threshold.
            if capacity.raw < 2 * adump_capacity {
                continue;
            }
        }

        let storage = ctx.world.team_units[team.0 as usize]
            .current_unit_values(unit_type as u16)
            .get_attribute(ATTRIB_STORAGE);

        match cargo_type_of(unit_type) {
            CargoType::Raw => capacity.raw += storage,
            CargoType::Fuel => capacity.fuel += storage,
            CargoType::Gold => capacity.gold += storage,
            _ => {}
        }
    }

    // Owner task 2026-12-18 (rule 4 of `economy-placement-rules.md`): the storage
    // threshold is 80% of the cargo capacity. The oracle's `EndTurn` uses 75%
    // (`taskmanagebuildings.cpp:2332-2343`); the owner's explicit 80% is a deliberate
    // deviation.
    if raw_mining_max > 0
        && (cargo.raw >= (capacity.raw * 4) / 5 || capacity.raw < 2 * adump_capacity)
        && capacity.raw < 500
    {
        manage_create_building(
            kind,
            ctx,
            header,
            UnitType::MaterialStorage,
            TASK_PRIORITY_BUILDING_DUMP,
        );
    }

    if fuel_mining_max > 0 && cargo.fuel >= (capacity.fuel * 4) / 5 && capacity.fuel < 500 {
        manage_create_building(
            kind,
            ctx,
            header,
            UnitType::FuelStorage,
            TASK_PRIORITY_BUILDING_DUMP,
        );
    }

    if gold_mining_max > 0
        && cargo.gold >= (capacity.gold * 4) / 5
        && capacity.gold < 500
        && is_buildable(UnitType::GoldVault)
    {
        manage_create_building(
            kind,
            ctx,
            header,
            UnitType::GoldVault,
            TASK_PRIORITY_BUILDING_DUMP,
        );
    }
}

pub(crate) fn manage_buildings_add_unit(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) {
    let TaskKind::ManageBuildings { units, tasks, .. } = kind else {
        return;
    };

    // `TaskManageBuildings::AddUnit` (`taskmanagebuildings.cpp:2168`): a
    // stationary unit joins `units`; a mobile builder gets a fresh
    // `TaskCreateBuilding` child (`:2181-2186`).
    let Some(info) = ctx.unit(unit) else {
        return;
    };

    if info.is_mobile() {
        resume_builder_construction(tasks, ctx, header, unit, &info);
        return;
    }

    if !units.contains(&unit) {
        units.push(unit);
    }

    let _ = header;
}

/// `TaskManageBuildings::AddUnit` for a mobile builder
/// (`taskmanagebuildings.cpp:2180-2186`): `TaskCreateBuilding(&unit, this)`.
///
/// This is the **resume** path. The AI task queue is not part of the V70 save
/// (`Ai_FileLoad`, `ai.cpp:164`): after a load the queue is empty and `need_init`
/// makes the first `Ai_BeginTurn` rebuild it. A builder that was mid-construction
/// at save time keeps its `ORDER_BUILD` order (the simulation state is saved), so
/// without this task it finishes the building and stays in
/// `ORDER_BUILD`/`ORDER_STATE_UNIT_READY` forever: `TaskCreateBuilding::Activate`
/// never runs (`create_building_work.rs`), the builder never leaves, and
/// `UnitsManager_BuildingReady` never removes the tape and cones. C++ avoids that
/// by creating the task from the unit in `AddUnit`.
///
/// The fields follow `TaskCreateBuilding(UnitInfo*, TaskManageBuildings*)`
/// (`taskcreatebuilding.cpp:83-94`) and `TaskCreate(Task*, UnitInfo*)`
/// (`taskcreate.cpp:29-36`): `site` = the parented construction tape (the
/// builder's cell when the tape covers it), the type is the parent building's in
/// `ORDER_STATE_UNIT_READY` (finished, waiting for the exit) or the constructed
/// type otherwise, and the state is `MOVING_OFF_SITE`/`BUILDING`.
fn resume_builder_construction(
    tasks: &mut Vec<u32>,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    builder: UnitId,
    info: &crate::unit::UnitInfo,
) {
    if !matches!(info.orders, UnitOrder::Build | UnitOrder::HaltBuilding) {
        return;
    }

    // A builder that is already tracked keeps its task (the normal in-game path;
    // the fresh-game first turn has no builders in `ORDER_BUILD` yet).
    if ctx.tm.unit_task(builder).is_some() {
        return;
    }

    let unit_type = if info.state == UnitOrderState::UnitReady {
        info.parent_unit
            .and_then(|parent| ctx.unit(parent))
            .map(|building| building.unit_type)
    } else {
        info.build_list.first().copied()
    };
    let Some(unit_type) = unit_type else {
        return;
    };

    // A construction site always produces a stationary unit: a mobile type in
    // `build_list` is a factory queue (the factory itself is the builder), never
    // a mobile builder's site.
    if unit_type.is_mobile() {
        return;
    }

    let op_state = if info.state == UnitOrderState::UnitReady {
        crate::ai::tasks::create_building_state::MOVING_OFF_SITE
    } else {
        crate::ai::tasks::create_building_state::BUILDING
    };

    // The tape is the site. The oracle re-derives `site = unit->grid`
    // (`taskcreatebuilding.cpp:84`) and can do so because the builder always
    // stands on the tape (`unitinfo.cpp:3531`). The port broke that invariant by
    // using the movement goal (`target_grid`/`move_to`) as the site identity; a
    // builder saved off its footprint was resumed at the wrong cell. Resolve the
    // site through the parented tape of the constructed footprint and restore the
    // invariant: move the builder back onto the tape, and forget the stale goal.
    let tape = crate::production::construction_tape_for_builder(
        ctx.world,
        header.team,
        builder,
        info.grid,
        unit_type,
    )
    .and_then(|tape| ctx.unit(tape));

    let site = match tape {
        Some(tape) => {
            let site = tape.grid;
            let on_tape = crate::production::site_covers(tape.unit_type, tape.grid, info.grid);
            let needs_repin =
                !on_tape || info.target_grid != site || ctx.order_data(builder).move_to != site;

            if needs_repin {
                let mut updated = info.clone();

                if !on_tape {
                    updated.grid = site;
                    crate::unit_order::update_grid_position(&mut updated);
                }

                updated.target_grid = site;
                ctx.write_unit(builder, updated);

                let mut data = ctx.order_data(builder);
                data.move_to = site;
                ctx.set_order_data(builder, data);
            }

            site
        }
        None => info.grid,
    };

    // A saved site that overlaps an existing building must not be resumed: the
    // first construction gate (`IsSafeSite`, `taskmanagebuildings.cpp:753-759`)
    // refuses a footprint that is not wholly free, and the placement gate would
    // refuse it later anyway. A finished site (`ORDER_STATE_UNIT_READY`) only
    // needs its builder's exit task — the building is already placed — so the
    // check covers the construction in progress.
    if info.state != UnitOrderState::UnitReady {
        let mut allowed = vec![builder];
        allowed.extend(crate::production::construction_site_decals_at(
            ctx.world,
            header.team,
            site,
        ));

        if !crate::production::site_is_free_except(
            ctx.world,
            header.team,
            unit_type,
            site,
            &allowed,
        ) {
            // Abort the overlapped construction: the builder is freed, the stale
            // site decals are removed, and the manager re-plans.
            crate::access::destroy_utilities(ctx.world, site, true, false, false, false);
            let mut updated = info.clone();
            updated.build_list.clear();
            updated.build_time = 0;
            updated.build_rate = 1;
            updated.orders = UnitOrder::Await;
            updated.state = UnitOrderState::ExecutingOrder;
            updated.target_grid = updated.grid;
            ctx.write_unit(builder, updated);
            return;
        }
    }

    let kind = TaskKind::CreateBuilding {
        unit_type,
        site,
        op_state,
        builder: Some(builder),
        building: None,
        manager: Some(header.id),
        needs_water_platforms: false,
        tasks: Vec::new(),
    };

    let task_id = ctx.append_task(
        header.team,
        Some(header.id),
        ctx.priority_of(header.id),
        kind,
    );

    // `TaskCreateBuilding::Init` attaches the task to the builder; a finished
    // site is activated immediately (the exit order), so the task may already be
    // gone and must not be registered in the manager's list then.
    if ctx.tm.has_task(task_id) {
        tasks.push(task_id);
    }
}

/// `TaskManageBuildings::IsUnitUsable` — a stationary team building.
pub(crate) fn manage_buildings_is_unit_usable(
    world: &crate::game::GameState,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    let Some(info) = world.unit(unit) else {
        return false;
    };

    info.team == header.team
        && !info.is_mobile()
        && info.flags & crate::enums::unit_flags::GROUND_COVER == 0
        && info.orders != UnitOrder::Idle
}
