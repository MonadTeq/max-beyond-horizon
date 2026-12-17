//! Order construction from HUD clicks: move, attack, build and power.
//!
//! Split from `hud` under HR-2.2; behaviour-neutral.

use super::*;

/// Ready move order: packet 38 + route preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveOrder {
    /// `Command::Move` (38) for the session/simulation.
    pub command: Command,
    /// Route line for the HUD.
    pub preview: PathPreview,
}

/// Builds a move order (packet **38**) for `id` into the cell `destination`.
///
/// The path is computed by [`find_ground_path`] with the same access modifier as
/// the receiver's `PathRequest` (`ACCESS_MODIFIER_SAME_CLASS_BLOCKS`), so the
/// route matches what `Paths_RequestPath` would build. The order state —
/// `InProgress`: the path is ready, the receiver does not need to request
/// it again (`apply_packet_38` does not set a request for `InProgress`).
///
/// `None` — no unit, it is destroyed, already in the target cell, the path is not
/// found or is longer than [`MAX_PATH_STEPS`].
///
/// The `Command` itself is built by the shared constructor
/// [`max_core::order_build::move_order`] — the same one the external drivers of
/// `max_drivers` use (`ai-plugin-design.md` §5.2, hybrid light): this function only
/// adds the HUD route preview.
pub fn build_move_order(state: StateRef<'_>, id: UnitId, destination: Point) -> Option<MoveOrder> {
    let unit = state.unit(id)?;
    let grid = unit.grid;
    let command = max_core::order_build::move_order(state, id, destination)?;

    let Command::Move(packet) = &command else {
        return None;
    };
    let Some(MovePathData::Ground(steps)) = &packet.path else {
        return None;
    };

    let preview = PathPreview::new(id, grid, destination, steps.clone());

    Some(MoveOrder { command, preview })
}

/// Builds a **group** move order (packet **08**, processor `P3`, `ORDER_MOVE`/`Init`).
///
/// A group leader is ordered exactly like the oracle orders it in
/// `GameManager_SetUnitOrder` (`game_manager.cpp:4152-4194`): no path is built on
/// the player's side — the simulation's `UnitsManager_InitUnitPath`
/// (`units_manager.cpp:4804-4805`) sees the group list and runs
/// `Access_GroupAttackOrder`, which sets every member's formation target, waits for
/// all paths ([`max_core::access`]) and only then starts the whole group.
///
/// The single-unit path ([`build_move_order`], packet 38 with a ready path) is
/// deliberately not used here: a packet-38 order arrives in `IN_PROGRESS`, skips
/// `InitUnitPath` and would leave the members behind.
pub fn build_group_move_order(
    state: StateRef<'_>,
    id: UnitId,
    destination: Point,
) -> Option<Command> {
    let unit = state.unit(id)?;

    if unit.hits == 0 || unit.grid == destination {
        return None;
    }

    if destination.x < 0
        || destination.y < 0
        || destination.x >= MAP_WIDTH
        || destination.y >= MAP_HEIGHT
    {
        return None;
    }

    Some(Command::Order(Packet08Order {
        unit: id,
        payload: OrderPayload::P3(PayloadP3 {
            p2: PayloadP2 {
                p1: PayloadP1 {
                    order: UnitOrder::Move,
                    state: UnitOrderState::Init,
                    prior_order: unit.orders,
                    prior_state: unit.state,
                    disabled_reaction_fire: unit.disabled_reaction_fire,
                },
                parent_unit: unit.parent_unit,
                experience: unit.experience,
            },
            move_to: destination,
            fire_on: Point::ZERO,
            enemy_unit: unit.enemy_unit,
            transfer_cargo: unit.transfer_cargo,
            stealth_dice_roll: unit.stealth_dice_roll,
        }),
    }))
}

