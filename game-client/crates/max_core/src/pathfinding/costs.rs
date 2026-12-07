//! The access cost map (`AccessMap::Init`) and the cells it blocks.
//! Split from `pathfinding` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Cost map (AccessMap)
// ---------------------------------------------------------------------------

/// Builds the entry-cost map for a unit — a port of `AccessMap::Init`
/// (`accessmap.cpp:372`). `0` — impassable.
pub(crate) fn build_access_costs(
    state: &GameState,
    unit: &UnitInfo,
    flags: u32,
) -> [u8; MAP_TILES] {
    let mut costs = [0u8; MAP_TILES];
    let is_air = unit.is_air();

    if is_air {
        costs.fill(4);
        process_mobile_air_units(state, unit, flags, &mut costs);
        return costs;
    }

    let land_type = access::unit_type_land_type(unit.unit_type);
    let water_value =
        if land_type & access::SURFACE_TYPE_LAND != 0 && unit.unit_type != UnitType::Surveyor {
            8
        } else {
            4
        };

    for index in 0..MAP_TILES {
        let x = (index % MAP_WIDTH as usize) as i16;
        let y = (index / MAP_WIDTH as usize) as i16;
        let surface = state.map.surface_at(x, y).bits();
        costs[index] = if surface == access::SURFACE_TYPE_LAND {
            if land_type & access::SURFACE_TYPE_LAND != 0 {
                4
            } else {
                0
            }
        } else if surface == access::SURFACE_TYPE_COAST {
            if land_type & access::SURFACE_TYPE_COAST != 0 {
                4
            } else {
                0
            }
        } else if surface == access::SURFACE_TYPE_WATER {
            if land_type & access::SURFACE_TYPE_WATER != 0 {
                water_value
            } else {
                0
            }
        } else {
            0
        };
    }

    process_ground_cover(state, unit, land_type, &mut costs);
    process_mobile_land_sea_units(state, unit, flags, &mut costs);
    process_mobile_air_units(state, unit, flags, &mut costs);
    process_stationary_units(state, unit, &mut costs);

    costs
}

pub(crate) fn tile_index(grid: Point) -> Option<usize> {
    if grid.x < 0 || grid.y < 0 || grid.x >= MAP_WIDTH || grid.y >= MAP_HEIGHT {
        None
    } else {
        Some(grid.y as usize * MAP_WIDTH as usize + grid.x as usize)
    }
}

pub(crate) fn block_cell(costs: &mut [u8; MAP_TILES], grid: Point, value: u8) {
    if let Some(index) = tile_index(grid) {
        costs[index] = value;
    }
}

/// The cells a unit can actually reach over the access cost map — the
/// `PathFill` result of C++ `TransporterMap::Search`
/// (`transportermap.cpp:43-89`, `PathFill::Fill`).
///
/// The C++ `TransporterMap` flood-fills once and answers `Search(site)` in O(1);
/// a per-cell `find_ground_path` call would run a separate A* for every candidate
/// of the `TaskAutoSurvey` scan. This is the same connectivity decision with the
/// **same** `AccessModifier_*` flags as the following `Paths_RequestPath`, so a
/// cell is a candidate only when the move path request can actually reach it.
pub(crate) struct ReachableMap {
    cells: [bool; MAP_TILES],
}

impl ReachableMap {
    /// Flood-fills from `unit.grid`, exactly like `PathFill::Fill`
    /// (`pathfill.cpp`): the start is always reached, a neighbour only when its
    /// `AccessMap` entry is passable (`costs != 0`).
    pub(crate) fn new(state: &GameState, unit: &UnitInfo, flags: u32) -> Self {
        let costs = build_access_costs(state, unit, flags);
        let mut cells = [false; MAP_TILES];
        let Some(start) = tile_index(unit.grid) else {
            return Self { cells };
        };

        cells[start] = true;
        let mut queue = VecDeque::from([start]);

        while let Some(index) = queue.pop_front() {
            let x = (index % MAP_WIDTH as usize) as i16;
            let y = (index / MAP_WIDTH as usize) as i16;

            for direction in 0..8usize {
                let offset = DIRECTION_OFFSETS[direction];
                let next = Point::new(x + offset.x, y + offset.y);
                let Some(next_index) = tile_index(next) else {
                    continue;
                };

                if cells[next_index] || costs[next_index] == 0 {
                    continue;
                }

                cells[next_index] = true;
                queue.push_back(next_index);
            }
        }

        Self { cells }
    }

