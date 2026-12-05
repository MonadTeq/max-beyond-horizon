# max_net — module map

> Convention: [`conventions.md` §2.7](../../../docs/conventions.md). Every
> non-test module under `src/` is listed below with its path, module path and
> one line of purpose; the test modules are listed separately. A new module or
> a change of a module's responsibility updates this file in the same commit.

A module that was split under HR-2.2 keeps its public path: the parent module
declares the child modules and re-exports the moved public items, so
`crate::<module>::<item>` did not change. The source of truth for the split
policy is [`hard-requirements.md` §2 and §8](../../../docs/development/hard-requirements.md).

`src/lib.rs` is the library root (`crate` for the `max_net` library) and is
listed as `crate`.

## Modules

| File | Module | Purpose |
|---|---|---|
| `src/enet.rs` | `crate::enet` | The only `unsafe` module: a safe wrapper over the vendored ENet 1.3.18 C library. |
| `src/handshake.rs` | `crate::handshake` | Channel-0 `TP 00`/`TP 03` handshake codecs and the data hash of `MAX.RES`/`PATCHES.RES`. |
| `src/horizon.rs` | `crate::horizon` | Horizon lobby/admin client over gRPC: the typed async façade of the `horizon.v1` stubs. |
| `src/host/handle.rs` | `crate::host::handle` | The handle of a running host: command channel, events and shutdown. |
| `src/host/heartbeat.rs` | `crate::host::heartbeat` | Transport heartbeat (APPL packet 55) and the session policy it carries. |
| `src/host/session.rs` | `crate::host::session` | The bound ENet server: accept loop, per-peer handshake, relay and heartbeat repeat. |
| `src/host/takeover.rs` | `crate::host::takeover` | Transport takeover negotiation (APPL packet 56): kinds, counters and roster. |
| `src/host.rs` | `crate::host` | ENet server transport of the P2P host mode (H1): configuration, events and errors. |
| `src/lib.rs` | `crate` | `max_net` — Horizon gRPC lobby, ENet session, host transport and wire codecs. |
| `src/lobby.rs` | `crate::lobby` | WS client to Horizon: the JSON lobby request/response over RFC 6455. |
| `src/protocol.rs` | `crate::protocol` | Horizon lobby JSON events (`max_lobby:*`) shared by the WS channel. |
| `src/session/barrier.rs` | `crate::session::barrier` | Barrier bookkeeping: timings, retransmission actions and the tracker. |
| `src/session/handle.rs` | `crate::session::handle` | The handle of a running session: command channel, events and shutdown. |
| `src/session/projection.rs` | `crate::session::projection` | Read-only projections of the simulation onto the wire (packets 45 and 53). |
| `src/session/transport.rs` | `crate::session::transport` | The session transport: connect, `TP 00` handshake, event loop and packet sends. |
| `src/session.rs` | `crate::session` | UDP session with the headless server: configuration, commands, events and barrier policy. |
| `src/wire/command/barriers.rs` | `crate::wire::command::barriers` | Packets 00/01/06/45/50/52: turn and frame barriers, CRC, stop and end turn. |
| `src/wire/command/control.rs` | `crate::wire::command::control` | Packets 12/13/14/18/43/57: mission supply, seed, deploy, chat, rename and group select. |
| `src/wire/command/movement.rs` | `crate::wire::command::movement` | Packets 38 and 41: movement paths and the move-finished report. |
| `src/wire/command/orders.rs` | `crate::wire::command::orders` | Packet 08: the unit-order processor payloads (P0–P5). |
| `src/wire/command/teams.rs` | `crate::wire::command::teams` | Packets 09/10/11/20/53: team state, unit upgrades and complex summaries. |
| `src/wire/command.rs` | `crate::wire::command` | Command codecs: the shared field readers/writers and the decode/encode dispatch. |
| `src/wire/lobby.rs` | `crate::wire::lobby` | In-game lobby packet codecs (28/44/29/47/30/36/35/32/05/34). |
| `src/wire/mod.rs` | `crate::wire` | Game protocol envelope: the `Packet` model and the APPL type-byte dispatch. |
| `src/wire/network.rs` | `crate::wire::network` | Codecs for the facade transport DTOs (`NetworkCommand`/`RemoteCommand`). |
| `src/wire/reader.rs` | `crate::wire::reader` | Byte-level primitives of the protocol: reader/writer, `WireError` and wire names. |
| `src/wire/state.rs` | `crate::wire::state` | Audit/synchronisation and auxiliary packets: state sync, game options, save requests. |

## Tests

Unit tests live in `src/` next to the code and are included with
`#[cfg(test)] #[path = "<name>_tests.rs"] mod tests;` — the `*_tests.rs` files
do not count toward HR-2.2 and get no row above:

`src/enet_tests.rs`, `src/handshake_tests.rs`, `src/horizon_tests.rs`, `src/host_tests.rs`, `src/protocol_tests.rs`, `src/session_tests.rs`, `src/wire/lobby_tests.rs`, `src/wire/network_tests.rs`, `src/wire/reader_tests.rs`, `src/wire/state_tests.rs`, `src/wire/wire_tests.rs`.