/// Builds a **route plot** order (packet **08**, processor `P3`, `ORDER_MOVE` with
/// `ORDER_STATE_MOVE_INIT`) — the Shift+click of the original.
///
/// Oracle: the cursor over an accessible map cell with Shift held is `CURSOR_WAY`
/// (`GameManager_GetUnitActionCursor`, `game_manager.cpp:5989`; the air branch —
/// `:4459`), and its LMB sends the move order in `ORDER_STATE_MOVE_INIT` instead of
/// `ORDER_STATE_INIT` (`:6893-6898`, the minimap right click — `:6693-6697`):
///
/// ```c
/// GameManager_SetUnitOrder(ORDER_MOVE,
///     Cursor_GetCursor() == CURSOR_UNIT_GO ? ORDER_STATE_INIT : ORDER_STATE_MOVE_INIT, …);
/// ```
///
/// `UnitsManager_InitUnitMove`/`InitUnitPath` (`units_manager.cpp:3605`, `:4787-4801`)
/// then requests the path in the `MOVE_INIT` branch, and `PathRequest::Finish`
/// (`pathrequest.cpp:193-205`) answers it with `RestoreOrders()`: the unit keeps the
/// finished `path` and returns to its previous order, so **it does not move** —
/// the route is only plotted. `GameManager_RenderScanRangeIndicators`
/// (`game_manager.cpp:936-946`) draws it for the selected unit while the order state
/// is `EXECUTING_ORDER`/`MOVE_GETTING_PATH`/`READY_TO_EXECUTE_ORDER` and `path` is
/// set; `GroundPath::Draw` (`groundpath.cpp:436-556`) paints the cells the current
/// movement points reach green and the following turns blue. `UnitsManager_PerformAction`
/// starts the plotted route on `Done` (`units_manager.cpp:779-796`).
///
/// The route itself is built by the simulation, not by the player's side: `move_to`
/// is the clicked cell and the path request follows the unit's own access rules.
pub fn build_route_plot_order(
    state: StateRef<'_>,
    id: UnitId,
    destination: Point,
) -> Option<Command> {
    let unit = state.unit(id)?;

    if unit.hits == 0 || unit.grid == destination {
        return None;
    }

    if destination.x < 0
        || destination.y < 0
        || destination.x >= MAP_WIDTH
        || destination.y >= MAP_HEIGHT
    {
        return None;
    }

    Some(Command::Order(Packet08Order {
        unit: id,
        payload: OrderPayload::P3(PayloadP3 {
            p2: PayloadP2 {
                p1: PayloadP1 {
                    order: UnitOrder::Move,
                    state: UnitOrderState::MoveInit,
                    prior_order: unit.orders,
                    prior_state: unit.state,
                    disabled_reaction_fire: unit.disabled_reaction_fire,
                },
                parent_unit: unit.parent_unit,
                experience: unit.experience,
            },
            move_to: destination,
            fire_on: Point::ZERO,
            enemy_unit: unit.enemy_unit,
            transfer_cargo: unit.transfer_cargo,
            stealth_dice_roll: unit.stealth_dice_roll,
        }),
    }))
}

/// Builds an attack order (packet **08**, processor `P3`) on the enemy `target`.
/// `P3 ⊃ P2 ⊃ P1`: the new order `ORDER_MOVE_TO_ATTACK`, state `Init`,
/// the target in `move_to`/`fire_on`/`enemy_unit`. The path to the attack position is built
/// by the receiver (`Paths_RequestPath` in `process_order_move`) — as in C++.
pub fn build_attack_order(state: StateRef<'_>, id: UnitId, target: UnitId) -> Option<Command> {
    let unit = state.unit(id)?;
    let enemy = state.unit(target)?;

    if unit.hits == 0 || enemy.hits == 0 || unit.team == enemy.team || id == target {
        return None;
    }

    let payload = PayloadP3 {
        p2: PayloadP2 {
            p1: PayloadP1 {
                order: UnitOrder::MoveToAttack,
                state: UnitOrderState::Init,
                prior_order: unit.orders,
                prior_state: unit.state,
                disabled_reaction_fire: unit.disabled_reaction_fire,
            },
            parent_unit: unit.parent_unit,
            experience: unit.experience,
        },
        move_to: enemy.grid,
        fire_on: enemy.grid,
        enemy_unit: Some(target),
        transfer_cargo: 0,
        stealth_dice_roll: 0,
    };

    Some(Command::Order(Packet08Order {
        unit: id,
        payload: OrderPayload::P3(payload),
    }))
}

