//! Path requests: the queue, request submission and the `PathRequest::Finish` state machine.
//! Split from `pathfinding` under HR-2.2; behaviour-neutral.

use super::*;

/// `PathRequest_CautionLevels[0]` — without caution (P5 does not model
/// AI damage maps; danger warnings are considered zero).
pub const CAUTION_LEVEL_NONE: i32 = 0;

/// `SHRT_MAX` — "no limit" in `Paths_GetAirPath`.
pub(crate) const SHRT_MAX: i32 = 32767;

/// A path request — C++ `class PathRequest` (`pathrequest.hpp`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathRequest {
    /// Client unit (`client`).
    pub unit: UnitId,
    /// `AccessModifier_*` flags (`flags`).
    pub flags: u32,
    /// Destination at submission time (`point`).
    pub destination: Point,
    /// Minimum distance to the target (`minimum_distance`) — the attack radius
    /// squared for `MOVE_TO_ATTACK`.
    pub minimum_distance: i32,
    /// Request to board a transport (`board_transport`).
    pub board_transport: bool,
    /// Cost limit (`max_cost`; C++ defaults to `INT16_MAX`).
    pub max_cost: i32,
}

impl PathRequest {
    /// `PathRequest::PathRequest` (`pathrequest.cpp:34`).
    pub fn new(unit: UnitId, flags: u32, destination: Point) -> Self {
        Self {
            unit,
            flags,
            destination,
            minimum_distance: 0,
            board_transport: false,
            max_cost: i32::from(i16::MAX),
        }
    }
}

/// `Paths_RequestPath` (`paths.cpp:46`).
///
/// Returns `true` if the request was enqueued. With an invalid
/// destination the unit receives `BlockedOnPathRequest(false)` and the function
/// returns `false` (as in C++).
pub(crate) fn request_path(state: &mut GameState, id: UnitId, mode: u32) -> bool {
    let Some(unit) = state.unit(id).cloned() else {
        return false;
    };

    let mut data = state.order_data(id);
    let destination = if unit.orders == UnitOrder::MoveToAttack {
        match unit
            .enemy_unit
            .and_then(|enemy| state.unit(enemy).map(|enemy| enemy.grid))
        {
            Some(enemy_grid) => {
                data.move_to = enemy_grid;
                state.set_order_data(id, data);
                enemy_grid
            }
            None => data.move_to,
        }
    } else {
        data.move_to
    };

    if destination.x < 0
        || destination.y < 0
        || destination.x >= MAP_WIDTH
        || destination.y >= MAP_HEIGHT
    {
        if let Some(mut unit) = state.unit(id).cloned() {
            unit_order::blocked_on_path_request(&mut unit, false, state.disable_fire);
            state.write_unit(id, unit);
        }
        return false;
    }

    let mut request = PathRequest::new(id, mode, destination);
    request.board_transport = unit.orders == UnitOrder::MoveToUnit;

    if mode & access::ACCESS_MODIFIER_ENEMY_SAME_CLASS_BLOCKS != 0 {
        request.minimum_distance = 3;
    }

    if unit.orders == UnitOrder::MoveToAttack {
        let range = unit.base_values.get_attribute(ATTRIB_RANGE);
        request.minimum_distance = range * range;
    }

    if unit.state == UnitOrderState::NewOrder {
        state.path_requests.retain(|queued| queued.unit != id);
    }

    // Identical requests of one unit are not duplicated (otherwise `PursueEnemy`
    // would enqueue a request every tick until the path is ready).
    if state
        .path_requests
        .iter()
        .any(|queued| queued.unit == id && queued.destination == destination)
    {
        return true;
    }

    if state.teams[unit.team.0 as usize].team_type == crate::team::TeamKind::Computer {
        state.path_requests.push_back(request);
    } else {
        state.path_requests.push_front(request);
    }

    true
}

/// `PathsManager::DispatchJobs` — in the synchronous model the work is done in
/// [`poll_results`]; the call site is kept for tick order (DESIGN §5.1).
pub(crate) fn dispatch_jobs(_state: &mut GameState) {}

/// `PathsManager::PollResults` — computes and applies all requests in
/// submission order.
pub(crate) fn poll_results(state: &mut GameState) {
    let mut requests: Vec<PathRequest> = Vec::new();
    while let Some(request) = state.path_requests.pop_front() {
        requests.push(request);
    }

    for request in requests {
        apply_request(state, &request);
    }
}

