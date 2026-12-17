//! Move and fire order processors.
//! Split from `unit_order` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Order processors
// ---------------------------------------------------------------------------

/// `UnitsManager_PerformAutoSurvey`, simplified to state decisions.
pub(crate) fn perform_auto_survey(ctx: &mut OrderContext<'_>) {
    if ctx.world.play_mode == crate::enums::PlayMode::Unknown {
        return;
    }
    if !ctx.world.is_active_turn(ctx.unit.team) {
        return;
    }
    if !ctx.unit.auto_survey || ctx.unit.speed == 0 {
        return;
    }

    let team_info = &ctx.world.teams[ctx.unit.team.0 as usize];
    if ctx.world.network_game && team_info.finished_turn {
        return;
    }

    let team_type = team_info.team_type;
    if team_type == crate::team::TeamKind::Computer || team_type == crate::team::TeamKind::Remote {
        ctx.unit.auto_survey = false;
    } else {
        // C++ `UnitsManager_PerformAutoSurvey` (`units_manager.cpp:2584-2603`):
        // `if (!unit->GetTask()) Ai_EnableAutoSurvey(unit);` — the task is created
        // **once**; the surveyor then owns it and is re-entered through the
        // "movement finished" reminder. The port used to create a fresh
        // `TaskAutoSurvey` on every tick (two tasks per move), so the surveyor
        // accumulated tasks and lost the spiral state.
        if ctx.world.ai.task_manager.unit_task(ctx.id).is_none() {
            ctx.world.ai_enable_auto_survey(ctx.id);
        }

        schedule_delayed_tasks(ctx.world, ctx.id, false);
    }
}

/// `UnitsManager_ProcessOrderAwait` (`units_manager.cpp:2606`).
pub(crate) fn process_order_await(ctx: &mut OrderContext<'_>) {
    if ctx.unit.unit_type == UnitType::Road || ctx.unit.unit_type == UnitType::WaterPlatform {
        return;
    }

    match ctx.unit.state {
        UnitOrderState::ExecutingOrder => {
            if ctx.unit.unit_type == UnitType::Bridge
                && is_bridge_elevated(&ctx.unit)
                && access::get_active_unit_with_flags(ctx.world, ctx.unit.grid, MOBILE_SEA_UNIT)
                    .is_none()
            {
                ctx.set_new_order(UnitOrder::Move, UnitOrderState::Lower);
            }

            perform_auto_survey(ctx);
            animate(&ctx.unit);
        }
        UnitOrderState::ReadyToExecuteOrder => {
            perform_auto_survey(ctx);
            animate(&ctx.unit);
        }
        UnitOrderState::ClearPath => {
            ctx.unit.path = None;
            ctx.unit.state = UnitOrderState::ExecutingOrder;

            if ctx.unit.unit_type == UnitType::Bridge
                && is_bridge_elevated(&ctx.unit)
                && access::get_active_unit_with_flags(ctx.world, ctx.unit.grid, MOBILE_SEA_UNIT)
                    .is_none()
            {
                ctx.set_new_order(UnitOrder::Move, UnitOrderState::Lower);
            }

            perform_auto_survey(ctx);
            animate(&ctx.unit);
        }
        _ => {}
    }
}

/// `UnitsManager_ProcessOrderTransform` (`units_manager.cpp:2646`).
pub(crate) fn process_order_transform(ctx: &mut OrderContext<'_>) {
    ai_task_flag(ctx.world, "Transform");
    refresh_screen(&ctx.unit);

    match ctx.unit.state {
        UnitOrderState::Init => {
            // `UnitsManager_DeployMasterBuilderInit`:
            //   DeployConstructionSiteUtilities(MININGST) — P5 access;
            //   SetOrderState(PROGRESS_TRANSFORMING);
            //   SetNewOrderInt(AWAIT_TAPE_POSITIONING, TAPE_POSITIONING_INIT).
            ctx.unit.state = UnitOrderState::ProgressTransforming;
            ctx.set_new_order(
                UnitOrder::AwaitTapePositioning,
                UnitOrderState::TapePositioningInit,
            );
        }
        UnitOrderState::ProgressTransforming => {
            // TODO(P3/P5): `UnitsManager_DeployMasterBuilder` — destruction
            // of the constructor and placement of the mine/generator/slab.
        }
        UnitOrderState::FinishTransforming => {
            ctx.unit.orders = UnitOrder::PowerOn;
            ctx.unit.state = UnitOrderState::Init;

            if ctx.world.teams[ctx.unit.team.0 as usize].team_type == crate::team::TeamKind::Player
            {
                // TODO(P3): GameManager_OptimizeProduction + AutoSelectNext.
            }
        }
        _ => {}
    }
}

