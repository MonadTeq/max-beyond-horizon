//! Rubble and mine clearing, scavenging, mine laying and zone clearing.
//! Split from `misc` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// TaskRemoveRubble / TaskRemoveMines
// ---------------------------------------------------------------------------

/// The cleaner unit type for the target.
///
/// `TaskRemoveMines::ObtainUnit` (`taskremovemines.cpp:101`) picks the layer by
/// the modified surface at the mine cell: `MINELAYR` on land, `SEAMNLYR` on
/// water (the sea variant exists exactly for this), while rubble is removed by
/// a `BULLDOZR` (`taskremoverubble.cpp:256`).
pub(crate) fn clearer_type_for(ctx: &TaskCtx<'_>, target: &crate::unit::UnitInfo) -> UnitType {
    if target.unit_type == UnitType::LandMine || target.unit_type == UnitType::SeaMine {
        if crate::access::modified_surface_type(ctx.world, target.grid, false)
            == crate::access::SURFACE_TYPE_LAND
        {
            UnitType::MineLayer
        } else {
            UnitType::SeaMineLayer
        }
    } else {
        UnitType::Bulldozer
    }
}

pub(crate) fn remove_rubble_end_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let state = match kind {
        TaskKind::RemoveRubble(state) => state,
        TaskKind::RemoveMines { rubble } => rubble,
        _ => return,
    };

    let Some(target) = state.target else {
        ctx.remove_self(header.id);
        return;
    };

    let Some(target_info) = ctx.unit(target) else {
        ctx.remove_self(header.id);
        return;
    };

    let team = target_info.team;
    let clearer_type = clearer_type_for(ctx, &target_info);

    if state.unit.is_none() {
        match find_closest_unit_of_type(ctx, team, clearer_type, target_info.grid) {
            Some(unit) => {
                state.unit = Some(unit);
                ctx.attach(header.id, unit);
            }
            None => {
                if !state.unit_requested {
                    state.unit_requested = true;
                    let mut obtain = TaskKind::obtain_units(target_info.grid);
                    crate::ai::tasks::create::obtain_units_add_type(&mut obtain, clearer_type);
                    ctx.append_task(team, Some(header.id), TASK_PRIORITY_REMOVE_RUBBLE, obtain);
                }
                return;
            }
        }
    }

    let Some(clearer) = state.unit else { return };
    let Some(clearer_info) = ctx.unit(clearer) else {
        state.unit = None;
        return;
    };

    if clearer_info.grid == target_info.grid {
        // `TaskRemoveRubble::Execute` (`taskremoverubble.cpp:102`): the clear starts
        // only when the bulldozer stands on the rubble's **exact** cell (the anchor
        // of a 2×2 wreck) — not merely next to it. `StartClearing` then drives it
        // into the middle of the tape (`unitinfo.cpp:4414`).
        if clearer_info.orders == UnitOrder::Await {
            let clearing_time = if target_info.flags & crate::enums::unit_flags::BUILDING != 0 {
                4
            } else {
                1
            };

            if let Some(mut clearer_info) = ctx.unit(clearer) {
                clearer_info.target_grid = target_info.grid;
                // `unit.SetParent(&*target)` + `build_time = 4/1`
                // (`taskremoverubble.cpp:104-106`); `SpawnNewUnit` clears the parent
                // and reads the large-rubble footprint from it.
                clearer_info.parent_unit = Some(target);
                clearer_info.build_time = clearing_time;
                ctx.write_unit(clearer, clearer_info);
            }

            let mut data = ctx.order_data(clearer);
            data.move_to = target_info.grid;
            ctx.set_order_data(clearer, data);

            ctx.set_new_order(clearer, UnitOrder::Clear, UnitOrderState::Init);
        }
    } else if clearer_info.orders == UnitOrder::Await || clearer_info.orders == UnitOrder::Sentry {
        let priority = ctx.priority_of(header.id);
        let move_kind =
            TaskKind::move_to(clearer, target_info.grid, 1, CautionLevel::AvoidAllDamage);
        ctx.append_task(team, Some(header.id), priority, move_kind);
    }
}

// ---------------------------------------------------------------------------
// TaskScavenge
// ---------------------------------------------------------------------------

