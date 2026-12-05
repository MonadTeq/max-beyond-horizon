//! The deterministic A* ground path search and ground path metrics.
//! Split from `pathfinding` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Ground path search
// ---------------------------------------------------------------------------

/// Finds a path `unit.grid → destination` over the cost map.
///
/// `minimum_distance` — the squared radius: the search stops at any cell
/// from which the target is already reachable (C++ `BuildAccessMap` + `IsProcessed`).
pub(crate) fn find_ground_path(
    state: &GameState,
    unit: &UnitInfo,
    destination: Point,
    flags: u32,
    minimum_distance: i32,
) -> Option<GroundPath> {
    find_ground_path_inner(state, unit, destination, flags, minimum_distance, false)
}

/// The same with the transport boarding flag (`PathRequest::board_transport`): the
/// receiver's cell is marked passable, as `PathsManager::BuildAccessMap`.
pub(crate) fn find_ground_path_inner(
    state: &GameState,
    unit: &UnitInfo,
    destination: Point,
    flags: u32,
    minimum_distance: i32,
    board_transport: bool,
) -> Option<GroundPath> {
    if destination.x < 0
        || destination.y < 0
        || destination.x >= MAP_WIDTH
        || destination.y >= MAP_HEIGHT
    {
        return None;
    }

    let start = unit.grid;
    if start == destination {
        return None;
    }

    let start_index = tile_index(start)?;
    let destination_index = tile_index(destination)?;
    let mut costs = build_access_costs(state, unit, flags);

    if board_transport {
        if let Some(receiver) = access::get_receiver_unit(state, unit, destination) {
            if let Some(receiver_unit) = state.unit(receiver) {
                if receiver_unit.is_quad() {
                    block_building(&mut costs, receiver_unit.grid, 2);
                } else {
                    block_cell(&mut costs, receiver_unit.grid, 2);
                }
            }
        }
    }

    // Trivial case: an adjacent cell (`paths_manager.cpp:415`).
    if access::squared_distance(start, destination) <= 2 {
        let receiver_reachable =
            board_transport && access::get_receiver_unit(state, unit, destination).is_some();
        let viable = receiver_reachable
            || (if flags & access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS != 0 {
                let mut costs = costs;
                costs[start_index] = 2;
                costs[destination_index] != 0
            } else {
                access::is_accessible(state, unit.unit_type, unit.team, destination, flags) != 0
            });

        return viable.then(|| GroundPath {
            end_x: destination.x,
            end_y: destination.y,
            step_index: 0,
            steps: vec![PathStep::new(
                (destination.x - start.x) as i8,
                (destination.y - start.y) as i8,
            )],
        });
    }

    let mut cost_map = [u32::MAX; MAP_TILES];
    let mut direction_map = [i8::MIN; MAP_TILES];
    let mut explored = [false; MAP_TILES];
    let mut heap: BinaryHeap<Reverse<(u32, u32, usize)>> = BinaryHeap::new();
    let mut sequence = 0u32;

    cost_map[start_index] = 0;
    heap.push(Reverse((0, sequence, start_index)));

    let in_range = |index: usize| -> bool {
        if minimum_distance <= 0 {
            return index == destination_index;
        }
        let x = (index % MAP_WIDTH as usize) as i16;
        let y = (index / MAP_WIDTH as usize) as i16;
        access::squared_distance(Point::new(x, y), destination) <= minimum_distance
    };

    let mut reached = None;

    while let Some(Reverse((cost, _, index))) = heap.pop() {
        if explored[index] {
            continue;
        }
        explored[index] = true;

        if index != start_index && in_range(index) {
            reached = Some(index);
            break;
        }

        let x = (index % MAP_WIDTH as usize) as i16;
        let y = (index / MAP_WIDTH as usize) as i16;

        for direction in 0..8usize {
            let offset = DIRECTION_OFFSETS[direction];
            let next = Point::new(x + offset.x, y + offset.y);
            let Some(next_index) = tile_index(next) else {
                continue;
            };
            if explored[next_index] {
                continue;
            }

            let step_cost = costs[next_index];

            if step_cost == 0 {
                continue;
            }

            let mut step_cost = u32::from(step_cost);
            if direction & 1 != 0 {
                step_cost = (step_cost * 3) / 2;
            }

            let next_cost = cost.saturating_add(step_cost);
            if next_cost < cost_map[next_index] {
                cost_map[next_index] = next_cost;
                direction_map[next_index] = direction as i8;
                sequence = sequence.wrapping_add(1);
                heap.push(Reverse((next_cost, sequence, next_index)));
            }
        }
    }

    let reached = reached?;

    let mut reversed = Vec::new();
    let mut position = reached;
    while position != start_index {
        let direction = direction_map[position];
        if direction < 0 {
            return None;
        }
        let offset = DIRECTION_OFFSETS[(direction as usize) & 7];
        reversed.push(PathStep::new(offset.x as i8, offset.y as i8));
        position = tile_index(Point::new(
            (position % MAP_WIDTH as usize) as i16 - offset.x,
            (position / MAP_WIDTH as usize) as i16 - offset.y,
        ))?;
    }
    reversed.reverse();

    if reversed.is_empty() {
        return None;
    }

    Some(GroundPath {
        end_x: destination.x,
        end_y: destination.y,
        step_index: 0,
        steps: reversed,
    })
}

/// `GroundPath::AppendLinearSteps` (`groundpath.cpp:582`) — a straight
/// route (a P4-compatible helper; used in the simulation as a fallback).
pub fn append_linear_steps(from: Point, to: Point) -> Vec<PathStep> {
    let mut steps = Vec::new();
    let mut x = i32::from(to.x) - i32::from(from.x);
    let mut y = i32::from(to.y) - i32::from(from.y);

    while x != 0 || y != 0 {
        let step_x = x.signum() as i8;
        let step_y = y.signum() as i8;
        steps.push(PathStep::new(step_x, step_y));
        x -= i32::from(step_x);
        y -= i32::from(step_y);
    }

    steps
}

/// Path cost `GroundPath::GetMovementCost` (`groundpath.cpp:178`).
#[cfg(test)]
pub(crate) fn ground_path_movement_cost(state: &GameState, unit: &UnitInfo) -> i32 {
    let Some(UnitPath::Ground(path)) = unit.path.as_ref() else {
        return 0;
    };

    let mut x = unit.grid.x;
    let mut y = unit.grid.y;
    let mut result = 0;

    for step in path.steps.iter().skip(path.step_index as usize) {
        if step.x != 0 || step.y != 0 {
            x += i16::from(step.x);
            y += i16::from(step.y);
            let mut step_cost = access::is_accessible_unit(
                state,
                unit,
                Point::new(x, y),
                access::ACCESS_MODIFIER_NONE,
            ) as i32;
            if step.x != 0 && step.y != 0 {
                step_cost = (step_cost * 3) / 2;
            }
            result += step_cost;
        }
    }

    result
}

/// `GroundPath::IsEndStep` (`groundpath.cpp:561`).
pub fn ground_path_is_end_step(unit: &UnitInfo) -> bool {
    match unit.path.as_ref() {
        Some(UnitPath::Ground(path)) => path.step_index as usize + 1 == path.steps.len(),
        _ => false,
    }
}
