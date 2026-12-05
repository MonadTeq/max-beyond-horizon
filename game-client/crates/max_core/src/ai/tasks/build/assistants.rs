//! Power, habitat, radar, connection, defense, frontier and mine assistants with their manager checks.
//! Split from `build` under HR-2.2; behaviour-neutral.

use super::*;

/// `TaskManageBuildings::CheckWorkers` (`taskmanagebuildings.cpp:2521`).
pub(crate) fn check_workers(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) -> bool {
    let mut total_consumption = 0;

    for unit_id in manager_units(kind) {
        if let Some(unit) = ctx.unit(unit_id) {
            let rate = cargo_life_consumption_rate(unit.unit_type);
            if rate > 0 {
                total_consumption += rate;
            }
        }
    }

    for task_id in manager_tasks(kind) {
        let Some(task) = ctx.tm.task(task_id) else {
            continue;
        };

        if !task.kind.is_actively_building() {
            continue;
        }

        if let Some(unit_type) = task.kind.create_unit_type() {
            let rate = cargo_life_consumption_rate(unit_type);
            if rate > 0 {
                total_consumption += rate;
            }
        }
    }

    let rate = -cargo_life_consumption_rate(UnitType::Habitat);

    if rate <= 0 {
        return false;
    }

    let habitat_demand = (total_consumption + rate - 1) / rate;

    create_buildings(
        kind,
        ctx,
        header,
        habitat_demand,
        UnitType::Habitat,
        TASK_PRIORITY_BUILDING_HABITAT,
    )
}

/// `TaskManageBuildings::CheckPower` (`taskmanagebuildings.cpp:2552`).
pub(crate) fn check_power(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) -> bool {
    let team = header.team;
    let mut power_consumption = 0;
    let mut power_generation = 0;
    let mut total_storage = 0;

    for unit_id in manager_units(kind) {
        let Some(unit) = ctx.unit(unit_id) else {
            continue;
        };

        let rate = cargo_power_consumption_rate(unit.unit_type);

        if rate >= 0 {
            power_consumption += rate;
        } else {
            power_generation -= rate;
        }

        if cargo_type_of(unit.unit_type) == CargoType::Air {
            total_storage += i32::from(unit.storage);
        }
    }

    let mut turns_to_build =
        crate::production::turns_to_build(ctx.world, team, UnitType::PowerStation);
    let mut total_power_generation = power_generation;

    for task_id in manager_tasks(kind) {
        let Some(task) = ctx.tm.task(task_id) else {
            continue;
        };

        if task.kind.create_unit_type() == Some(UnitType::PowerGenerator) {
            total_power_generation += 1;
        }

        if task.kind.is_actively_building()
            && task.kind.create_unit_type() == Some(UnitType::PowerStation)
        {
            turns_to_build = turns_to_build.min(estimate_build_time(ctx, task_id));
        }
    }

    for task_id in manager_tasks(kind) {
        let Some(task) = ctx.tm.task(task_id) else {
            continue;
        };

        if !task.kind.is_actively_building() || estimate_build_time(ctx, task_id) >= turns_to_build
        {
            continue;
        }

        if let Some(unit_type) = task.kind.create_unit_type() {
            let rate = cargo_power_consumption_rate(unit_type);
            if rate > 0 {
                power_consumption += rate;
            }
        }
    }

    let generation_rate = -cargo_power_consumption_rate(UnitType::PowerStation);
    let generator_rate = -cargo_power_consumption_rate(UnitType::PowerGenerator);
    let station_fuel = cargo_fuel_consumption_rate(UnitType::PowerStation);
    let generator_fuel = cargo_fuel_consumption_rate(UnitType::PowerGenerator);

    if total_storage < 50 && generation_rate > 0 && generator_fuel > 0 {
        let mut power_station_demand =
            generation_rate - (station_fuel * generator_rate) / generator_fuel;

        power_station_demand = (power_consumption + power_station_demand) / generation_rate;

        if create_buildings(
            kind,
            ctx,
            header,
            power_station_demand,
            UnitType::PowerStation,
            TASK_PRIORITY_BUILDING_POWER,
        ) {
            return true;
        }
    }

    if power_consumption > total_power_generation
        && manage_create_building(
            kind,
            ctx,
            header,
            UnitType::PowerGenerator,
            TASK_PRIORITY_BUILDING_POWER,
        )
        .is_some()
    {
        return true;
    }

    false
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// `TaskPowerAssistant::BeginTurn` — request a power station.
pub(crate) fn power_assistant_begin_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::PowerAssistant { manager } = kind else {
        return;
    };

    let Some(manager_id) = *manager else {
        ctx.remove_self(header.id);
        return;
    };

    let Some((mut manager_kind, manager_header)) = read_manager_kind(ctx, manager_id) else {
        ctx.remove_self(header.id);
        return;
    };

    check_power(&mut manager_kind, ctx, manager_header);

    write_manager_kind(ctx, manager_id, manager_kind);
}

