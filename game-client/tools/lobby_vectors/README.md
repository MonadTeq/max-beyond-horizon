# Lobby wire reference vectors

Generator of the reference lobby-packet bytes for `game-client/crates/max_net/src/wire/lobby.rs`.

## Why

`Remote_WriteNetNode` (`origins/max-cpp-port/src/remote.cpp:772`) serializes `NetNode`
not as a whole, but field by field — yet the address is written as an
**aggregate**:

```cpp
packet << node.entity_id;
packet << node.address;          // <-- sizeof(NetAddress), not 6!
packet.Write(node.name, sizeof(node.name));
packet << node.is_host;
```

`NetAddress` is declared in `origins/max-cpp-port/src/net_address.hpp` as
`{ uint32_t host; uint16_t port; }`, so on the game ABI
`sizeof(NetAddress) == 8`: after `port` come **two bytes of struct padding**.
`operator<<` copies `sizeof(T)` bytes, i.e. the padding reaches the packet too.
Its value on the sender is undefined (in C++ that is uninitialized memory), but
its **length** is part of the wire format.

The Rust parser read only the 6 address bytes. On packet 30 (one NetNode before
the GameSettings block) this shifted the read by 2 bytes, and
`mission_category` was read as `name[29] is_host 04 00` = `0x000400FC` — the
very `invalid MissionCategory value 262396` from the live smoke.

## Build and run

```bash
docker run --rm -v "D:/dev/max-port-debug:/src" \
  -w /src/game-client/tools/lobby_vectors rust:1.94.0-bookworm \
  bash -c "g++ -O2 -std=c++17 -Wall -Wextra main.cpp -o gen && ./gen > vectors.txt"
```

`main.cpp` includes the **real** `net_address.hpp` from `origins/max-cpp-port/src`
(only it, no SDL dependencies) and contains self-contained copies of
`Remote_WriteNetNode` / `Remote_WriteGameSettings` /
`Remote_SendNetPacket_30/35/37/44/47`. The port itself is not built and not
modified.

The `static_assert(sizeof(NetAddress) == 8)` in the generator fails the build
if the ABI or the header changes.

## `vectors.txt` format (v1)

`#` lines are comments, the rest:

```
packet <number> <hex bytes of the whole frame, including type>
```

Packets: 28, 29, 30, 35, 37, 44, 47. Vector 30 contains two NetNodes (host and
client) — this checks that the padding is skipped on every node, not only on
the first one. In vector 47 the address padding is intentionally filled with
`0xCD`: a parser that simply assumes zeros will fail on it.

`vectors.txt` is committed; the Rust tests `max_net::wire::lobby::tests` contain
the same bytes as hex literals and additionally compare them against
`vectors.txt` (`literals_match_cpp_generated_vectors`).

## Regeneration

If you change the vector set/values — update `main.cpp`, regenerate
`vectors.txt` with the command above and sync the hex literals in
`max_net/src/wire/lobby.rs`. `cargo test -p max_net` must stay green.
