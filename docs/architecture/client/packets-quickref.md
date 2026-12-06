# Network packets — quick reference

Every packet of the session protocol of M.A.X. : Beyond Rust Horizon with its
direction, purpose and codec entry point. The normative description is
[protocol.md](protocol.md); the barrier state machine and the exchange diagrams —
[barrier-flow.md](barrier-flow.md).

**Deterministic lockstep, no snapshots.** The headless server and every client
simulate the whole world from the same seed and the same data files; only
orders, input events and barriers travel over the network. The protocol has no
snapshot, delta or `SNAP` packet: packet 54 is the authoritative state of one
team's units, published on every desync check, and packet 23 is the audit
snapshot of a single unit (§4, §8.1, §9).

**Two planes, two channels.** Horizon is a WS JSON control plane — lobby
sessions, tickets, admin events, no game data (§3.1–3.2, §5). The game itself
runs over ENet/UDP to the headless server in a star: channel 0 carries the `TP`
handshake (00 hello, 03 reject), channel 1 carries `APPL` packets whose first
byte is `0x50 + number`. Fields are a little-endian raw dump with no length
prefix; every packet is RELIABLE and ordered, the ceiling is 1440 bytes (§8.1,
§11).

**Audit and CRC.** At every turn end a team sends barrier 52 and then the CRC
barrier 45 with a 16-bit CRC of its own units; the server compares it with its
own simulation and answers 51 on a mismatch. Packet 23 audits one unit against
the owner's copy (24 acknowledges, 49 closes), packet 54 re-synchronises the
owner's units and economy. Barriers 00/45/52/54 repeat every 3 s, the per-frame
barrier 01 goes out every tick, and a wait times out after 30 s, after which the
team is marked `ELIMINATED` (§8.5, §8.6).

Legend: `C` — client, `S` — headless server, `P2P` — host mode without a
dedicated server. `→ peers` means the server relays the packet to every other
verified peer and does not echo it to the sender. `TP` rows use channel 0, all
other rows channel 1 with type byte `0x50 + number`. In the last column the
first link is the protocol section and the second reference is the codec entry
point, relative to `game-client/crates/max_net/src/`.

