//! Frontal attack, wait-to-attack, escort and retreat life cycles.
//! Split from `combat` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// TaskFrontalAttack
// ---------------------------------------------------------------------------

pub(crate) fn frontal_attack_begin_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::FrontalAttack {
        units1,
        units2,
        site,
        movement_in_progress,
        ..
    } = kind
    else {
        return;
    };

    units1.retain(|unit| ctx.unit(*unit).map(|info| info.hits > 0).unwrap_or(false));
    units2.retain(|unit| ctx.unit(*unit).map(|info| info.hits > 0).unwrap_or(false));

    if units1.is_empty() && units2.is_empty() {
        ctx.remove_self(header.id);
        return;
    }

    if *movement_in_progress {
        return;
    }

    *movement_in_progress = true;

    for unit_id in units1.clone() {
        if let Some(info) = ctx.unit(unit_id) {
            if info.orders == UnitOrder::Await {
                let priority = ctx.priority_of(header.id);
                let move_kind =
                    TaskKind::move_to(unit_id, *site, 0, CautionLevel::AvoidNextTurnsFire);
                ctx.append_task(info.team, Some(header.id), priority, move_kind);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// TaskWaitToAttack
// ---------------------------------------------------------------------------

/// `TaskWaitToAttack::Init` (`taskwaittoattack.cpp:41`) — only one wait task per
/// unit; a duplicate removes itself.
pub(crate) fn wait_to_attack_init(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) -> bool {
    let TaskKind::WaitToAttack { attacker } = kind else {
        return false;
    };

    let Some(unit) = *attacker else {
        ctx.remove_self(header.id);
        return true;
    };

    let already_waiting = ctx.tm.unit_tasks_of(unit).into_iter().any(|task_id| {
        ctx.tm
            .task(task_id)
            .map(|task| task.get_type() == crate::ai::task::TASK_TYPE_WAIT_TO_ATTACK)
            .unwrap_or(false)
    });

    if already_waiting {
        ctx.set_parent(header.id, None);
        ctx.remove_self(header.id);
    } else {
        ctx.attach(header.id, unit);
    }

    true
}

/// `TaskWaitToAttack::CheckReactions` (`taskwaittoattack.cpp:71`).
pub(crate) fn wait_to_attack_run(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
    let TaskKind::WaitToAttack { attacker } = kind else {
        return;
    };

    let Some(unit_id) = *attacker else {
        ctx.remove_self(header.id);
        return;
    };

    let Some(info) = ctx.unit(unit_id) else {
        ctx.remove_self(header.id);
        return;
    };

    if info.hits == 0 || info.shots == 0 || info.ammo == 0 {
        ctx.remove_self(header.id);
        return;
    }

    let reactions_settled = info.delayed_reaction == 0
        && ctx.world.pending_attacks.is_empty()
        && ctx.world.ai.reaction_state != crate::ai::AiReactionState::AnimationsActive;

    if reactions_settled {
        attack::evaluate_attack(ctx.tm, ctx.world, unit_id, true);

        ctx.remove_self(header.id);
    }
}

// ---------------------------------------------------------------------------
// TaskEscort
// ---------------------------------------------------------------------------

pub(crate) fn escort_end_turn(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
    let TaskKind::Escort {
        target,
        escort,
        unit_type,
        is_escort_requested,
    } = kind
    else {
        return;
    };

    let Some(target_id) = *target else {
        ctx.remove_self(header.id);
        return;
    };

    let Some(target_info) = ctx.unit(target_id) else {
        ctx.remove_self(header.id);
        return;
    };

    // Find an escort of the required type.
    if escort.is_none() {
        let candidate = ctx
            .list(UnitListKind::MobileLandSea)
            .into_iter()
            .chain(ctx.list(UnitListKind::MobileAir))
            .find(|unit_id| {
                ctx.unit(*unit_id)
                    .map(|info| {
                        info.team == header.team && info.unit_type == *unit_type && info.hits > 0
                    })
                    .unwrap_or(false)
            });

        if let Some(unit_id) = candidate {
            *escort = Some(unit_id);
            ctx.attach(header.id, unit_id);
        } else if !*is_escort_requested {
            *is_escort_requested = true;

            let mut obtain = TaskKind::obtain_units(target_info.grid);
            crate::ai::tasks::create::obtain_units_add_type(&mut obtain, *unit_type);
            ctx.append_task(header.team, Some(header.id), TASK_PRIORITY_ESCORT, obtain);
        }

        return;
    }

    let Some(escort_id) = *escort else { return };

    if ctx
        .unit(escort_id)
        .map(|info| info.hits == 0)
        .unwrap_or(true)
    {
        *escort = None;
        return;
    }

    if !ctx.ready_to_take_orders(escort_id) {
        return;
    }

    // `ORDER_MOVE_TO_UNIT` toward the target.
    if let Some(mut info) = ctx.unit(escort_id) {
        info.parent_unit = Some(target_id);
        ctx.write_unit(escort_id, info);
    }

    ctx.set_new_order(
        escort_id,
        UnitOrder::MoveToUnit,
        UnitOrderState::ExecutingOrder,
    );
}

// ---------------------------------------------------------------------------
// TaskRetreat
// ---------------------------------------------------------------------------

/// `TaskRetreat::Search` — a safe cell within the radius.
///
/// C++ iterates cells with a `ZoneWalker`-like loop using `steps_in_direction`
/// and `direction`; here — the same `ZoneWalker` walk from the current position,
/// the criterion is the AI damage map (`GetDamagePotentialMap`) and passability.
pub(crate) fn retreat_search(
    ctx: &TaskCtx<'_>,
    state: &crate::ai::tasks::RetreatState,
) -> Option<Point> {
    let unit_id = state.unit_to_retreat?;
    let info = ctx.unit(unit_id)?;
    let caution = state.caution_level;

    let map = crate::ai::strategy::get_damage_potential_map(ctx.world, info.team, &info, caution);

    let mut walker =
        crate::ai::threat::ZoneWalker::new(info.grid, i32::from(state.search_radius.max(1)));

    loop {
        let site = walker.current_location();

        if site != info.grid && crate::ai::threat::in_bounds(site) {
            let safe = match &map {
                Some(map) => {
                    map.damage_at(i32::from(site.x), i32::from(site.y)) < i32::from(info.hits)
                }
                None => true,
            };

            if safe
                && crate::access::is_accessible(
                    ctx.world,
                    info.unit_type,
                    info.team,
                    site,
                    crate::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
                ) != 0
            {
                return Some(site);
            }
        }

        if !walker.find_next() {
            break;
        }
    }

    None
}

pub(crate) fn retreat_run(kind: &mut TaskKind, ctx: &mut TaskCtx<'_>, header: TaskHeader) {
    let (unit_id, found_valid_position, destination, caution_level) = match kind {
        TaskKind::Retreat {
            unit_to_retreat,
            found_valid_position,
            destination,
            caution_level,
            ..
        } => (
            *unit_to_retreat,
            found_valid_position,
            destination,
            *caution_level,
        ),
        _ => return,
    };

    let Some(unit_id) = unit_id else {
        ctx.remove_self(header.id);
        return;
    };

    let Some(info) = ctx.unit(unit_id) else {
        ctx.remove_self(header.id);
        return;
    };

    if info.hits == 0 || info.speed == 0 {
        ctx.remove_self(header.id);
        return;
    }

    let snapshot = crate::ai::tasks::RetreatState {
        unit_to_retreat: Some(unit_id),
        search_radius: 3,
        position: info.grid,
        direction: 0,
        steps_in_direction: 0,
        caution_level,
        found_valid_position: *found_valid_position,
        destination: *destination,
    };

    match retreat_search(ctx, &snapshot) {
        Some(site) => {
            *destination = site;
            *found_valid_position = 1;

            if info.orders == UnitOrder::Await || info.orders == UnitOrder::Sentry {
                if let Some(mut info) = ctx.unit(unit_id) {
                    info.ai_state_bits |= crate::enums::AI_STATE_NO_RETREAT;
                    ctx.write_unit(unit_id, info);
                }

                let priority = ctx.priority_of(header.id);
                let move_kind = TaskKind::move_to(unit_id, site, 0, CautionLevel::AvoidAllDamage);
                ctx.append_task(info.team, Some(header.id), priority, move_kind);
            }
        }
        None => {
            if let Some(mut info) = ctx.unit(unit_id) {
                info.ai_state_bits |= crate::enums::AI_STATE_NO_RETREAT;
                ctx.write_unit(unit_id, info);
            }

            ctx.remove_self(header.id);
        }
    }
}