/// `TaskHabitatAssistant` — a habitat when workers are short.
pub(crate) fn habitat_assistant_begin_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::HabitatAssistant { manager } = kind else {
        return;
    };

    let Some(manager_id) = *manager else {
        ctx.remove_self(header.id);
        return;
    };

    let Some((mut manager_kind, manager_header)) = read_manager_kind(ctx, manager_id) else {
        ctx.remove_self(header.id);
        return;
    };

    check_workers(&mut manager_kind, ctx, manager_header);

    write_manager_kind(ctx, manager_id, manager_kind);
}

/// `TaskRadarAssistant` — a radar when absent.
///
/// Simplification: `FindSiteForRadar`/`EvaluateNeedForRadar` need the
/// `AccessMap` site marking (P7); the port builds a radar when the team has none
/// and the mission still lasts long enough.
pub(crate) fn radar_assistant_begin_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::RadarAssistant { manager } = kind else {
        return;
    };

    let Some(manager_id) = *manager else {
        ctx.remove_self(header.id);
        return;
    };

    let Some((mut manager_kind, manager_header)) = read_manager_kind(ctx, manager_id) else {
        ctx.remove_self(header.id);
        return;
    };

    let team = manager_header.team;
    let turns = ctx.world.team_units[team.0 as usize]
        .current_unit_values(UnitType::Radar as u16)
        .get_attribute(ATTRIB_TURNS);

    if task_estimate_turns_till_mission_end(ctx.world) >= turns
        && get_unit_count(
            &manager_kind,
            ctx,
            UnitType::Radar,
            TASK_PRIORITY_BUILDING_RADAR,
        ) == 0
    {
        manage_create_building(
            &mut manager_kind,
            ctx,
            manager_header,
            UnitType::Radar,
            TASK_PRIORITY_BUILDING_RADAR,
        );
    }

    write_manager_kind(ctx, manager_id, manager_kind);
}

/// `TaskConnectionAssistant` — connectors between buildings.
pub(crate) fn connection_assistant_begin_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::ConnectionAssistant { manager } = kind else {
        return;
    };

    let Some(manager_id) = *manager else {
        ctx.remove_self(header.id);
        return;
    };

    if !ctx.tm.has_task(manager_id) {
        ctx.remove_self(header.id);
        return;
    }

    // `MakeConnectors`/`ConnectBuilding` require the `AccessMap` marking (P7).
    let _ = TASK_PRIORITY_BUILDING_CONNECTOR;
}

/// `TaskDefenseAssistant` — a defensive turret.
pub(crate) fn defense_assistant_begin_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::DefenseAssistant { manager, unit_type } = kind else {
        return;
    };

    let Some(manager_id) = *manager else {
        ctx.remove_self(header.id);
        return;
    };

    if !ctx.tm.has_task(manager_id) {
        ctx.remove_self(header.id);
        return;
    }

    // `FindDefenseSite` requires the `AccessMap` defense-site marking (P7).
    let _ = (unit_type, TASK_PRIORITY_BUILDING_DEFENSE);
}

/// `TaskFrontierAssistant` — frontier: mining/mine laying.
pub(crate) fn frontier_assistant_begin_turn(
    _kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    // The frontier site is chosen by `TaskUpdateTerrain`/`PlanMinefields` (P7).
    ctx.remove_self(header.id);
}

/// `TaskMineAssistant` — the minefield manager (`TaskMineAssistant`).
pub(crate) fn mine_assistant_begin_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::MineAssistant { manager } = kind else {
        return;
    };

    if let Some(manager_id) = *manager {
        if !ctx.tm.has_task(manager_id) {
            ctx.remove_self(header.id);
            return;
        }
    }

    ctx.remove_self(header.id);
}

/// `TaskUpdateTerrain` — updating the distance field (`AiPlayer_TerrainDistanceField`).
pub(crate) fn update_terrain_begin_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::UpdateTerrain { location } = kind else {
        return;
    };

    *location = Point::ZERO;
    ctx.remove_self(header.id);
}
