//! Cargo demand (`UpdateMiningNeeds`) and factory unit production decisions.
//! Split from `build` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Cargo demand — UpdateMiningNeeds
// ---------------------------------------------------------------------------

/// `TaskManageBuildings::UpdateCargoDemand` (`taskmanagebuildings.cpp:1220`).
pub(crate) fn update_cargo_demand(limit: &mut i16, material: &mut i32, max_mining: i32) {
    let mut demand = -*material;

    if demand > 0 {
        demand = demand.min(i32::from(*limit));
        demand = demand.min(max_mining);

        *limit = limit.wrapping_sub(demand as i16);
        *material += demand;
    }
}

/// `TaskManageBuildings::UpdateMiningNeeds` (`taskmanagebuildings.cpp:1237`).
///
/// Returns the demand computed for the team (also stored in the task state, as
/// in C++ `cargo_demand`) and creates the communications tower when the gold
/// balance covers it.
pub(crate) fn update_mining_needs(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) -> Cargo {
    let team = header.team;
    let mut cargo_demand = Cargo::init();

    for unit_id in ctx.list(UnitListKind::MobileLandSea) {
        let Some(unit) = ctx.unit(unit_id) else {
            continue;
        };

        if unit.team != team {
            continue;
        }

        if matches!(unit.unit_type, UnitType::Engineer | UnitType::Constructor) {
            cargo_demand.raw += i32::from(unit.storage);

            if unit.unit_type == UnitType::Engineer {
                cargo_demand.raw -= 20;
            } else {
                cargo_demand.raw -= 40;
            }
        }
    }

    cargo_demand.raw = (cargo_demand.raw - 50) / 10;
    cargo_demand.fuel -= 5;

    if is_buildable(UnitType::GoldRefinery) {
        cargo_demand.gold -= cargo_gold_consumption_rate(UnitType::GoldRefinery);
    }

    for unit_id in ctx.list(UnitListKind::Stationary) {
        let Some(unit) = ctx.unit(unit_id) else {
            continue;
        };

        if unit.team != team {
            continue;
        }

        cargo_demand.raw -= cargo_raw_consumption_rate(unit.unit_type, 1);
        cargo_demand.fuel -= cargo_fuel_consumption_rate(unit.unit_type);
        cargo_demand.gold -= cargo_gold_consumption_rate(unit.unit_type);

        match cargo_type_of(unit.unit_type) {
            CargoType::Raw => cargo_demand.raw += i32::from(unit.storage) / 10,
            CargoType::Fuel => cargo_demand.fuel += i32::from(unit.storage) / 10,
            CargoType::Gold => cargo_demand.gold += i32::from(unit.storage) / 20,
            _ => {}
        }
    }

    let mut cargo_gold = cargo_demand.gold;

    for task_id in manager_tasks(kind) {
        let Some(task) = ctx.tm.task(task_id) else {
            continue;
        };

        let Some(unit_type) = task.kind.create_unit_type() else {
            continue;
        };

        cargo_gold -= cargo_gold_consumption_rate(unit_type);

        if task.kind.is_actively_building() {
            cargo_demand.raw -= cargo_raw_consumption_rate(unit_type, 1);
            cargo_demand.fuel -= cargo_fuel_consumption_rate(unit_type);
            cargo_demand.gold -= cargo_gold_consumption_rate(unit_type);
        }
    }

    for unit_id in ctx.list(UnitListKind::Stationary) {
        let Some(unit) = ctx.unit(unit_id) else {
            continue;
        };

        if unit.team != team || unit.unit_type != UnitType::MiningStation {
            continue;
        }

        let mut capacity_limit = 16i16;

        update_cargo_demand(
            &mut capacity_limit,
            &mut cargo_demand.fuel,
            i32::from(unit.fuel_mining_max),
        );
        update_cargo_demand(
            &mut capacity_limit,
            &mut cargo_demand.raw,
            i32::from(unit.raw_mining_max),
        );

        cargo_gold += i32::from(capacity_limit).min(i32::from(unit.gold_mining_max));

        update_cargo_demand(
            &mut capacity_limit,
            &mut cargo_demand.gold,
            i32::from(unit.gold_mining_max),
        );
    }

    for task_id in manager_tasks(kind) {
        let Some(task) = ctx.tm.task(task_id) else {
            continue;
        };

        if task.kind.create_unit_type() != Some(UnitType::MiningStation) {
            continue;
        }

        let mut capacity_limit = 16i16;
        let bounds = ctx.tm.task_get_bounds(ctx.world, task_id);

        // `Survey_GetTotalResourcesInArea(bounds.ulx, bounds.uly, 1, …)`.
        let (raw, gold, fuel) = crate::deploy::survey_resources_in_area(
            ctx.world,
            Point::new(bounds.ulx as i16, bounds.uly as i16),
            1,
        );

        update_cargo_demand(&mut capacity_limit, &mut cargo_demand.fuel, fuel);
        update_cargo_demand(&mut capacity_limit, &mut cargo_demand.raw, raw);

        let actively_building = task.kind.is_actively_building();

        if actively_building {
            cargo_gold += i32::from(capacity_limit).min(gold);
        }

        update_cargo_demand(&mut capacity_limit, &mut cargo_demand.gold, gold);
    }

    if let TaskKind::ManageBuildings {
        cargo_demand: stored,
        ..
    } = kind
    {
        *stored = cargo_demand;
    }

    if cargo_gold_consumption_rate(UnitType::GoldRefinery) <= cargo_gold {
        manage_create_building(
            kind,
            ctx,
            header,
            UnitType::GoldRefinery,
            TASK_PRIORITY_BUILDING_UPGRADES,
        );
    }

    cargo_demand
}

