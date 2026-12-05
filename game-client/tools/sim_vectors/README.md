# SIM reference vectors (P7)

Generator of the reference vectors for the final `max_core` phase (P7):
the packet-45 CRC16, the canonical state digest and a mini replay.

`main.cpp` — a standalone `g++` program that executes the **oracle code**:

| What | Source in `origins/max-cpp-port/src` |
|---|---|
| `crc16()` | `crc16.c:24` (verbatim copy) |
| `get_crc16_word()` | `game_manager.cpp:2315` (`GameManager_GetCrc16`) |
| map/resource/derelict generation | `../map_vectors/main.cpp` (**included** in the same TU; `#define main` renames its `main`), i.e. copies of `resource_allocator.cpp`, `game_manager.cpp`, `world.cpp`, `access.cpp` |
| victory/defeat rules | `winloss.cpp`, `scripter.cpp`, `menu.cpp` — ported into `max_core::victory` |
| mission scripts | `assets/PATCHES.RES` → `SC_L0002`, `SC_T0001..15`, `SC_S0001..24`, `SC_C0001..09` |

## Two sections of `vectors.txt`

### 1. CRC16 (`crc_bytes`, `crc_word`)

`crc_bytes <hex payload> <crc16 hex>` — `crc16()` over a buffer (init `0xFFFF`,
polynomial `0x1021`, most significant bit first).

`crc_word <data> <state> <crc>` — `GameManager_GetCrc16`: 16 shifts with the
polynomial, then XOR with the data. The equivalence of two byte-wise steps
(high byte, then low byte) — this property is checked by
`max_core::crc::tests::word_step_matches_two_byte_steps`.

⚠️ This is **not** CRC-16/CCITT-FALSE: the `crc16.c` implementation injects the
data bit into the low position **after** the shift, so «123456789» yields
`0xa69d` (CCITT-FALSE would give `0x29b1`). The reference is this file only.

### 2. Mini replay (`replay_*`)

Scenario: the map is built with the same parameters as the case
`p00_l111_d0_s0` from `../map_vectors/vectors.txt` (planet 0, levels 1/1/1/0,
seed 0, starts `(0,20,20)` and `(2,70,70)`, alien costs `4 8 5 6`), then:

1. `UnitsManager_DeployUnit`: red `ENGINEER` at `(20,20)`, blue `TANK`
   at `(24,20)`;
2. 10 ticks (`UnitsManager_ProcessOrders` over the two lists);
3. printing the canonical digest `max_core::crc::replay_digest_bytes`
   (magic `MAXRPL1\0`, CRC of the maps, teams, units in five-list order,
   CRC16 at the end).

Records:

| Record | Value |
|---|---|
| `replay_case <name>` | the case in `../map_vectors/vectors.txt` (source of tile_ids/pass_table) |
| `replay_levels <raw> <fuel> <gold> <derelicts>` | menu levels |
| `replay_seed <u32>` | seed (matches the P2 case) |
| `replay_start <team> <x> <y>` | starting positions |
| `replay_alien_costs <...>` | `ATTRIB_TURNS` of the alien units (input, as in P2) |
| `replay_deploy <unit_type> <team> <x> <y>` | `DeployUnit` order |
| `replay_ticks <n>` | number of ticks |
| `replay_checksum <hex>` | packet-45 CRC over this state (`GameManager_CheckDesync`, `game_manager.cpp:2356`) |
| `replay_digest <hex>` | the digest (little-endian fields) |

The two units' constants are P3 data: `ENGINEER` (`SC_ATTRI`: turns 6, hits 14,
armor 4, speed 6, scan 3, storage 40; `SC_UNITS`: flags `0x04684180`) and
`TANK` (turns 4, hits 24, armor 10, attack 16, speed 6, range 4, rounds 2,
scan 4, ammo 14; flags `0x06624100`). There are no assets in the repository, so
the values are inlined as constants — exactly like `alien_costs` in the P2
generator.

### What the digest proves

A byte-for-byte match between the C++ generator and `max_core`
(`tests/p7.rs::mini_replay_matches_cpp_digest_bit_for_bit`) means: the same map
(CRC of surface and resources), the same RNG state after generation, the same
ids/counters/flags/attributes of the units, the same five-list order and the
same canonical digest format. Additionally `replay_checksum` cross-checks the
**network** packet-45 CRC: `GameManager_GetUnitListChecksum` over four lists
and five teams (field order: team, type, `unit_id`, cell, `hits`, `speed` for
non-stationary, `shots`, `storage` when the type carries cargo, `ammo`). In
this scenario both units are idle (AWAIT/INIT, human teams), so 10 ticks change
no digest field — the test pins the tick loop itself and the absence of drift.
A more «lively» replay (movement/combat) requires the full headless port
(`max-port --server`), see «Open questions» in the crate's README.

## Build

Ubuntu 24.04 (as in the task):

```bash
docker run --rm -v "D:/dev/max-port-debug:/src" \
  -w /src/game-client/tools/sim_vectors ubuntu:24.04 \
  bash -c "apt-get update -qq && apt-get install -y -qq g++ >/dev/null && \
           g++ -O2 -std=c++17 -Wall -Wextra main.cpp -o gen && ./gen > vectors.txt"
```

`vectors.txt` is committed; `max_core` reads it through
`include_str!("../../../tools/sim_vectors/vectors.txt")`.

## Regeneration

`vectors.txt` must not be edited by hand: update `main.cpp` and regenerate with
the command above, then run `cargo test -p max_core`.
