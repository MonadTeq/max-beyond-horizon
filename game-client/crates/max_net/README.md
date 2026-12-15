# max_net

The network part of the Rust M.A.X. client: the game session over UDP/ENet 1.3.18,
the native host transport and the packet-28/44 LAN discovery. The protocol contract is
`docs/architecture/client/protocol.md`.

## Modules

| Module | Purpose |
|---|---|
| `wire` | The byte (de)serializers of the game protocol (`docs/architecture/client/protocol.md` §8): the `0x50 + n` envelope, commands 00/01/06/08/10/11/12/13/14/18/20/38/41/43/45/50/52/53, lobby 05/26/28/29/30/31/32/33/34/35/36/37/44/47, state 09/16/17, audit/sync 23/24/49/51/54, control 07/39/40/42/46/48. Packets ≤ 1440 bytes. |
| `handshake` | `TP 00` / `TP 03` (channel 0), `data_hash = SHA256(MAX.RES)‖SHA256(PATCHES.RES)` (128 hex), version/ticket/data checks. |
| `session` | The ENet connection, the `TP 00` exchange, the async "commands → events" loop, the 00/45/52 barriers (retry 3 s, timeout 30 s). |
| `host` | The ENet **server** of the host mode (`PLAN-host-mode.md` §5 H1): the accept loop, per-peer `TP 00`/`TP 03`, multicast-except-source relay (copy-forward, receive order), heartbeat with packet 55 (`HostHeartbeat`). Pure transport: no `GameState`/`Dispatcher`; a guest is an ordinary `session`. |
| `discovery` | The packet-28/44 LAN discovery beacon and its query/reply codecs. |
| `enet` | The only `unsafe` module: a minimal wrapper over the vendored C ENet. |

### Reusing `max_core`

Command packets are **not duplicated**: `wire::command` writes/reads
`max_core::input::{Packet08Order, Packet38Move, …}` and returns
`max_core::input::Command`, which is immediately applicable through
`max_core::events::apply_command`. Own wire DTOs exist only for what
`max_core` does not have: NetNode/lobby, `UnitState` (Packet23Data), `StateSync`
(54), `GameOptions` (17).

## Build

### ENet 1.3.18 (vendor + cc)

The `enet-1.3.18` sources are copied from `dependencies/enet-1.3.18.tar.gz` into
[`vendor/enet/`](vendor/enet); `build.rs` builds them with `cc::Build` into a static
library and links it (`winmm`/`ws2_32` on Windows). This is exactly the version
the C++ port builds (`CMakeLists.txt` → `include(enet)`,
`ENET_VERSION = 0x010312`), so `TP 00` compares the same value.
No system ENet or `apt` packages are needed; a C compiler
(`gcc`/`cl`) is enough to build.

Why `unsafe` is acceptable and localized — see the `enet` module docs: one
`ENetHost*` per owner, `Send` without `Sync`, every call through `&mut self`,
packets are copied and destroyed per ENet's ownership rules.

### The Windows build (`x86_64-pc-windows-msvc`, native; `windows-gnu` — also works)

`build.rs` picks the platform ENet file by **`CARGO_CFG_TARGET_OS`**, not
by `cfg!(target_os = "windows")`: in a build script this `cfg!` expands for the
**host**, so when cross-building to Windows, `unix.c` was compiled (it is entirely
under `#ifndef _WIN32` → an empty object) and linking failed on
`undefined reference to enet_socket_create`. The same env variable drives
`winmm`/`ws2_32`. On native MSVC `cfg!` and `CARGO_CFG_TARGET_OS` agree,
the rule matters for any cross target.

Build: `powershell -ExecutionPolicy Bypass -File
cicd\scripts\build-windows-console.ps1` (native MSVC, headless:
`--no-default-features`, no `sdl*`/`sound`), see `cicd/scripts/README.md`.

## Verification

```sh
# from the repository root; gcc/g++/cmake are needed for cc/vendor enet
docker run --rm -v "$PWD:/src" -w /src/game-client rust:1.94.0-bookworm bash -c \
  "apt-get update -qq && apt-get install -y -qq gcc g++ cmake >/dev/null && cargo check && cargo test"
```

The tests need no network:

* wire: exact byte literals for `TP 00`, `TP 03`, 08 P0–P5, 38 (ground and
  air), 41 (the full and short forms), 50, 06, 52, 45, 12, 18 and round-trips
  of the remaining packets;
* `data_hash`: known SHA-256 vectors (`"abc"`/an empty file), reading
  `MAX.RES`/`PATCHES.RES` from a directory;
* ENet: the linked library's version, client/server host creation, the byte
  order of the address;
* barriers: retry/timeout on a synthetic `Instant`;
* host: 2–3 real ENet peers — accept and `TP 00`/`TP 03` in both directions,
  relay to everyone except the source, FIFO and byte-exact relay, dropping APPL from
  an unverified peer, `send(PeerId|Broadcast)`, heartbeat 55 retries;
* discovery: packet-28/44 encode/decode and a live round on loopback.

## Native host smoke

The end-to-end host-mode smoke is `cicd/scripts/host-smoke.sh` (and `.ps1`): it
spawns headless `game-client` processes on `127.0.0.1` (one `--host`, the rest
`--connect`), checks `desyncs=0`, equal `shared:` digests and the absence of
`desync-turn*.txt`.
