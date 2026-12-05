//! `PathFill` flood fill, processed cells and the builder path step.
//! Split from `pathfinding` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// PathFill / MAXFloodFill
// ---------------------------------------------------------------------------

/// `PathFill` (`pathfill.cpp`) — flood-fill of a connected area over the cost map.
///
/// `mark` — the `0x20` bit "cell processed by the fill"; `0x1F` — cost,
/// `0x80` — "impassable/do not process". Returns the number of marked cells.
pub fn path_fill(costs: &[u8; MAP_TILES], start: Point) -> ([u8; MAP_TILES], u32) {
    let mut map = *costs;
    let Some(start_index) = tile_index(start) else {
        return (map, 0);
    };

    if map[start_index] & 0x1F == 0 || map[start_index] & 0x20 != 0 {
        return (map, 0);
    }

    let mut stack: VecDeque<usize> = VecDeque::new();
    stack.push_back(start_index);
    let mut count = 0;

    while let Some(index) = stack.pop_front() {
        if map[index] & 0x1F == 0 || map[index] & 0x20 != 0 {
            continue;
        }
        map[index] |= 0x20;
        count += 1;

        let x = (index % MAP_WIDTH as usize) as i16;
        let y = (index / MAP_WIDTH as usize) as i16;

        // Traversal order: 4 orthogonal directions `0,2,4,6`, as in
        // `MAXFloodFill` (N, E, S, W).
        for direction in [0usize, 2, 4, 6] {
            let offset = DIRECTION_OFFSETS[direction];
            let neighbor = Point::new(x + offset.x, y + offset.y);
            if let Some(neighbor_index) = tile_index(neighbor) {
                if map[neighbor_index] & 0x1F != 0 && map[neighbor_index] & 0x20 == 0 {
                    stack.push_back(neighbor_index);
                }
            }
        }
    }

    (map, count)
}

/// `AccessMap::IsProcessed` (`accessmap.cpp:52`).
pub fn is_processed(costs: &[u8; MAP_TILES], grid: Point) -> bool {
    match tile_index(grid) {
        Some(index) => costs[index] != 0 && costs[index] & 0x80 == 0,
        None => false,
    }
}

// ---------------------------------------------------------------------------
// BuilderPath (P5: minimal port)
// ---------------------------------------------------------------------------

/// `BuilderPath::Execute` (`builderpath.cpp`) — the builder's path: movement to
/// the target along one axis (direction `(1,1)` by default). Returns the step to
/// the target if it is passable.
pub(crate) fn builder_path_step(
    state: &GameState,
    unit: &UnitInfo,
    target: Point,
) -> Option<PathStep> {
    let dx = i32::from(target.x) - i32::from(unit.grid.x);
    let dy = i32::from(target.y) - i32::from(unit.grid.y);

    if dx == 0 && dy == 0 {
        return None;
    }

    let step = PathStep::new(dx.signum() as i8, dy.signum() as i8);
    let next = Point::new(
        unit.grid.x + i16::from(step.x),
        unit.grid.y + i16::from(step.y),
    );

    (access::is_accessible_unit(state, unit, next, access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS) != 0)
        .then_some(step)
}
