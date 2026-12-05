# Barrier wire reference vectors

Generator of the reference barrier-packet bytes for
`game-client/crates/max_net/src/wire` (53/54/45).

## Why

The canon is the C++ `origins/max-cpp-port/src/remote.cpp`:

* **53** — `Remote_SendNetPacket_53` (`remote.cpp:4243`): `type, team u16,
  turn i32, count u16, count × {complex_id u16, 6×i16}`; the six values are
  `Complex::WritePacket` (`complex.cpp:65`) in the order
  `material, fuel, gold, power, workers, buildings`.
* **54** — `Remote_SendUnitStates` (`remote.cpp:4333`):
  `type, team u16, sync_index u8, is_last bool, count u16,
  count × {unit_id u16, Packet23Data}` plus the tail of the last chunk
  `gold u32, gold_spent_on_upgrades u32, research[8] (i32×3),
  number_of_objects_created u16, unit_counters[93] (u32)`.
  `Packet23Data` is written field by field (`Remote_ReadPacket23Data`,
  `remote.cpp:3298`), so C++ struct padding does **not** reach the packet:
  the wire size is 45 bytes, while `sizeof(Packet23Data)` on the game ABI is 50.
* **45** — `Remote_SendNetPacket_45` (`remote.cpp:3556`):
  `type, team u16, next_turn_index u8, crc_checksum u16`.

`main.cpp` contains self-contained copies of these serializers; the port itself
is not built and not modified.

## Build and run

```bash
docker run --rm -v "D:/dev/max-port-debug:/src" \
  -w /src/game-client/tools/barrier_vectors rust:1.94.0-bookworm \
  bash -c "g++ -O2 -std=c++17 -Wall -Wextra -Werror main.cpp -o gen && ./gen > vectors.txt"
```

## `vectors.txt` format (v1)

`#` lines are comments, the rest:

```
packet <number> <hex bytes of the whole frame, including type>
```

Packets: 53, 54, 45. Vector 54 contains two units (different values, including
negative coordinates/cargo) and the full tail: 8 research topics and 93
counters `unit_counters[i] = i*3+1` — this checks both the tail layout and its
length.

`vectors.txt` is committed; the `max_net::wire::tests` tests contain the same
bytes as hex literals and compare them against `vectors.txt`
(`barrier_literals_match_cpp_generated_vectors`).

## Regeneration

If you change the vector set/values — update `main.cpp`, regenerate
`vectors.txt` with the command above and sync the hex literals in
`max_net/src/wire/mod.rs`. `cargo test -p max_net` must stay green.
