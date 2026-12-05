# Plan: Dedicated Server for M.A.X. based on Horizon + client changes

> **Historical/working server document.** Direction A is complete (0 desyncs,
> 10 turns); section 10 records the architecture change. The overall picture is
> in [`../../PLAN.md`](../../PLAN.md).

Version: 0.1 (draft for discussion) · 2026-11-12

The goal is to stand up a dedicated server for M.A.X. Port that runs without a
host player: round-the-clock public games, server-side AI teams,
lobby/matchmaking, administration. `max-brh-server/` holds a ready-made Rust
game-server framework (WebSocket/WebTransport, plugins, event bus, GORC
replication) — it becomes the control plane, while the game simulation remains
in the native C++ engine.

---

## 1. Key problem: M.A.X. is deterministic lockstep, not client/server

Today the M.A.X. network is arranged as follows (from the analysis of
`src/remote.cpp`, `src/transport_udp_default.cpp`):

- **Every peer simulates the whole world** (deterministically). Only *orders and
  events* travel over the network, not the state.
- Synchronization is provided by **barriers**: per-frame synchronization every
  ~2 ms (`Remote_Synchronize`, packet 1), start/end-of-turn barriers (packets
  00/52), the CRC barrier (45), the unit audit (23/24), owner-authoritative
  state sync (54 — added in the project fork, commits `b2d0700`, `5ff247d`).
- The "server" today is the host player (the first peer, ENet server role,
  `Remote_Lobby(true)`); that same peer plays for the red team.
- Transport: ENet/UDP, packets ≤ 1440 bytes, version handshake
  (`TRANSPORT_PACKET_00`), mesh connections after the peer list is exchanged.

Consequences for a dedicated server:

1. A fully authoritative server-authoritative design (the server keeps the
   state, the clients are thin) = rewriting the game's network model.
   Impractical within a reasonable timeframe.
2. The pragmatic path: **the server = a headless peer** that runs the same
   deterministic simulation and acts as the arbiter/host. All the mechanisms
   already exist; what is required is a headless mode and switching the "holder
   of the truth" from the player to the server.
3. Horizon, for its part, covers the functions missing in the game: lobby,
   sessions, authorization, metrics, administration, relay.

---

## 2. Architecture options

| # | Option | Scope of work | Estimate | Verdict |
|---|---|---|---|---|
| A | **Headless peer + Horizon control** | max-port in a mode without video/audio/UI — game host and arbiter; Horizon — lobby/sessions/admin | ~2-3 months to MVP | **recommended** |
| B | Headless peer only, without Horizon | faster, but without a lobby and control | ~1 month | an intermediate step of A |
| C | Full simulation in Horizon Rust plugins | rewrite ~100k lines of game logic | years | do not do (long-term only) |
| D | Horizon as a pure relay, P2P remains | the server only forwards UDP | weeks | cannot be weakened: an arbiter is required |

Outcome: **A**, with phases; B is phase 0 inside A.

---

## 3. Target architecture

```text
                        Horizon Server (Rust, max-brh-server/)
  ┌──────────────────────────────────────────────────────────────────────┐
  │  WS/WebTransport listeners (config.toml)                             │
  │   ├─ max_lobby    — game list, create/join, matchmaking              │
  │   ├─ max_auth     — session ticket issuance (uuid + signature)       │
  │   ├─ max_session  — Process Manager: spawn/health/restart headless   │
  │   │                 max-port, UDP port allocation, session mapping   │
  │   ├─ max_chat_bridge — WS chat ↔ in-game chat (REMOTE_PACKET_18)     │
  │   ├─ max_metrics  — players/turns/desyncs into monitoring            │
  │   └─ max_admin    — kick/ban/pause/save/restart commands             │
  │   GORC: session metadata as objects (player positions for the lobby) │
  └───────────────┬──────────────────────────────────────────────────────┘
                  │ spawn/stop, config (CLI/JSON), tickets
        ┌─────────▼──────────────────────────────────────────────────┐
        │  max-port.exe — console client build (MAX_HEADLESS)        │
        │  role: TRANSPORT_SERVER (host peer)                        │
        │  - full simulation (its own copy of the world)             │
        │  - arbiter: order validation, server authority on          │
        │    desync (inversion of the fork's owner-authoritative)    │
        │  - AI teams (TEAM_TYPE_COMPUTER)                           │
        │  - session autosaves (slot 10 — restart on desync)         │
        │  - collection of reports (desync-turn*.txt) from peers     │
        └─────────▲──────────────────────────────────────────────────┘
                  │ ENet/UDP :31554 (or a dedicated session port)
      ┌───────────┴────────────────────┐
      │  Client (max-port.exe)         │  normal game, changes below
      │  - WS: server list, ticket     │
      │  - ENet: game traffic as today │
      └────────────────────────────────┘
```