| # | Name | Direction | Purpose | Layout |
|---|---|---|---|---|
| TP 00 | Version/ticket handshake | C→S and S→C | Game, ENet and protocol versions, ticket, data hash | [§7](protocol.md#7-udp-handshake-enet) · `handshake.rs:264` |
| TP 03 | Handshake rejection | S→C and C→S | Rejection reason (version, ticket, game data), then a disconnect | [§7](protocol.md#7-udp-handshake-enet) · `handshake.rs:351` |
| 00 | Turn-start barrier | C→S → peers | Blocks the turn start until every team confirms the same counter | [§8.6](protocol.md#86-barriers--summary) · `wire/command/barriers.rs:11` |
| 01 | Per-frame barrier | C→S → peers | Paces the real-time tick; every team confirms a 6-bit counter each frame | [§8.6](protocol.md#86-barriers--summary) · `wire/command/barriers.rs:18` |
| 05 | Setup acknowledgement | C→S | Confirms setup packet 32; the server starts after all of them | [§8.2](protocol.md#82-in-game-lobby-after-the-udp-handshake) · `wire/lobby.rs:500` |
| 06 | Turn finished | C→S → peers | Marks the team's turn as finished before the 52 barrier | [§8.4](protocol.md#84-input-orders-to-units-to-complexes-upgrades-turn-end-chat) · `wire/command/barriers.rs:25` |
| 07 | Leave request | C→S → peers | Asks to leave the game; the recipient answers with 48 | [§8.4](protocol.md#84-input-orders-to-units-to-complexes-upgrades-turn-end-chat) · `wire/mod.rs:244` |
| 08 | Unit order | C→S → peers | Applies one order to one unit; the payload grows through P1–P5 | [§8.4](protocol.md#84-input-orders-to-units-to-complexes-upgrades-turn-end-chat) · `wire/command/orders.rs:169` |
| 09 | Team state | C→S → peers | Absolute gold, gold spent, the 8 research topics and the team name | [§8.4](protocol.md#84-input-orders-to-units-to-complexes-upgrades-turn-end-chat) · `wire/command/teams.rs:15` |
| 10 | Unit-type upgrade | C→S → peers | Upgrades one unit type for the whole team (13 `u16` values) | [§8.4](protocol.md#84-input-orders-to-units-to-complexes-upgrades-turn-end-chat) · `wire/command/teams.rs:56` |
| 11 | Complex order | C→S → peers | Production allocation of a complex: material, fuel, gold, power, workers, buildings | [§8.4](protocol.md#84-input-orders-to-units-to-complexes-upgrades-turn-end-chat) · `wire/command/teams.rs:71` |
| 12 | Landing site / mission supply | C→S → peers | Landing site, gold and starting units of one site-select round | [§8.3](protocol.md#83-game-start-seed-and-landing-site-selection) · `wire/command/control.rs:11` |
| 13 | RNG seed | S→C | The host's `time(nullptr)` seed that fixes the simulation RNG | [§8.3](protocol.md#83-game-start-seed-and-landing-site-selection) · `wire/command/control.rs:61` |
| 14 | Unit landing | C→S → peers | Places one landed unit at a map cell | [§8.3](protocol.md#83-game-start-seed-and-landing-site-selection) · `wire/command/control.rs:68` |
| 16 | Save request | C→S → peers | Requests a save file with a validated name | [§8.4](protocol.md#84-input-orders-to-units-to-complexes-upgrades-turn-end-chat) · `wire/state.rs:346` |
| 17 | Game settings | S→C and host | 38 `i32` options applied to every peer's `settings.json` | [§8.3](protocol.md#83-game-start-seed-and-landing-site-selection) · `wire/state.rs:331` |
| 18 | In-game chat | C→S | Unicast message with the sender team | [§8.4](protocol.md#84-input-orders-to-units-to-complexes-upgrades-turn-end-chat) · `wire/command/control.rs:98` |
| 20 | Unit upgrade | C→S → peers | Upgrades one concrete unit (13 `u16` values) | [§8.4](protocol.md#84-input-orders-to-units-to-complexes-upgrades-turn-end-chat) · `wire/command/teams.rs:64` |
| 23 | Unit audit | S→C | Authoritative state of one unit; the owner verifies it and answers 24 | [§8.5](protocol.md#85-state-audit-and-synchronization-a-snapshot-analogue) · `wire/state.rs:261` |
| 24 | Audit acknowledgement | C→S → peers | The owner's verdict on the 23 snapshot | [§8.5](protocol.md#85-state-audit-and-synchronization-a-snapshot-analogue) · `wire/mod.rs:217` |
| 26 | Clan choice | C→S → peers | Team picks a clan in the lobby | [§8.2](protocol.md#82-in-game-lobby-after-the-udp-handshake) · `wire/lobby.rs:485` |
| 28 | Lobby entry request | C→S | Broadcast join request with node 0 | [§8.2](protocol.md#82-in-game-lobby-after-the-udp-handshake) · `wire/lobby.rs:426` |
| 29 | Host registration | C→S | Unicast registration at the host node learned from 44 | [§8.2](protocol.md#82-in-game-lobby-after-the-udp-handshake) · `wire/lobby.rs:429` |
| 30 | Session welcome | S→C | Node ids, team nodes and names, the node list and game settings | [§8.2](protocol.md#82-in-game-lobby-after-the-udp-handshake) · `wire/lobby.rs:441` |
| 31 | Host left the lobby | C→S → peers | The human host is gone; clients reset the session | [§8.2](protocol.md#82-in-game-lobby-after-the-udp-handshake) · `wire/lobby.rs:494` |
| 32 | Setup / start announcement | S→C all | The server announces the setup; every client answers 05 | [§8.2](protocol.md#82-in-game-lobby-after-the-udp-handshake) · `wire/lobby.rs:497` |
| 33 | Lobby chat | C→S → peers | Lobby chat line in the form `name: text` | [§8.2](protocol.md#82-in-game-lobby-after-the-udp-handshake) · `wire/lobby.rs:481` |
| 34 | Game start confirmation | S→C all | Confirms the game start after every 05 acknowledgement | [§8.2](protocol.md#82-in-game-lobby-after-the-udp-handshake) · `wire/lobby.rs:503` |
| 35 | Team slot / READY | C→S → peers | Takes a team slot 0–3, sets READY and the team name | [§8.2](protocol.md#82-in-game-lobby-after-the-udp-handshake) · `wire/lobby.rs:474` |
| 36 | Player name | C→S → peers | Announces a node's player name | [§8.2](protocol.md#82-in-game-lobby-after-the-udp-handshake) · `wire/lobby.rs:470` |
| 37 | Game settings from the host | C→S → peers | The human host distributes the same block as packet 30 | [§8.2](protocol.md#82-in-game-lobby-after-the-udp-handshake) · `wire/lobby.rs:466` |
| 38 | Move with path | C→S → peers | Movement order with the full path: one air step or a ground step list | [§8.4](protocol.md#84-input-orders-to-units-to-complexes-upgrades-turn-end-chat) · `wire/command/movement.rs:11` |
| 39 | Pause request | C→S → peers | Requests a pause with a parameter | [§8.4](protocol.md#84-input-orders-to-units-to-complexes-upgrades-turn-end-chat) · `wire/mod.rs:227` |
| 40 | Pause release | C→S → peers | Releases the pause | [§8.4](protocol.md#84-input-orders-to-units-to-complexes-upgrades-turn-end-chat) · `wire/mod.rs:231` |
| 41 | Movement finished | C→S → peers | Reports the move completion: cell, speed, shots, fraction | [§8.4](protocol.md#84-input-orders-to-units-to-complexes-upgrades-turn-end-chat) · `wire/command/movement.rs:115` |
| 42 | Site selection cancelled | C→S → peers | Cancels the current landing-site selection round | [§8.3](protocol.md#83-game-start-seed-and-landing-site-selection) · `wire/mod.rs:235` |
| 43 | Unit rename | C→S → peers | Renames one unit | [§8.4](protocol.md#84-input-orders-to-units-to-complexes-upgrades-turn-end-chat) · `wire/command/control.rs:110` |
| 44 | Host announcement | S→C | Tells a newcomer the host node, game version and host name | [§8.2](protocol.md#82-in-game-lobby-after-the-udp-handshake) · `wire/lobby.rs:432` |
| 45 | CRC barrier | C→S → peers | 16-bit CRC of the team's own units; a mismatch produces 51 | [§8.6](protocol.md#86-barriers--summary) · `wire/command/barriers.rs:31` |
| 46 | Delayed reactions | C→S → peers | Synchronises deferred reactions: state flag and `u32` counter | [§8.4](protocol.md#84-input-orders-to-units-to-complexes-upgrades-turn-end-chat) · `wire/mod.rs:254` |
| 47 | Node registered | S→C all | Multicasts the `NetNode` of a newly registered client | [§8.2](protocol.md#82-in-game-lobby-after-the-udp-handshake) · `wire/lobby.rs:437` |
| 48 | Leave acknowledgement | C→S → peers | Answers the leave request 07 | [§8.4](protocol.md#84-input-orders-to-units-to-complexes-upgrades-turn-end-chat) · `wire/mod.rs:249` |
| 49 | Audit finished | S→C all | The audit of the team's units is complete | [§8.5](protocol.md#85-state-audit-and-synchronization-a-snapshot-analogue) · `wire/mod.rs:223` |
| 50 | Emergency stop | C→S → peers | Stops one unit immediately | [§8.4](protocol.md#84-input-orders-to-units-to-complexes-upgrades-turn-end-chat) · `wire/command/barriers.rs:39` |
| 51 | Desync detected | S→C all | The server reports a CRC mismatch for a team | [§8.6](protocol.md#86-barriers--summary) · `wire/mod.rs:239` |
| 52 | Turn-end barrier | C→S → peers | A team confirms the turn end; waits for the same counter from all | [§8.6](protocol.md#86-barriers--summary) · `wire/command/barriers.rs:45` |
| 53 | Complex totals | C→S → peers | Turn-start complex totals replicated to the peers | [§8.4](protocol.md#84-input-orders-to-units-to-complexes-upgrades-turn-end-chat) · `wire/command/teams.rs:84` |
| 54 | State synchronization | C→S → peers | Authoritative state of one team's units in 32-unit chunks plus the economy tail | [§8.5](protocol.md#85-state-audit-and-synchronization-a-snapshot-analogue) · `wire/state.rs:274` |
| 55 | Host heartbeat | P2P | Transport heartbeat with the session policy (BRH extension) | [§3.4](protocol.md#34-udp-enet-game-channel-1-appl-the-first-byte-is-the-type) · `host/heartbeat.rs:113` |
| 56 | Host takeover | P2P | Takeover offer, accept or reject with epoch, turn and roster (BRH extension) | [§3.4](protocol.md#34-udp-enet-game-channel-1-appl-the-first-byte-is-the-type) · `host/takeover.rs:102` |
| 57 | Group selection | C→S → peers | Frame, Shift, make-leader or reset group selection as an input event (BRH extension) | [§3.4](protocol.md#34-udp-enet-game-channel-1-appl-the-first-byte-is-the-type) · `wire/command/control.rs:126` |

## Notes on the number space

- **Unused numbers.** 02–04, 15, 19, 21, 22, 25 and 27 exist as constants in
  `remote.hpp` but are neither sent nor handled; 55/56 and 57 are port
  extensions absent from the original.
- **Strings.** `std::string` is a `u32` length without NUL (packets 33/35/36/44);
  `SmartString` is a `u16` length including NUL (09/16/18/43).
- **Horizon WS messages** (`hello`, `max_lobby:*`, `max_admin:*`, `system:ping`)
  are JSON request/reply without packet numbers — see §3.1–3.2 and §5.3–5.5.

## Full layouts

- [protocol.md](protocol.md) — §3 summary, [§7](protocol.md#7-udp-handshake-enet)
  handshake, [§8.1](protocol.md#81-model-and-serialization) serialization,
  [§8.2](protocol.md#82-in-game-lobby-after-the-udp-handshake) lobby,
  [§8.3](protocol.md#83-game-start-seed-and-landing-site-selection) start and
  landing, [§8.4](protocol.md#84-input-orders-to-units-to-complexes-upgrades-turn-end-chat)
  input, [§8.5](protocol.md#85-state-audit-and-synchronization-a-snapshot-analogue)
  audit and synchronization, [§8.6](protocol.md#86-barriers--summary) barriers.
- [barrier-flow.md](barrier-flow.md) — the barrier FSM and the exchange diagram.
- [handshake.rs](../../../game-client/crates/max_net/src/handshake.rs) — TP 00 and
  TP 03.
- [wire/mod.rs](../../../game-client/crates/max_net/src/wire/mod.rs) — APPL
  dispatch, 07/24/39/40/42/46/48/49/51.
- [wire/command.rs](../../../game-client/crates/max_net/src/wire/command.rs) —
  command codec dispatch, with [barriers.rs](../../../game-client/crates/max_net/src/wire/command/barriers.rs),
  [control.rs](../../../game-client/crates/max_net/src/wire/command/control.rs),
  [movement.rs](../../../game-client/crates/max_net/src/wire/command/movement.rs),
  [orders.rs](../../../game-client/crates/max_net/src/wire/command/orders.rs),
  [teams.rs](../../../game-client/crates/max_net/src/wire/command/teams.rs).
- [wire/lobby.rs](../../../game-client/crates/max_net/src/wire/lobby.rs) —
  05/26/28–37/44/47.
- [wire/state.rs](../../../game-client/crates/max_net/src/wire/state.rs) —
  16/17/23/54.
- [host/heartbeat.rs](../../../game-client/crates/max_net/src/host/heartbeat.rs)
  and [host/takeover.rs](../../../game-client/crates/max_net/src/host/takeover.rs)
  — 55/56.
- [max_types input.rs](../../../game-client/crates/max_types/src/input.rs) — the
  command DTOs.
- [PLAN-host-mode.md](../../development/PLAN-host-mode.md) — host mode and the
  55/56 extension contract.