    /// Whether the flood fill reached `site` — `TransporterMap::Search(site)`.
    pub(crate) fn contains(&self, site: Point) -> bool {
        tile_index(site).is_some_and(|index| self.cells[index])
    }
}

pub(crate) fn block_building(costs: &mut [u8; MAP_TILES], grid: Point, value: u8) {
    block_cell(costs, grid, value);
    block_cell(costs, Point::new(grid.x + 1, grid.y), value);
    block_cell(costs, Point::new(grid.x, grid.y + 1), value);
    block_cell(costs, Point::new(grid.x + 1, grid.y + 1), value);
}

pub(crate) fn is_visible_or_detected(unit: &UnitInfo, team: crate::team::TeamId) -> bool {
    unit.is_visible_to_team(team) || unit.is_detected_by_team(team)
}

/// `AccessMap::ProcessGroundCover` (`accessmap.cpp:196`).
pub(crate) fn process_ground_cover(
    state: &GameState,
    unit: &UnitInfo,
    land_type: u8,
    costs: &mut [u8; MAP_TILES],
) {
    let team = unit.team;
    let process_paved = land_type & access::SURFACE_TYPE_LAND != 0
        && unit.laying_state != 2
        && unit.laying_state != 1;

    for id in state.unit_list(UnitListKind::GroundCover) {
        let Some(cover) = state.unit(*id) else {
            continue;
        };
        if !is_visible_or_detected(cover, team) {
            continue;
        }

        match cover.unit_type {
            UnitType::Bridge => {
                if land_type & (access::SURFACE_TYPE_LAND | access::SURFACE_TYPE_WATER) != 0 {
                    block_cell(costs, cover.grid, 4);
                }
            }
            UnitType::WaterPlatform => {
                if land_type & access::SURFACE_TYPE_LAND != 0 {
                    block_cell(costs, cover.grid, 4);
                } else {
                    block_cell(costs, cover.grid, 0);
                }
            }
            UnitType::Road | UnitType::SmallSlab | UnitType::LargeSlab => {
                if process_paved {
                    block_cell(costs, cover.grid, 2);
                    if cover.is_quad() {
                        block_building(costs, cover.grid, 2);
                    }
                }
            }
            UnitType::LargeTape | UnitType::SmallTape => {
                block_cell(costs, cover.grid, 0);
                if cover.is_quad() {
                    block_building(costs, cover.grid, 0);
                }
            }
            UnitType::LandMine | UnitType::SeaMine => {
                if cover.team != team && cover.is_detected_by_team(team) {
                    block_cell(costs, cover.grid, 0);
                }
            }
            _ => {}
        }
    }
}

/// `AccessMap::ProcessMobileUnits` for ground/naval units.
pub(crate) fn process_mobile_land_sea_units(
    state: &GameState,
    unit: &UnitInfo,
    flags: u32,
    costs: &mut [u8; MAP_TILES],
) {
    let team = unit.team;

    for id in state.unit_list(UnitListKind::MobileLandSea) {
        let Some(other) = state.unit(*id) else {
            continue;
        };
        if other.orders != UnitOrder::Idle
            && other.is_visible_to_team(team)
            && (flags & access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS != 0
                || (flags & access::ACCESS_MODIFIER_ENEMY_SAME_CLASS_BLOCKS != 0
                    && other.team != team))
        {
            block_cell(costs, other.grid, 0);

            if other.path.is_some()
                && other.state != UnitOrderState::ExecutingOrder
                && other.id != unit.id
            {
                let position = ground_path_position(state, other);
                block_cell(costs, position, 0);
            }
        }
    }
}

