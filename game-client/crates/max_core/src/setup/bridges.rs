//! Bridge cells and spot selection of the generator.
//! Split from `setup` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Alien derelicts: GameManager_PopulateMapWithAlienUnits / SpawnAlienDerelicts
// ---------------------------------------------------------------------------

/// State of cells covered by bridges (`BRIDGE`).
///
/// `Access_GetModifiedSurfaceType()` (`access.cpp:950`) reports `LAND` for
/// water/coast on which a bridge stands — the only unit effect that
/// generation sees.
pub(crate) struct BridgeCells {
    cells: [bool; MAP_TILES],
}

impl BridgeCells {
    pub(crate) fn new() -> Self {
        Self {
            cells: [false; MAP_TILES],
        }
    }
    pub(crate) fn mark(&mut self, position: Point) {
        if let Some(index) = SurfaceMap::index(position.x, position.y) {
            self.cells[index] = true;
        }
    }
    /// `Access_GetModifiedSurfaceType(x, y, false)` ignoring other units.
    pub(crate) fn modified_surface_type(&self, surface: &SurfaceMap, position: Point) -> Surface {
        let surface_type = surface.get(position.x, position.y);

        if surface_type == Surface::WATER || surface_type == Surface::COAST {
            if let Some(index) = SurfaceMap::index(position.x, position.y) {
                if self.cells[index] {
                    return Surface::LAND;
                }
            }
        }

        surface_type
    }
}

/// `Access_IsInsideBounds(&bounds{0,0,W,H}, point)`.
#[inline]
pub(crate) fn is_inside_bounds(position: Point) -> bool {
    position.x >= 0
        && (position.x as i32) < MAP_WIDTH as i32
        && position.y >= 0
        && (position.y as i32) < MAP_HEIGHT as i32
}

/// `GameManager_FindSpot(Point* point)` (`game_manager.cpp:4763`).
pub(crate) fn find_spot(
    point: &mut Point,
    surface: &SurfaceMap,
    teams: &[TeamStart],
    bridges: &BridgeCells,
) {
    let width = MAP_WIDTH as i32;
    let height = MAP_HEIGHT as i32;
    let mut range = 2i32;

    loop {
        point.x = (point.x as i32 - 1) as i16;
        point.y = (point.y as i32 + 1) as i16;

        for direction in (0..8usize).step_by(2) {
            for _ in 0..range {
                *point += DIRECTION_OFFSETS[direction];

                if point.x >= 1
                    && point.y >= 1
                    && (point.x as i32 + 3) < width
                    && (point.y as i32 + 3) < height
                {
                    let mut is_found = true;

                    for team in teams {
                        if team.position.distance_squared(Point::new(point.x, point.y)) < 256 {
                            is_found = false;
                        }
                    }

                    let mut grid_x = point.x as i32;

                    while grid_x < point.x as i32 + 2 && is_found {
                        let mut grid_y = point.y as i32;

                        while grid_y < point.y as i32 + 2 && is_found {
                            if bridges.modified_surface_type(
                                surface,
                                Point::new(grid_x as i16, grid_y as i16),
                            ) == Surface::AIR
                            {
                                is_found = false;
                            }

                            grid_y += 1;
                        }

                        grid_x += 1;
                    }

                    if is_found {
                        return;
                    }
                }
            }
        }

        range += 2;
    }
}
