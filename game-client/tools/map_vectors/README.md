# MAP reference vectors (P2)

Generator of the reference vectors for `max_core::map` / `max_core::setup`
(`game-client/crates/max_core/src/map.rs`, `.../src/setup.rs`).

`main.cpp` is a **self-contained copy** of the oracle paths (`origins/max-cpp-port/src`)
that really execute during game creation. `origins/max-cpp-port` itself is neither
modified nor built: the copy is intentional, so that the generator depends only
on `g++` (no SDL, no assets).

## What is copied from the oracle

| Code in `main.cpp` | Source in `origins/max-cpp-port/src` |
|---|---|
| `splitmix64_next`, `Randomizer_GetNext`, `Randomizer_Generate<T>` | `randomizer.cpp` / `randomizer.hpp` + `XoshiroCpp.hpp` |
| `menu_update_resource_levels()` | `menu.cpp:866` (levels `raw/fuel/gold/derelicts` 0–2 → numeric settings) |
| `ResourceRange::GetValue`, `ResourceAllocator` (`PopulateCargoMap`, `Optimize`, `OptimizeResources`, `GetZoneResoureLevel`, `ConcentrateResources`, `SeparateResources`, `SettleMinimumResourceLevels`) | `resource_allocator.cpp` (verbatim) |
| `Access_GetApproximateDistance`, `Access_IsInsideBounds`, `Access_GetSurfaceType`, `Access_GetModifiedSurfaceType` | `access.cpp:386`, `:2409`, `:936`, `:950` |
| `GameManager_IsValidStartingPosition`, `GameManager_FindValidStartingPosition` | `game_manager.cpp:4196`, `:4712` |
| `GameManager_PopulateMapWithResources` | `game_manager.cpp:4730` |
| `GameManager_FindSpot`, `GameManager_SpawnAlienDerelicts`, `GameManager_PopulateMapWithAlienUnits` | `game_manager.cpp:4763`, `:4805`, `:4942` |
| `World_BuildSurfaceMap` (`PassData[tile_ids]`) | `world.cpp:382-409` |

`UnitsManager_DeployUnit()` is replaced with `Tool_DeployUnit()`, which only
records `(unit_type, x, y)` and marks bridge cells: per
`units_manager.cpp:2354` and `unitinfo.cpp:1301` deployment writes neither
`CargoMap` nor `SurfaceMap`, so this substitution is equivalent.

## Two inputs that are not in the repository

Stated honestly, so that the vector does not look like a «real game map»:

1. **The planet's `.wrl` asset.** The port has no procedural surface
   generation: `ResourceManager_InitInGameAssets(settings["world"])` reads the
   planet file, and `World::LoadTilesAndMetadata()` turns `tile_ids` +
   `pass_table` into `SurfaceMap` bytes. There are no `.wrl` files in the
   repository, so `build_world_input()` synthesizes a fixed layout per `planet`
   (a land block at 12..99 and water/coast/air along the edges). The
   **transformation** `pass_table → SurfaceMap` is nevertheless the real oracle
   code, and it is exactly what the Rust test checks.
2. **`ATTRIB_TURNS` of the alien units.** The 93×14 attribute tables are P3, so
   each case has its own `alien_costs` line (`ALNTANK`, `JUGGRNT`, `ALNASGUN`,
   `ALNPLANE`). For the alien team `current_values == base_values`, so one
   table suffices for both reads in `GameManager_SpawnAlienDerelicts`.

## Build and run

Ubuntu 24.04 with `g++` (as in the task description):

```bash
docker run --rm -v "D:/dev/max-port-debug:/src" \
  -w /src/game-client/tools/map_vectors ubuntu:24.04 \
  bash -c "apt-get update -qq && apt-get install -y -qq g++ >/dev/null && \
           g++ -O2 -std=c++17 -Wall -Wextra main.cpp -o gen && ./gen > vectors.txt"
```

Locally (any Linux/macOS with `g++`):

```bash
g++ -O2 -std=c++17 -Wall -Wextra main.cpp -o gen && ./gen > vectors.txt
```

`vectors.txt` is committed and read by the Rust test through
`include_str!("../../../tools/map_vectors/vectors.txt")`.

## `vectors.txt` format (v1)

Line-based; lines starting with `#` are comments. A block starts with `case`
and contains:

| Record | Value |
|---|---|
| `case <name>` | vector name |
| `planet <u8>` | planet id (`settings["world"]`), selects the `.wrl` input |
| `levels <raw> <fuel> <gold> <derelicts>` | menu levels 0–2 (`menu_update_resource_levels`) |
| `seed <u32>` | seed (`Remote_RngSeed`) |
| `start <team> <x> <y>` | team starting position (input; `FindValidStartingPosition` may shift it) |
| `pass_table <hex>` | raw `.wrl` pass table (indices into `PassData`) |
| `tile_ids <hex u16 LE>` | tile-id map of the `.wrl` |
| `surface <hex, 12544 bytes>` | expected `SurfaceMap` (port of `world.cpp:382-409`) |
| `alien_costs <alntank> <juggrnt> <alnasgun> <alnplane>` | `ATTRIB_TURNS` (input) |
| `resources <hex u16 LE, 12544>` | expected `ResourceManager_CargoMap` after the resource phase |
| `placement <unit_type> <x> <y>` | `UnitsManager_DeployUnit` order in the alien phase |
| `rng_state <s0> <s1> <s2> <s3>` | RNG state after the whole generation (decimal) |

Six vectors cover `planet × levels × seed`:

| case | planet | raw/fuel/gold/derelicts | seed |
|---|--:|---|---|
| `p00_l111_d0_s0` | 0 | 1/1/1/0 | `0` |
| `p03_l000_d1_s1` | 3 | 0/0/0/1 | `1` |
| `p07_l222_d1_sdeadbeef` | 7 | 2/2/2/1 | `0xDEADBEEF` |
| `p12_l201_d2_s1234567890` | 12 | 2/0/1/2 | `1234567890` |
| `p17_l022_d2_s42` | 17 | 0/2/2/2 | `42` |
| `p23_l120_d0_s7fffffff` | 23 | 1/2/0/0 | `0x7FFFFFFF` |

## What the Rust test checks

`setup::tests::matches_cpp_reference_vectors` compares **bit-for-bit** for each
case:

1. `derive_surface_map(tile_ids, pass_table)` — `SurfaceMap` (12 544 bytes);
2. `populate_map_with_resources` — `ResourceMap` (12 544 × u16 LE);
3. `populate_map_with_alien_units` — the full `AlienPlacement` list
   (186 entries across all cases, including slabs/buildings/bridges/units);
4. `rng.state()` after generation — catches any mismatch in the number or order
   of RNG calls (not just in the result).

Additionally: `generation_is_deterministic` (double run),
`generated_resources_stay_within_bitfield` (bitfield bounds, visibility is not
set), `menu_levels_match_cpp_settings`, `derive_surface_map_follows_pass_data_order`,
`find_valid_starting_position_walks_spiral`, `starting_position_requires_pure_land`,
`alien_population_disabled_consumes_no_rng`, `resource_bits_are_written_like_cpp`.

## Regeneration

If the case set, the format or the copied oracle code changes — update
`main.cpp`, regenerate `vectors.txt` with the command above and make sure
`cargo test` is green. `vectors.txt` must not be edited by hand: it must be the
result of building this file.
