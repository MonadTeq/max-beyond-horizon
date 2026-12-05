//! `PlanNextBuildJob` and the team-rank helpers of the build plan.
//! Split from `build` under HR-2.2; behaviour-neutral.

use super::*;

/// `TaskManageBuildings::IsSupremeTeam` (`taskmanagebuildings.cpp:945`).
///
/// The C++ loop compares the team with **every** active team including itself,
/// so a team with points always fails the `team_points <= other_points` check.
/// The behavior is kept as is (a 1:1 port, not a wish).
pub(crate) fn is_supreme_team(world: &crate::game::GameState, team: TeamId) -> bool {
    let team_points = i64::from(world.teams[team.0 as usize].team_points);

    if team_points <= 0 {
        return false;
    }

    for other in 0..crate::game::PLAYER_TEAM_COUNT {
        if world.teams[other].team_type != crate::team::TeamKind::None
            && team_points <= i64::from(world.teams[other].team_points)
        {
            return false;
        }
    }

    true
}

/// `TaskManageBuildings::GetHighestGreenHouseCount` (`taskmanagebuildings.cpp:967`).
pub(crate) fn get_highest_greenhouse_count(world: &crate::game::GameState, team: TeamId) -> i32 {
    // `PLAYER_TEAM_MAX` slots: ALIEN buildings are counted (C++ indexes the
    // array by team) but never considered for the highest opponent count.
    let mut counts = [0i32; crate::game::TEAM_SLOTS];

    for unit_id in world.unit_list(UnitListKind::Stationary) {
        if let Some(unit) = world.unit(*unit_id) {
            if unit.unit_type == UnitType::EcoSphere {
                counts[unit.team.0 as usize] += 1;
            }
        }
    }

    for unit_id in world.unit_list(UnitListKind::MobileLandSea) {
        if let Some(unit) = world.unit(*unit_id) {
            if unit.unit_type == UnitType::Constructor
                && unit.orders == UnitOrder::Build
                && unit.state == crate::enums::UnitOrderState::BuildInProgress
                && unit.build_list.first().copied() == Some(UnitType::EcoSphere)
            {
                counts[unit.team.0 as usize] += 1;
            }
        }
    }

    let mut highest = 0;
    for (index, count) in counts
        .iter()
        .enumerate()
        .take(crate::game::PLAYER_TEAM_COUNT)
    {
        if index != team.0 as usize {
            highest = highest.max(*count);
        }
    }

    highest
}

