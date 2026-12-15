# Barrier Flow: 00 / 45 / 52 (and 01 / 53 / 54 / 06 / 51) in the «star» topology

> Status: FILLED IN from the code `src/remote.cpp`, `src/transport_udp_default.cpp`,
> `src/game_manager.cpp`, the canon `origins/max-cpp-port/src/remote.cpp` and the Rust side
> (`game-client/crates/max_net/src/session.rs`, `game-client/crates/max_app/src/net.rs`,
> `game-client/crates/max_core/src/{events,game,crc}.rs`). Related layouts —
> `docs/protocol.md` §7–8.
>
> **P5 status:** the server relay, the receiving/sending of 53/54/45 and the
> application of 54 in Rust are implemented; §6 contains a historical snapshot of
> the deviations at the time of the diagnostics. The current reconnect limits —
> `docs/protocol.md` §9.

## 1. Roles in the star

```
Rust client A ──┐                                   ┌── Rust client B
 (team RED)      │  ENet APPL (channel 1)            │   (team GREEN)
                 ▼                                   ▼
           headless max-port (C++ fork src/)
           · full deterministic simulation, has NO team of its own
           · barrier arbiter: waits for the consent of all teams (Remote_ServerWaitBarrier)
           · relay: must forward APPL packets of client A to client B and vice versa
```

- In the star topology the client is connected **only** to the server. In the
  client's transport, any outgoing APPL packet becomes a broadcast to its only
  peer — the server: `src/transport_udp_default.cpp:867-872`
  (`local.ClearAddressTable()`).
- The server sends its own packets (13 seed, 17 settings, 32/34/44/47/30/51) to
  the clients directly: `Remote_TransmitPacket(..., REMOTE_MULTICAST)` addresses
  them to all `Remote_Nodes` nodes (`src/remote.cpp:993-1013`).
- Packets of client A addressed to «all» are delivered **only to the server**;
  after that the server relays them (`TransportUdpDefault_RelayApplPacket`,
  `transport_udp_default.cpp`): a copy goes to all verified peers except the
  sender; lobby packets are not relayed. Verified by `host-smoke.sh`.
- Addressing by content: `Remote_GetSenderTeam()` determines the sender by the
  source address (`remote.cpp:1237-1249`), but **the barrier handlers 00/01/45/52
  do not check the source at all** — the team is read from the `team u16` field
  inside the packet. That is why the server relay is correct for barriers even
  though on receive the «sender» is recorded as the server (it has no team → -1).

## 2. Summary of packets and their semantics

| Packet | Who sends | Who receives | Fields | Meaning |
|---|---|---|---|---|
| **00** | client | all (relay) | `team u16, counter u8` | **turn start** barrier: «the team has entered round counter» |
| **01** | client | all (relay) | `team u16, counter u8 (6 bits)` | per-frame sync (real-time pacing) |
| **06** | client | all (relay) | `team u16` | «the team has finished the turn» (`finished_turn = 1`, in turn-based mode — `GameState = END_TURN`) |
| **52** | client | all (relay) | `team u16, counter u8` | **turn end** barrier: «the team has reached the barrier of round counter» |
| **53** | team owner | all (relay) | `team u16, turn i32, count u16, count×{complex_id u16, 6×i16}` | base totals at the start of the turn (economy) |
| **54** | team owner | all (relay) | `team u16, sync_index u8, is_last bool, count u16, …` | authoritative state of the team's units (a snapshot analogue) |
| **45** | client | all (relay) | `team u16, next_turn_index u8, crc16 u16` | **CRC** barrier: «the team's world CRC after the turn = crc16» |
| **51** | **server** | all clients | `team u16, param u8` | «desync» → clients write a desync report / restart from the autosave |

**No barrier has a «reply» in the ack sense:** a barrier is considered passed
when a peer has received a counter value **from every remote team** equal to its
own. The server-arbiter sends no echo and generates no barrier packets itself
(it has no team) — it only observes and compares (`Remote_ServerWaitBarrier`).

### 2.1 Who and when (client side, from `src/remote.cpp`)