/// `UnitsManager_ProcessOrderMove` (`units_manager.cpp:2672`).
pub(crate) fn process_order_move(ctx: &mut OrderContext<'_>) {
    if ctx.unit.state == UnitOrderState::IssuingPath {
        ctx.unit.state = UnitOrderState::InProgress;
    }

    match ctx.unit.state {
        UnitOrderState::ExecutingOrder => {
            let pursuing = pursue_enemy(ctx);
            if !pursuing {
                perform_auto_survey(ctx);
                animate(&ctx.unit);
            }
        }
        UnitOrderState::Store => {
            ai_task_flag(ctx.world, "Storing");
            store_unit(ctx);
        }
        UnitOrderState::InProgress => {
            let moved = execute_move(ctx);
            if moved {
                ai_task_flag(ctx.world, "Moving");
                unit_move(ctx);
            }
        }
        UnitOrderState::InTransition => {
            ai_task_flag(ctx.world, "Moving");
            unit_move(ctx);
        }
        UnitOrderState::PathRequestCancel => {
            ctx.unit.enemy_unit = None;
            ctx.blocked_on_path_request(false);
        }
        UnitOrderState::Init | UnitOrderState::MoveInit => {
            let moved = init_unit_move(ctx) && execute_move(ctx);
            if moved {
                ai_task_flag(ctx.world, "Moving");
                unit_move(ctx);
            }
        }
        UnitOrderState::MoveGettingPath => {
            let pursuing = pursue_enemy(ctx);
            if !pursuing {
                perform_auto_survey(ctx);
                animate(&ctx.unit);
            }
        }
        UnitOrderState::Elevate => {
            if ctx.unit.image_index == ctx.unit.image_index_max {
                ctx.set_new_order(UnitOrder::Await, UnitOrderState::ExecutingOrder);
            } else {
                if !is_bridge_elevated(&ctx.unit) {
                    // A bridge raised again before the end of lowering is still in the
                    // stationary unit list.
                    if remove_from_list(ctx.world, ctx.id, UnitListKind::GroundCover) {
                        ctx.world
                            .add_to_draw_list_with(ctx.id, STATIONARY | UPGRADABLE | SELECTABLE);
                    }
                }
                ctx.unit.image_index = ctx.unit.image_index.wrapping_add(1);
            }
        }
        UnitOrderState::Lower => {
            if access::get_active_unit_with_flags(ctx.world, ctx.unit.grid, MOBILE_SEA_UNIT)
                .is_some()
            {
                ctx.set_new_order(UnitOrder::Move, UnitOrderState::Elevate);
            } else if is_bridge_elevated(&ctx.unit) {
                ctx.unit.image_index = ctx.unit.image_index.wrapping_sub(1);
            } else {
                if remove_from_list(ctx.world, ctx.id, UnitListKind::Stationary) {
                    ctx.world.add_to_draw_list(ctx.id);
                }
                ctx.set_new_order(UnitOrder::Await, UnitOrderState::ExecutingOrder);
            }
        }
        UnitOrderState::NewOrder => {
            // C++ sets `PendingAirGroupLeader` only for a member of a group
            // list (`UnitInfo::GetUnitList() != nullptr`).
            if ctx.unit.is_air()
                && ctx.world.teams[ctx.unit.team.0 as usize].team_type
                    == crate::team::TeamKind::Player
                && ctx.world.group_members(ctx.id).is_some()
            {
                ctx.world.pending_air_group_leader = Some(ctx.id);
            }

            // `Access_AreTaskEventsPending` (`access.cpp:2281-2300`): a movement order
            // in `ORDER_STATE_NEW_ORDER` whose path is gone or stale asks for the path
            // again; a grouped member whose path is already installed re-runs the group
            // barrier (`Access_ProcessNewGroupOrder`). Without the re-request the unit
            // waits in `NEW_ORDER` forever, and the turn-close drain, which counts the
            // state as pending, never settles. `request_path` de-duplicates an
            // identical queued request, so the pass may call it on every tick.
            if ctx.unit.orders != UnitOrder::MoveToAttack && ctx.unit.has_move_order() {
                if ctx.unit.path.is_some() && ctx.world.group_members(ctx.id).is_some() {
                    ctx.sync_to_world();
                    crate::access::process_new_group_order(ctx.world, ctx.id);
                    ctx.sync_from_world();
                }

                if ctx.unit.state == UnitOrderState::NewOrder {
                    pathfinding::request_path(
                        ctx.world,
                        ctx.id,
                        access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
                    );
                }
            }

            if !pursue_enemy(ctx) {
                perform_auto_survey(ctx);
                animate(&ctx.unit);
            }
        }
        _ => {}
    }
}

