//! Shared `FindDestination` search: the search class, the `IsVisited` predicates and the ring scan.
//! Split from `search` under HR-2.2; behaviour-neutral.

use super::*;

/// Default search radius of a free cell (`FindDestination`) for the searches that
/// pass a literal radius in C++ (`TaskSurvey`/`TaskFindMines`: 1).
pub(crate) const SEARCH_RADIUS: i32 = 1;

/// `INFO_MAP_EXPLORED` — the reconnaissance map cell was seen by the team.
pub(crate) const INFO_MAP_EXPLORED: u8 = crate::enums::INFO_MAP_EXPLORED;

/// Which `TaskAbstractSearch` subclass runs the destination search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SearchClass {
    /// `TaskSurvey`.
    Survey,
    /// `TaskExplore`.
    Explore,
    /// `TaskFindMines`.
    FindMines,
}

/// The subclass of a search task (or `None` for any other task).
pub(crate) fn search_class(kind: &TaskKind) -> Option<SearchClass> {
    match kind {
        TaskKind::Survey { .. } => Some(SearchClass::Survey),
        TaskKind::Explore { .. } => Some(SearchClass::Explore),
        TaskKind::FindMines { .. } => Some(SearchClass::FindMines),
        _ => None,
    }
}

/// The `TaskAbstractSearch::units` list of a search task.
pub(crate) fn search_units(kind: &TaskKind) -> Option<&Vec<UnitId>> {
    match kind {
        TaskKind::Survey { search } => Some(&search.units),
        TaskKind::Explore { search, .. } => Some(&search.units),
        TaskKind::FindMines { search } => Some(&search.units),
        _ => None,
    }
}

/// Mutable access to the `TaskAbstractSearch` part of a search task.
pub(crate) fn search_units_mut(kind: &mut TaskKind) -> Option<&mut Vec<UnitId>> {
    match kind {
        TaskKind::Survey { search } => Some(&mut search.units),
        TaskKind::Explore { search, .. } => Some(&mut search.units),
        TaskKind::FindMines { search } => Some(&mut search.units),
        _ => None,
    }
}

/// `TaskAbstractSearch::point` (`GetPoint`).
pub(crate) fn search_point(kind: &TaskKind) -> Option<Point> {
    match kind {
        TaskKind::Survey { search } => Some(search.point),
        TaskKind::Explore { search, .. } => Some(search.point),
        TaskKind::FindMines { search } => Some(search.point),
        _ => None,
    }
}

/// The search radius C++ passes to `FindDestination`.
pub(crate) fn search_radius(class: SearchClass, unit: &UnitInfo) -> i32 {
    match class {
        // `TaskExplore::Execute` (`taskexplore.cpp:91`):
        // `unit.GetBaseValues()->GetAttribute(ATTRIB_SCAN)`.
        SearchClass::Explore => unit
            .base_values
            .get_attribute(ATTRIB_SCAN)
            .max(SEARCH_RADIUS),
        // `TaskSurvey::MoveFinishedCallback`/`TaskFindMines::Execute`:
        // `FindDestination(unit, 1)`.
        SearchClass::Survey | SearchClass::FindMines => SEARCH_RADIUS,
    }
}

/// In-map check (`Access_IsInsideBounds`).
pub(crate) fn is_inside_map(site: Point) -> bool {
    site.x >= 0 && site.y >= 0 && site.x < MAP_WIDTH && site.y < MAP_HEIGHT
}

/// `Task::IsReadyForOrders(this)` — ready *for this task*.
pub(crate) fn is_ready_for_task(ctx: &TaskCtx<'_>, header: TaskHeader, unit: UnitId) -> bool {
    ctx.tm.unit_task(unit) == Some(header.id) && ctx.ready_to_take_orders(unit)
}

// ---------------------------------------------------------------------------
// `IsVisited` implementations
// ---------------------------------------------------------------------------