Phases 0-1 do not require changing the network model; phase 2 makes the server
the arbiter.

---

## 4. Scope of work in Horizon (server side)

Horizon provides most of the required functions: listeners (WS `json`/`bitcode`,
zstd/lz4 compression; optionally WebTransport/QUIC with datagrams — useful for
relay in phase 3), the event bus (`core:*`, `client:*`, `plugin:*`, `gorc:*`),
plugins as dynamic libraries, rate limiting, monitoring, Docker.

New artifacts:

1. **The `max_session` crate (Process Manager)** — the only thing Horizon does
   not have: management of child processes.
   - API: `start_session(config) -> SessionHandle {port, pid, status}`,
     `stop_session`, `health_check` (heartbeat/exit code), restart on a crash,
     resource limits.
   - Each session = one headless max-port on its own UDP port (a port
     allocation strategy from a pool).
   - The session config is passed via a CLI/JSON file: map, mode, timers,
     teams/AI, autosave slot, password, player limit.

2. **The `max_lobby` plugin** (events `client:max:list_games`, `create_game`,
   `join_game`): a session registry (name, map, players, status), password
   verification, limits. GORC: the session as an object with metadata/status
   channels for live list updates.

3. **The `max_auth` plugin**: ticket = `{session_id, player_id, exp, sig}` (a
   shared secret with the headless process). The client obtains the ticket over
   WS and presents it in the ENet handshake (an extension of
   `TRANSPORT_PACKET_00`). Without a ticket the server drops the connection —
   eliminating the current problem of "access to the port without
   authorization".

4. **The `max_admin` plugin**: commands (kick/ban/pause/save/chat/restart) via a
   WS admin socket → into the headless process over stdin/a local channel.

5. **`max_metrics` / `max_chat_bridge`** — as shown above in the diagram.

6. `config.toml`: the `[max]` section (path to the headless binary, port pool,
   ticket secret, paths to the game data and saves).

---

## 5. Client-side changes (by file)

### 5.1 Headless mode (phase 0, critical path)

A new build option **`MAX_HEADLESS`** (CMake) + the runtime flag `--server`:

| File | What changes |
|---|---|
| `src/main.cpp` | the mode dispatcher; in server mode, without a menu: resource init → programmatic setup → `Remote_Lobby(host)` → `GameManager_GameLoop` |
| `src/svga.cpp` | SDL video driver `"dummy"` (no window is created), disable `SDL_StartTextInput`, mouse |
| `src/window_manager.cpp`, `gfx.cpp`, `drawmap.cpp`, `flicsmgr.cpp`, `movie.cpp` | rendering stubs (empty functions) under `#if defined(MAX_HEADLESS)` |
| `src/sound_manager.cpp` | no-op audio (do not initialize miniaudio) |
| `src/mouse.c`, `cursor.cpp`, `mouseevent.cpp` | no input |
| `src/menu.cpp`, `src/gamesetup.cpp`, `src/networkmenu.cpp` | extract the non-UI setup logic (it is already called by the menu functions): build the game from the config — world, teams, clans, timers — and start it. The project's test driver (`build/hostclient-test.ps1`) has already confirmed that the full scenario runs without a single action in the UI |
| `src/crash_reporter.cpp` | in server mode: log to stdout/file, reports into the session directory |

Important: the headless peer **does not occupy a team** (in the current
implementation the host automatically occupies the red team in
`NetworkMenu::NetSync(0)`). In server mode the host = an observer-arbiter; the
game start is triggered by a Horizon command (all players ready) or by a timer.

