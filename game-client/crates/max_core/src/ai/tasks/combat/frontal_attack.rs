//! `TaskFrontalAttack` (`taskfrontalattack.cpp`) — the group assault loop.
//! Split from `minor_tasks` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// TaskFrontalAttack
// ---------------------------------------------------------------------------

/// The live target of a frontal attack (`spotted_unit->GetUnit()` and its
/// `last_position`).
fn frontal_attack_target(
    ctx: &TaskCtx<'_>,
    header: TaskHeader,
    spotted_unit: Option<u32>,
) -> Option<(UnitId, UnitInfo, Point)> {
    let spotted = ctx.world.ai.players[header.team.0 as usize]
        .spotted_units
        .get(spotted_unit? as usize)?;
    let unit_id = spotted.unit?;
    let info = ctx.unit(unit_id)?;

    Some((unit_id, info, spotted.last_position))
}

fn frontal_attack_ready(ctx: &TaskCtx<'_>, header: TaskHeader, unit: UnitId) -> bool {
    ctx.tm.unit_task(unit) == Some(header.id) && ctx.ready_to_take_orders(unit)
}

/// `TaskFrontalAttack::Finish` (`taskfrontalattack.cpp:41`) — drop the movement
/// tasks and the task itself, releasing every member.
pub(crate) fn frontal_attack_finish(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::FrontalAttack { units1, units2, .. } = kind else {
        return;
    };

    let units: Vec<UnitId> = units1.iter().chain(units2.iter()).copied().collect();

    for unit_id in units {
        crate::ai::task::task_remove_movement_tasks(ctx.tm, ctx.world, unit_id);
    }

    units1.clear();
    units2.clear();
    ctx.tm.remove_task(ctx.world, header.id);
}

/// `TaskFrontalAttack::Init` (`taskfrontalattack.cpp:329`) — recruit every
/// ready mobile unit that can still damage the target.
pub(crate) fn frontal_attack_init(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) -> bool {
    let TaskKind::FrontalAttack {
        spotted_unit,
        caution_level,
        units1,
        ..
    } = kind
    else {
        return false;
    };

    let Some((_, target, _)) = frontal_attack_target(ctx, header, *spotted_unit) else {
        frontal_attack_finish(kind, ctx, header);
        return true;
    };

    let priority = ctx.priority_of(header.id);
    let caution = *caution_level;
    let mut recruits = Vec::new();

    for list_kind in [UnitListKind::MobileAir, UnitListKind::MobileLandSea] {
        for unit_id in ctx.list(list_kind) {
            let Some(info) = ctx.unit(unit_id) else {
                continue;
            };

            if info.team != header.team {
                continue;
            }

            let transferable = ctx
                .tm
                .unit_task(unit_id)
                .and_then(|task_id| ctx.tm.task(task_id))
                .map(|task| task.compare_priority(ctx.world, priority) > 0)
                .unwrap_or(true);

            if transferable
                && crate::ai::strategy::get_projected_damage(ctx.world, &info, &target, caution) > 0
            {
                recruits.push(unit_id);
            }
        }
    }

    for unit_id in recruits {
        if !units1.contains(&unit_id) {
            units1.push(unit_id);
            ctx.attach(header.id, unit_id);
        }
    }

    if !ctx
        .tm
        .task(header.id)
        .map(|task| task.scheduled_for_turn_end)
        .unwrap_or(false)
    {
        ctx.remind_turn_end(header.id, false);
    }

    true
}

/// `TaskFrontalAttack::BeginTurn` (`taskfrontalattack.cpp:358`): a still
/// unfinished approach ends the task at the turn boundary.
pub(crate) fn frontal_attack_begin_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::FrontalAttack {
        movement_in_progress,
        ..
    } = kind
    else {
        return;
    };

    if *movement_in_progress {
        frontal_attack_finish(kind, ctx, header);
    }
}

/// `TaskFrontalAttack::EndTurn` (`taskfrontalattack.cpp:365`).
pub(crate) fn frontal_attack_end_turn(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let has_units = matches!(kind, TaskKind::FrontalAttack { units1, .. } if !units1.is_empty());

    if has_units {
        frontal_attack_issue_orders(kind, ctx, header);
    } else {
        frontal_attack_finish(kind, ctx, header);
    }
}

/// `TaskFrontalAttack::Execute` (`taskfrontalattack.cpp:373`).
pub(crate) fn frontal_attack_execute(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
) -> bool {
    let _ = unit;
    frontal_attack_issue_orders(kind, ctx, header);

    true
}

/// `TaskFrontalAttack::MoveFinishedCallback` (`taskfrontalattack.cpp:29`).
pub(crate) fn frontal_attack_move_finished(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
    unit: UnitId,
    result: i8,
) {
    let TaskKind::FrontalAttack {
        units1,
        units2,
        movement_in_progress,
        ..
    } = kind
    else {
        return;
    };

    *movement_in_progress = false;

    if result == crate::ai::task::TASKMOVE_RESULT_BLOCKED && units1.contains(&unit) {
        units1.retain(|id| *id != unit);
        if !units2.contains(&unit) {
            units2.push(unit);
        }
    }

    frontal_attack_issue_orders(kind, ctx, header);
}