/// Removing a unit from a concrete list (C++ `SmartList::Remove`).
pub(crate) fn remove_from_list(state: &mut GameState, id: UnitId, kind: UnitListKind) -> bool {
    state.remove_from_list(kind, id)
}

/// `UnitsManager_PursueEnemy` (`units_manager.cpp:3516-3603`).
///
/// The order conditions and transitions are ported 1:1 (the path search itself is
/// [`pathfinding::request_path`], the attack range `Access_IsWithinAttackRange`).
///
/// The branches the oracle distinguishes and the port used to conflate:
///
/// * a **valid** enemy out of range whose approach condition does not hold this pass
///   (the enemy is moving and has not settled) - the order is **kept** and retried on
///   the next pass (`result = false`). Dropping it here ended every attack on a moving
///   target after one shot, i.e. the owner's "a combat unit fires once instead of
///   emptying its rounds";
/// * the enemy is **gone or invalid** (dead, invisible and stationary, idle, another
///   team, no ammo) - `SetEnemy(nullptr)` + `AWAIT`/`CLEAR_PATH`, exactly the oracle's
///   `else` branch (`:3582-3593`). This is the only branch that drops the order;
/// * the enemy **cannot be hit any more** (`Access_IsValidAttackTarget` fails on the
///   live instance flags, e.g. an aircraft took off) - the port nulls `enemy` too and
///   the pursuit leaves through the same drop branch below. C++ has no such gate here
///   and fires at the cell for no damage (`unitinfo.cpp:2700-2724`), relying on
///   `AiAttack_EvaluateAttack` (`aiattack.cpp:716-718`) one pass later
///   (owner defect 2026-12-07 b/1);
/// * in range with `shots == 0` - the order is kept for the next turn, when the shot
///   budget is restored (`UnitInfo::UpdateProduction`).
///
/// The order matters for the volley: after each shot `RestoreOrders` returns the unit
/// to `MOVE_TO_ATTACK`/`EXECUTING_ORDER`, and every following pass must reach the fire
/// branch (`UnitsManager_Units[team]` -> `CheckDelayedReactions`) until `shots` is empty
/// or the target dies.
pub(crate) fn pursue_enemy(ctx: &mut OrderContext<'_>) -> bool {
    if ctx.unit.orders != UnitOrder::MoveToAttack
        || ctx.unit.state != UnitOrderState::ExecutingOrder
        || ctx.unit.delayed_reaction != 0
        || ctx.world.units_active[ctx.unit.team.0 as usize].is_some()
    {
        return false;
    }

    let team = ctx.unit.team;
    let team_type = ctx.world.teams[team.0 as usize].team_type;
    let is_computer = team_type == crate::team::TeamKind::Computer;
    let is_eliminated = team_type == crate::team::TeamKind::Eliminated;
    let is_remote = team_type == crate::team::TeamKind::Remote;
    let unit_range = ctx
        .unit
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_RANGE);
    let unit_has_no_speed = ctx
        .unit
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_SPEED)
        == 0;

    // The target the order is aimed at; `None` - `GetEnemy() == nullptr`.
    let mut enemy = ctx.unit.enemy_unit.and_then(|enemy| ctx.other(enemy));

    if let Some(target) = &enemy {
        let can_pursue = target.hits > 0
            && ctx.unit.ammo > 0
            && team != target.team
            && target.orders != UnitOrder::Idle
            && (target.is_visible_to_team(team)
                || target
                    .base_values
                    .get_attribute(crate::unit_values::ATTRIB_SPEED)
                    == 0);

        if !can_pursue {
            // `ScheduleDelayedTasks(true)` and then the oracle's `enemy_unit = nullptr`
            // path: the order is abandoned below.
            schedule_delayed_tasks(ctx.world, ctx.id, true);
            enemy = None;
        } else {
            let position = attack_position(ctx, target);
            let squared_distance = squared_distance(ctx.unit.grid, position);

            if ((is_computer || unit_has_no_speed) && squared_distance > unit_range * unit_range)
                || is_eliminated
            {
                enemy = None;
            } else if !access::is_valid_attack_target(ctx.world, &ctx.unit, target) {
                // Live target gate (owner defect 2026-12-07 b/1). The target passed the
                // keep gate above but is no longer attackable: an aircraft that took off
                // after the order was issued keeps `MOBILE_AIR_UNIT` and only an AA
                // attacker matches it (`Access_IsValidAttackTarget`, `access.cpp:1968-1993`).
                // The pursuit is dropped through the oracle's `enemy_unit = nullptr`
                // branch (`units_manager.cpp:3540-3543`, then `:3582-3593`).
                schedule_delayed_tasks(ctx.world, ctx.id, true);
                enemy = None;
            }
        }
    }

    let Some(enemy) = enemy else {
        // `if (!enemy_unit)`: the target is gone - the only branch that drops the order.
        if !is_remote {
            ctx.unit.enemy_unit = None;
            ctx.set_new_order(UnitOrder::Await, UnitOrderState::ClearPath);
            schedule_delayed_tasks(ctx.world, ctx.id, false);
        }
        return false;
    };

    let position = attack_position(ctx, &enemy);
    let squared_distance = squared_distance(ctx.unit.grid, position);
    let move_to = ctx.data.move_to;
    let enemy_is_moving = matches!(
        enemy.orders,
        UnitOrder::Move | UnitOrder::MoveToUnit | UnitOrder::MoveToAttack
    );

    if squared_distance > unit_range * unit_range
        && (ctx.unit.path.is_none() || move_to.x != enemy.grid.x || move_to.y != enemy.grid.y)
        && (!enemy_is_moving || enemy.state == UnitOrderState::ExecutingOrder)
    {
        // `Paths_RequestPath(unit, SameClassBlocks)` - the path to the attack position.
        pathfinding::request_path(ctx.world, ctx.id, access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS);
        return false;
    }

    if ctx.unit.shots > 0
        && access::is_within_attack_range(ctx.world, &ctx.unit, position, unit_range)
    {
        if !ctx.world.unit_list(UnitListKind::Particle).is_empty() {
            return false;
        }

        ctx.world.units_active[team.0 as usize] = Some(ctx.id);
        ctx.world.delayed_reactions_pending = true;
        return true;
    }

    // Out of range while the approach condition did not hold, or no rounds left this
    // turn: the order stays on the unit and is retried on the next pass / next turn.
    false
}