/// `TaskManageBuildings::PlanNextBuildJob` (`taskmanagebuildings.cpp:1011`).
///
/// The strategy now drives which factories and support buildings the AI adds;
/// the turn heuristic (mine/storage/generator/radar on fixed turns) is gone.
pub(crate) fn plan_next_build_job(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) -> bool {
    if manager_units(kind).is_empty() {
        return false;
    }

    let team = header.team;

    // `LIGHTPLT`: the first factory of every base.
    if get_unit_count(
        kind,
        ctx,
        UnitType::LightVehiclePlant,
        TASK_PRIORITY_BUILDING_LIGHT_PLANT,
    ) == 0
        && manage_create_building(
            kind,
            ctx,
            header,
            UnitType::LightVehiclePlant,
            TASK_PRIORITY_BUILDING_LIGHT_PLANT,
        )
        .is_some()
    {
        return true;
    }

    // `LANDPLT`: the second one.
    if get_unit_count(
        kind,
        ctx,
        UnitType::HeavyVehiclePlant,
        TASK_PRIORITY_BUILDING_HEAVY_PLANT,
    ) == 0
        && manage_create_building(
            kind,
            ctx,
            header,
            UnitType::HeavyVehiclePlant,
            TASK_PRIORITY_BUILDING_HEAVY_PLANT,
        )
        .is_some()
    {
        return true;
    }

    // Both plants exist: the support block.
    {
        let unit_count_lightplant = get_unit_count(kind, ctx, UnitType::LightVehiclePlant, 0x00);
        let unit_count_landplant = get_unit_count(kind, ctx, UnitType::HeavyVehiclePlant, 0x00);
        let unit_count_airplant = get_unit_count(kind, ctx, UnitType::AirUnitsPlant, 0x00);
        let unit_count_shipyard = get_unit_count(kind, ctx, UnitType::Shipyard, 0x00);
        let unit_count_trainhall = get_unit_count(kind, ctx, UnitType::TrainingHall, 0x00);
        let total_unit_count = unit_count_lightplant
            + unit_count_landplant
            + unit_count_airplant
            + unit_count_shipyard
            + unit_count_trainhall;

        if unit_count_lightplant > 0 && unit_count_landplant > 0 {
            if get_unit_count(
                kind,
                ctx,
                UnitType::AirUnitsPlant,
                TASK_PRIORITY_BUILDING_HEAVY_PLANT,
            ) == 0
                && manage_create_building(
                    kind,
                    ctx,
                    header,
                    UnitType::AirUnitsPlant,
                    TASK_PRIORITY_BUILDING_HEAVY_PLANT,
                )
                .is_some()
            {
                return true;
            }

            if get_unit_count(kind, ctx, UnitType::Habitat, TASK_PRIORITY_BUILDING_HABITAT) == 0
                && manage_create_building(
                    kind,
                    ctx,
                    header,
                    UnitType::Habitat,
                    TASK_PRIORITY_BUILDING_HABITAT,
                )
                .is_some()
            {
                return true;
            }

            if get_unit_count(
                kind,
                ctx,
                UnitType::EcoSphere,
                TASK_PRIORITY_BUILDING_GREENHOUSE,
            ) == 0
                && manage_create_building(
                    kind,
                    ctx,
                    header,
                    UnitType::EcoSphere,
                    TASK_PRIORITY_BUILDING_GREENHOUSE,
                )
                .is_some()
            {
                return true;
            }

            if get_unit_count(
                kind,
                ctx,
                UnitType::ResearchCentre,
                TASK_PRIORITY_BUILDING_UPGRADES,
            ) == 0
                && manage_create_building(
                    kind,
                    ctx,
                    header,
                    UnitType::ResearchCentre,
                    TASK_PRIORITY_BUILDING_UPGRADES,
                )
                .is_some()
            {
                return true;
            }

            if unit_count_airplant > 0 {
                // `GetGreenhouseRatio()` is rolled in `Init` before the first
                // turn; the `max(0)` guard only covers a not-yet-initialized
                // player (-1), where C++ would wrap the unsigned ratio.
                let greenhouse_ratio = i32::from(
                    ctx.world.ai.players[team.0 as usize]
                        .greenhouse_ratio
                        .max(0),
                );
                let greenhouse_demand = (greenhouse_ratio * total_unit_count) / 10;

                if create_buildings(
                    kind,
                    ctx,
                    header,
                    greenhouse_demand,
                    UnitType::EcoSphere,
                    TASK_PRIORITY_BUILDING_GREENHOUSE,
                ) {
                    return true;
                }

                let research_demand = get_unit_count(
                    kind,
                    ctx,
                    UnitType::EcoSphere,
                    TASK_PRIORITY_BUILDING_UPGRADES,
                );

                if create_buildings(
                    kind,
                    ctx,
                    header,
                    research_demand,
                    UnitType::ResearchCentre,
                    TASK_PRIORITY_BUILDING_UPGRADES,
                ) {
                    return true;
                }

                if is_supreme_team(ctx.world, team) {
                    let demand = get_highest_greenhouse_count(ctx.world, team) + 1;

                    if create_buildings(
                        kind,
                        ctx,
                        header,
                        demand,
                        UnitType::EcoSphere,
                        TASK_PRIORITY_BUILDING_GREENHOUSE,
                    ) {
                        return true;
                    }
                }
            }
        }

        let total_unit_count = total_unit_count / 3;

        match ctx.world.ai.players[team.0 as usize].strategy {
            crate::enums::AiStrategy::Defensive => {
                if create_buildings(
                    kind,
                    ctx,
                    header,
                    total_unit_count,
                    UnitType::LightVehiclePlant,
                    TASK_PRIORITY_BUILDING_EXPANSION,
                ) {
                    return true;
                }
            }

            crate::enums::AiStrategy::Missiles => {}

            crate::enums::AiStrategy::Air => {
                if get_unit_count(
                    kind,
                    ctx,
                    UnitType::AirUnitsPlant,
                    TASK_PRIORITY_BUILDING_HEAVY_PLANT,
                ) == 0
                    && manage_create_building(
                        kind,
                        ctx,
                        header,
                        UnitType::AirUnitsPlant,
                        TASK_PRIORITY_BUILDING_HEAVY_PLANT,
                    )
                    .is_some()
                {
                    return true;
                }

                if create_buildings(
                    kind,
                    ctx,
                    header,
                    total_unit_count,
                    UnitType::AirUnitsPlant,
                    TASK_PRIORITY_BUILDING_EXPANSION,
                ) {
                    return true;
                }
            }

            crate::enums::AiStrategy::Sea => {
                if get_unit_count(
                    kind,
                    ctx,
                    UnitType::Shipyard,
                    TASK_PRIORITY_BUILDING_HEAVY_PLANT,
                ) == 0
                    && manage_create_building(
                        kind,
                        ctx,
                        header,
                        UnitType::Shipyard,
                        TASK_PRIORITY_BUILDING_HEAVY_PLANT,
                    )
                    .is_some()
                {
                    return true;
                }

                if create_buildings(
                    kind,
                    ctx,
                    header,
                    total_unit_count,
                    UnitType::Shipyard,
                    TASK_PRIORITY_BUILDING_EXPANSION,
                ) {
                    return true;
                }
            }

            crate::enums::AiStrategy::ScoutHorde => {
                if create_buildings(
                    kind,
                    ctx,
                    header,
                    total_unit_count,
                    UnitType::LightVehiclePlant,
                    TASK_PRIORITY_BUILDING_EXPANSION,
                ) {
                    return true;
                }
            }

            crate::enums::AiStrategy::TankHorde => {
                if create_buildings(
                    kind,
                    ctx,
                    header,
                    total_unit_count,
                    UnitType::HeavyVehiclePlant,
                    TASK_PRIORITY_BUILDING_EXPANSION,
                ) {
                    return true;
                }
            }

            crate::enums::AiStrategy::FastAttack => {
                if create_buildings(
                    kind,
                    ctx,
                    header,
                    total_unit_count / 2,
                    UnitType::LightVehiclePlant,
                    TASK_PRIORITY_BUILDING_EXPANSION,
                ) {
                    return true;
                }

                if create_buildings(
                    kind,
                    ctx,
                    header,
                    total_unit_count / 2,
                    UnitType::HeavyVehiclePlant,
                    TASK_PRIORITY_BUILDING_EXPANSION,
                ) {
                    return true;
                }
            }

            crate::enums::AiStrategy::CombinedArms => {
                if create_buildings(
                    kind,
                    ctx,
                    header,
                    total_unit_count,
                    UnitType::HeavyVehiclePlant,
                    TASK_PRIORITY_BUILDING_EXPANSION,
                ) {
                    return true;
                }
            }

            crate::enums::AiStrategy::Espionage => {
                if get_unit_count(
                    kind,
                    ctx,
                    UnitType::TrainingHall,
                    TASK_PRIORITY_BUILDING_HEAVY_PLANT,
                ) == 0
                    && manage_create_building(
                        kind,
                        ctx,
                        header,
                        UnitType::TrainingHall,
                        TASK_PRIORITY_BUILDING_HEAVY_PLANT,
                    )
                    .is_some()
                {
                    return true;
                }

                if create_buildings(
                    kind,
                    ctx,
                    header,
                    total_unit_count,
                    UnitType::TrainingHall,
                    TASK_PRIORITY_BUILDING_EXPANSION,
                ) {
                    return true;
                }
            }

            crate::enums::AiStrategy::Random => {}
        }
    }

    // Repair shops and their capacity upkeep.
    if get_unit_count(kind, ctx, UnitType::HeavyVehiclePlant, 0x00) > 0
        && get_unit_count(
            kind,
            ctx,
            UnitType::Depot,
            TASK_PRIORITY_BUILDING_REPAIR_SHOP,
        ) == 0
        && manage_create_building(
            kind,
            ctx,
            header,
            UnitType::Depot,
            TASK_PRIORITY_BUILDING_REPAIR_SHOP,
        )
        .is_some()
    {
        return true;
    }

    if get_unit_count(kind, ctx, UnitType::AirUnitsPlant, 0x00) > 0
        && get_unit_count(
            kind,
            ctx,
            UnitType::Hangar,
            TASK_PRIORITY_BUILDING_REPAIR_SHOP,
        ) == 0
        && manage_create_building(
            kind,
            ctx,
            header,
            UnitType::Hangar,
            TASK_PRIORITY_BUILDING_REPAIR_SHOP,
        )
        .is_some()
    {
        return true;
    }

    if get_unit_count(kind, ctx, UnitType::Shipyard, 0x00) > 0
        && get_unit_count(
            kind,
            ctx,
            UnitType::Dock,
            TASK_PRIORITY_BUILDING_REPAIR_SHOP,
        ) == 0
        && manage_create_building(
            kind,
            ctx,
            header,
            UnitType::Dock,
            TASK_PRIORITY_BUILDING_REPAIR_SHOP,
        )
        .is_some()
    {
        return true;
    }

    if get_unit_count(kind, ctx, UnitType::TrainingHall, 0x00) > 0
        && get_unit_count(
            kind,
            ctx,
            UnitType::Barracks,
            TASK_PRIORITY_MANAGE_BUILDINGS,
        ) == 0
        && manage_create_building(
            kind,
            ctx,
            header,
            UnitType::Barracks,
            TASK_PRIORITY_MANAGE_BUILDINGS,
        )
        .is_some()
    {
        return true;
    }

    if get_unit_count(kind, ctx, UnitType::AirUnitsPlant, 0x00) > 0
        && get_unit_count(
            kind,
            ctx,
            UnitType::Shipyard,
            TASK_PRIORITY_BUILDING_HEAVY_PLANT,
        ) == 0
        && manage_create_building(
            kind,
            ctx,
            header,
            UnitType::Shipyard,
            TASK_PRIORITY_BUILDING_HEAVY_PLANT,
        )
        .is_some()
    {
        return true;
    }

    // `Access_GetRepairShopClientCount`: one shop per `capacity * 2` clients.
    for (shop, priority) in [
        (UnitType::Depot, TASK_PRIORITY_BUILDING_REPAIR_SHOP),
        (UnitType::Hangar, TASK_PRIORITY_BUILDING_REPAIR_SHOP),
        (UnitType::Dock, TASK_PRIORITY_BUILDING_REPAIR_SHOP),
        (UnitType::Barracks, TASK_PRIORITY_MANAGE_BUILDINGS),
    ] {
        let clients = crate::access::get_repair_shop_client_count(ctx.world, team, shop);
        let capacity = ctx.world.team_units[team.0 as usize]
            .base_unit_values(shop as u16)
            .get_attribute(ATTRIB_STORAGE);

        if capacity <= 0 {
            continue;
        }

        if get_unit_count(kind, ctx, shop, priority) < clients / (capacity * 2)
            && manage_create_building(kind, ctx, header, shop, priority).is_some()
        {
            return true;
        }
    }

    false
}
