# Project architecture

> **The unified project plan — [`../PLAN.md`](../PLAN.md)** (goals, status,
> backlog by agent). Here — the architecture documentation of the client.

The architecture of the M.A.X. client, its protocols and models.

## Client architecture — [`client/`](client/)

A single-player game, hot-seat and network play in the native host mode (one
of the players is the host; the others connect directly). The plan and goal
status — [client/README.md](client/README.md).

| Document | Content |
|---|---|
| [README.md](client/README.md) | The client plan: goals and status (modes, host, parity) |
| [plan-modes.md](client/plan-modes.md) | The three game modes (single-player, hot-seat, network) and the 1:1 visual parity principle |
| [game-mechanics.md](client/game-mechanics.md) | Game mechanics (resources, production, combat, movement) — the contract for cross-checking |
| [state-model.md](client/state-model.md) | The state model of a game session (15 enums, 11 structs, snapshot projection) |
| [barrier-flow.md](client/barrier-flow.md) | Lockstep barriers 00/52/45/54 and the star-topology relay |
| [protocol.md](client/protocol.md) | The network contract: an ENet session, ~70 messages byte for byte |

## Extensions

| Document | Content |
|---|---|
| [ai-plugin-design.md](ai-plugin-design.md) | AI as a swappable module: the `PlayerDriver`/`OrderSource` contract, observation, the LLM path, plugin packaging, roadmap |
| [client/ai-crate-structure.md](client/ai-crate-structure.md) | AI crate layout: `max_types`/`max_core`/`max_drivers`/`max_ai_llm`/`max_app`, dependency directions, the memory and learning placement |

## Overall diagram

```
host client (--host)  ◄──── ENet/UDP (host-client star) ────►  guest clients (--connect)
```

- **max_core** — the full deterministic lockstep simulation (bit for bit with C++), pure functions without I/O.
- **max_net** — the binary session protocol: flat little-endian packets over ENet/UDP, the host relay and host migration.
- **max_assets/max_render** — the original resource formats and 1:1 visuals.
- **origins/max-cpp-port** — the C++ port oracle (read-only); the reference for the mechanics and the network semantics.

## Reference oracles (not modified)

- `origins/max-cpp-port/` — the canonical M.A.X. Port code (klei1984/max, a git submodule).
- `origins/max-cpp-port-docs/` — the author's documentation (V70 save format, Watcom constructs, network).
- `origins/max-original/` — the original game; `origins/max-original-dasm/` — the project's RE artifacts.