/// `UnitsManager_GetAttackPosition` (`units_manager.cpp:4847`).
pub(crate) fn attack_position(ctx: &OrderContext<'_>, enemy: &UnitInfo) -> Point {
    access::get_attack_position(ctx.world, &ctx.unit, enemy)
}

/// `Access_GetSquaredDistance` (`access.cpp`) — the squared distance in cells.
pub(crate) fn squared_distance(first: Point, second: Point) -> i32 {
    let dx = i32::from(first.x) - i32::from(second.x);
    let dy = i32::from(first.y) - i32::from(second.y);
    dx * dx + dy * dy
}

/// `UnitsManager_InitUnitMove` (`units_manager.cpp:3605`) + `InitUnitPath`
/// (part of `UnitsManager_InitUnitPath`).
pub(crate) fn init_unit_move(ctx: &mut OrderContext<'_>) -> bool {
    refresh_screen(&ctx.unit);
    init_unit_path(ctx);

    if ctx.unit.state == UnitOrderState::Init {
        // `FollowUnit()` + `Redraw()` — P5/UI.
        ctx.unit.state = UnitOrderState::InProgress;

        if ctx.world.network_game && ctx.unit.is_air() {
            // `Remote_SendNetPacket_38(unit)` — network (max_net), not max_core.
            return false;
        }
    }

    ctx.unit.state == UnitOrderState::InProgress
}