pub(crate) fn scavenge_end_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
    let TaskKind::Scavenge { units, .. } = kind else {
        return;
    };

    units.retain(|unit| ctx.unit(*unit).map(|info| info.hits > 0).unwrap_or(false));

    // Recruiting engineers/bulldozers.
    if units.is_empty() {
        for id in ctx.list(UnitListKind::MobileLandSea) {
            let Some(info) = ctx.unit(id) else { continue };
            if info.team == header.team
                && matches!(info.unit_type, UnitType::Engineer | UnitType::Bulldozer)
                && crate::ai::task::task_is_recruitable(
                    ctx.tm,
                    ctx.world,
                    id,
                    header.team,
                    TASK_PRIORITY_SCAVENGE,
                )
            {
                units.push(id);
                ctx.attach(header.id, id);
            }
        }

        if units.is_empty() {
            ctx.remove_self(header.id);
            return;
        }
    }

    // Rubble on the map (`TaskScavenge`).
    let mut site: Option<Point> = None;
    for id in ctx.list(UnitListKind::Stationary) {
        let Some(info) = ctx.unit(id) else { continue };
        if matches!(
            info.unit_type,
            UnitType::LargeRubble | UnitType::SmallRubble
        ) {
            site = Some(info.grid);
            break;
        }
    }

    if let Some(target) = site {
        for unit in units.clone() {
            let Some(info) = ctx.unit(unit) else { continue };

            if info.orders != UnitOrder::Await && info.orders != UnitOrder::Sentry {
                continue;
            }

            let priority = ctx.priority_of(header.id);
            let move_kind = TaskKind::move_to(unit, target, 1, CautionLevel::AvoidNextTurnsFire);
            ctx.append_task(info.team, Some(header.id), priority, move_kind);
        }
    }
}

/// `TaskScavenge::IsUnitUsable`.
pub(crate) fn scavenge_is_unit_usable(
    world: &crate::game::GameState,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    let Some(info) = world.unit(unit) else {
        return false;
    };

    info.team == header.team
        && matches!(info.unit_type, UnitType::Engineer | UnitType::Bulldozer)
        && info.hits > 0
}

// ---------------------------------------------------------------------------
// TaskPlaceMines
// ---------------------------------------------------------------------------

pub(crate) fn place_mines_end_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
    let TaskKind::PlaceMines {
        units,
        mine_layer_count,
        sea_mine_layer_count,
    } = kind
    else {
        return;
    };

    units.retain(|unit| ctx.unit(*unit).map(|info| info.hits > 0).unwrap_or(false));

    let mut layers = 0;
    let mut sea_layers = 0;

    for id in ctx.list(UnitListKind::MobileLandSea) {
        let Some(info) = ctx.unit(id) else { continue };
        if info.team != header.team {
            continue;
        }

        match info.unit_type {
            UnitType::MineLayer => layers += 1,
            UnitType::SeaMineLayer => sea_layers += 1,
            _ => {}
        }
    }

    *mine_layer_count = layers;
    *sea_mine_layer_count = sea_layers;

    // Minelaying site: the first frontier (`INFO_MAP_FRONTIER`) of the info map.
    let player = &ctx.world.ai.players[header.team.0 as usize];
    let mut frontier: Option<Point> = None;

    for y in 0..crate::geo::MAP_HEIGHT {
        for x in 0..crate::geo::MAP_WIDTH {
            let index = y as usize * crate::geo::MAP_WIDTH as usize + x as usize;
            if player.info_map[index] & crate::enums::INFO_MAP_FRONTIER != 0 {
                frontier = Some(Point::new(x, y));
                break;
            }
        }
        if frontier.is_some() {
            break;
        }
    }

    let Some(site) = frontier else {
        return;
    };

    for unit in units.clone() {
        let Some(info) = ctx.unit(unit) else { continue };

        if info.orders != UnitOrder::Await && info.orders != UnitOrder::Sentry {
            continue;
        }

        let priority = ctx.priority_of(header.id);
        let move_kind = TaskKind::move_to(unit, site, 1, CautionLevel::AvoidNextTurnsFire);
        ctx.append_task(info.team, Some(header.id), priority, move_kind);
    }
}

/// `TaskPlaceMines::IsUnitUsable`.
pub(crate) fn place_mines_is_unit_usable(
    world: &crate::game::GameState,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    let Some(info) = world.unit(unit) else {
        return false;
    };

    info.team == header.team
        && matches!(info.unit_type, UnitType::MineLayer | UnitType::SeaMineLayer)
        && info.hits > 0
}