/// Computes the path for a request and applies it via `PathRequest::Finish`.
pub(crate) fn apply_request(state: &mut GameState, request: &PathRequest) {
    let Some(unit) = state.unit(request.unit).cloned() else {
        return;
    };

    if unit.hits == 0 {
        return;
    }

    let path = find_ground_path_inner(
        state,
        &unit,
        request.destination,
        request.flags,
        request.minimum_distance,
        request.board_transport,
    );
    finish_path(state, request, path);
}

/// `PathRequest::Finish` (`pathrequest.cpp:145`).
pub(crate) fn finish_path(state: &mut GameState, request: &PathRequest, path: Option<GroundPath>) {
    let Some(unit) = state.unit(request.unit).cloned() else {
        return;
    };

    let order = unit.orders;
    let order_state_accepts = matches!(
        unit.state,
        UnitOrderState::NewOrder | UnitOrderState::MoveGettingPath
    ) || (order == UnitOrder::MoveToAttack
        && unit.state == UnitOrderState::ExecutingOrder);

    if unit.hits == 0
        || !matches!(
            order,
            UnitOrder::Move | UnitOrder::MoveToUnit | UnitOrder::Build | UnitOrder::MoveToAttack
        )
        || !order_state_accepts
    {
        return;
    }

    let previous_state = unit.state;
    let has_group = state.group_members(request.unit).is_some();
    let mut unit = unit;
    let path_steps = path.as_ref().map(|path| path.steps.clone());
    unit.path = path.map(UnitPath::Ground);

    if order == UnitOrder::MoveToAttack {
        if let Some(steps) = path_steps {
            assign_ground_path(&mut unit, &steps, request.destination);
        }
    }

    // `PathRequest::Finish` (`pathrequest.cpp:145-215`). The group branches are
    // ordered exactly like the oracle: a `MOVE_GETTING_PATH` unit restores its
    // orders, a group member with a path **stays in `NEW_ORDER`** and only runs
    // the start barrier (`Access_ProcessNewGroupOrder`) — no member moves before
    // every member's path is ready.
    let mut group_barrier = false;

    if unit.path.is_none() {
        if order == UnitOrder::MoveToAttack {
            let range = unit.base_values.get_attribute(ATTRIB_RANGE);
            if access::squared_distance(unit.grid, request.destination) <= range * range {
                unit_order::set_new_order_int(
                    &mut unit,
                    UnitOrder::MoveToAttack,
                    UnitOrderState::ExecutingOrder,
                );
                state.write_unit(request.unit, unit);
                access::process_new_group_order(state, request.unit);
                return;
            }
        }

        unit_order::blocked_on_path_request(&mut unit, false, state.disable_fire);
    } else if order == UnitOrder::Build {
        // `UnitsManager_StartBuild` — P3 site logic; the state does not change.
        unit.state = UnitOrderState::InProgress;
    } else if previous_state == UnitOrderState::MoveGettingPath {
        if order == UnitOrder::MoveToAttack {
            unit.state = UnitOrderState::ExecutingOrder;
        } else {
            unit_order::restore_orders(&mut unit);
        }
    } else if has_group {
        group_barrier = true;
    } else {
        unit.state = UnitOrderState::InProgress;
    }

    let path_ready = unit.path.is_some() && previous_state != UnitOrderState::MoveGettingPath;
    let path_failed = unit.path.is_none();

    state.write_unit(request.unit, unit);

    if path_failed && previous_state == UnitOrderState::NewOrder && has_group {
        // A group member without a path leaves the group (`ClearUnitList`).
        access::clear_unit_group(state, request.unit);
    } else if group_barrier && path_ready {
        access::process_new_group_order(state, request.unit);
    }
}

/// `PathRequest::AssignGroundPath` (`pathrequest.cpp:115`): the path is truncated
/// at the point from which the target is already within attack range.
pub(crate) fn assign_ground_path(unit: &mut UnitInfo, steps: &[PathStep], destination: Point) {
    let range = unit.base_values.get_attribute(ATTRIB_RANGE);
    let range = range * range;
    let mut position = unit.grid;
    let mut used = 0usize;

    while used < steps.len() && access::squared_distance(position, destination) > range {
        position.x += i16::from(steps[used].x);
        position.y += i16::from(steps[used].y);
        used += 1;
    }

    if used == 0 {
        unit.path = None;
        return;
    }

    let mut path = GroundPath {
        end_x: position.x,
        end_y: position.y,
        step_index: 0,
        steps: steps[..used].to_vec(),
    };

    if unit.is_air() {
        // C++: `SetEndXY(position)` + `Paths_GetAirPath(unit)`.
        path.end_x = position.x;
        path.end_y = position.y;
    }

    unit.path = Some(UnitPath::Ground(path));
}