### 5.2 Transport (`src/transport_udp_default.cpp`)

1. **Ticket in the handshake**: extend `TRANSPORT_PACKET_00` (or a new packet
   04): `{game_version, enet_version, protocol_version, session_ticket}`; the
   server checks the signature/expiry, the client checks the expected
   `session_id`. A mismatch → `TRANSPORT_PACKET_03` (reject) with a reason.
2. **WAN timings**: move `REMOTE_RESPONSE_TIMEOUT` (30 s), the ping periods and
   the queue sizes into the config; for a server game the timeout policy is
   "pause and wait", not disconnecting the peer (see 5.3.4).
3. **Reconnect/Resume (phase 2)**: on reconnection with the same ticket the
   server sends a full state snapshot (based on packet 54, which already
   serializes units, gold, research, counters) and returns the player into the
   barriers.

### 5.3 Game protocol (`src/remote.cpp`, `remote.hpp`)

1. **Server authority (phase 2)** — the main logic change. Today the truth is
   the *owner* of the unit: `Remote_ApplyUnitState` takes the state from the
   owner, and `Remote_ReceiveNetPacket_54` accepts the packet only from the
   owner. For the DS the holder of the truth becomes the server: corrections are
   applied from the server to any peer; packet 54 from the server takes
   priority; orders (23/38/41) are validated against the server simulation
   (reject impossible actions). This is a mechanism added by the fork; only the
   direction changes.
2. **New REMOTE packets (55+)**: `auth_result`, `server_chat` (system messages),
   `desync_report_upload` (the peer sends the server the contents of
   `desync-turnN.txt` — the server aggregates it and passes it to Horizon),
   `pause_state`, `rejoin_snapshot`.
3. **Spectator (phase 2)**: a new `TEAM_TYPE_SPECTATOR`/flag — receives state
   sync (54) without a team, `all_visible` is forced for it, it does not
   participate in the turn barriers. The UI side is a spectator screen.
4. **Disconnect policy**: the `pause_on_disconnect` option — when a peer is
   lost, the barriers are held with a long timeout (a "waiting for player"
   indicator), the server can hand the team over to AI or kick on an admin
   command.
5. **Determinism/data**: add a data hash to the handshake (`MAX.RES`/
   `PATCHES.RES` SHA256 + version); a mismatch is a refusal with a clear
   message. (`ResourceManager_Sha256` already exists for worlds.)

### 5.4 Lobby/UI (phase 1)

- A new transport `"horizon"` (the `transport` setting): the client connects to
  Horizon over WS (`libcurl`/a minimal WS client or the JSON format built into
  `max-brh-server`), receives the game list and a ticket, then makes the usual
  ENet connection to the session address.
- In `src/networkmenu.cpp`: instead of «Searching for hosts» — a list of servers
  from Horizon (name, map, players, ping), a "connect" button, password input.
- Settings in `assets/settings.json`: `horizon_address`, `player_token` (later —
  an account), `spectator`.

### 5.5 Build

- `CMakeLists.txt`: the `MAX_HEADLESS` option (it will not be possible to
  exclude the GUI dependencies entirely — SDL is required, but without
  video/audio; the miniaudio/SDL_mixer initialization is disabled), the
  `max-port-server` target.
- Phase 1: a WS client dependency (or implement a thin WS on top of SDL sockets
  so as not to pull in boost).
- CI (`.github/workflows/build.yml`): a job that builds the headless binary.

---

## 6. Roadmap

| Phase | Content | Result | Estimate |
|---|---|---|---|
| **0. Headless host** | MAX_HEADLESS, programmatic setup, ticket in the handshake, the server does not play itself, AI teams, autosave | a dedicated server = one process; the client connects by address:port and ticket; the project's pair tests run client+client against the headless | 2-3 weeks |
| **1. Horizon control** | `max_session` (process manager), `max_lobby`, `max_auth`, `max_admin`, WS client in the game, server list in NetworkMenu | a full-fledged «dedicated server»: starting a session from the lobby, spectating, admin | 3-4 weeks |
| **2. Server authority and UX** | inversion of authority to the server, order validation, rejoin/resume, spectator mode, pause_on_disconnect, desync report upload, server chat | an anti-cheat contour, WAN stability, spectators | 4-6 weeks |
| **3. Scale** | WebTransport relay for players behind strict NAT (datagram relay), matchmaking, metrics in Grafana, a web admin panel | a public server "as a service" | as needed |
| **4. (Optional, long)** | server-side simulation without client lockstep / a Rust port of the logic | thin clients | not planned |

