//! The top-level deterministic map generation.
//! Split from `setup` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// SurfaceMap from tile data (.wrl): world.cpp:382-409
// ---------------------------------------------------------------------------

/// Builds [`SurfaceMap`] from the map's tile ids and pass table — a verbatim port
/// `World::LoadTilesAndMetadata()` (`world.cpp:382-409`).
///
/// ```c
/// const uint8_t PassData[] = {LAND, WATER, COAST, AIR};
/// for (i = 0; i < tile_count; ++i) pass_table[i] = PassData[pass_table[i]];
/// for (i = 0; i < map_cell_count; ++i) surface[i] = pass_table[tile_ids[i]];
/// ```
///
/// Invalid indices (outside `pass_table`/`PassData`) are out-of-bounds accesses
/// in C++; here they yield [`Surface::NONE`] and are recorded by `debug_assert`.
pub fn derive_surface_map(tile_ids: &[u16], pass_table: &[u8]) -> SurfaceMap {
    let mut tiles = [Surface::NONE; MAP_TILES];
    let mut table = Vec::with_capacity(pass_table.len());

    for &raw_index in pass_table {
        debug_assert!(
            (raw_index as usize) < PASS_TABLE_SURFACES.len(),
            "pass table entry {raw_index} is out of PassData bounds"
        );
        table.push(
            PASS_TABLE_SURFACES
                .get(raw_index as usize)
                .copied()
                .unwrap_or(Surface::NONE),
        );
    }

    let cells = tile_ids.len().min(MAP_TILES);

    for (index, slot) in tiles.iter_mut().take(cells).enumerate() {
        let tile_id = tile_ids[index] as usize;

        // In C++, `pass_table[tile_ids[i]]` reads out of bounds of the pass table;
        // here such a tile stays `NONE` (the `.wrl` data is always valid).
        *slot = table.get(tile_id).copied().unwrap_or(Surface::NONE);
    }

    SurfaceMap::from_tiles(tiles)
}

// ---------------------------------------------------------------------------
// Orchestrator
// ---------------------------------------------------------------------------

/// Full map generation at game start — the simulation part of
/// `GameManager_InitGame()` (`game_manager.cpp:3056`) in call order.
///
/// C++ correspondence:
/// ```c
/// GameManager_PopulateMapWithResources();                      // the seed is set inside
/// GameManager_PopulateMapWithAlienUnits(alien_seperation, alien_unit_value);
/// ```
///
/// `rng` must be freshly seeded (`Randomizer::new(seed)`) — this is
/// the equivalent of `Randomizer_SetSeed(Remote_RngSeed)` at the start of
/// `GameManager_PopulateMapWithResources`.
///
/// The function is pure: the only inputs are `setup`, `surface` and the `rng` state;
/// the only outputs are [`SetupOutput`] and the advanced `rng`.
pub fn generate_map(
    setup: &mut GameSetup,
    surface: &SurfaceMap,
    rng: &mut Randomizer,
) -> SetupOutput {
    let resources = populate_map_with_resources(&setup.settings, surface, &mut setup.teams, rng);
    let aliens = populate_map_with_alien_units(
        &setup.settings,
        surface,
        &setup.teams,
        &setup.alien_costs,
        rng,
    );

    SetupOutput {
        map: Map::from_parts(surface.clone(), resources),
        aliens,
    }
}