/// `UnitsManager_InitUnitPath` (`units_manager.cpp:4776`).
///
/// The air path is computed immediately (`Paths_GetAirPath`); the ground one is put into
/// the [`pathfinding::request_path`] queue (synchronous pathfinding, DESIGN
/// §1.4/risk 2), and the order moves to `MOVE_GETTING_PATH`/`NEW_ORDER` until
/// the result is applied in `poll_results`.
pub(crate) fn init_unit_path(ctx: &mut OrderContext<'_>) {
    ctx.unit.path = None;

    if ctx.unit.flags & MISSILE_UNIT != 0 {
        let fire_on = ctx.data.fire_on;
        ctx.unit.path = pathfinding::get_missile_path(&ctx.unit, fire_on).map(UnitPath::Air);
        return;
    }

    if ctx.world.teams[ctx.unit.team.0 as usize].team_type == crate::team::TeamKind::Remote {
        ctx.unit.state = UnitOrderState::NewOrder;
        return;
    }

    if ctx.unit.state == UnitOrderState::MoveInit {
        if ctx.unit.is_air() && ctx.unit.orders != UnitOrder::MoveToAttack {
            let target = ctx.data.move_to;
            ctx.unit.path = pathfinding::paths_get_air_path(ctx.world, &mut ctx.unit, target)
                .map(UnitPath::Air);
            ctx.restore_orders();
        } else if pathfinding::request_path(
            ctx.world,
            ctx.id,
            access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
        ) {
            ctx.unit.state = UnitOrderState::MoveGettingPath;
        }
    } else if ctx.world.group_members(ctx.id).is_some() {
        // `Access_GroupAttackOrder(unit, true)` writes the group speed and the
        // member orders into the state — including the leader's own new order, so
        // the working copy must be re-read before it is committed
        // (`UnitsManager_InitUnitPath`, `units_manager.cpp:4804-4805`).
        access::group_attack_order(ctx.world, ctx.id, true);
        ctx.sync_from_world();
    } else if ctx.unit.is_air() && ctx.unit.orders != UnitOrder::MoveToAttack {
        let target = ctx.data.move_to;
        ctx.unit.path =
            pathfinding::paths_get_air_path(ctx.world, &mut ctx.unit, target).map(UnitPath::Air);
    } else if pathfinding::request_path(
        ctx.world,
        ctx.id,
        access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
    ) {
        ctx.unit.state = UnitOrderState::NewOrder;
    }
}

/// Linear route (`GroundPath::AppendLinearSteps`) — used by
/// the network layer/tests (packet 38), not by the simulation search.
#[allow(dead_code)]
pub(crate) fn build_linear_path(ctx: &mut OrderContext<'_>) {
    let start = ctx.unit.grid;
    let target = ctx.data.move_to;
    let steps = pathfinding::append_linear_steps(start, target);

    ctx.unit.path = Some(UnitPath::Ground(GroundPath {
        end_x: target.x,
        end_y: target.y,
        step_index: 0,
        steps,
    }));
}

/// `UnitsManager_Store` (`units_manager.cpp:3625`).
pub(crate) fn store_unit(ctx: &mut OrderContext<'_>) {
    let Some(parent_id) = ctx.unit.parent_unit else {
        return;
    };
    let Some(mut parent) = ctx.other(parent_id) else {
        return;
    };

    if parent.storage
        < parent
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_STORAGE) as i16
    {
        parent.storage = parent.storage.wrapping_add(1);
        ctx.world.write_unit(parent_id, parent);
    }

    // `ClearUnitList()` — P5.
    ctx.unit.orders = UnitOrder::Idle;
    ctx.unit.state = UnitOrderState::Store;
}

/// `UnitsManager_ProcessOrderFire` (`units_manager.cpp:2781`).
pub(crate) fn process_order_fire(ctx: &mut OrderContext<'_>) {
    ai_task_flag(ctx.world, "Firing");
    ctx.world.combat_effects_active = true;

    match ctx.unit.state {
        UnitOrderState::Init => {
            ctx.world.pending_attacks.push(ctx.id);
            ctx.pin_attack_targets();
            ctx.unit.state = UnitOrderState::AttackPending;
        }
        UnitOrderState::InProgress => {
            ctx.world.orders_pending = true;

            if combat::aim_at_target(ctx.world, &mut ctx.unit, ctx.data.fire_on) {
                ctx.world.orders_pending = true;
                combat::prepare_fire(ctx.world, &mut ctx.unit);
            }
        }
        UnitOrderState::ReadyToFire => {
            ctx.world.orders_pending = true;
            combat::prepare_fire(ctx.world, &mut ctx.unit);
        }
        UnitOrderState::FireInProgress => {
            ctx.world.orders_pending = true;
            let fire_on = ctx.data.fire_on;
            let finished = combat::progress_fire(ctx.world, &mut ctx.unit);
            if finished {
                // `Attack(fire_on)` works with game state: first
                // we write the working copy, then re-read it after combat.
                ctx.sync_to_world();
                combat::attack(ctx.world, ctx.id, fire_on);
                ctx.sync_from_world();
            }
        }
        UnitOrderState::AttackPending => {}
        UnitOrderState::AttackBeginning => {
            ctx.unit.state = UnitOrderState::InProgress;
            ctx.world.orders_pending = true;

            if combat::aim_at_target(ctx.world, &mut ctx.unit, ctx.data.fire_on) {
                ctx.world.orders_pending = true;
                combat::prepare_fire(ctx.world, &mut ctx.unit);
            }
        }
        _ => {}
    }
}
