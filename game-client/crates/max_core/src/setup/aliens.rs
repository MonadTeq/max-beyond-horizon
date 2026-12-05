//! Alien derelicts and their units.
//! Split from `setup` under HR-2.2; behaviour-neutral.

use super::*;

/// `GameManager_SpawnAlienDerelicts(Point point, int32_t alien_unit_value)`
/// (`game_manager.cpp:4805`).
///
/// `UnitsManager_DeployUnit` is replaced here by a write to `placements` (it has no
/// side effects on the resource map), and `BRIDGE` additionally marks
/// the cell as passable land for later checks.
pub(crate) fn spawn_alien_derelicts(
    point: Point,
    alien_unit_value: i32,
    surface: &SurfaceMap,
    teams: &[TeamStart],
    costs: &AlienUnitCosts,
    bridges: &mut BridgeCells,
    placements: &mut Vec<AlienPlacement>,
    rng: &mut Randomizer,
) {
    let mut point = point;
    let mut position = Point::ZERO;

    find_spot(&mut point, surface, teams, bridges);

    placements.push(AlienPlacement {
        unit_type: UnitType::LargeSlab,
        position: point,
    });

    // `Randomizer_Generate(std::size(GameManager_AlienBuildings))` — the `size_t` branch.
    let building_index = rng.generate_u64(ALIEN_BUILDINGS.len() as u64) as usize;

    placements.push(AlienPlacement {
        unit_type: ALIEN_BUILDINGS[building_index],
        position: point,
    });

    position.x = (point.x as i32 - 1) as i16;
    position.y = (point.y as i32 + 2) as i16;

    for direction in (0..8usize).step_by(2) {
        for _ in 0..3 {
            position += DIRECTION_OFFSETS[direction];

            if is_inside_bounds(position) {
                let surface_type = surface.get(position.x, position.y);

                if surface_type == Surface::WATER || surface_type == Surface::COAST {
                    placements.push(AlienPlacement {
                        unit_type: UnitType::Bridge,
                        position,
                    });

                    bridges.mark(position);
                }
            }
        }
    }

    let cost = costs.turns(UnitType::AlienTank);
    let mut alien_unit_value = alien_unit_value;
    let mut offset = 2i32;

    while alien_unit_value >= cost && offset > 0 {
        let mut land_tiles: Vec<Point> = Vec::new();
        let mut water_tiles: Vec<Point> = Vec::new();

        position.x = (point.x as i32 - offset) as i16;
        position.y = (point.y as i32 + offset + 1) as i16;

        for direction in (0..8usize).step_by(2) {
            for _ in 0..(2 * offset + 1) {
                position += DIRECTION_OFFSETS[direction];

                if is_inside_bounds(position) {
                    let surface_type = bridges.modified_surface_type(surface, position);

                    if surface_type == Surface::WATER {
                        water_tiles.push(position);
                    } else if surface_type == Surface::LAND {
                        land_tiles.push(position);
                    }
                }
            }
        }

        let mut value = if alien_unit_value < costs.turns(UnitType::Juggernaut) {
            1
        } else {
            0
        };

        if alien_unit_value < value {
            water_tiles.clear();
        }

        while alien_unit_value >= cost && (land_tiles.len() + water_tiles.len()) > 0 {
            let total = (land_tiles.len() + water_tiles.len()) as u32;
            let deployed;

            if rng.generate(total) < water_tiles.len() as u32 {
                debug_assert!(!water_tiles.is_empty());

                let index = rng.generate(water_tiles.len() as u32) as usize;

                position = water_tiles.remove(index);
                deployed = UnitType::Juggernaut;
            } else {
                debug_assert!(!land_tiles.is_empty());

                let index = rng.generate(land_tiles.len() as u32) as usize;

                position = land_tiles.remove(index);

                // `do { idx = Generate(size(AlienUnits)); } while (turns > value)`.
                let alien_unit_index = loop {
                    let candidate = rng.generate_u64(ALIEN_UNITS.len() as u64) as usize;

                    if costs.turns(ALIEN_UNITS[candidate]) <= alien_unit_value {
                        break candidate;
                    }
                };

                deployed = ALIEN_UNITS[alien_unit_index];
            }

            placements.push(AlienPlacement {
                unit_type: deployed,
                position,
            });

            alien_unit_value -= costs.turns(deployed);

            value = if alien_unit_value < costs.turns(UnitType::Juggernaut) {
                1
            } else {
                0
            };

            if alien_unit_value < value {
                water_tiles.clear();
            }
        }

        offset -= 1;
    }
}

/// Port of `GameManager_PopulateMapWithAlienUnits(alien_seperation, alien_unit_value)`
/// (`game_manager.cpp:4942`).
///
/// The point grid is walked with `flag` alternation (as in C++); inside each point —
/// [`spawn_alien_derelicts`]. With `alien_unit_value == 0` (derelicts disabled)
/// the function makes no RNG calls.
pub fn populate_map_with_alien_units(
    settings: &GenerationSettings,
    surface: &SurfaceMap,
    teams: &[TeamStart],
    costs: &AlienUnitCosts,
    rng: &mut Randomizer,
) -> Vec<AlienPlacement> {
    let mut placements = Vec::new();

    if settings.alien_unit_value > 0 {
        let alien_seperation = settings.alien_seperation;
        let alien_unit_value = settings.alien_unit_value;
        let mut bridges = BridgeCells::new();
        let point1_x = rng.generate_i32((alien_seperation * 4) / 5 + 1);
        let point1_y = rng.generate_i32(alien_seperation / 2 + 1);
        let variance = ((alien_seperation / 5) - ((-alien_seperation) / 5)) + 1;
        let offset = (-alien_seperation) / 5;
        let mut flag = false;
        let mut i = point1_x;

        while i < MAP_WIDTH as i32 {
            let mut j = if flag {
                alien_seperation / 2 + point1_y
            } else {
                point1_y
            };

            while j < MAP_HEIGHT as i32 {
                let point2_x = rng.generate_i32(variance) + offset + i;
                let point2_y = rng.generate_i32(variance) + offset + j;

                spawn_alien_derelicts(
                    Point::new(point2_x as i16, point2_y as i16),
                    alien_unit_value,
                    surface,
                    teams,
                    costs,
                    &mut bridges,
                    &mut placements,
                    rng,
                );

                j += alien_seperation;
            }

            flag = !flag;
            i += (alien_seperation * 4) / 5;
        }
    }

    placements
}

/// `CARGO_GOLD` as `u16` — a helper constant for test readability.
pub const CARGO_GOLD_BITS: u16 = CARGO_GOLD as u16;