/// Whether a click on the enemy `target` is an **attack** and not an inspection
/// selection — a port of `GameManager_GetMilitaryCursor`
/// (`game_manager.cpp:6150-6227`).
///
/// C++ returns `CURSOR_ENEMY` (in range, with ammo) or `CURSOR_FAR_TARGET`
/// (mobile unit out of range → `ORDER_MOVE_TO_ATTACK`), and `CURSOR_UNIT_NO_GO`
/// in every other case:
///
/// * the selected unit has a delayed reaction (the reaction-fire window);
/// * `weapon != 2` (the type has no attack);
/// * `ammo == 0` (there is no group fire in the port — the C++ `GetUnitList()`
///   branch of a multi-selection is not modelled);
/// * `Access_GetAttackTarget` finds no valid **visible** target in the cell
///   (invalid target type, an idle unit, or fog of war);
/// * the target is out of `ATTRIB_RANGE` and the selected unit is `STATIONARY`.
///
/// On `CURSOR_UNIT_NO_GO` the click does not give an order:
/// `GameManager_UpdateSelection` (`:6292-6298`) calls
/// `GameManager_UnitSelectOther` (`:6229-6244`), which selects the **visible**
/// enemy and `GameManager_UpdateInfoDisplay` (`:7667`) draws its portrait and
/// statistics — the original's "inspect a visible opponent" path.
pub fn attack_cursor_active(state: StateRef<'_>, id: UnitId, target: UnitId) -> bool {
    let Some(unit) = state.unit(id) else {
        return false;
    };
    let Some(enemy) = state.unit(target) else {
        return false;
    };

    if unit.hits == 0 || enemy.hits == 0 || unit.team == enemy.team || id == target {
        return false;
    }

    // `GameManager_GetMilitaryCursor`: `if (SelectedUnit->delayed_reaction) return CURSOR_UNIT_NO_GO;`.
    if unit.delayed_reaction != 0 {
        return false;
    }

    // `if (SelectedUnit->GetUnitType() != COMMANDO) { if (weapon != 2) NO_GO; ... }`.
    // The port only has the regular weapon path: the infiltrator's click actions
    // are the separate stealth cursor modes 8/9.
    if unit.weapon != 2 {
        return false;
    }

    // `if (ammo == 0 && GetUnitList() == nullptr) return CURSOR_UNIT_NO_GO;` —
    // the group list is not ported, so an out-of-ammo unit cannot attack.
    if unit.ammo == 0 {
        return false;
    }

    // `Access_GetAttackTarget(SelectedUnit, grid)` — a visible valid target,
    // not an idle unit (`access.cpp:1999`).
    if state.get_attack_target(unit, enemy.grid, false) != Some(target) {
        return false;
    }

    let range = unit
        .base_values
        .get_attribute(max_core::unit_values::ATTRIB_RANGE);

    if state.is_within_attack_range(unit, enemy.grid, range) {
        return true;
    }

    // Out of range: a mobile unit gets `CURSOR_FAR_TARGET` (`ORDER_MOVE_TO_ATTACK`),
    // a stationary one — `CURSOR_UNIT_NO_GO`.
    unit.flags & unit_flags::STATIONARY == 0
}

