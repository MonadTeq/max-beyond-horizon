# max_net

The network part of the Rust M.A.X. client: **Horizon over gRPC** and **the game session over
UDP/ENet 1.3.18**. Contracts — `max-brh-docs/protocol-grpc.md`, `max-brh-docs/protocol.md`,
schemas — `max-brh-server/proto/`.

## Modules

| Module | Purpose |
|---|---|
| `horizon` | A typed async Horizon client: `connect`, `hello`, `list_games`, `create_game`, `join_game` (→ `GameJoined` with a `ticket`), `ping`. Timeouts on connect and on every call. Errors — standard gRPC statuses (`HorizonError::Status { code, message }`). |
| `wire` | The byte (de)serializers of the game protocol (`max-brh-docs/protocol.md` §8): the `0x50 + n` envelope, commands 00/01/06/08/10/11/12/13/14/18/20/38/41/43/45/50/52/53, lobby 05/26/28/29/30/31/32/33/34/35/36/37/44/47, state 09/16/17, audit/sync 23/24/49/51/54, control 07/39/40/42/46/48. Packets ≤ 1440 bytes. |
| `handshake` | `TP 00` / `TP 03` (channel 0), `data_hash = SHA256(MAX.RES)‖SHA256(PATCHES.RES)` (128 hex), version/ticket/data checks. |
| `session` | The ENet connection, the `TP 00` exchange, the async "commands → events" loop, the 00/45/52 barriers (retry 3 s, timeout 30 s). |
| `host` | The ENet **server** of the host mode (`PLAN-host-mode.md` §5 H1): the accept loop, per-peer `TP 00`/`TP 03`, multicast-except-source relay (copy-forward, receive order), heartbeat with packet 55 (`HostHeartbeat`). Pure transport: no `GameState`/`Dispatcher`; a guest is an ordinary `session`. |
| `enet` | The only `unsafe` module: a minimal wrapper over the vendored C ENet. |
| `lobby`, `protocol` | The legacy WS-JSON client. Kept so that `max_app` builds until the migration completes; new code must use `horizon`. |

### Reusing `max_core`

Command packets are **not duplicated**: `wire::command` writes/reads
`max_core::input::{Packet08Order, Packet38Move, …}` and returns
`max_core::input::Command`, which is immediately applicable through
`max_core::events::apply_command`. Own wire DTOs exist only for what
`max_core` does not have: NetNode/lobby, `UnitState` (Packet23Data), `StateSync`
(54), `GameOptions` (17).

## Build

### Proto (gRPC)

`build.rs` invokes `tonic-prost-build` for
`../../../max-brh-server/proto` relative to `CARGO_MANIFEST_DIR`
(from `max-brh/crates/max_net` that is `<repo>/max-brh-server/proto`). The path
is fixed and checked by an assert; `protoc` comes from the `protoc-bin-vendored`
crate, so `apt-get install protobuf-compiler` is not needed.

The generated code is available as `max_net::horizon::proto` (`horizon.v1`).
After changing `.proto`, `cargo check` is enough — `cargo:rerun-if-changed`
regenerates the stubs.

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

### TLS: off by default (the `tls` feature)

Horizon is plaintext `http://host:port` (`horizon.rs` builds an `Endpoint` from
`format!("http://{host}:{port}")`), so the crate needs no TLS stack.
`tonic` is connected with `default-features = false` and an explicit
`router,transport,codegen` set. In tonic 0.14 the default is TLS-less anyway, but the set
is pinned explicitly: rustls/ring/aws-lc (C/asm dependencies that break
light cross-builds) will not appear in the built graph if the `tonic`
defaults change.

If Horizon ever moves to `https://`:

```sh
cargo build -p max_app --features tls      # max_net/tls → tonic/tls-ring + tls-webpki-roots
```

### The Windows build (`x86_64-pc-windows-msvc`, native; `windows-gnu` — also works)

`build.rs` picks the platform ENet file by **`CARGO_CFG_TARGET_OS`**, not
by `cfg!(target_os = "windows")`: in a build script this `cfg!` expands for the
**host**, so when cross-building to Windows, `unix.c` was compiled (it is entirely
under `#ifndef _WIN32` → an empty object) and linking failed on
`undefined reference to enet_socket_create`. The same env variable drives
`winmm`/`ws2_32`. On native MSVC `cfg!` and `CARGO_CFG_TARGET_OS` agree,
the rule matters for any cross target.

Build: `powershell -ExecutionPolicy Bypass -File
max-brh-cicd\scripts\build-windows-console.ps1` (native MSVC, headless:
`--no-default-features`, no `sdl*`/`sound`), see `max-brh-cicd/scripts/README.md`.

## Verification

```sh
# from the repository root; gcc/g++/cmake are needed for cc/vendor enet
docker run --rm -v "$PWD:/src" -w /src/max-brh rust:1.94.0-bookworm bash -c \
  "apt-get update -qq && apt-get install -y -qq gcc g++ cmake >/dev/null && cargo check && cargo test"
```

The tests need no network:

* gRPC: a `horizon.v1` mock server on `127.0.0.1:0` (real tonic calls of
  `Hello`/`ListGames`/`CreateGame`/`JoinGame`/`Ping`, gRPC-status mapping,
  timeout);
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
  an unverified peer, `send(PeerId|Broadcast)`, heartbeat 55 retries.

## Live smoke (Docker)

1. Build and start Horizon + headless per
   `max-brh-server/README.Docker.md` / `Dockerfile`, setting in
   `config.toml` the `[max]` section (the headless binary, `template_dir`, the UDP
   port range) and a gRPC listener (`max-brh-docs/protocol-grpc.md` §4.4, port 8082).
2. Make sure the lobby has a game (`ListGames`), or create one with
   `CreateGame`.
3. `JoinGame` → `GameJoined { host, port, ticket }`.
4. Build `DataHash::from_data_dir(<a directory with MAX.RES/PATCHES.RES>)`; it is important
   that the files match the server's byte-for-byte (otherwise `TP 03` reason 3).
5. `SessionConfig::from_joined(&joined, data_hash)` (with
   `with_game_version(...)` if needed — the `GAME_VERSION` of the specific build), then
   `SessionHandle::start(config)`.
6. Wait for `SessionEvent::HandshakeOk`, send `LobbyPacket::EnterLobby`,
   go through 44 → 29 → 30 → 36 → 35 → 32 → 05 → 34, then send orders
   (`Command::Order`/`Move`/…) and barriers.
7. The markers in the headless logs (`sessions/<uuid>/ai_log.txt`): the client's entry,
   `Main game loop`, the absence of `Desync check failed` / `desync-*.txt`.

Limitations fixed in the contract: no in-game reconnect/SNAP
(`max-brh-docs/protocol.md` §9), the "server → the other clients" retransmission in the current
snapshot is not confirmed (§12.1), `host` in `JoinGameResponse` is still
`127.0.0.1` (§12.2) — for a remote server substitute the address from the config.
