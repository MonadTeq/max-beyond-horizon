# Plan: host network mode (P2P) — goal 2

Version: 0.2 (Architect's draft) · 2026-11-24. Replaces draft v0.1 §3–§6 with the
step-by-step spec H1–H5.

Key principle: **do not break `NetworkDispatcher`** (covered by tests), **do not change
the barrier FSM**, the host relay is **deterministic** (do not change/reorder packets).

## 1. Initial state

- `GameUniverse` facade + `App<D: Dispatcher>` + `NetworkDispatcher` (FSM
  00→53→06→52→54→45, retransmit 3 s / timeout 30 s, resume-54) — ready (stages A/B/C).
- `max_net` transport: `Host::client()` and `Host::server(...)` already exist
  (`enet.rs:279-412`); `Session` is client-only (one Peer, TP 00, no accept/
  multi-peer/relay).
- Oracle (Klei): host = `TRANSPORT_SERVER`, guest = `TRANSPORT_CLIENT`
  (`remote.cpp:928-994`); lobby authority 28…34 (`remote.cpp:2930-3014`); multicast
  relay (`remote.cpp:826-862`); barriers/desync (`remote.cpp:1558-1878`).
- **Decision `PLAN-host-mode.md §5` is already made: the first step is "a star through
  the host", not a mesh** (mesh is phase 2, if needed).

## 2. Architecture

- **Host = player + session authority**: `App<NetworkDispatcher>` (plays for its own
  team) + `max_app::host` (driver composition: lobby authority + relay +
  quorum/migration) + `max_net::host::HostSession` (ENet server, accept/TP/relay).
- **Guest = the same client as today**, only without Horizon: `SessionHandle` to
  `--connect <host-ip:port>` directly.
- **Boundary principle:** `max_net::host` — pure transport (accept/TP/relay/
  heartbeat), does not know `GameState`/`Dispatcher`; all game policy — in
  `max_app::host.rs`. The relay **does not interpret** packets — copy-forward.
- **Relay determinism:** the host's relay order = the global order; ENet RELIABLE
  FIFO + forwarding in arrival order; own commands — via `submit(Broadcast)`;
  the relay does not change bytes/order, does not drop valid APPLs.

## 3. Host migration (by sequence number)

- **Successor = `min(player_node)`** among the reachable survivors (player_node =
  join order, shared by all through packet 30). Plus `host_epoch: u32`
  (monotonic) to resolve "two hosts" after a partition.
- Protocol: a guest hears no heartbeat > `host_timeout` → candidate P raises the
  server → `Takeover{epoch+1, turn_counter, phase, counters, roster}` (packet 56) →
  position validation (mismatch = STOP) → TP 00 reconnect without a new lobby →
  resume-54 → resume of the barriers.
- **Recovery = resume from the same point** (lockstep ⇒ the state is byte-for-byte
  identical for the survivors). There is no full SNAP ⇒ a laggard from a minority
  partition **does not catch up** ⇒ without a quorum — **a full pause**, not
  continuation by a minority partition.

## 4. Quorum and split-brain

- `quorum = floor(N_active/2) + 1` (N=2→2, N=3→2, N=4→3).
- The host closes the barrier only when (a) all Remotes have sent the counter and (b)
  `reachable_peers + 1 >= quorum`.
- Split-brain **does not diverge by construction**: the barrier requires unanimity of
  all Remotes, without the host relay a guest does not advance. Elimination is
  host-authoritative and quorum-gated.
- Detection: guest silent → `SessionPolicy` (`Pause` — default;
  `EliminateAfter{ticks}` with a quorum, elimination by ticks); host silent →
  migration; partition → both sides stall, after the merge — resume; two hosts → the
  larger epoch wins (a tie — the smaller player_node).

**`SessionPolicy`** (session configuration, serialized, passed to guests):
`Pause` (default) | `EliminateAfter { ticks: u32 }` — the counter
`ticks_without_heartbeat`, elimination emits a deterministic
`PlayerEliminated{team, sequence}` (not a timestamp).

## 5. Step-by-step spec (H1–H5)

**Guardrails (all stages):** do not touch `NetworkDispatcher`/FSM/timeouts; do not
change CRC/`snapshot_bytes`; relay copy-forward; `max_net::host` does not import
`max_core`; monomorphization; comments in English; new APPL packets 55/56 —
transport-only (not via `Dispatcher::route`).

### H1 — `max_net::host`: ENet server, TP, relay (transport)
`HostSession::bind` (accept loop), per-peer TP 00/03,
`HostHandle`/`HostEvent{sender,kind}`, `send(PeerId|Broadcast, Packet)`, relay
multicast-exclude-source, heartbeat packet 55.
UNIT tests: 2–3 ENet peers (accept, TP, relay to all but the source, FIFO, drop of an
unverified one).
**Gate H1:** `cargo test -p max_net` green; `NetworkDispatcher`/`max_app` untouched.

### H2 — host server lobby (28…34) + `--host/--listen` CLI
Port of the server lobby (28→44; 29→entity_id by join order + 47+30;
36/35/26→team_nodes; READY≥min_players→32; 05→34). Flags
`--host`/`--listen`/`--host-port`/`--min-players`/`--host-policy`.
Guest: `--connect <host-ip:port>` without `--join`.
**Gate H2:** two headless processes reach 34; `host_node`/`team_nodes`/`rng_seed` match.

### H3 — host as a player + relay-arbiter (lockstep)
Host game loop: composition of `App<NetworkDispatcher>` + `HostHandle`; the generic form
of the driver `I: HostIo` (SessionHandle for the guest, HostHandle for the host); FSM
semantics verbatim.
**Gate (a):** host+guest 10 turns natively, 0 desync, digests match, CRC 45 converges.
**Gate (b):** 3 clients (host + 2 guests) 10 turns, packet histograms match.

### H4 — host migration + quorum/split-brain + SessionPolicy
Heartbeat/`host_timeout` (config 5–300 s, default 90 s, validation), election of
`min(player_node)`, `Takeover` (56), reconnect, resume-54, quorum gate,
`SessionPolicy` (Pause/EliminateAfter{ticks}), host-authoritative `TeamEliminated`.
**Gate (c):** kill the host → successor, match up to 10 turns, 0 desync.
**Gate (d):** split-brain → both sides pause, after the merge resume.
**Gate (e):** elimination at 3 (quorum 2) continues; at 2 (quorum 2) pause.
**Gate (elimination determinism):** two clients with different drift/heartbeat delay
eliminate a player **on the same tick** (otherwise `EliminateAfter` is unsuitable).

### H5 — desync audit, native smoke (UI — separately, at the very last moment)
1. Reconnect (resume-54) — already covered in H4; verify guest reconnect in host mode.
2. Desync audit 23/24/49 (`remote.cpp:880-1428`) on the host; `--host` writes
   `desync-turn*.txt`.
3. **UI `Host Network Game`/`Join Network Game` — DONE (2026-12-08).**
   `Host` → `Start` binds the live `HostLobby` + packet-28 beacon; a click on the
   join list runs 28/29/30 and shows the host's packet-30 party; both READY →
   `Start` → the ordinary lockstep loop with the UI sink. See
   `docs/analysis/network-screens-oracle.md` §5.1 and `host/live.rs`.
4. **Native smoke** `host-smoke.sh` (+ `.ps1`): spawns N native `game-client` (headless)
   on 127.0.0.1, `--turns 10`, 2 and 3 clients; assert 0 desyncs + equal digests. Without
   Horizon/Docker/`live-smoke.sh`.
5. Parity with C++ — optional (histograms/barrier order per
   protocol.md/barrier-flow.md).

**Gate (e) DoD (no UI):** `cargo test` (all crates) + H1–H4 gates + `host-smoke.sh`
2× and 3× clients = PASS + a host+guest match against AI 10 turns 0 desyncs.

## 6. Owner decisions (2026-11-24) and remaining risks

**Decisions (before H1 starts):**

1. **Elimination vs pause.** Pause by default (determinism, alignment with the dedicated
   server). `SessionPolicy::EliminateAfter { ticks: u32 }` — a session option for
   competitive modes; elimination **by ticks, not by seconds** (seconds are
   non-deterministic). The policy is serialized and passed to guests; elimination
   emits a deterministic `PlayerEliminated{team, sequence}`.
2. **`host_timeout`** — a `Duration`, default 90 s, range 5–300 s with validation;
   **separate from `elimination_timeout`** (these are different timers: a pause on host
   loss ≠ elimination of a departed player).

**Mandatory elimination determinism test (if `EliminateAfter`):** two clients
with different clock drift/heartbeat delay eliminate a player **on the same tick**;
otherwise the policy is unsuitable.

**Remaining risks:**

- Host change = restart of the ENet topology (guests reconnect without a new
  lobby) — gate (c).
- Star-through-host (the first step) vs the original's mesh (phase 2) — the decision
  is made (star).
- NAT/UPnP — LAN/localhost only in the MVP.

> **P2P/host (H1–H5) — a separate track**: does not affect acceptance of stage C
> (NetworkDispatcher) or the Horizon-smoke release gate. Three parallel lines; do not
> mix acceptance.

## 7. Reference summary

- Ours: `max_app/src/net/dispatcher.rs:351-563` (NetworkDispatcher), `:87-290` (FSM);
  `max_app/src/net.rs:1312-1508,1634-2076` (driver); `max_net/src/enet.rs:279-412`
  (Host::server), `session.rs:362-711` (Session/payload_team); `max_app/src/main.rs:147-186`;
  `docs/architecture/client/{game-universe-facade,protocol,barrier-flow,plan-modes}.md`;
  `development/game-universe-stage-c.md` (spec template).
- Klei oracle: `remote.cpp:928-994` (host/client), `:544-591` (SetupPlayers),
  `:826-862` (multicast), `:1558-1878` (barriers/desync), `:2930-3014,3528-3554` (lobby),
  `:225-245` (entity_id/sequence), `:880-1428` (desync audit);
  `transport_udp_default.cpp:234-244,718-829`.