/// `TaskManageBuildings::CheckNeeds` (`taskmanagebuildings.cpp:1383`).
///
/// First the strategic build plan, then the mining demand. The C++ retry
/// reminder (`RemindTurnStart`) is unnecessary: the task manager reminds every
/// task at every turn start.
pub(crate) fn check_needs(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    if plan_next_build_job(kind, ctx, header) {
        return true;
    }

    let cargo_demand = update_mining_needs(kind, ctx, header);

    if cargo_demand.raw < 0 || cargo_demand.fuel < 0 || cargo_demand.gold < 0 {
        let team = header.team;
        let has_mining_station = ctx
            .list(UnitListKind::Stationary)
            .into_iter()
            .any(|unit_id| {
                ctx.unit(unit_id)
                    .map(|unit| unit.team == team && unit.unit_type == UnitType::MiningStation)
                    .unwrap_or(false)
            });

        let priority = if has_mining_station {
            TASK_PRIORITY_BUILDING_MEDIUM
        } else {
            TASK_PRIORITY_BUILDING_LOW
        };

        if manage_create_building(kind, ctx, header, UnitType::MiningStation, priority).is_some() {
            return true;
        }
    }

    false
}

// ---------------------------------------------------------------------------
// Unit production on factories
// ---------------------------------------------------------------------------

/// The `TaskAttackReserve::AddUnit` factory branch
/// (`taskattackreserve.cpp:136-164`).
///
/// C++ rolls a unit type per idle factory from
/// `GetFilteredWeightTable(INVALID_ID, 3)`, zeroes the weights of types another
/// factory builds or that no longer fit into the mission time, and orders the
/// rolled type through `TaskObtainUnits`. The reserve life cycle is phase A.4;
/// the manager performs the same roll so that the weight tables drive unit
/// production already at A.3. `flags = 3` disables stationary (factories must
/// not build factories) and regenerating (alien) types.
pub(crate) fn plan_unit_production(kind: &TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
    let team = header.team;
    let Some(site) = manager_site(kind) else {
        return;
    };

    let factories: Vec<UnitId> = ctx
        .list(UnitListKind::Stationary)
        .into_iter()
        .filter(|unit_id| {
            ctx.unit(*unit_id)
                .map(|unit| {
                    unit.team == team
                        && is_factory(unit.unit_type)
                        && unit.orders != UnitOrder::Idle
                        // A factory already running a production task is not
                        // "available" (C++ `FindTaskForUnit` skips `GetTask()`).
                        && ctx.tm.unit_task(*unit_id).is_none()
                })
                .unwrap_or(false)
        })
        .collect();

    for factory_id in factories {
        let Some(factory) = ctx.unit(factory_id) else {
            continue;
        };

        let Some(complex_id) = factory.complex else {
            continue;
        };

        let (material, fuel) = ctx.world.team_units[team.0 as usize]
            .get_complex(complex_id)
            .map(|complex| (complex.raw, complex.fuel))
            .unwrap_or((0, 0));

        if material <= 10 || fuel <= 10 {
            continue;
        }

        let turns_till_mission_end = task_estimate_turns_till_mission_end(ctx.world);
        let mut table =
            ctx.world.ai.players[team.0 as usize].get_filtered_weight_table(ctx.world, None, 0x03);

        for entry in table.entries_mut() {
            let Some(unit_type) = entry.unit_type else {
                continue;
            };

            let builder_matches = crate::production::builder_type(unit_type)
                .map(|builder| builder == factory.unit_type)
                .unwrap_or(false);

            let turns = ctx.world.team_units[team.0 as usize]
                .current_unit_values(unit_type as u16)
                .get_attribute(ATTRIB_TURNS);

            if !builder_matches || turns > turns_till_mission_end {
                entry.weight = 0;
            }
        }

        let unit_type = table.roll_unit_type(&mut ctx.world.rng);
        let Some(unit_type) = unit_type else {
            continue;
        };

        let mut obtain_kind = TaskKind::obtain_units(site);
        crate::ai::tasks::create::obtain_units_add_type(&mut obtain_kind, unit_type);

        // `TaskObtainUnits(this, site)` — the C++ parent is the attack reserve
        // (priority `TASK_PRIORITY_ATTACK_RESERVE_POOL`).
        ctx.append_task(
            team,
            Some(header.id),
            crate::ai::task::TASK_PRIORITY_ATTACK_RESERVE_POOL,
            obtain_kind,
        );
    }
}

/// The C++ factory types (`LANDPLT`/`LIGHTPLT`/`AIRPLT`/`SHIPYARD`/`TRAINHAL`).
pub(crate) fn is_factory(unit_type: UnitType) -> bool {
    matches!(
        unit_type,
        UnitType::HeavyVehiclePlant
            | UnitType::LightVehiclePlant
            | UnitType::AirUnitsPlant
            | UnitType::Shipyard
            | UnitType::TrainingHall
    )
}

// ---------------------------------------------------------------------------
// Assistants — CheckPower / CheckWorkers / radar
// ---------------------------------------------------------------------------

/// `TaskCreateBuilding::EstimateBuildTime` (`taskcreatebuilding.cpp:98`).
pub(crate) fn estimate_build_time(ctx: &TaskCtx<'_>, task_id: u32) -> i32 {
    let Some(task) = ctx.tm.task(task_id) else {
        return 100;
    };

    match &task.kind {
        TaskKind::CreateBuilding {
            builder: Some(builder),
            ..
        } if task.kind.is_actively_building() => ctx
            .unit(*builder)
            .map(|unit| i32::from(unit.build_time))
            .unwrap_or(100),
        _ => 100,
    }
}