- **00** — `Remote_WaitBeginTurnAcknowledge()` (`remote.cpp:1876-1933`):
  `++Remote_FrameSyncCounter[own team]` → send 00 → wait until **all** remote
  teams have `Remote_FrameSyncCounter[team] == own value`; repeat every 3 s
  (`REMOTE_PING_TIME_PERIOD`, line 63), a 30 s timeout
  (`REMOTE_RESPONSE_TIMEOUT`, line 61) for a lagging team →
  `Remote_ResponseTimeout(team, true)` (elimination). Calls: game load
  (`game_manager.cpp:3560`), the start of every turn in simultaneous mode
  (`game_manager.cpp:496`, `GameManager_TeamTurnConcurrent`).
- **01** — `Remote_Synchronize()` (`remote.cpp:1794-1874`): the client sends 01
  every ~2 ms with the counter `Remote_FrameSyncCounter2` (6 bits) and waits
  until each remote team has `FrameSyncCounter2values[team] == (own − 1) & 0x3F`.
  The server-arbiter does not send 01 and does not wait for the peers' frame
  positions (`remote.cpp:1804-1815`).
- **06** — the `GameManager_EndTurn` path: `game_manager.cpp:898-900`
  (`Remote_SendNetPacket_Signal(REMOTE_PACKET_06, team, 0)`), when the team
  pressed «end turn» (in turn-based mode it puts everyone into
  `GAME_STATE_9_END_TURN`).
- **52** — `Remote_WaitEndTurnAcknowledge()` (`remote.cpp:1935-1991`): the same
  scheme as 00, but with the counter `Remote_TurnIndices[team]`; called from
  `Access_AreTaskEventsPending` (`access.cpp:2312-2314`) when all local
  input/movement of this turn has been processed.
- **53** — the owner sends its base totals at the start of the economy
  (`GameManager_ManageEconomy`, `game_manager.cpp:2083-2089`); every peer waits
  for 53 **of every remote team** for the current `GameManager_TurnCounter`
  (`Remote_WaitComplexTotals`, `remote.cpp:4286-4331`).
- **54** — `Remote_SynchronizeUnitStates()` (`remote.cpp:4654-4708`):
  `++Remote_StateSyncIndex` → the owner sends the state of **its own** team
  (`Remote_SendUnitStates`, `remote.cpp:4333-4381`) → wait until all remote
  teams have `StateSyncIndices[team] == own value`.
- **45** — `Remote_CheckDesync(team, crc)` (`remote.cpp:2207-2300`): after 54
  the world CRC is computed (`GameManager_CheckDesync`,
  `game_manager.cpp:2442-2492`, initial `0xFFFF`, lists
  GroundCover→MobileLandSea→Stationary→MobileAir, teams RED..ALIEN) →
  `++Remote_NextTurnIndices[team]` → send 45 → wait until all remote teams have
  `NextTurnIndices == own` → compare `Remote_TeamDataCrc16[team] == own CRC`.
  A mismatch → the server sends 51.

The order within a turn (turn-based and simultaneous differ only in the place of
the 00 barrier):

```
[game load: 00(1)] → [00 every turn — SimultaneousMoves only]
→ 53 (economy) → ticks/orders (08/38/41/50…) → 06
→ 52 → 54 → 45 → next turn
```

### 2.2 Server-arbiter (`Remote_ServerWaitBarrier`, `remote.cpp:607-670`)

- The barrier is complete when `min == max` over all remote teams **and**
  `max > *last_value || *last_value != 0`; after completion `*last_value = max`.
- Counters on the wire must be **≥ 1 in the first round** (the C++ client always
  sends `++counter` from zero → 1): the condition `max > last` with `last == 0`
  cannot distinguish «the peers agreed on 0» from «the data has not arrived
  yet» — with zero counters the arbiter does not complete the barrier.
- The arbiter eliminates no one itself: on a mismatch it logs the lagging team
  once every 30 s and keeps waiting (`remote.cpp:643-656`).
- Server barrier branches: 00 — `remote.cpp:1877-1881`, 52 — `1936-1940`,
  45 — `2208-2231`, 54 — `4655-4660` (after the 45 agreement the server compares
  `Remote_TeamDataCrc16[i]` with its own simulation and sends 51 on a mismatch).

## 3. The exact finite-state machine of the CLIENT barriers