Phase 0 acceptance criteria: the headless server brings up a 2×client game (the
project's autodrivers), the AI team on the server plays, the desync audit passes
10+ turns, the restart on desync works from the server save.

---

## 7. Risks and open questions

1. **Lockstep on WAN (the main risk).** The per-frame barrier every ~2 ms
   (`Remote_Synchronize`) at an RTT of 50–100 ms will slow down/stall the
   simulation. A phase 0 experiment is needed: measure the degradation with
   artificial latency (the project's pair test reproduces the scenario);
   mitigations: (a) an adaptive frame-barrier interval based on RTT, (b) moving
   to synchronization only by orders with timestamps (a large change to
   `remote.cpp`), (c) input delay in the style of fighting games. Without
   solving this item the DS will be "for nearby regions".
2. **Determinism**: all peers must have an identical build and data — this is
   covered by the handshake hash (5.3.5), but heterogeneous platforms
   (Windows/Linux) must be run through the pair test — the project's driver
   allows that.
3. **Desync restart**: currently every peer loads the autosave from *its own*
   pref directory (`da11387`); on the server the truth is the save, which must
   be distributed by the server (packet 16 can already transfer a file).
4. **Security**: today a peer trusts the unit owner (a cheat = editing the
   client). Phase 2 closes this with server validation; before that the server
   is suitable only for a trusted audience.
5. **License/data**: the server likewise requires the original data (MAX.RES) —
   they cannot be distributed; deployment is up to the data owner. The client
   and the server are GPL-3.0-or-later.
6. **Process manager**: Horizon does not have it; do it carefully (zombie
   processes on Linux, graceful shutdown, limits). Possibly start with
   systemd/a container per session and only then embed it.

---

## 8. First steps (available for execution)

1. The `MAX_HEADLESS` build: implement items 5.1; the criterion is that the
   headless process passes the full cycle with `build/hostclient-test.ps1` (the
   clients play automatically, the server is an arbiter without its own team).
2. Protocol extensions of the handshake (ticket + data hash) in
   `transport_udp_default.cpp` — an independent part.
3. In `remote.cpp` — the inversion of authority (5.3.1) as the
   `server_authoritative` configuration flag; check the regression on the
   existing pair tests.
4. In parallel: in Horizon — the `max_session` crate (spawn/health) and the
   skeletons of the `max_lobby`/`max_auth` plugins following the example of
   `plugin_player`.

---

## 9. Progress (updated as implementation proceeds)

- **Phase 0 — done**: MAX_HEADLESS build, headless server-arbiter without its
  own team, lobby autostart, passive barriers, waiting for the site select, CRC
  comparison, autorestart on desync; the full pair test passed (2 clients,
  3–4 turns, 0 desyncs). Details: `build/server-phase0-status.md`.
- **Handshake v4 — done**: session ticket (`session_ticket` /
  `server_session_ticket`) + SHA256 data hash in `TRANSPORT_PACKET_00`, reject
  `TRANSPORT_PACKET_03` with a reason (version/ticket/data); the negative test
  with a wrong ticket passed.
- **The `max_session` crate (max-brh-server/crates/max_session) — ready**:
  `SessionManager` (start/stop/restart/health/list/shutdown_all), a port pool,
  an isolated session directory (a copy of the template + `settings.json` with
  the port, the ticket and the game rules), a watchdog with restart on a crash
  and backoff, ticket generation for protected sessions. The build and 19 tests
  pass (`cargo test -p max_session`); the integration smoke test launches a real
  headless process when `MAX_SESSION_TEST_EXE` is set.
- **The `max_lobby` plugin (max-brh-server/crates/max_lobby) — ready**: client
  events `max_lobby:list_games` / `create_game` / `join_game`, a lazy
  SessionManager from the `MAX_*` variables, a session registry without storing
  passwords/tickets in plaintext, `shutdown_all()` on shutdown.
  `cargo check`/`cargo test` pass.
- **A6 is closed**: the server-arbiter completes turns normally. The cause of the
  problem was that the headless loop lacked the GUI game frame loop: the server
  branch of `TeamTurnConcurrent` now executes `Remote_Synchronize()` +
  `while (!GameManager_ProcessTick(false)) { MouseEvent::ProcessInput(); }`
  (the same as the GUI on the clients). Additionally: the server does not
  eliminate peers (barriers and frame synchronization only log and wait — A3
  core), oldest-drop in the receiver queue, idempotent completion of barriers for
  repeated round calls, append-mode rollover of ai_log. Three consecutive
  successful runs: 4 turns, all «server saw end-of-turn» True, complete packet
  histograms on the server (00/45/52/53/54) match the clients, 0 desyncs.
- **A5b — server adaptation to WAN**: the server's `Remote_Synchronize` no
  longer waits for frame positions of peers (the clients also do not wait for the
  server's frames — it has no team; the turn barriers and CRC keep lockstep). The
  direct regression is successful (3 turns, complete histograms, 0 desyncs). The
  WAN run is limited by an artifact of the test proxy: the mesh peer addresses
  announced by the server point to ephemeral proxy ports, and the client-side
  FindPeer does not find them (in a real WAN the NAT addresses are consistent). A
  refined proxy is required (stable "public" ports on the client) or a separate
  test of only the client↔server connection.
- **A1 — CLOSED**: elimination of the AI desync. The final sequence of fixes: a
  SmartPointer guard in RemindMoveFinished (a failure on completing AI tasks),
  session seeds instead of local clocks (InitUnitsAndGameState/GameSetup/
  InitGame), the NetworkMenu::Init seed removed, server clan draws in GameSetup,
  fixed clans in AI mode, **the server applies its session settings to
  ini_setting_victory_type/limit** (the clients received them from packet 30, the
  server did not, as a result of which the AI victory factor differed and the
  army composition was formed differently). **Result: 10 turns, 0 desyncs** on the
  server and the client, histograms without anomalies. The A1 tools
  (compare-rng.ps1, snapshot diff by packet 51) remain for A4.
- **A2 — the restart flow is verified end-to-end**: the test hook
  `server_desync_test` (a DEBUG setting, make-server-run.ps1 -DesyncTest) changes
  a local unit value on the arbiter → a desync on the 1st turn → reports on both
  sides (`desync-turn1.txt` × 2), packet 51, restart from the autosave — **the
  match continued for all 6 turns without new desyncs**. The server autosave
  (save10.mlt) works. Remaining for A2: verification of the client DesyncMenu
  confirmation with 2 clients (later, in the A4 run).
- **A3 — the core verified**: server failures when a client disconnects were
  caused by a latent AI bug in upstream — **an unprotected
  `Access_GetConstructionUtility`** (NULL when there is no builder): 3 places
  fixed (PrepareConstructionSite, GetTargetUnitAngle, construction completion).
  The run: the client was force-terminated after 2 turns → **the server runs
  after the disconnect and after 60 s of observation, 0 eliminations** —
  pause_on_disconnect works. The pause indicator in the barrier is implemented
  (a log of the lagging team). Remaining: admin kick (together with B4/C1).
- **A4 — CLOSED**: the pair regression is eliminated. The cause of the
  human-vs-human desync was residual COMPUTER teams in the client settings
  (client 1 deployed teams 2-3, the server did not): the driver now mirrors
  team_player of free slots from the server. **Result: 10 turns of pair mode, 0
  desyncs on all three instances**, 9/10 turns «server saw end-of-turn: True»,
  the histograms match. Direction A (A1–A6 and refinements) is complete; what
  remains is cleaning up the debug breadcrumbs and the final regression of both
  modes.
- **Cleanup and final regression — done**: the debug breadcrumbs are removed
  (RNG/gamesetup/deploy/p12); on a clean tree **pair mode 10 turns — 0 desyncs
  (9/10 end-of-turn True), AI mode 10 turns — 0 desyncs**. Direction A is fully
  closed.
- **B6 — Linux headless starts**: max_session is ported to Unix (the name is
  `max-port`, LD_LIBRARY_PATH to the session directory; the tests are successful),
  the `bin/linux-server-template` template is built (exe + 7 .so + game data),
  ldd is clean, the smoke run `--server` works (exit 0). The final step
  remains: Horizon with this template starts a session → the game is in the list
  → the clients connect → a full smoke.
- **B6 — the full smoke is in progress, the cause of "join not arriving" found
  and eliminated**: Horizon (Docker) launches the Linux headless (status
  running), the client sees games in the lobby, the enet connect and the
  version handshake pass in both directions (probe logs «SERVER: enet CONNECT»
  + «Transport peer verified» on both sides), but packet 29 was dropped «No
  connected peer». Checks in `TransmitApplPackets` showed a byte-order mismatch:
  the destination address of packet 29 was network-order (`7F000001`), while
  `peer->address.host` was host-order (`0100007F`): enet on Windows writes raw
  octets into `ENetAddress.host` by memcpy (`enet_address_set_host_ip`), on
  Linux — network-order (inet_pton), while `parse_ipv4` in
  `NetworkMenu::QueryHorizon` assembled network-order manually. **Fix**:
  addresses are now resolved only through the transport —
  `Transport_ResolveAddress()` added to transport.hpp/transport_udp_default.cpp
  (the same enet calls as in the client connect), `parse_ipv4` switched to it
  (incidentally the winsock2/Button::PlaySoundA conflict was eliminated, which
  made it impossible to include enet.h in networkmenu.cpp).
- **Horizon (Rust)**: the failing test
  `stop_unknown_session_reports_an_error` («Cannot drop a runtime in a context
  where blocking is not allowed») — the owned `Runtime` in SessionManager was
  freed inside an async context (#[tokio::test]/luminal handlers). Fix: a static
  runtime with the process lifetime
  (`static SESSION_RUNTIME: OnceLock<Runtime>`), which is not freed. All 31
  max_session tests and the doctest are successful.
- **B4 — DONE (autonomous executor, all checks successful)**: the `[max]`
  section in config.toml (10 keys, documented), the loader
  `max_session::config::{MaxTomlConfig, apply_toml/from_env_and_toml,
  load_max_toml_section}` (defaults → [max] → env, env takes priority, secrets
  redacted in Debug), real max_auth tickets in join_game (a verify test),
  fail-closed admin authorization HMAC-SHA256(admin_secret, "max-admin") in all
  5 max_admin events. Tests: max_session 31, max_lobby 5, max_admin 7 — all
  successful; an additional test of parsing the real config.toml.
- **B2 (max_auth) — ready**: the `max-brh-server/crates/max_auth` crate —
  `Auth::issue/verify` (ticket `v1.<session>.<player>.<expiry>.<hmac>`),
  constant-time HMAC-SHA256 (`hmac`/`subtle`), fuzz-safe parsing, time injection
  in tests; 17 tests and the doctest are successful, `max_lobby` is not affected
  (a TODO integration point added).
- **Next (phase 1)**: the `max_admin` plugins, the `[max]` section in
  `config.toml`, the WS client in the game and the server list in
  `networkmenu.cpp`; then phase 2 (C1–C4) and phase 3 (D1–D3) — the complete
  remaining plan in `PLAN.md`.

## 10. Architecture change (2026-11-13): abandoning peer-to-peer lockstep

Practice on the P2P path (mesh, desync restarts, passive barriers, mirroring of
client settings) has shown that peer-to-peer lockstep does not meet the
operational requirements (reconnect, spectators, validation). **A decision has
been made: a complete transition to client-server** — the only game authority is
the headless server under Horizon, a "star" topology, the clients are reworked
into mirrors (input to the server, authoritative state back), and a desync is
eliminated by a state snapshot rather than by restarting the match.

The current plan is `PLAN.md` (version 2.0): phase 1 (star + server authority),
phase 2 (SNAP/DELTA + reconnect), phase 3 (spectators), phase 4 (full order
validation), phase 5 (public server, metrics, CI). Sections 1–9 of this document
remain as a description of the work done and as a reference on the headless
engine, the lobby and the builds.