/// Fire-at-cell order without a target — C++ `GameManager_SetUnitOrder`
/// (`game_manager.cpp:6360-6370`): in `targeting_mode` a click on an empty cell within
/// range gives `fire_on_grid = (x, y)` and `ORDER_FIRE`/`ORDER_STATE_INIT`.
///
/// `None` — the unit has no shots or cannot fire.
pub fn build_ground_fire_order(state: StateRef<'_>, id: UnitId, grid: Point) -> Option<Command> {
    let unit = state.unit(id)?;

    if unit.hits == 0 || unit.shots == 0 {
        return None;
    }

    Some(Command::Order(Packet08Order {
        unit: id,
        payload: OrderPayload::P3(PayloadP3 {
            p2: PayloadP2 {
                p1: PayloadP1 {
                    order: UnitOrder::Fire,
                    state: UnitOrderState::Init,
                    prior_order: unit.orders,
                    prior_state: unit.state,
                    disabled_reaction_fire: unit.disabled_reaction_fire,
                },
                parent_unit: unit.parent_unit,
                experience: unit.experience,
            },
            move_to: grid,
            fire_on: grid,
            enemy_unit: unit.enemy_unit,
            transfer_cargo: unit.transfer_cargo,
            stealth_dice_roll: unit.stealth_dice_roll,
        }),
    }))
}

/// Order for the builder to leave a completed site — packet **08**, processor
/// `P3` (`ORDER_ACTIVATE`/`ORDER_STATE_IN_TRANSITION`).
///
/// The literal C++ player path (`game_manager.cpp:6879-6890`): the selected unit in
/// ORDER_STATE_UNIT_READY receives move_to_grid = the cell under the cursor, then
/// `UnitsManager_SetNewOrder(selected, ORDER_ACTIVATE,
/// `ORDER_STATE_IN_TRANSITION)` (in the network — `Remote_SendNetPacket_08`). The path is
/// **not built** here: `PositionInTape` DEINIT takes the builder to the tape edge
/// toward `move_to`, `ActivateEngineer` removes the tape and cones and
/// issues `ORDER_MOVE` (the simulation will request the path), and the building opens
/// via `UnitsManager_BuildingReady` when the builder leaves the 2×2 bounds.
///
/// `None` — the unit is not a "completed builder" (no parent building in
/// `ORDER_IDLE`/`BUILDING_READY`): the click remains a regular move order.
pub fn build_builder_exit_order(
    state: StateRef<'_>,
    id: UnitId,
    destination: Point,
) -> Option<Command> {
    state.builder_awaiting_exit(id)?;

    let unit = state.unit(id)?;

    Some(Command::Order(Packet08Order {
        unit: id,
        payload: OrderPayload::P3(PayloadP3 {
            p2: PayloadP2 {
                p1: PayloadP1 {
                    order: UnitOrder::Activate,
                    state: UnitOrderState::InTransition,
                    prior_order: unit.orders,
                    prior_state: unit.state,
                    disabled_reaction_fire: unit.disabled_reaction_fire,
                },
                parent_unit: unit.parent_unit,
                experience: unit.experience,
            },
            move_to: destination,
            fire_on: Point::ZERO,
            enemy_unit: unit.enemy_unit,
            transfer_cargo: unit.transfer_cargo,
            stealth_dice_roll: unit.stealth_dice_roll,
        }),
    }))
}

/// `GameManager_IsUnitNextToPosition` (`game_manager.cpp:3208`) — the cell
/// falls into the rectangle `grid-1 .. grid+size` (bounds inclusive).
///
/// For a 2×2 building this is 4×4: the site cells themselves and the `BLDMRK*` ring around it.
/// C++ uses the check in `GameManager_GetBuilderUnitCursor`
/// (`:5832-5843`): while the builder is in `ORDER_STATE_UNIT_READY`, the cursor over such
/// a cell — `CURSOR_UNIT_GO`, and the click gives `ORDER_ACTIVATE`
/// (`:6879-6890`). The hint `_(276c)` asks the player to click "the cell with the
/// symbol" — this is exactly this ring.
pub fn builder_exit_zone_contains(building: &UnitInfo, cell: Point) -> bool {
    let size: i16 = if building.is_quad() { 2 } else { 1 };

    cell.x >= building.grid.x.wrapping_sub(1)
        && cell.x <= building.grid.x.wrapping_add(size)
        && cell.y >= building.grid.y.wrapping_sub(1)
        && cell.y <= building.grid.y.wrapping_add(size)
}