Designations: `R` — the set of remote teams (`TEAM_TYPE_REMOTE`), `own` — the own
team. The repeat and the timeout are the same for all barriers: **repeat every
3 s, timeout 30 s** (after the timeout C++ eliminates the lagging team; Rust
logs and waits, the arbiter does not exclude anyone itself).

```
STATE BEGIN (00):
  counter = prev + 1                 # C++: ++Remote_FrameSyncCounter[own]; first round = 1
  send 00(own, counter)
  while ∃ team ∈ R: FrameSyncCounter[team] != counter:
      pump packets; send 01 (frame sync); repeat 00 every 3 s; timeout 30 s
  → PLAY

STATE PLAY (economy + input):
  send 53(own, turn=GameManager_TurnCounter, complexes)
  while ∃ team ∈ R: 53(team) not received for the current turn:
      pump; repeat 53 every 3 s; timeout 30 s        # Remote_WaitComplexTotals
  apply 08/38/41/50/11/… as they arrive; send 01 every frame
  local input processed → send 06(own)
  when the local turn queue is empty → END

STATE END (52):
  counter = prev + 1                 # C++: ++Remote_TurnIndices[own]; first round = 1
  send 52(own, counter)
  while ∃ team ∈ R: TurnIndices[team] != counter:
      pump (apply incoming 08/06/52); send 01; repeat 52 every 3 s; timeout 30 s
  → SYNC

STATE SYNC (54):
  index = prev + 1                   # ++Remote_StateSyncIndex
  send 54(own, index, units of the own team, [tail if last])
  while ∃ team ∈ R: StateSyncIndices[team] != index:
      pump; apply incoming 54; repeat 54 every 3 s; timeout 30 s
  → CRC

STATE CRC (45):
  crc = CRC16(0xFFFF, unit lists)    # max_core::crc::state_checksum
  index = prev + 1                   # ++Remote_NextTurnIndices[own]; first round = 1
  send 45(own, index, crc)
  while ∃ team ∈ R: NextTurnIndices[team] != index:
      pump; repeat 45 every 3 s; timeout 30 s
  if ∃ team ∈ R: TeamDataCrc16[team] != crc:
      # desync: the server will send 51; write a report, restart from the autosave
  → finish_turn() → BEGIN
```

Relation to `GameState`/the end of the turn: 06 sets `finished_turn = true`
(`remote.cpp:2359-2398`, in turn-based mode — `GAME_STATE_9_END_TURN`); 52
closes the barrier, after which all peers simultaneously execute
`GameManager_TeamTurnFinish` (reset of `finished_turn`,
`++GameManager_TurnCounter`, victory check, `game_manager.cpp:583-630`); 45/54
come BEFORE the transition to the next turn and certify that the worlds match.

## 4. Exchange diagram (star, 2 clients)

```
A (RED)                headless (arbiter+relay)           B (GREEN)
   │  00(0x50, RED, c=1) ────────►│                              │
   │                              ├─── 00(RED, c=1) ───────────► │   (relay)
   │ ◄────────────────── 00(GREEN, c=1) ─────────────────────────┤
   │  00 barrier passed: FrameSyncCounter of both == 1           │
   │  53(RED, turn, …) ──────────►│                              │
   │                              ├─── 53(RED, …) ─────────────► │
   │ ◄────────────────── 53(GREEN, …) ───────────────────────────┤
   │  01, 01, … (frame sync, every ~2 ms)    ◄═ relay ═►         │
   │  06(RED) ───────────────────►│                              │
   │                              ├─── 06(RED) ────────────────► │
   │  52(0x84, RED, c=1) ────────►│                              │
   │                              ├─── 52(RED, c=1) ───────────► │
   │ ◄────────────────── 52(GREEN, c=1) ─────────────────────────┤
   │  52 barrier passed: TurnIndices of both == 1                │
   │  54(0x86, RED, i=1, units) ─►│                              │
   │                              ├─── 54(RED, i=1, …) ────────► │
   │ ◄────────────────── 54(GREEN, i=1, …) ──────────────────────┤
   │  45(0x7D, RED, i=1, crc) ───►│                              │
   │                              ├─── 45(RED, i=1, crc) ──────► │
   │ ◄────────────────── 45(GREEN, i=1, crc) ────────────────────┤
   │  arbiter: crc_RED == crc_GREEN == server simulation?        │
   │        if not → 51(0x83, team, 0) to all clients            │
   │  clients: their CRC matched all R → finish_turn             │
   └─────────────────────── next turn ───────────────────────────┘
```

