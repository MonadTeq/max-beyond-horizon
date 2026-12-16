//! Shared unit lookups: the nearest team unit, the repair shop type and the material source/truck.
//! Split from `misc` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Common searches
// ---------------------------------------------------------------------------

/// Squared distance.
pub(crate) fn distance_squared(first: Point, second: Point) -> i32 {
    let dx = i32::from(first.x) - i32::from(second.x);
    let dy = i32::from(first.y) - i32::from(second.y);
    dx * dx + dy * dy
}

/// The nearest team unit with the given type (`FindClosestBuilding`).
pub(crate) fn find_closest_unit_of_type(
    ctx: &TaskCtx<'_>,
    team: crate::team::TeamId,
    unit_type: UnitType,
    from: Point,
) -> Option<UnitId> {
    let mut best: Option<(i32, UnitId)> = None;

    for kind in [
        UnitListKind::Stationary,
        UnitListKind::MobileLandSea,
        UnitListKind::MobileAir,
        UnitListKind::GroundCover,
    ] {
        for id in ctx.list(kind) {
            let Some(info) = ctx.unit(id) else { continue };

            if info.team != team || info.unit_type != unit_type || info.hits == 0 {
                continue;
            }

            let distance = distance_squared(info.grid, from);

            if best
                .map(|(best_distance, _)| distance < best_distance)
                .unwrap_or(true)
            {
                best = Some((distance, id));
            }
        }
    }

    best.map(|(_, id)| id)
}

/// Repair shop for a unit type (`TaskRepair::GetRepairShopType`).
pub(crate) fn repair_shop_type(unit_type: UnitType) -> UnitType {
    if unit_type.is_air() {
        UnitType::Hangar
    } else if unit_type.is_sea() || unit_type.is_amphibious() {
        UnitType::Dock
    } else {
        UnitType::Depot
    }
}

/// Source of raw material — `TaskGetMaterials::FindBuilding`
/// (`taskgetmaterials.cpp:211`): the nearest stationary building of the team
/// that holds raw material (`storage > 0`).
pub(crate) fn find_source_building(
    ctx: &TaskCtx<'_>,
    team: crate::team::TeamId,
    requestor: UnitId,
) -> Option<UnitId> {
    let requestor_grid = ctx.unit(requestor).map(|info| info.grid)?;
    let mut best: Option<(i32, UnitId)> = None;

    for id in ctx.list(UnitListKind::Stationary) {
        let Some(info) = ctx.unit(id) else { continue };

        if info.team != team
            || info.hits == 0
            || info.storage <= 0
            || id == requestor
            || crate::ai::tasks::create::cargo_type_of(info.unit_type)
                != Some(crate::ai::tasks::create::CargoType::Raw)
        {
            continue;
        }

        let distance = distance_squared(info.grid, requestor_grid);

        if best
            .map(|(best_distance, _)| distance < best_distance)
            .unwrap_or(true)
        {
            best = Some((distance, id));
        }
    }

    best.map(|(_, id)| id)
}

/// Truck for the material — `TaskGetMaterials::FindTruck`
/// (`taskgetmaterials.cpp:239`): any mobile land/sea unit of the team that
/// carries raw material and waits for orders (`ORDER_AWAIT`, or a stopped
/// `ORDER_MOVE`), other than the requestor itself.
///
/// A unit with a task is a candidate only when that task is not more urgent than
/// the material request: `ComparePriority(GetPriority()) > 0`, or the same
/// priority and another `TaskGetMaterials` with a higher id
/// (`taskgetmaterials.cpp:255-273`). Without the filter the fetch takes a
/// builder that is already committed to a more urgent construction (the
/// connector chain), stalling the base.
pub(crate) fn find_truck(
    ctx: &TaskCtx<'_>,
    team: crate::team::TeamId,
    requestor: UnitId,
    request_priority: u16,
    request_task: u32,
) -> Option<UnitId> {
    let requestor_grid = ctx.unit(requestor).map(|info| info.grid)?;
    let mut best: Option<(i32, UnitId)> = None;

    for id in ctx.list(UnitListKind::MobileLandSea) {
        let Some(info) = ctx.unit(id) else { continue };

        if info.team != team
            || id == requestor
            || info.hits == 0
            || info.storage <= 0
            || crate::ai::tasks::create::cargo_type_of(info.unit_type)
                != Some(crate::ai::tasks::create::CargoType::Raw)
            || !(info.orders == UnitOrder::Await
                || (info.orders == UnitOrder::Move && info.speed == 0))
        {
            continue;
        }

        if let Some(task_id) = ctx.tm.unit_task(id) {
            let Some(task) = ctx.tm.task(task_id) else {
                continue;
            };

            let comparison = task.compare_priority(ctx.world, request_priority);
            let candidate = comparison > 0
                || (comparison == 0
                    && task.get_type() == crate::ai::task::TASK_TYPE_GET_MATERIALS
                    && task.id > request_task);

            if !candidate {
                continue;
            }
        }

        let distance = distance_squared(info.grid, requestor_grid);

        if best
            .map(|(best_distance, _)| distance < best_distance)
            .unwrap_or(true)
        {
            best = Some((distance, id));
        }
    }

    best.map(|(_, id)| id)
}