pub(crate) fn clear_zone_end_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
    let TaskKind::ClearZone {
        state,
        zones,
        moving_unit,
    } = kind
    else {
        return;
    };

    if zones.is_empty() {
        ctx.remove_self(header.id);
        return;
    }

    *state = clear_zone_state::EXAMINING_ZONES;

    let site = zones[0];
    let occupant = ctx.world.units_at(site).iter().copied().find(|id| {
        ctx.unit(*id)
            .map(|info| {
                info.team != header.team
                    || matches!(
                        info.unit_type,
                        UnitType::LargeRubble | UnitType::SmallRubble | UnitType::LandMine
                    )
            })
            .unwrap_or(false)
    });

    match occupant {
        Some(target) => {
            *state = clear_zone_state::MOVING_UNIT;

            let existing = moving_unit.and_then(|id| ctx.unit(id)).is_some();
            if !existing {
                *moving_unit = None;

                let priority = TASK_PRIORITY_REMOVE_RUBBLE_LOW;
                let kind_task = TaskKind::RemoveRubble(crate::ai::tasks::RemoveRubbleState {
                    unit: None,
                    target: Some(target),
                    site,
                    unit_requested: false,
                });
                ctx.append_task(header.team, Some(header.id), priority, kind_task);
            }
        }
        None => {
            zones.remove(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::tasks::RemoveRubbleState;
    use crate::team::TeamId;

    /// A RED bulldozer and a 2×2 wreck, with the `TaskRemoveRubble` queued.
    fn clearing_state(bulldozer_grid: Point) -> (crate::game::GameState, UnitId, UnitId, u32) {
        let mut state = crate::game::GameState::new();
        // Units need the real base attributes (`hits > 0`), otherwise
        // `find_closest_unit_of_type` skips them.
        state.team_units[0] = crate::TeamUnits::with_clan(crate::enums::TeamClan::Random);
        let site = Point::new(20, 20);
        let rubble = state
            .spawn_unit(UnitType::LargeRubble, TeamId::RED, site, 0)
            .expect("rubble");
        let bulldozer = state
            .spawn_unit(UnitType::Bulldozer, TeamId::RED, bulldozer_grid, 0)
            .expect("bulldozer");

        let task = state.ai_append_task(
            TeamId::RED,
            None,
            TASK_PRIORITY_REMOVE_RUBBLE,
            TaskKind::RemoveRubble(RemoveRubbleState {
                unit: None,
                target: Some(rubble),
                site,
                unit_requested: false,
            }),
        );

        (state, bulldozer, rubble, task)
    }

    fn run_end_turn(state: &mut crate::game::GameState, task: u32) {
        state.with_task_manager(|task_manager, world| {
            let header = task_manager.task(task).expect("task").header();
            let mut kind = task_manager.task(task).expect("task").kind.clone();

            {
                let mut ctx = TaskCtx::new(task_manager, world);
                remove_rubble_end_turn(&mut kind, &mut ctx, header);
            }

            task_manager.task_mut(task).expect("task").kind = kind;
        });
    }

    /// `TaskRemoveRubble::Execute` (`taskremoverubble.cpp:102`): the clear starts
    /// only when the bulldozer stands on the rubble's exact cell. The old port
    /// gate was `distance_squared <= 1`, which started clearing from a diagonal
    /// neighbour and never drove the bulldozer onto the wreck's centre.
    #[test]
    fn remove_rubble_starts_only_on_the_exact_cell() {
        let (mut state, bulldozer, rubble, task) = clearing_state(Point::new(21, 20));

        run_end_turn(&mut state, task);
        assert_ne!(
            state.unit(bulldozer).expect("bulldozer").orders,
            UnitOrder::Clear,
            "a diagonal neighbour (distance squared = 1) is not the rubble cell"
        );

        {
            let unit = state.unit_mut(bulldozer).expect("bulldozer");
            unit.grid = Point::new(20, 20);
            unit.target_grid = Point::new(20, 20);
        }

        run_end_turn(&mut state, task);
        let unit = state.unit(bulldozer).expect("bulldozer");
        assert_eq!(
            (unit.orders, unit.state),
            (UnitOrder::Clear, UnitOrderState::Init),
            "on the exact cell the clear order starts"
        );
        assert_eq!(unit.parent_unit, Some(rubble), "unit.SetParent(target)");
        assert_eq!(unit.build_time, 4, "build_time = 4 for a building wreck");
    }
}