/// **Left** click on a cell next to a completed building —
/// `CURSOR_UNIT_GO` → `ORDER_ACTIVATE`/`IN_TRANSITION`
/// (`game_manager.cpp:5832-5843` + `:6879-6890`).
///
/// The difference from [`build_builder_exit_order`] is the **cursor gate**: C++
/// gives this order only when the cursor is over a cell "next to the building"
/// (4×4) **and** the builder type can stand there
/// (`Access_IsAccessible(..., SameClassBlocks)`). The second test excludes the
/// four cells of the building footprint itself (the `Idle`/`BuildingReady`
/// building blocks the mobile builder) and any occupied/impassable ring cell;
/// without it the click issued an exit order C++ never gives and the constructor
/// drove to a cell it could not leave, stalling the building in
/// `Idle`/`BuildingReady`.
pub fn build_builder_exit_click_order(
    state: StateRef<'_>,
    id: UnitId,
    destination: Point,
) -> Option<Command> {
    let building_id = state.builder_awaiting_exit(id)?;
    let building = state.unit(building_id)?;
    let unit = state.unit(id)?;

    if !builder_exit_zone_contains(building, destination) {
        return None;
    }

    if state.is_accessible(
        unit.unit_type,
        unit.team,
        destination,
        max_core::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
    ) == 0
    {
        return None;
    }

    build_builder_exit_order(state, id, destination)
}

/// Order to bring a ready unit out of a factory/transport — C++ `CURSOR_ACTIVATE`
/// (`game_manager.cpp:6918-6926`), packet **08/P3**.
///
/// C++ in `GameManager_ManagePlayerAction` for a selected unit with
/// `GetOrder() == ORDER_IDLE` (the ready unit stands **inside** the container) computes
/// the cursor `GameManager_GetAirUnitCursor` (`game_manager.cpp:5937-5962`):
/// a click on a cell next to the container — `CURSOR_ACTIVATE`, and then:
///
/// ```text
/// UnitInfo* parent = GameManager_SelectedUnit->GetParent();
/// parent->move_to_grid_x/y = GameManager_MousePosition;   // the click cell
/// parent->SetParent(&*GameManager_SelectedUnit);
/// UnitsManager_SetNewOrder(parent, ORDER_ACTIVATE, ORDER_STATE_EXECUTING_ORDER);
/// ```
///
/// `parent` — the container (a factory whose `parent_unit` is the ready unit, or a transport
/// with a passenger); **it** receives the order, and `UnitsManager_ActivateUnit`
/// (`units_manager.cpp:3826`) moves/releases the unit. A cell inside the container's
/// 2×2 — `CURSOR_FRIEND`, no order.
///
/// `None` — the selected unit is not "in a container" (`ORDER_IDLE` without a parent),
/// the click is not next to the container or the cell is impassable for it.
pub fn build_activate_order(
    state: StateRef<'_>,
    id: UnitId,
    destination: Point,
) -> Option<Command> {
    let unit = state.unit(id)?;

    if unit.hits == 0 || unit.orders != UnitOrder::Idle {
        return None;
    }

    let parent_id = unit.parent_unit?;
    let parent = state.unit(parent_id)?;

    // `GameManager_IsUnitNextToPosition(parent, grid_x, grid_y)`.
    if !builder_exit_zone_contains(parent, destination) {
        return None;
    }

    // An air unit inside the container's 2×2 — `CURSOR_FRIEND` (not launched).
    if unit.is_air()
        && parent.grid.x <= destination.x
        && parent.grid.x + 1 >= destination.x
        && parent.grid.y <= destination.y
        && parent.grid.y + 1 >= destination.y
    {
        return None;
    }

    if state.is_accessible(
        unit.unit_type,
        unit.team,
        destination,
        max_core::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
    ) == 0
    {
        return None;
    }

    Some(Command::Order(Packet08Order {
        unit: parent_id,
        payload: OrderPayload::P3(PayloadP3 {
            p2: PayloadP2 {
                p1: PayloadP1 {
                    order: UnitOrder::Activate,
                    state: UnitOrderState::ExecutingOrder,
                    prior_order: parent.orders,
                    prior_state: parent.state,
                    disabled_reaction_fire: parent.disabled_reaction_fire,
                },
                parent_unit: Some(id),
                experience: parent.experience,
            },
            move_to: destination,
            fire_on: Point::ZERO,
            enemy_unit: parent.enemy_unit,
            transfer_cargo: parent.transfer_cargo,
            stealth_dice_roll: parent.stealth_dice_roll,
        }),
    }))
}