/// `TaskFrontalAttack::IssueOrders` (`taskfrontalattack.cpp:67`).
pub(crate) fn frontal_attack_issue_orders(
    kind: &mut TaskKind,
    ctx: &mut TaskCtx<'_>,
    header: TaskHeader,
) {
    let TaskKind::FrontalAttack {
        spotted_unit,
        units1,
        units2,
        movement_in_progress,
        ..
    } = kind
    else {
        return;
    };

    let target_index = *spotted_unit;

    let Some((target_id, target, spotted_position)) =
        frontal_attack_target(ctx, header, target_index)
    else {
        frontal_attack_finish(kind, ctx, header);
        return;
    };

    if ctx.world.play_mode == crate::enums::PlayMode::Unknown || target.hits == 0 {
        frontal_attack_finish(kind, ctx, header);
        return;
    }

    // Units that cannot fire at all leave the group.
    units1.retain(|unit_id| {
        let Some(info) = ctx.unit(*unit_id) else {
            return false;
        };
        let move_and_fire = info
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_MOVE_AND_FIRE);

        !(info.shots == 0
            && (info.speed == 0
                || (move_and_fire != 0
                    && ctx.world.ai.settings.opponent >= crate::enums::Opponent::Average as u8)))
    });

    if ctx.world.is_active_turn(header.team) {
        for unit_id in units1.clone() {
            let Some(info) = ctx.unit(unit_id) else {
                continue;
            };

            if !ctx.ready_to_take_orders(unit_id) {
                continue;
            }

            let range = info
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_RANGE);
            let in_range =
                crate::access::squared_distance(info.grid, spotted_position) <= range * range;

            if info.speed == 0 || in_range {
                if !attack::evaluate_attack(ctx.tm, ctx.world, unit_id, true) {
                    units1.retain(|id| *id != unit_id);
                    if !units2.contains(&unit_id) {
                        units2.push(unit_id);
                    }
                }

                if !units1.is_empty()
                    && !ctx
                        .tm
                        .task(header.id)
                        .map(|task| task.scheduled_for_turn_end)
                        .unwrap_or(false)
                {
                    ctx.remind_turn_end(header.id, false);
                }

                return;
            }
        }
    }

    units1.retain(|unit_id| {
        ctx.unit(*unit_id)
            .map(|info| info.speed > 0)
            .unwrap_or(false)
    });

    let mut ready_for_orders = 0usize;

    {
        let mut attacker: Option<UnitId> = None;
        let mut best_unit_value = 0i32;
        let mut has_attack_target = false;

        for unit_id in units1.clone() {
            let Some(info) = ctx.unit(unit_id) else {
                continue;
            };

            let range = info
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_RANGE);
            let in_range =
                crate::access::squared_distance(info.grid, spotted_position) <= range * range;

            if info.orders == UnitOrder::MoveToAttack || in_range {
                has_attack_target = true;
                continue;
            }

            let current_task = ctx
                .tm
                .unit_task(unit_id)
                .and_then(|task_id| ctx.tm.task(task_id));
            let available = match current_task {
                None => true,
                Some(task) => {
                    task.get_type() == crate::ai::task::TASK_TYPE_FIND_PATH
                        || task.get_type() == crate::ai::task::TASK_TYPE_MOVE
                        || matches!(task.kind, TaskKind::FrontalAttack { .. })
                }
            };

            if !available {
                continue;
            }

            let scan = info
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_SCAN);
            let scan_ok = crate::access::squared_distance(info.grid, target.grid) > scan * scan;

            if units1.len() != 1
                && ctx.world.ai_heat_map_complete(
                    header.team,
                    i32::from(target.grid.x),
                    i32::from(target.grid.y),
                ) == 1
                && !scan_ok
            {
                continue;
            }

            let turns = info
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_TURNS);
            if turns <= 0 {
                continue;
            }
            let armor = info
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_ARMOR);
            let mut unit_value = ((armor * 4 + i32::from(info.hits)) * 12) / turns;

            let ready = frontal_attack_ready(ctx, header, unit_id);
            let previous_ready =
                attacker.is_some_and(|previous| frontal_attack_ready(ctx, header, previous));

            if attacker.is_some() && unit_value < best_unit_value && !previous_ready {
                unit_value = best_unit_value;
            }

            if ready {
                ready_for_orders += 1;
            }

            if attacker.is_none()
                || unit_value > best_unit_value
                || (unit_value == best_unit_value && !previous_ready)
            {
                attacker = Some(unit_id);
                best_unit_value = unit_value;
            }
        }

        let Some(attacker) = attacker else {
            if !has_attack_target {
                for unit_id in units2.clone().into_iter().chain(units1.clone()) {
                    if crate::ai::task::task_retreat_if_necessary(
                        ctx.tm,
                        ctx.world,
                        Some(header.id),
                        unit_id,
                        CautionLevel::AvoidNextTurnsFire,
                    ) {
                        if !ctx
                            .tm
                            .task(header.id)
                            .map(|task| task.scheduled_for_turn_end)
                            .unwrap_or(false)
                        {
                            ctx.remind_turn_end(header.id, false);
                        }

                        return;
                    }
                }
            }

            frontal_attack_finish(kind, ctx, header);
            return;
        };

        if !frontal_attack_ready(ctx, header, attacker) {
            return;
        }

        let Some(attacker_info) = ctx.unit(attacker) else {
            units1.retain(|id| *id != attacker);
            return;
        };

        let move_and_fire = attacker_info
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_MOVE_AND_FIRE);
        let local_caution_level = if move_and_fire != 0
            && ctx.world.ai.settings.opponent >= crate::enums::Opponent::Average as u8
        {
            CautionLevel::AvoidReactionFire
        } else {
            CautionLevel::AvoidNextTurnsFire
        };

        let site_result = if attack::is_valid_sabotage_target(ctx.world, &attacker_info, &target) {
            attack::choose_site_to_sabotage(ctx.world, &attacker_info, &target, local_caution_level)
        } else {
            let mut attacker_range = attacker_info
                .base_values
                .get_attribute(crate::unit_values::ATTRIB_RANGE);

            if !target.is_visible_to_team(header.team) {
                attacker_range = attacker_range.min(
                    attacker_info
                        .base_values
                        .get_attribute(crate::unit_values::ATTRIB_SCAN),
                );
            }

            attack::choose_site_for_attacker(
                ctx.world,
                &attacker_info,
                spotted_position,
                local_caution_level,
                attacker_range,
                true,
            )
        };

        let mut found = site_result;
        let mut local_caution_level = local_caution_level;

        if let Some((site_cell, _)) = found {
            if !attack::decide_desperation_attack(ctx.world, attacker, target_id) {
                let mut total_predicted_damage = 0;

                for unit_id in units1.clone() {
                    if let Some(info) = ctx.unit(unit_id) {
                        total_predicted_damage += crate::ai::strategy::calculate_projected_damage(
                            ctx.world,
                            &info,
                            &target,
                            local_caution_level,
                        );
                    }
                }

                let mut damage_potential = crate::ai::strategy::get_damage_potential(
                    ctx.world,
                    header.team,
                    &attacker_info,
                    site_cell,
                    local_caution_level,
                );

                if !attack::is_attack_profitable_with(
                    ctx.world,
                    &attacker_info,
                    &target,
                    damage_potential,
                    local_caution_level,
                    total_predicted_damage,
                    true,
                ) {
                    found = None;

                    if local_caution_level == CautionLevel::AvoidReactionFire {
                        local_caution_level = CautionLevel::AvoidNextTurnsFire;
                        total_predicted_damage = 0;

                        for unit_id in units1.clone() {
                            if let Some(info) = ctx.unit(unit_id) {
                                total_predicted_damage +=
                                    crate::ai::strategy::calculate_projected_damage(
                                        ctx.world,
                                        &info,
                                        &target,
                                        local_caution_level,
                                    );
                            }
                        }

                        damage_potential = crate::ai::strategy::get_damage_potential(
                            ctx.world,
                            header.team,
                            &attacker_info,
                            site_cell,
                            local_caution_level,
                        );

                        if attack::is_attack_profitable_with(
                            ctx.world,
                            &attacker_info,
                            &target,
                            damage_potential,
                            local_caution_level,
                            total_predicted_damage,
                            true,
                        ) {
                            found = Some((site_cell, damage_potential));
                        }
                    }
                }
            }
        }

        if let Some((site_cell, _)) = found {
            if attacker_info.grid != site_cell {
                let mut move_kind = TaskKind::move_to(attacker, site_cell, 0, CautionLevel::None);
                if let TaskKind::Move(state) = &mut move_kind {
                    state.is_optional = true;
                    state.finish_on_arrival = true;
                }

                let priority = ctx.priority_of(header.id);
                ctx.append_task(header.team, Some(header.id), priority, move_kind);
                *movement_in_progress = true;

                if ready_for_orders > 1 {
                    ctx.remind_turn_end(header.id, true);
                }

                return;
            }

            return;
        }

        units1.retain(|id| *id != attacker);
        if !units2.contains(&attacker) {
            units2.push(attacker);
        }

        if !ctx
            .tm
            .task(header.id)
            .map(|task| task.scheduled_for_turn_end)
            .unwrap_or(false)
        {
            ctx.remind_turn_end(header.id, false);
        }
    }
}
