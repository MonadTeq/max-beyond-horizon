# Project architecture

> **The unified project plan — [`../PLAN.md`](../PLAN.md)** (goals, status,
> backlog by agent). Here — the architecture documentation of the client and
> the server.

The architecture of the M.A.X. client and the Horizon dedicated server, the
protocols and models. The documentation is split into two subdirectories:

## Client architecture — [`client/`](client/)

A single-player game, hot-seat and Peer-to-Peer network play over TCP/IP (one
of the players is the host). The plan and goal status —
[client/README.md](client/README.md).

| Document | Content |
|---|---|
| [README.md](client/README.md) | The client plan: goals and status (modes, host, parity) |
| [plan-modes.md](client/plan-modes.md) | The three game modes (single-player, hot-seat, network) and the 1:1 visual parity principle |
| [game-mechanics.md](client/game-mechanics.md) | Game mechanics (resources, production, combat, movement) — the contract for cross-checking |
| [state-model.md](client/state-model.md) | The state model of a game session (15 enums, 11 structs, snapshot projection) |
| [barrier-flow.md](client/barrier-flow.md) | Lockstep barriers 00/52/45/54 and the star-topology relay |
| [protocol.md](client/protocol.md) | The network contract: an ENet session + WS to Horizon, ~70 messages byte for byte |

## Dedicated server architecture — [`server/`](server/)

Players connect to the dedicated server through a lobby.

| Document | Content |
|---|---|
| [dedicated-server-plan.md](server/dedicated-server-plan.md) | The dedicated server plan: C++ headless under Horizon |
| [lobby-ui.md](server/lobby-ui.md) | The server's UI lobby (game lobby + admin console) — separate from the game |
| [protocol-grpc.md](server/protocol-grpc.md) | Horizon protobuf schemas (horizon.v1), decisions, JSON↔proto |

## Extensions

| Document | Content |
|---|---|
| [ai-plugin-design.md](ai-plugin-design.md) | AI as a swappable module: the `PlayerDriver`/`OrderSource` contract, observation, the LLM path, plugin packaging, roadmap |

## Overall diagram

```
Rust client (game-client)          Horizon (max-brh-server)        C++ headless (origins/max-cpp-port)
┌─────────────────────┐   gRPC      ┌───────────────────────┐  spawn     ┌───────────────────┐
│ max_app (UI/loop)   │◄───────────►│ WS+gRPC lobby/admin   │───────────►│ max-port --server │
│ max_render (visual) │   ENet/UDP  │ tickets, sessions     │            │ relay/arbiter     │
│ max_core (sim)      │◄───────────►│                       │            │ barriers          │
│ max_net (protocol)  │             └───────────────────────┘            └───────────────────┘
│ max_assets (formats)│
└─────────────────────┘
```

- **max_core** — the full deterministic lockstep simulation (bit for bit with C++), pure functions without I/O.
- **max_net** — binary protocols: gRPC (Horizon) + UDP/ENet semantics (the session).
- **max_assets/max_render** — the original resource formats and 1:1 visuals.
- **origins/max-cpp-port** — the C++ port oracle; the headless arbiter server is built from it (`--server`: packet relay, CRC barriers).
- **max-brh-server** — the session orchestrator (Rust).

## Reference oracles (not modified)

- `origins/max-cpp-port/` — the canonical M.A.X. Port code (klei1984/max, a git submodule).
- `origins/max-cpp-port-docs/` — the author's documentation (V70 save format, Watcom constructs, network).
- `origins/max-original/` — the original game; `origins/max-original-dasm/` — the project's RE artifacts.