/// `TaskExplore::IsVisited` (`taskexplore.cpp:108`).
///
/// Water units (`FASTBOAT`/`SUBMARNE`, i.e. `Escort`/`Submarine`) skip non-water
/// cells, every other unit skips non-land cells; after the surface check the
/// cell is visited only if the team's `info_map` has `INFO_MAP_EXPLORED`.
pub(crate) fn explore_is_visited(
    world: &crate::game::GameState,
    team: TeamId,
    unit: &UnitInfo,
    point: Point,
) -> bool {
    let surface = surface_type(world, point);

    if matches!(unit.unit_type, UnitType::Escort | UnitType::Submarine) {
        if surface != SURFACE_TYPE_WATER {
            return true;
        }
    } else if surface != SURFACE_TYPE_LAND {
        return true;
    }

    let player = &world.ai.players[team.0 as usize];
    let index = point.y as usize * MAP_WIDTH as usize + point.x as usize;

    player.info_map.get(index).copied().unwrap_or(0) & INFO_MAP_EXPLORED != 0
}

/// `TaskSurvey::IsVisited` (`tasksurvey.cpp:131`) — the team knows the tile's
/// resources (`ResourceManager_CargoMap & hash_team_id`).
pub(crate) fn survey_is_visited(
    world: &crate::game::GameState,
    team: TeamId,
    point: Point,
) -> bool {
    world
        .map
        .resources
        .get(point.x, point.y)
        .is_visible_to(team.0)
}

/// `TaskFindMines::IsVisited` (`taskfindmines.cpp:92`) — `AiPlayer::GetMineMapEntry(site) <= 0`.
pub(crate) fn find_mines_visited_for_team(
    world: &crate::game::GameState,
    team: TeamId,
    point: Point,
) -> bool {
    let player = &world.ai.players[team.0 as usize];
    let index = point.y as usize * MAP_WIDTH as usize + point.x as usize;

    player.mine_map.get(index).copied().unwrap_or(0) <= 0
}

/// The subclass predicate of `TaskAbstractSearch::IsVisited` (`sub_3DFCF`).
pub(crate) fn is_visited(
    world: &crate::game::GameState,
    team: TeamId,
    class: SearchClass,
    unit: &UnitInfo,
    point: Point,
) -> bool {
    match class {
        SearchClass::Survey => survey_is_visited(world, team, point),
        SearchClass::Explore => explore_is_visited(world, team, unit, point),
        SearchClass::FindMines => find_mines_visited_for_team(world, team, point),
    }
}

// ---------------------------------------------------------------------------
// Damage potential (`Search`/`SearchTrySite`)
// ---------------------------------------------------------------------------

/// `AiPlayer::GetDamagePotentialMap(unit, CAUTION_LEVEL_AVOID_ALL_DAMAGE)`.
pub(crate) fn damage_map(
    world: &crate::game::GameState,
    team: TeamId,
    unit: &UnitInfo,
) -> Option<crate::ai::ThreatMap> {
    crate::ai::strategy::get_damage_potential_map(world, team, unit, CautionLevel::AvoidAllDamage)
}

/// `damage_potential_map[x][y] < 1` — the cell is free of known threats.
pub(crate) fn is_safe(map: Option<&crate::ai::ThreatMap>, site: Point) -> bool {
    match map {
        Some(map) => map.damage_at(i32::from(site.x), i32::from(site.y)) < 1,
        // Without an AI player (non-computer team) no threat is known.
        None => true,
    }
}

// ---------------------------------------------------------------------------
// `FindDestination` (TaskSearchDestination)
// ---------------------------------------------------------------------------

/// `TaskSearchDestination::sub_3DFCF` — not visited and enterable.
pub(crate) fn is_search_candidate(
    ctx: &TaskCtx<'_>,
    team: TeamId,
    class: SearchClass,
    unit: &UnitInfo,
    map: Option<&crate::ai::ThreatMap>,
    site: Point,
) -> bool {
    if !is_inside_map(site) || is_visited(ctx.world, team, class, unit, site) || !is_safe(map, site)
    {
        return false;
    }

    ctx.accessible(
        unit.unit_type,
        unit.team,
        site,
        crate::access::ACCESS_MODIFIER_ENEMY_SAME_CLASS_BLOCKS,
    )
}