Without the relay the right half of the arrows is absent: A never sees
00/53/52/54/45 of team GREEN → its barriers wait until the 30-second timeout.

## 5. Table «packet → who → to whom → reply → timeout»

| Packet | Initiator | Where (star) | Reply/completion condition | Repeat | Timeout |
|---|---|---|---|---|---|
| 00 (0x50) | client (turn entry) | → server → relay to all other clients | no reply; wait for `FrameSyncCounter[all R] == own` | 3 s | 30 s → elimination of the lagging one |
| 01 (0x51) | client (every frame ~2 ms) | → server → relay to all | no reply; wait for `FrameSyncCounter2values[all R] == (own−1)&0x3F` (the arbiter does not wait) | — (every frame) | 30 s |
| 06 (0x56) | client (end of the local turn) | → server → relay to all | no reply; applied (`finished_turn`) | — (sent once) | — |
| 52 (0x84) | client (everything processed) | → server → relay to all | no reply; wait for `TurnIndices[all R] == own` | 3 s | 30 s |
| 53 (0x85) | team owner (economy) | → server → relay to all | no reply; wait for 53 of every R for the current `turn` | — (C++ sends once; a repeat is safe) | 30 s |
| 54 (0x86) | team owner (after 52) | → server → relay to all | no reply; wait for `StateSyncIndices[all R] == own` (apply the foreign state) | 3 s | 30 s |
| 45 (0x7D) | client (after 54) | → server → relay to all | no reply; wait for `NextTurnIndices[all R] == own`, then compare the CRC of all R with own | 3 s | 30 s |
| 51 (0x83) | **server** (the CRCs did not match) | → all clients directly | restart from the autosave / desync report | — | — |
| 13/17/32/34/44/47/30 | server | → client(s) directly (no relay needed) | per the lobby/start protocol | — | — |

## 6. Comparison with the Rust implementation (deviations)

Canon: `max_app` sends only **00, 01, 52** (`game-client/crates/max_app/src/net.rs`,
`run_game_loop`, lines 380–503); the session relays 00/45/52
(`session.rs:637-644`). Deviations:

