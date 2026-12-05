//! Starting positions and the initial resource population.
//! Split from `setup` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Start positions: game_manager.cpp
// ---------------------------------------------------------------------------

/// `GameManager_IsValidStartingPosition(grid_x, grid_y)` (`game_manager.cpp:4196`).
///
/// During generation the map is empty, so
/// `Access_GetModifiedSurfaceType()` == `World::GetSurfaceType()`, and the check
/// reduces to "all 16 cells of the surrounding 4×4 are exactly `LAND`".
pub fn is_valid_starting_position(surface: &SurfaceMap, grid_x: i32, grid_y: i32) -> bool {
    if grid_x < 1
        || grid_y < 1
        || (grid_x + 3) > MAP_WIDTH as i32
        || (grid_y + 3) > MAP_HEIGHT as i32
    {
        return false;
    }

    for x in (grid_x - 1)..(grid_x + 3) {
        for y in (grid_y - 1)..(grid_y + 3) {
            if surface.get(x as i16, y as i16) != Surface::LAND {
                return false;
            }
        }
    }

    true
}

/// `Ai_SelectStartingPosition` (`ai.cpp:105`) on a ready surface.
///
/// A computer team chooses its landing point itself before resource generation —
/// exactly as C++ in `GameManager_InitGame` (`Ai_SetupStrategy` → `Ai_SelectStartingPosition`
/// before `GameManager_PopulateMapWithResources`). The conditions are the same:
///
/// * `random(3 .. size - 3)` on both axes (`Randomizer_Generate(size - 6) + 3`);
/// * the 5×5 area around the point is `LAND` only (`Ai_IsValidStartingPosition`);
/// * to already landed teams — no closer than [`crate::ai::AI_SAFE_ENEMY_DISTANCE`]
///   (`Ai_IsSafeStartingPosition`).
///
/// Unlike C++ (an infinite `do … while`), the number of attempts is limited:
/// on a map without a suitable area the function returns the last point instead of
/// hanging. The returned point does not guarantee the 4×4 condition of
/// [`is_valid_starting_position`] — deployment still checks it.
pub fn ai_choose_starting_position(
    surface: &SurfaceMap,
    rng: &mut Randomizer,
    taken: &[Point],
) -> Point {
    let mut position = Point::ZERO;
    let mut attempts = 0;

    loop {
        position.x = rng.generate_i32(i32::from(MAP_WIDTH) - 6) as i16 + 3;
        position.y = rng.generate_i32(i32::from(MAP_HEIGHT) - 6) as i16 + 3;
        attempts += 1;

        if ai_is_safe_starting_position(surface, position, taken) || attempts >= 64 {
            return position;
        }
    }
}

/// `Ai_IsSafeStartingPosition` (`ai.cpp:80`) without `GameState`.
///
/// `taken` — the points of already landed teams (C++ counts only teams
/// with `units.GetCount() > 0`, i.e. those that passed point selection).
pub fn ai_is_safe_starting_position(
    surface: &SurfaceMap,
    position: Point,
    taken: &[Point],
) -> bool {
    let grid_x = i32::from(position.x);
    let grid_y = i32::from(position.y);

    // `Ai_IsValidStartingPosition`: the 5×5 area around the point (x-2 … x+2) is land.
    for y in (grid_y - 2)..=(grid_y + 2) {
        for x in (grid_x - 2)..=(grid_x + 2) {
            let tile = surface.get(x as i16, y as i16);

            if !tile.intersects(Surface::LAND)
                || tile.intersects(Surface::WATER)
                || tile.intersects(Surface::COAST)
            {
                return false;
            }
        }
    }

    for point in taken {
        let dx = grid_x - i32::from(point.x);
        let dy = grid_y - i32::from(point.y);

        if dx * dx + dy * dy < crate::ai::AI_SAFE_ENEMY_DISTANCE {
            return false;
        }
    }

    true
}

/// `GameManager_FindValidStartingPosition(Point* position)` (`game_manager.cpp:4712`).
///
/// Mutates the position; if there are no valid cells at all, the loop will not terminate
/// (as in C++). `range` grows by 2 each iteration.
pub fn find_valid_starting_position(surface: &SurfaceMap, position: &mut Point) {
    if is_valid_starting_position(surface, position.x as i32, position.y as i32) {
        return;
    }

    let mut range = 2i32;

    loop {
        position.x = (position.x as i32 - 1) as i16;
        position.y = (position.y as i32 + 1) as i16;

        for direction in (0..8usize).step_by(2) {
            for _ in 0..range {
                *position += DIRECTION_OFFSETS[direction];

                if is_valid_starting_position(surface, position.x as i32, position.y as i32) {
                    return;
                }
            }
        }

        range += 2;
    }
}

// ---------------------------------------------------------------------------
// Resources: GameManager_PopulateMapWithResources
// ---------------------------------------------------------------------------

/// Port of `GameManager_PopulateMapWithResources()` (`game_manager.cpp:4730`).
///
/// RNG call order 1:1 with C++:
/// 1. `PopulateCargoMap` for materials, fuel, gold (in this order);
/// 2. for each active team (ascending index):
///    `FindValidStartingPosition`, then `Optimize` of materials (`minimum_materials`,
///    100) and fuel (`minimum_fuel`, 100);
/// 3. `materials.SeparateResources(&fuel)`;
/// 4. `ConcentrateResources` — materials, fuel, gold;
/// 5. `SettleMinimumResourceLevels(min_resources)`.
///
/// C++ reseeds the RNG at the start of the function (`Randomizer_SetSeed(Remote_RngSeed)`);
/// the Rust analog — the caller creates [`Randomizer::new(seed)`] directly
/// before the call (see [`generate_map`]).
pub fn populate_map_with_resources(
    settings: &GenerationSettings,
    surface: &SurfaceMap,
    teams: &mut [TeamStart],
    rng: &mut Randomizer,
) -> ResourceMap {
    let materials = ResourceAllocator::new(settings, ResourceKind::Raw);
    let fuel = ResourceAllocator::new(settings, ResourceKind::Fuel);
    let gold = ResourceAllocator::new(settings, ResourceKind::Gold);

    let max_resources = settings.max_resources;
    let minimum_fuel = (max_resources * 8 + 10) / 20;
    let minimum_materials = (max_resources * 12 + 10) / 20;

    let mut cargo = ResourceMap::new();

    materials.populate_cargo_map(&mut cargo, rng);
    fuel.populate_cargo_map(&mut cargo, rng);
    gold.populate_cargo_map(&mut cargo, rng);

    for team in teams.iter_mut() {
        find_valid_starting_position(surface, &mut team.position);
        materials.optimize(&mut cargo, team.position, minimum_materials, 100);
        fuel.optimize(&mut cargo, team.position, minimum_fuel, 100);
    }

    materials.separate_resources(&fuel, &mut cargo, rng);

    materials.concentrate_resources(&mut cargo, rng);
    fuel.concentrate_resources(&mut cargo, rng);
    gold.concentrate_resources(&mut cargo, rng);

    ResourceAllocator::settle_minimum_resource_levels(&mut cargo, settings.min_resources);

    cargo
}