/// `TaskSearchDestination::Search` + `SearchTrySite`
/// (`tasksearchdestination.cpp:171-325`).
///
/// `task_point` is `TaskAbstractSearch::GetPoint()`: the site the search is
/// oriented at. `SearchTrySite` walks from the found cell away from that point by
/// up to `radius` cells while the cells stay valid, and moves the unit there.
pub(crate) fn find_search_destination(
    ctx: &TaskCtx<'_>,
    team: TeamId,
    class: SearchClass,
    task_point: Point,
    unit: &UnitInfo,
    radius: i32,
) -> Option<Point> {
    let map = damage_map(ctx.world, team, unit);
    let center = unit.grid;
    let max_radius = i32::from(MAP_WIDTH) + i32::from(MAP_HEIGHT);

    let mut found: Option<Point> = None;

    // `TaskSearchDestination::Init` aims the spiral at the task point
    // (`spiral_target = search_task->GetPoint()`, `tasksearchdestination.cpp:64-84`):
    // the ring walk starts on the side of that point, not at the top-left cell.
    // The port walks the **Chebyshev ring** around the unit; taking its first
    // cell (top-left to bottom-right) biased every step to `(-1, -1)`. A surveyor
    // therefore drove to the map corner `(0, 0)` and walked the border for ten
    // turns (`QA-4AI-SURVEY-CORNER`). `TaskSurvey` takes the ring cell closest to
    // the task point — the side where the C++ spiral starts — so the search stays
    // around its point of interest instead of the corner. `TaskExplore` and
    // `TaskFindMines` keep the first-cell order: their phase-5 routes are
    // digest-pinned. The candidate set (not visited, accessible, safe, inside
    // the map) and the radius order are unchanged.
    'rings: for current in 1..=max_radius {
        let mut ring_best: Option<(Point, i32)> = None;

        for dy in -current..=current {
            for dx in -current..=current {
                if dx.abs() != current && dy.abs() != current {
                    continue;
                }

                let site = Point::new(center.x + dx as i16, center.y + dy as i16);

                if !is_search_candidate(ctx, team, class, unit, map.as_ref(), site) {
                    continue;
                }

                if class != SearchClass::Survey {
                    found = Some(site);
                    break 'rings;
                }

                let distance = crate::access::squared_distance(task_point, site);

                if ring_best.is_none_or(|(_, best)| distance < best) {
                    ring_best = Some((site, distance));
                }
            }
        }

        if let Some((site, _)) = ring_best {
            found = Some(site);
            break 'rings;
        }
    }

    let site = found?;

    // `SearchTrySite`: `direction = UnitsManager_GetTargetAngle(site - point)`.
    let direction = crate::combat::get_target_angle(
        i32::from(site.x) - i32::from(task_point.x),
        i32::from(site.y) - i32::from(task_point.y),
    ) & 0x7;
    let offset = DIRECTION_OFFSETS[direction as usize];

    let mut best_site = site;
    let mut cursor = site;

    let mut i = radius;
    while i > 0 {
        cursor = Point::new(cursor.x + offset.x, cursor.y + offset.y);

        if !is_inside_map(cursor)
            || is_visited(ctx.world, team, class, unit, cursor)
            || !is_safe(map.as_ref(), cursor)
            || !ctx.accessible(
                unit.unit_type,
                unit.team,
                cursor,
                crate::access::ACCESS_MODIFIER_ENEMY_SAME_CLASS_BLOCKS,
            )
        {
            break;
        }

        best_site = cursor;
        i -= 1;
    }

    Some(best_site)
}

#[cfg(test)]
#[path = "search_destination_tests.rs"]
mod tests;