| # | Location | Problem | What it should be |
|---|---|---|---|
| 1 | `net.rs:375-384` | the first **00 has counter = 0** (C++ sends `++counter` → 1). An arbiter with `last_value==0` will not complete round 0 (`remote.cpp:639`); C++ peers wait for 1 | the counters of 00/52/45 start at **1** (pre-increment), separate counters for 00 and 52 (C++: `Remote_FrameSyncCounter` and `Remote_TurnIndices` are different arrays) |
| 2 | `net.rs:391-428` | the client **does not wait for the 00 barrier**: after sending 00 it starts the simulation at once | wait until `frame_sync_counter[all playing] == own` (a helper `GameState::begin_turn_barrier()` is needed, analogous to `end_turn_barrier()`, `game.rs:1645`) |
| 3 | `net.rs` (none) | **53 is not sent** → the server in `Remote_WaitComplexTotals` waits already at the first economy (`game_manager.cpp:2088`) | after 00: `Command::ComplexSummary` with `turn = current GameManager_TurnCounter` (C++ starts at 1; Rust `turn_counter` starts at 0 — `game.rs:287`) |
| 4 | `net.rs` (none) | **54 is not sent** → the server `Remote_SynchronizeUnitStates` (the 54 barrier) does not complete | after 52: `encode_state_sync` (`max_net/wire/state.rs`) of the own team with `sync_index` starting at 1 |
| 5 | `net.rs` (none), `session.rs:651` unused | **45 is not sent** → the server `Remote_CheckDesync` waits; no one compares the CRC | after 54: `session::crc_barrier_for(team, index, state)` + wait for `crc_barrier() == Some(index)` (`game.rs:1651`) + compare `team_data_crc16` |
| 6 | `net.rs:552-554` | the incoming **54 is ignored** (log only) | apply `StateSync` to `GameState` (a port of `Remote_ApplyUnitState`/`Remote_RemoveExtraUnits`, `remote.cpp:4383-4545`) — otherwise the worlds diverge and the CRC barrier correctly records a desync |
| 7 | `net.rs:331,579-589` | the team types are not set: `App::new` (`lib.rs:389`) leaves all teams `TeamKind::None` → `common_barrier()` (`game.rs:1658-1675`) sees no team at all → `end_turn_barrier()` is always `None` → 52 is never «agreed»; `are_teams_finished_turn()` is immediately true → 52 is sent at once, 06 — never | set `team_type` from `Welcome.team_nodes[team] > 4`: the own `player_node` → `Player`, a foreign one → `Remote` (like `Remote_SetupPlayers`, `remote.cpp:703-729`); the world/seed from `Welcome.settings` (`rng_seed` from packet 30, or 13 after 34) |
| 8 | `session.rs:511-515` + `net.rs:509-513` | **double tracking/repeat of 52**: the retransmit of the app tracker goes through `SessionCommand::Send` → `send_packet` → `track()` again → every repeat adds a new entry to the session tracker, and the number of parallel retransmits grows without bound | send retransmits with a separate command (`SendUntracked`), or keep only the session tracker and drive the logic by `BarrierDue`/`BarrierTimeout` |
| 9 | `net.rs:391-428` | `ready = are_teams_finished_turn()` with all-None is instantly true (see #7); 06 is sent only for `TeamKind::Player` — after fixing #7 this is acceptable, but 06 must go **once**, when the local team has finished (C++: the end of the local turn), and not at the first `ready` | tie 06 to the local `finished_turn`, 52 — to the emptying of the turn queue |
| 10 | `net.rs:417-427` | 01 is sent once per tick (20 ms), C++ — once per ~2 ms; Rust peers do not wait for foreign 01 | for Rust-only and the headless arbiter this is enough; if C++ clients join the session — raise the cadence to ~2 ms and wait for `frame_sync_counter2[all R] == (own−1)&0x3F` |
| 11 | `session.rs:267-271` | the comment «the server does not echo barriers» is true, but a wrong conclusion was drawn from it: the barrier is completed not by the server's echo, but by **packets of other clients through the relay** | wait for the peers' values (see FSM §3); apply the own packet locally (already done, `net.rs:454`) |

## 7. Headless smoke diagnosis

1. **The relay is absent.** `TransportUdpDefault_ProcessApplPacket`
   (`transport_udp_default.cpp:778-817`) on the server only puts the packet into
   `RxPackets`; there is no forwarding to other clients. Client A sees none of
   client B's packets (and vice versa) → all client barriers (00/52/45 and the
   waits for 53/54) do not complete until the timeout.
2. **The arbiter does not complete the very first 00.** Both Rust clients send
   00 with `counter = 0`; `Remote_ServerWaitBarrier`: `min == max == 0`,
   `last == 0` → the condition `(0 > 0 || 0 != 0)` is false → `done = false`,
   and the round does not complete (the server logs «team N is lagging» every
   30 s, but does not exit). «Main game loop start.» is the last thing the
   server outputs.
3. Even after fixes 1–2 the server will stop at **53** (Rust does not send it),
   then at **54**, then at **45** — the chain in §6.
4. The client side: `BarrierTimeout` on 00/52 (the session tracker + the max_app
   tracker), packet 45 is not sent, incoming 54 is not applied.

## 8. What to fix

### 8.1 Headless (C++ `src/`)