/// Air unit move order — packet **08/P3**
/// (`ORDER_MOVE`/`ORDER_STATE_INIT`).
///
/// In C++ the air unit receives the order through the same
/// `GameManager_SetUnitOrder(ORDER_MOVE, …)` (`game_manager.cpp:6898`), and the path
/// is built by the receiver: `UnitsManager_InitUnitPath` →
/// `Paths_GetAirPath` (`paths.cpp:97`) in a straight line in pixels. The port does not
/// run aviation through the ground `Packet38Move` (`build_move_order`), so here
/// only `move_to`: the simulation itself will compute `AirPath` and the takeoff
/// (`ExecuteMove` → `ORDER_TAKE_OFF`).
pub fn build_air_move_order(
    state: StateRef<'_>,
    id: UnitId,
    destination: Point,
) -> Option<Command> {
    let unit = state.unit(id)?;

    if unit.hits == 0 || unit.grid == destination {
        return None;
    }

    if destination.x < 0
        || destination.y < 0
        || destination.x >= MAP_WIDTH
        || destination.y >= MAP_HEIGHT
    {
        return None;
    }

    if !unit.is_air() {
        return None;
    }

    Some(Command::Order(Packet08Order {
        unit: id,
        payload: OrderPayload::P3(PayloadP3 {
            p2: PayloadP2 {
                p1: PayloadP1 {
                    order: UnitOrder::Move,
                    state: UnitOrderState::Init,
                    prior_order: unit.orders,
                    prior_state: unit.state,
                    disabled_reaction_fire: unit.disabled_reaction_fire,
                },
                parent_unit: unit.parent_unit,
                experience: unit.experience,
            },
            move_to: destination,
            fire_on: Point::ZERO,
            enemy_unit: unit.enemy_unit,
            transfer_cargo: unit.transfer_cargo,
            stealth_dice_roll: unit.stealth_dice_roll,
        }),
    }))
}

/// Builds a power on/off order (the `Power On`/`Power Off` popup
/// in C++, packet **08**, processor `P1`).
///
/// For `RESEARCH`, powering on starts research of the default topic
/// (C++ `ResearchMenu_UpdateResearchProgress(team, topic, +1)` in
/// `UnitsManager_ProcessOrderPowerOn`).
///
/// `None` for a unit of another team: the popup and the `O` key belong to the
/// selected **own** unit (`GameManager_InitPopupButtons` is reached only for the
/// player team, `game_manager.cpp:6253-6258`). Since a visible enemy is selectable
/// for inspection (defect 2), the order builders gate the team explicitly.
pub fn build_power_order(state: StateRef<'_>, id: UnitId) -> Option<Command> {
    let unit = state.unit(id)?;
    if unit.hits == 0 || unit.team != state.player_team() {
        return None;
    }

    let order = if unit.orders == UnitOrder::PowerOn {
        UnitOrder::PowerOff
    } else {
        UnitOrder::PowerOn
    };

    Some(Command::Order(Packet08Order {
        unit: id,
        payload: OrderPayload::P1(PayloadP1 {
            order,
            state: UnitOrderState::Init,
            prior_order: unit.orders,
            prior_state: unit.state,
            disabled_reaction_fire: unit.disabled_reaction_fire,
        }),
    }))
}