/// `AccessMap::ProcessMobileUnits` for air (and blocking of landed aircraft).
pub(crate) fn process_mobile_air_units(
    state: &GameState,
    unit: &UnitInfo,
    flags: u32,
    costs: &mut [u8; MAP_TILES],
) {
    let team = unit.team;
    let is_air_pathfinder = unit.is_air();

    for id in state.unit_list(UnitListKind::MobileAir) {
        let Some(other) = state.unit(*id) else {
            continue;
        };

        if other.orders != UnitOrder::Idle
            && other.is_visible_to_team(team)
            && (flags & access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS != 0
                || (flags & access::ACCESS_MODIFIER_ENEMY_SAME_CLASS_BLOCKS != 0
                    && other.team != team))
        {
            if other.is_air() && !is_air_pathfinder && other.flags & HOVERING != 0 {
                continue;
            }

            block_cell(costs, other.grid, 0);

            if other.path.is_some()
                && other.state != UnitOrderState::ExecutingOrder
                && other.id != unit.id
            {
                if let Some(UnitPath::Air(path)) = other.path.as_ref() {
                    block_cell(costs, air_path_position(other, path), 0);
                }
            }
        }

        if !is_air_pathfinder
            && other.is_air()
            && other.flags & HOVERING == 0
            && other.is_visible_to_team(team)
            && (other.orders != UnitOrder::Idle || !other.is_mobile())
        {
            block_cell(costs, other.grid, 0);
        }
    }
}

/// `AccessMap::ProcessStationaryUnits` (`accessmap.cpp:62`).
pub(crate) fn process_stationary_units(
    state: &GameState,
    unit: &UnitInfo,
    costs: &mut [u8; MAP_TILES],
) {
    let team = unit.team;

    for id in state.unit_list(UnitListKind::Stationary) {
        let Some(other) = state.unit(*id) else {
            continue;
        };
        if other.unit_type != UnitType::Connector && is_visible_or_detected(other, team) {
            block_cell(costs, other.grid, 0);
            if other.is_quad() {
                block_building(costs, other.grid, 0);
            }
        }
    }
}

/// `GroundPath::GetPosition` (`groundpath.cpp:94`) — predicted position of a moving
/// unit for the current turn (to block its "future" cell).
pub(crate) fn ground_path_position(state: &GameState, unit: &UnitInfo) -> Point {
    let mut position = unit.grid;
    let speed = i32::from(unit.speed) * 4;

    let Some(UnitPath::Ground(path)) = unit.path.as_ref() else {
        return position;
    };

    if unit.orders == UnitOrder::Build || unit.state != UnitOrderState::ExecutingOrder || speed <= 0
    {
        return position;
    }

    let mut move_fraction = i32::from(unit.move_fraction);

    for step in path.steps.iter().skip(path.step_index as usize) {
        if step.x == 0 && step.y == 0 {
            continue;
        }

        let point = Point::new(
            position.x + i16::from(step.x),
            position.y + i16::from(step.y),
        );
        if point.x < 0 || point.y < 0 || point.x >= MAP_WIDTH || point.y >= MAP_HEIGHT {
            continue;
        }

        let mut step_cost =
            access::is_accessible_unit(state, unit, point, access::ACCESS_MODIFIER_NONE) as i32;

        if step.x != 0 && step.y != 0 {
            step_cost = (step_cost * 3) / 2;
        }

        if move_fraction > step_cost {
            move_fraction = step_cost;
        }

        step_cost -= move_fraction;
        move_fraction = 0;

        if step_cost <= speed {
            position = point;
        } else {
            break;
        }
    }

    position
}