1. **Relay on the session authority** — `src/transport_udp_default.cpp`,
   `TransportUdpDefault_ProcessApplPacket`: after putting the packet into
   `RxPackets` (the `TRANSPORT_SERVER` role), put a copy of the payload into
   `TxPackets` with an address table of all **remaining** verified peers
   (without the sender):

   ```cpp
   if (context->NetRole == TRANSPORT_SERVER) {
       NetPacket forwarded;
       forwarded.Write(enet_packet->data, enet_packet->dataLength);
       for (uint32_t i = 0; i < context->Peers.GetCount(); ++i) {
           ENetPeer* const other = *context->Peers[i];
           if (other == peer || !TransportUdpDefault_IsPeerVerified(other)) continue;
           NetAddress target;
           target.host = other->address.host;
           target.port = other->address.port;
           forwarded.AddAddress(target);
       }
       if (forwarded.GetAddressCount() > 0) {
           TransportUdpDefault_LockQueue(context);
           context->TxPackets.push_back(std::move(forwarded)); /* with a queue limit */
           TransportUdpDefault_UnlockQueue(context);
       }
   }
   ```

   Consequences that must be accepted and documented: on a C++ client the source
   of a relay packet is the server (`Remote_GetSenderTeam` → -1). For barriers
   00/45/52 this does not matter (the team is in the `team` field); the owner
   check in `Remote_ReceiveNetPacket_54` with `sender_team == -1` is skipped —
   this is also acceptable; P53-holding on C++ clients will become inert (the
   order of 08 after 53 is no longer guaranteed for relayed packets) — accept it
   at the current stage.
2. **Arbiter robustness (optional)** — `src/remote.cpp`,
   `Remote_ServerWaitBarrier`: add a per-round «value received» flag (set it in
   `Remote_ReceiveNetPacket_00/45/52/54`), so that the first round completes even
   with zero counters; the main guarantee is the invariant «the first report ≥ 1»
   (item 8.2.1).
3. Keep the policy «the arbiter does not eliminate» unchanged.

### 8.2 Rust client

1. `game-client/crates/max_app/src/net.rs::run_game_loop`:
   - separate counters `begin_counter` (00) / `end_counter` (52) /
     `crc_index` (45) / `sync_index` (54), all pre-increment, **the first
     report = 1**;
   - set `TeamKind` from `LobbyWelcome.team_nodes` (the condition `> 4`, like
     `Remote_SetupPlayers`), remember `ini_play_mode`; with `SimultaneousMoves`
     the 00 barrier every turn, otherwise — once at the start;
   - the FSM from §3: explicit waits 00 → 53 → 52 → 54 → 45 with pumping of
     events, applying incoming commands and repeats (the session performs the
     repeat); `clear_barriers()` after every passed barrier;
   - send 53 (`Command::ComplexSummary`, `turn = GameManager_TurnCounter`),
     54 (`max_net::wire::state::encode_state_sync`), 45
     (`max_net::session::crc_barrier_for`, already written);
   - apply incoming `Packet::StateSync` and compare the CRC after the 45 round
     (`state.team_data_crc16[team] != own crc` → wait for 51/write a report);
   - remove the double tracking (item 6.8).
2. `game-client/crates/max_net/src/session.rs`:
   - add `SessionCommand::SendUntracked` for tracker retransmits;
   - keep `BarrierTracker`, but use its events as the single source of
     repeats/timeouts.
3. `game-client/crates/max_core/src/game.rs` + `events.rs`:
   - helper `begin_turn_barrier()` (common_barrier over `frame_sync_counter`);
   - `apply_packet_54` (a minimal port of `Remote_ApplyUnitState` +
     `Remote_RemoveExtraUnits` + alignment of `unit_counters`/gold);
   - align the turn counter with C++ (`GameManager_TurnCounter` starts at 1;
     Rust — at 0): for packet 53 use the server value (turn = the C++ turn
     counter).
4. `game-client/crates/max_app/src/lib.rs`: initialize the world/teams/seed from
   `LobbyGameSettings` (currently `App::new` is an empty game; the CRC barrier
   will compare the «empty world» with the server one and correctly record a
   desync, even if the barriers agree).

### 8.3 Acceptance criteria

- The server, after «Main game loop start.», passes 00→53→52→54→45 in the first
  turn (the log «server saw end-of-turn» and the full histogram of
  00/45/52/53/54, as in the phase 0 pair tests).
- Both Rust clients: 0 `barrier_timeouts` over 3+ turns, `turns_finished` grows,
  the 45 CRCs of all teams match.
- Regression: the pair test of two C++ clients through the same headless stays
  successful (the relay does not send an echo to the sender and does not break
  `Remote_GetSenderTeam` for direct server↔client connections).
