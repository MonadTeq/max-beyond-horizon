# Protocol client ↔ Horizon ↔ headless (specification for the max_net crate)

> Status: FILLED IN from the code (`src/transport_*.cpp`, `src/remote.cpp`,
> `src/ws_client.cpp`, `max-brh-server/crates/*`). This document is enough to
> write the network part of `max_net` without reading the C++/Rust sources.
> All field names, byte order and numeric constants are taken from the code;
> the places where the code gives no answer are moved to "Open questions"
> (§12).
>
> **Key clarification to the previous skeleton:** the game part is **NOT**
> client/server with snapshots and deltas. M.A.X. is a deterministic
> **lockstep**: every participant (the headless server and all clients)
> simulates the whole world; only orders/events and barrier synchronizations
> travel over the network. There are no "snapshot"/"delta"/"SNAP" packets in
> the protocol; the closest analogues are packet 54 (the authoritative
> synchronization of unit state on every CRC check) and packet 23 (the state
> of a single unit during an audit). The model is described in full in §8.1.

## 1. Topology

```
max_net (Rust) ──WS JSON (ws://, TCP 8081)──► Horizon (max-brh-server, Rust)
    │                                            │  spawn/stop/restart, settings.json, ticket
    │                                            ▼
    │                                   max-port.exe --server (headless, C++)
    │                                   simulation arbiter, own UDP session port
    └────────ENet/UDP (game)────────────► to the port from game_joined
```

- **Horizon** — the control plane: a WS listener (by default `0.0.0.0:8081`,
  JSON frames, see `max-brh-server/config.toml`), the `max_lobby` plugin
  (lobby/sessions) and `max_admin` (administration). It does **not** pass game
  data through itself (UDP relay is a plan only, phase 3).
- **Headless max-port** — the authority: one process per session, in its own
  directory (`sessions/<uuid>/`), with its own UDP port from `MAX_PORT_RANGE`
  (by default `32000-32100` in the code, `31554-31600` in the shipped
  `config.toml`), started with the command `<dir>/max-port(.exe) --server`
  with a rewritten `settings.json` (game rules, port, ticket, `server_mode=1`,
  `server_min_players`). The watchdog restarts the process on a crash
  (3 restarts by default, exponential backoff from 2 s).
- **The client** connects over UDP only to the headless server (a star, not a
  mesh). See the important note on relay in §11 and §12.
- Every WS connection to Horizon gets a server `player_id` (UUID v4); there is
  no authentication at the WS level (only the ticket for UDP and admin tokens
  for admin events).

## 2. Connection phases

1. **Lobby (WS)**: `max_lobby:list_games` → `game_list`;
   `max_lobby:create_game` (the creator gets a ticket) → `game_created`; the
   others — `max_lobby:join_game` → `game_joined` (`game_id`, `host`, `port`,
   `ticket`).
2. **UDP handshake (ENet, channel 0)**: the client connects to the `port` from
   the ticket; both sides exchange the `TP 00` packet (game/ENet/protocol
   versions, the client ticket, the game data hash). On a mismatch — the
   `TP 03` rejection with a reason, then a disconnect.
3. **In-game lobby (ENet, channel 1)**: 28 (join request) → 44 (host
   announcement) → 29 (registration with the host) → 47+30 (node identifier
   and full session information) → 36/35 (player name, team choice, READY) →
   the server starts by itself when `server_min_players` players have pressed
   READY: 32 (setup) → 05 (acknowledgement of each client) → 34 (start).
4. **Game**: 13 (RNG seed) → 17 (game settings) → 12 (landing site selection,
   rounds) → 14 (unit landing) → orders (08/38/41/50/…), barriers
   (01 — per-frame, 00 — turn start, 52 — turn end, 45 — CRC),
   state synchronization (54), chat (18), pause (39/40/46).
5. **Exit/timeouts**: 07 (exit request, reply 48); if a peer hangs, the
   barrier waits drop it after 30 s (`TEAM_TYPE_ELIMINATED`).

## 3. Messages (summary table)

Direction legend: **C** = client (max_net), **H** = Horizon, **S** = headless
server. "Encoding": JSON — a text WS frame; bin LE — the raw host byte order
(on all supported platforms x86/x86-64 this is little-endian), with no length
prefix (the length is the length of the ENet packet/WS frame).

### 3.1. WS: client → Horizon (JSON `{"namespace","event","data"}`)

| # | Message | Direction | `data` fields | Response | When sent |
|---|---|---|---|---|---|
| 1 | `{"type":"hello",…}` | C→H | `protocol_version: u16`, `client: string?`, `dictionary_id: u32?` | `hello_ack` (or close 4000/4002) | optional, as the first frame |
| 2 | `max_lobby:list_games` | C→H | `{}` | `game_list` | entering the join screen |
| 3 | `max_lobby:create_game` | C→H | `name?, world?, timer?, endturn?, play_mode?, start_gold?, victory_type?, victory_limit?, min_players?, password?` | `game_created` | game creation |
| 4 | `max_lobby:join_game` | C→H | `game_id: string(UUID), password?` | `game_joined` | joining a game |
| 5 | `max_admin:list_sessions` | C→H | `admin_token?` | `sessions_listed` | admin console |
| 6 | `max_admin:session_status` | C→H | `game_id, admin_token?` | `session_status` | admin console |
| 7 | `max_admin:stop_session` | C→H | `game_id, admin_token?` | `session_stopped` | admin console |
| 8 | `max_admin:restart_session` | C→H | `game_id, admin_token?` | `session_restarted` | admin console |
| 9 | `max_admin:start_session` | C→H | `port?, name?, world?, timer?, endturn?, play_mode?, start_gold?, victory_type?, victory_limit?, min_players?, admin_token?` | `session_started` | admin console |
| 10 | `system:ping` | C→H | any JSON | `{"timestamp","message":"pong"}` | liveness check |

### 3.2. WS: Horizon → client

| # | Message | Direction | Fields | In reply to |
|---|---|---|---|---|
| 11 | `{"type":"hello_ack",…}` | H→C | `type, protocol_version, format("json"), compression("none"\|"zstd"\|"lz4"), dictionary_id?` | #1 |
| 12 | `game_list` | H→C | `event:"game_list", games:[{id,name,world,status,port,players,min_players,password_protected}]` | #2 |
| 13 | `game_created` | H→C | `event, game:{…as in game_list…}, ticket` | #3 |
| 14 | `game_joined` | H→C | `event:"game_joined", game_id, host, port, ticket` | #4 |
| 15 | `error` | H→C | `event:"error", error` | any lobby error |
| 16 | `sessions_listed` | H→C | `event, sessions:[{game_id,name,port,state,dir}]` | #5 |
| 17 | `session_status` | H→C | `event, game_id, status:{state}` | #6 |
| 18 | `session_stopped` | H→C | `event, game_id, ok, error?` | #7 |
| 19 | `session_restarted` | H→C | `event, game_id, ok, new_game_id?, port?, error?` | #8 |
| 20 | `session_started` | H→C | `event, game_id, port` or `{ok:false, error}` | #9 |
| 21 | `admin_error` | H→C | `event:"admin_error", error` | admin console error |
| 22 | pong (`system`) | H→C | `{timestamp, message:"pong"}` | #10 |
| — | close 4000–4008 | H→C | a WS close with a code and a reason (§5.2) | connection errors |

### 3.3. UDP ENet, control channel 0 (TP)

| # | Packet | Direction | Fields (bin LE) | Purpose |
|---|---|---|---|---|
| 23 | `TP 00` (0x00) | C→S and S→C | `u8 0x00, u32 game_version, u32 enet_version, u16 protocol_version=0x0004, string ticket, string data_hash` | handshake of versions/ticket/data |
| 24 | `TP 03` (0x03) | S→C (and C→S) | `u8 0x03, u32 game_version, u32 enet_version, u16 protocol_version, u8 reason, string reason_text` | rejection with a reason, then a disconnect |

### 3.4. UDP ENet, game channel 1 (APPL), the first byte is the type

| # | Packet | Direction | Brief (full layouts in §8.7) |
|---|---|---|---|
| 25 | 00 | C→S (+peers) | turn-start barrier: `team u16, counter u8` |
| 26 | 01 | C→S (+peers) | per-frame sync: `team u16, counter u8` |
| 27 | 05 | C→S | setup acknowledgement: `host_node u16` |
| 28 | 06 | C→S (+peers) | finished the turn: `team u16` |
| 29 | 07 | C→S (+peers) | leaving the game: `team u16, request_id u8, mode bool` |
| 30 | 08 | C→S (+peers) | order to a unit: `unit_id u16` + payload by order type |
| 31 | 09 | C→S (+peers) | team state: `team u16, gold u32, gold_spent u32, research[8×12B], name SmartString` |
| 32 | 10 | C→S (+peers) | upgrade of a team unit type: `team u16, unit_type u16, 13×u16` |
| 33 | 11 | C→S (+peers) | order to a complex (Complex): `team u16, complex_id u16, 6×i16` |
| 34 | 12 | C→S (+peers) | mission supply / landing site: `team u16, round u8, …` |
| 35 | 13 | S→C | RNG seed: `team u16=0, rng_seed u32` |
| 36 | 14 | C→S (+peers) | unit landing: `team u16, unit_type u16, grid_x i32, grid_y i32` |
| 37 | 16 | C→S (+peers) | save request: `team u16=0, file SmartString, title SmartString` |
| 38 | 17 | S→C (and the host) | game settings: `team u16=0, game_state u8, 38×i32` |
| 39 | 18 | C→S (unicast) | in-game chat: `sender_team u16, message SmartString` |
| 40 | 20 | C→S (+peers) | upgrade of a specific unit: `unit_id u16, 13×u16` |
| 41 | 23 | S→C (audit) | unit state: `unit_id u16` + Packet23Data |
| 42 | 24 | C→S (+peers) | audit acknowledgement: `team u16, status bool` |
| 43 | 26 | C→S (+peers) | clan choice: `team u16, clan u8` |
| 44 | 28 | C→S (broadcast) | lobby join request: `node u16=0` |
| 45 | 29 | C→S (unicast) | registration with the host: `node u16 (the host's player_node)` |
| 46 | 30 | S→C (unicast) | session information: nodes + game settings |
| 47 | 31 | C→S (+peers) | the host leaving the lobby: `node u16` |
| 48 | 32 | S→C (broadcast) | setup/start: `host_node u16` |
| 49 | 33 | C→S (+peers) | lobby chat: `host_node u16, string` |
| 50 | 34 | S→C (+peers) | start acknowledgement: `host_node u16` |
| 51 | 35 | C→S (+peers) | team/READY: `host_node u16, player_node u16, team_slot u8, ready bool, name string` |
| 52 | 36 | C→S (+peers) | player name: `player_node u16, name string` |
| 53 | 37 | C→S (+peers) | game settings (from the human host): `player_node u16` + GameSettings |
| 54 | 38 | C→S (+peers) | movement order with a path: `unit_id u16, …` |
| 55 | 39 | C→S (+peers) | pause request: `team u16, param u8` |
| 56 | 40 | C→S (+peers) | pause release: `team u16, param u8` |
| 57 | 41 | C→S (+peers) | end of movement: `unit_id u16, mode bool, grid i16×2, speed u16, group_speed u16, shots u8, move_fraction u8` |
| 58 | 42 | C→S (+peers) | site selection cancellation: `team u16, param u8` |
| 59 | 43 | C→S (+peers) | unit rename: `unit_id u16, name SmartString` |
| 60 | 44 | S→C (unicast) | host announcement: `player_node u16, game_version u32, name string` |
| 61 | 45 | C→S (+peers) | turn end + CRC: `team u16, next_turn_index u8, crc16 u16` |
| 62 | 46 | C→S (+peers) | pause/deferred reactions: `team u16, state bool, counter u32` |
| 63 | 47 | S→C (+peers) | node registration: `player_node u16` + NetNode |
| 64 | 48 | C→S (+peers) | exit acknowledgement: `team u16, request_id u8` |
| 65 | 49 | S→C (+peers) | audit completed: `team u16, param u8` |
| 66 | 50 | C→S (+peers) | stop for a unit: `unit_id u16` |
| 67 | 51 | S→C (+peers) | desync detected: `team u16, param u8` |
| 68 | 52 | C→S (+peers) | turn-end barrier: `team u16, counter u8` |
| 69 | 53 | C→S (+peers) | complex totals at turn start: `team u16, turn i32, count u16, count×(complex_id u16+6×i16)` |
| 70 | 54 | C→S (+peers) | unit state synchronization: `team u16, sync_index u8, is_last bool, count u16, count×(unit_id u16 + Packet23Data) [+ team statistics]` |
| 71 | 55 | host mode (P2P) | host heartbeat — a BRH extension, a transport packet (`PLAN-host-mode.md`, `HOST_HEARTBEAT_PACKET_NUMBER`, `max_net::host`) |
| 72 | 56 | host mode (P2P) | takeover offer/accept/reject — a BRH extension (`PLAN-host-mode.md`, `HOST_TAKEOVER_PACKET_NUMBER`) |
| 73 | 57 | C→S (+peers) | group selection (frame/Shift+click) — a BRH extension: `team u16, mode u8 (0=frame, 1=Shift, 2=make leader, 3=reset group), unit u16, member u16, upper_x i16, upper_y i16, lower_x i16, lower_y i16` (`Packet57GroupSelect`; the oracle forms the group locally, the port needs a deterministic CRC) |

Unused/undefined APPL numbers: 02–04, 15, 19, 21, 22, 25, 27
(in `remote.hpp` they exist as constants, but there is neither a send nor a
handler).

**Packet 57 — a port extension.** The oracle forms the group only locally
(`Access_MultiSelect` from `GameManager_ProcessInput`, `game_manager.cpp:6518`)
and transmits only the consequences (08/38 per member). The port runs one
deterministic simulation on all peers (barrier 45 compares `snapshot_bytes`,
which includes the group tables), so the **input selection event** itself
travels as a command: every peer repeats `Access_MultiSelect` / the Shift branch
in `GameManager_UpdateSelection` / `MoveToFrontInUnitList` and gets the same
`UnitGroup`, `group_speed` and member orders. Mode `3` (group reset) is the port
of the selection-reset rule: the oracle clears the list of one unit
(`GameManager_ClickUnit` → `unit2->ClearUnitList()`, `game_manager.cpp:6267`),
while the port disbands the whole group so that the frame selection does not
pop up on the next click on a member and does not change the formation of the
next group order. The C++ headless server logs such a packet as unknown and
relays it unchanged (`remote.cpp`, the `default:` branch); it does not change
its own simulation.

## 4. Invariants

- **The server is the authority.** All client orders are applied only after
  replication; the team owner is the authority on the state of **its own** units
  (packets 23/54); the headless arbiter compares the CRC of all teams with its
  own simulation (packet 45) and broadcasts 51 on a mismatch.
- **Determinism.** Every peer simulates the whole world. Only input and events
  travel over the network; a mismatch = a desync. That is why the handshake
  compares the hash of the game data (`data_hash`), and the
  game/ENet/protocol versions must match.
- **Barriers.** Per-frame synchronization (packet 01, once per ~2 ms), the
  turn-start (00), turn-end (52), CRC (45) and state-synchronization (54)
  barriers: a peer waits for all remote teams; the send is repeated every 3 s;
  the wait timeout is 30 s, after which the hung team is marked ELIMINATED (the
  server itself excludes nobody — it only waits and logs).
- **Order.** ENet channels 0 and 1 with the RELIABLE flag: delivery is
  guaranteed and ordered within a channel. A packet ≤ 1440 bytes
  (`TRANSPORT_MAX_PACKET_SIZE`).
- **Reception only after verification.** APPL packets from an unverified peer
  are dropped (until a successful TP handshake). The minimum APPL packet size is
  3 bytes (type + u16 identifier).
- **Client previews do not change state:** an order acknowledgement is only its
  application in the local simulation (and, indirectly, CRC 45 / sync 54).

## 5. Horizon WS protocol (JSON)

### 5.1. Transport and envelope

- A regular RFC 6455 WebSocket. URL: `ws://<host>:<port>/` (root path).
  TLS (`wss://`) — only if `cert_path`/`key_path` are set in `config.toml`
  (`[server.websocket]`). By default it listens on `0.0.0.0:8081`, format
  `json`, without compression.
- Client frames are masked (RFC 6455), server frames are not.
  JSON messages travel in text frames (opcode 1); on a listener with compression
  every frame starts with a header byte: bits 0–1 = the codec
  (0 none, 1 zstd, 2 lz4), bit 2 = "compressed with a dictionary", bits 3–7 = 0.
  The default listener has no compression ⇒ there is no header byte.
- An event from the client: `{"namespace": "max_lobby", "event": "list_games",
  "data": {…}}` → the handler name `namespace:event`.
- An optional handshake with the **first** frame:
  `{"type":"hello","protocol_version":1,"client":"max_net/0.1","dictionary_id":null}`
  → the reply `{"type":"hello_ack","protocol_version":1,"format":"json",
  "compression":"none"}`. `protocol_version` does not match → close 4000;
  `dictionary_id` does not match the server one (with dictionary compression)
  → close 4002. Hello may be omitted (then the first event is considered valid
  immediately), but with it an incompatibility is detected earlier.
- Plugin replies are ordinary JSON objects (see the tables below); replies have
  **no** `{namespace, event, data}` envelope (the plugins send their JSON
  directly through `respond_json`).
- There are no acknowledgement replies: the "acknowledgement" is the event's
  reply itself. There is no timeout at the server level; it is reasonable for
  the client to keep its own (the C++ client waits 5 s). There are no pushes:
  the lobby is request/reply only (freshness — a repeated `list_games`).
- Limits: a frame ≤ `max_frame_size` (64 KiB by default) → otherwise close
  4004; more than `max_decode_errors` (5) unparsable frames → close 4003.

### 5.2. Close codes (WS close, range 4000–4999)

| Code | Reason |
|---|---|
| 4000 | protocol version not supported |
| 4001 | frames do not match the listener's settings |
| 4002 | compression dictionary mismatch |
| 4003 | too many invalid frames |
| 4004 | message too large |
| 4005 | kicked by server |
| 4006 | idle timeout |
| 4007 | server full |
| 4008 | client not reading fast enough |

### 5.3. `max_lobby`

Requests (all `data` fields):

`max_lobby:create_game` — all fields are optional; the unset ones are taken from
`SessionConfig::default()`:

| Field | Type | Default |
|---|---|---|
| `name` | string | the first 8 characters of the session UUID |
| `world` | i64 | 0 (world index, 0..=23) |
| `timer` | i64 | 30 (seconds per turn) |
| `endturn` | i64 | 15 |
| `play_mode` | i64 | 1 (1 = turn-based, 0 = simultaneous) |
| `start_gold` | i64 | 200 |
| `victory_type` | i64 | 0 |
| `victory_limit` | i64 | 100 |
| `min_players` | u32 | 2 (less than 2 → `error` "a network game needs at least 2 players") |
| `password` | string | — (if set: the game is protected, the password = the session ticket) |

`max_lobby:join_game`:

| Field | Type | Required |
|---|---|---|
| `game_id` | string, UUID | yes (not a UUID → `error` "game not found") |
| `password` | string | only for protected games (otherwise `error` "invalid password") |

Replies:

`game_list` / `game_created.game` — one game element:

| Field | Type | Value |
|---|---|---|
| `id` | string | session UUID |
| `name` | string | game name |
| `world` | i64 | world index |
| `status` | string | `starting` \| `running` \| `exited` \| `stopped` |
| `port` | u16 | UDP port of the headless process |
| `players` | number | how many players are registered (counting the creator) |
| `min_players` | u32 | limit/minimum |
| `password_protected` | bool | a password is set |

`game_created`: `{"event":"game_created","game":{…},"ticket":"<password or "">"}`
— the ticket is issued to the **creator**.
`game_joined`: `{"event":"game_joined","game_id":"<uuid>","host":"127.0.0.1",
"port":<u16>,"ticket":"<…>"}` — issued to the joiner. Note: `host` is currently
hardcoded to `127.0.0.1` (see §12).
`error`: `{"event":"error","error":"…"}`. Possible texts: `max_lobby is not
configured`, `game not found`, `invalid password`,
`game is not running (status: <…>)`, `a network game needs at least 2 players`,
process start errors.
`join_game` is allowed only when `manager.health(game_id) == Running`.

### 5.4. `max_admin`

Token: `admin_token = hex(HMAC-SHA256(admin_secret, "max-admin"))` — 64
lowercase hex characters, the comparison is constant-time. Without a configured
`MAX_ADMIN_SECRET`/`admin_secret` **all** admin events are rejected
(fail-closed): `{"event":"admin_error","error":"admin authorization is
disabled: no admin_secret is configured"}`. Other errors:
`missing admin_token`, `invalid admin_token`, `max_admin is not configured`,
`invalid max_admin:<event> payload: …` (unknown fields are an error too —
`deny_unknown_fields`).

| Request | `data` | Reply | Reply fields |
|---|---|---|---|
| `list_sessions` | `{}` | `sessions_listed` | `sessions: [{game_id, name, port, state, dir}]`; `state` = starting/running/exited/stopped |
| `session_status` | `game_id` | `session_status` | `game_id`, `status: {state}`; an unknown session → `state: "unknown"` |
| `stop_session` | `game_id` | `session_stopped` | `game_id`, `ok: bool`, `error?` |
| `restart_session` | `game_id` | `session_restarted` | `game_id`, `ok`, `new_game_id?`, `port?`, `error?` (the id and the port change) |
| `start_session` | like `create_game` + `port?` | `session_started` | `game_id`, `port` or `ok:false, error` |

The `port` in `start_session` is only a pre-check (it must lie within
`MAX_PORT_RANGE` and must not coincide with a running session); the real port is
still allocated by the manager.

### 5.5. `system:ping`

Request: `{"namespace":"system","event":"ping","data":{}}`.
Reply: `{"timestamp":<u64 ms>,"message":"pong"}`.

### 5.6. Bitcode mode (optional for max_net)

If the listener is configured with `protocol = "bitcode"`, frames are encoded by
the `bitcode` crate (the schema is fixed by `PROTOCOL_VERSION = 1`; a critical
dependency on the exact bitcode version). The client **must** send
`ClientFrame::Hello {protocol_version, client, dictionary_id}` as the first
frame; the server replies with
`ServerFrame::HelloAck {protocol_version, codec, dictionary_id, event_table:
Vec<(u16 id, String name)>}`. Then: `Event {key: Id(u16)|Name(String),
payload: Vec<u8>}` (the payload is the bitcode `data` of the event),
`GorcEvent {handle u32, channel u8, event: EventKey, payload}`, `Ping {nonce u32}`
→ `Pong`; the server sends
`ZoneEnter {handle, object_id [u8;16], object_type, channel, zone_data}`,
`GorcEvent {handle, channel, seq u16, event, payload}`,
`ZoneExit {handle, channel}`, `Batch {frames}`, `Disconnect {code u16, reason}`.
The C++ client uses JSON only — JSON is enough for max_net for compatibility.

## 6. Ticket

The ticket is the string that the client presents in the UDP handshake (`TP 00`)
in the `ticket` field; the headless server compares it with the value of the
`server_session_ticket` setting from its own `settings.json` (an empty string =
the session is open, there is no check; otherwise — exact string equality).

Two formats (whatever `game_joined.ticket` returned is what is sent):

1. **Legacy** (without `MAX_SESSION_SECRET`): the password of a protected game
   (for open ones — the empty string `""`).
2. **Signed** (`MAX_SESSION_SECRET` is configured):
   ```
   v1.<session_id>.<player_id>.<unix_expiry>.<hex_hmac>
   ```
   - `session_id`, `player_id` — a lowercase UUID, hyphen-separated;
   - `unix_expiry` — whole Unix seconds of expiry (the lobby issues a TTL of
     24 h);
   - `hex_hmac` — 64 characters, lowercase, hex:
     `HMAC-SHA256(secret, "v1.<session_id>.<player_id>.<unix_expiry>")`;
   - the check: form → signature (constant-time) → `session_id` match →
     the term (`now >= expiry` ⇒ expired). Uppercase hex is accepted too.

What the ticket gives the client: a session identifier (field 1), a binding to
a player (field 2), a term limit; the ticket does **not** carry the
address/port for connecting — those come in separate `game_joined` fields
(`host`, `port`). Security: the ticket is transmitted in the clear over UDP and
lies in the session's `settings.json` (`server_session_ticket`) — see §11.

## 7. UDP handshake (ENet)

- **Library: ENet 1.3.18** (`ENET_VERSION = 0x010312 = (1<<16)|(3<<8)|18`).
  A compatible implementation is mandatory: `renet` is a different protocol and
  does not fit; in Rust this is the `enet` crate (or an ENet 1.3.x analogue).
  `enet_initialize()` before work.
- The server host: `enet_host_create(&addr{ENET_HOST_ANY, port}, 32, 2, 0, 0)`;
  the client host: `enet_host_create(nullptr, 32, 2, 0, 0)` + `enet_host_connect`
  to the `host:port` from the ticket. **2 channels**: 0 — TP (control),
  1 — APPL (game). All packets are `ENET_PACKET_FLAG_RELIABLE`. The ENet
  timeouts are the standard ones (limit 32, minimum 5000 ms, maximum 30000 ms).
- The default port for a manual launch is `31554` (`host_port`); the Horizon
  session port — from `game_joined`.
- **Both sides** send `TP 00` right after `CONNECT` and accept it from the peer.

`TP 00` (all fields little-endian):

| Offset | Field | Type | Value |
|---|---|---|---|
| 0 | type | u8 | `0x00` |
| 1 | game_version | u32 | `GAME_VERSION = (major<<16)\|(minor<<8)\|patch` from the server build |
| 5 | enet_version | u32 | `0x010312` (ENet 1.3.18) |
| 9 | protocol_version | u16 | `0x0004` |
| 11 | ticket | string | client: from `game_joined`; server: the empty string |
| … | data_hash | string | see below |

- `string` = `u32` (the length in bytes, LE) + raw bytes without a terminator.
- `data_hash` = a concatenation of two hex strings without a separator:
  `SHA256(the MAX.RES file)` + `SHA256(the PATCHES.RES file)` (128 hex characters in
  total). Both files must match the server ones byte for byte, otherwise — a
  rejection (this is a check of the simulation's determinism).
- Reception checks (both sides): `game_version`, `enet_version`,
  `protocol_version`, `data_hash`; **the server additionally** verifies `ticket`
  against `server_session_ticket` if it is non-empty. Any mismatch → send
  `TP 03` and `disconnect_later`:

`TP 03`:

| Offset | Field | Type | Value |
|---|---|---|---|
| 0 | type | u8 | `0x03` |
| 1 | game_version | u32 | the local version (for diagnostics) |
| 5 | enet_version | u32 | the local one |
| 9 | protocol_version | u16 | the local one |
| 11 | reason | u8 | `1` = version, `2` = session ticket, `3` = game data |
| 12 | reason_text | string | `"version"` / `"session ticket"` / `"game data"` |

On `TP 03` (if the reason comes from the server) the client sets the error code
(`TICKET_REJECTED` / `DATA_MISMATCH` / `VERSION_MISMATCH`) and **does not
reconnect**; on a clean disconnect the client reconnects up to 5 attempts
(`MaximumConnectAttempts`), then ends the attempts with `PEER_CONNECT_FAILED`.

After successful verification: the peer is marked VERIFIED, APPL packets from it
are accepted; the server registers the client in the peer list, the client moves
its state to CONNECTED. An APPL packet from an unverified peer is dropped.

## 8. Game UDP protocol (channel 1)

### 8.1. Model and serialization

- **Model: deterministic lockstep.** The server and the clients simulate one and
  the same world; APPL packets carry orders/events/barriers, not the world
  state. The only exception is packets 23/54 (the authoritative unit state for
  the audit and for correction on a desync; there is no full "snapshot").
- **Framing:** the packet length = the ENet frame length; the first byte is the
  type (`0x50…0x86` = `TRANSPORT_APPL_PACKET_ID + number`). Then the fields in
  sequence, **little-endian, a raw dump of the structure memory** (without
  alignment to struct padding — written field by field through
  `operator<<`/`>>`). The only exception is `NetAddress` in NetNode: it is
  transmitted **whole** (`packet << node.address`), so `sizeof(NetAddress)` =
  8 bytes gets into the packet, including 2 trailing bytes of struct padding
  after `port` (see §8.2).
- **Scalar types:** u8/i8 — 1 byte; u16/i16 — 2; u32/i32 — 4; bool — 1 byte;
  `UnitOrderType`, `UnitOrderStateType`, `TEAM_TYPE` — 1 byte; `ResourceID`
  (the unit type) — 2 bytes; `Point` — `i16 x, i16 y`; `PathStep` —
  `i8 x, i8 y`.
- **Strings:**
  - `std::string` → `u32 len` + bytes (without NUL), the reception limit is 4096;
  - `SmartString` → `u16 len` + bytes **including the terminating NUL** (limit
    4096);
  - `std::vector<std::string>` → `u32 count` (≤1024) + elements.
- **Fixed-size arrays** (written as a raw dump): `char[30]` — 30 bytes,
  `char[4][30]` — 120 bytes, `uint16_t[4]` — 8 bytes, `ResearchTopic[8]` —
  96 bytes (an element = `i32 research_level, i32 turns_to_complete, i32
  allocation`), `uint32_t[UNIT_END=93]` — 372 bytes.
- **Addressing:** a packet has a transport recipient table (not on the wire; on
  reception the server puts the sender's address first). The client sends
  everything to the server; the recipient of an order is determined by the
  `team`/`unit_id` field inside the packet. The client recognizes the sender by
  the address table (`Remote_GetSenderTeam`).
- Validation: the team index must be < 4 (`Remote_IsValidTeamIndex`), the unit
  orders < `ORDER_COUNT_MAX`, the number of elements ≤ 1024, the strings
  ≤ 4096; otherwise the packet is marked malformed and ignored.

### 8.2. In-game lobby (after the UDP handshake)

| Step | Packet | Who | Fields |
|---|---|---|---|
| 1 | 28 | C→S broadcast | `type, node u16` (=0 from the client) |
| 2 | 44 | S→C unicast | `type, player_node u16 (of the host), game_version u32, player_name string` — the client accepts only when `game_version` is equal |
| 3 | 29 | C→S unicast | `type, node u16` (= the host's player_node from 44) |
| 4a | 47 | S→C multicast | `type, player_node u16` + the NetNode of the new client |
| 4b | 30 | S→C unicast | see below |
| 5 | 36 | C→S multicast | `type, player_node u16, player_name string` |
| 6 | 35 | C→S multicast | `type, host_node u16, player_node u16, team_slot u8 (0–3), ready bool, team_name string` |
| 7 | 33 | C→S multicast | lobby chat: `type, host_node u16, text string` ("name: text") |
| 8 | 26 | C→S multicast | `type, team u16, clan u8` |
| 9 | 32 | S→C broadcast | `type, host_node u16` — the server starts when `server_min_players` players have taken slots and all are READY |
| 10 | 05 | C→S unicast | `type, host_node u16` — every client acknowledges 32 |
| 11 | 34 | S→C multicast | `type, host_node u16` — the game start |
| — | 31 | C→S multicast | `type, node u16` — the human host has left the lobby (the clients reset the session) |

**NetNode** (in 47 and 30): `entity_id u16, address {host u32, port u16, pad u8[2]},
name char[30] (raw 30 bytes), is_host bool`. `address` is a raw C++ aggregate
`NetAddress`: `sizeof` = **8** bytes, that is, after `port` come **2 bytes of
struct padding**. Their value at the sender is undefined (uninitialized
memory), but the receiver must read them and ignore them — otherwise all the
following fields shift by 2 bytes per node. The server generates the node
identifier as `Randomizer(31991)+10` — this is **not** a UUID and not the WS
player_id.

**Packet 30** (the reply to the registration; the lobby welcome packet):

| Field | Type |
|---|---|
| type | u8 (0x6E) |
| player_node | u16 — the id issued to this client |
| host_node | u16 — the id of the host (server) node |
| team_nodes | u16[4] (a raw array, 8 bytes) |
| team_names | char[4][30] (120 bytes) |
| node_count | u32 (≤4) |
| nodes | node_count × NetNode |
| game settings | see GameSettings below |

**GameSettings** (in packets 30 and 37):

| Field | Type |
|---|---|
| mission_category | u32 (`MULTI`/`MULTI_PLAYER_SCENARIO`) |
| if MULTI: `multi_scenario_id` i32; if SCENARIO: `mission_hashes` vector\<string\> (SHA256 hashes of the mission files) | |
| world_name | char[30] |
| ini_world_index, ini_play_mode, ini_timer, ini_endturn, ini_opponent, ini_start_gold, ini_raw_resource, ini_fuel_resource, ini_gold_resource, ini_alien_derelicts, ini_victory_type, ini_victory_limit | i32 × 12 |
| is_map_changed, is_multi_scenario | char × 2 (1 byte each) |
| default_team_names | char[4][30] (120 bytes) |
| rng_seed | u32 |

### 8.3. Game start, seed and landing site selection

- **13** `S→C` (right after the lobby; in headless mode the server sends it):
  `type, team u16 (=0), rng_seed u32` — `rng_seed = time(nullptr)` of the host.
- **17** `S→C`: `type, team u16 (=0), game_state u8,` then **38 i32 fields**:
  `world, game_file_number, play_mode, all_visible, quick_build, real_time,
  log_file_debug, disable_fire, fast_movement, timer, endturn, start_gold,
  auto_save, victory_type, victory_limit,
  raw_normal_low, raw_normal_high, raw_concentrate_low,
  raw_concentrate_high, raw_concentrate_seperation, raw_concentrate_diffusion,
  fuel_normal_low, fuel_normal_high, fuel_concentrate_low,
  fuel_concentrate_high, fuel_concentrate_seperation, fuel_concentrate_diffusion,
  gold_normal_low, gold_normal_high, gold_concentrate_low,
  gold_concentrate_high, gold_concentrate_seperation, gold_concentrate_diffusion,
  mixed_resource_seperation, min_resources, max_resources, alien_seperation,
  alien_unit_value`. The receiver applies the settings to its own settings.json
  (a determinism requirement). The human host sends 37 (the same, but with
  `player_node` instead of `team=0`, and without `game_state`).
- **Landing site selection (site select) — packet 12** `C→S multicast`:

| Field | Type | Note |
|---|---|---|
| type | u8 (0x5C) | |
| team | u16 | |
| round | u8 | the re-selection round; packets of a foreign round are buffered/dropped |
| start_gold | u16 | the starting supply gold |
| team_gold | u16 | |
| unit_count | u32 | the number of pairs below |
| gold_spent_on_upgrades | u32 | |
| starting_position | Point (i16×2) | the selected landing site |
| proximity_alert_ack | u8 | |
| unit_count × | {unit_type u16 (ResourceID), cargo u16} | mission supply |

  The server/peers wait for packet 12 from **every** remote team for the current
  round; on a conflict of site proximity the round is incremented and everyone
  selects anew. Selection cancellation: **42** (`type, team u16, param u8`).
- **Unit landing — packet 14** `C→S multicast`: `type, team u16, unit_type u16,
  grid_x i32, grid_y i32` (the map cell coordinates).

### 8.4. Input: orders to units, to complexes, upgrades, turn end, chat

**08 — order to a unit** (`C→S multicast`): `type, unit_id u16` + a payload whose
format depends on the unit's *new* order (the first payload fields are the order
itself):

| Processor (orders) | Payload fields (in order) |
|---|---|
| P1: POWER_ON/OFF, EXPLODE, SENTRY, LAND, TAKE_OFF, LOAD, IDLE, HALT_BUILDING(_2), AWAIT_SCALING, AWAIT_TAPE_POSITIONING, LAY_MINE | `order u8, order_state u8, prior_order u8, prior_order_state u8, disabled_reaction_fire u8(bool)` |
| P2 (+ to P1): UNLOAD, REPAIR, RELOAD, UPGRADE | `+ parent_unit_id u16 (0 = none), experience i16` |
| P3 (+ to P2): AWAIT, MOVE, FIRE, ACTIVATE, TRANSFER, AWAIT_STEAL_UNIT, AWAIT_DISABLE_UNIT, MOVE_TO_UNIT, MOVE_TO_ATTACK | `+ move_to_grid_x i16, move_to_grid_y i16, fire_on_grid_x i16, fire_on_grid_y i16, enemy_unit_id u16 (0 = none), transfer_cargo i16, stealth_dice_roll u8` |
| P4 (+ to P3): TRANSFORM, BUILD, CLEAR, DISABLE | `+ repeat_build u8(bool), build_time u8, build_rate u16, build_count u32, build_count × unit_type u16` |
| P5 (+ to P3): NEW_ALLOCATE | `+ total_mining u8, raw_mining u8, fuel_mining u8, gold_mining u8` |
| P0: ORDER_17 | empty |

  The receiver validates `order`/`prior_order` < ORDER_COUNT_MAX and applies the
  order to the local simulation.

**38 — movement with a path**: `type, unit_id u16, order u8, order_state u8,
grid_x i16, grid_y i16, move_to_grid_x i16, move_to_grid_y i16,
group_speed u16, steps_count u16`, then:
- an air unit (exactly 1 step): `end_x i16, end_y i16, distance_x i32,
  distance_y i32, euclidean_distance i16, speed u16, move_fraction u8,
  max_velocity u8`;
- a ground unit: `steps_count × PathStep {x i8, y i8}`.
  (The receiver relocates the unit to the owner's cell — `Remote_RelocateUnit`.)

**41 — movement completion**: `type, unit_id u16, mode u8(bool),
grid_x i16, grid_y i16, speed u16, group_speed u16, shots u8, move_fraction u8`.

**50 — emergency stop**: `type, unit_id u16`.

**43 — rename**: `type, unit_id u16, name SmartString`.

**11 — order to a complex (Complex)**: `type, team u16, complex_id u16,
material i16, fuel i16, gold i16, power i16, workers i16, buildings i16`.

**53 — complex totals at turn start** (the team owner optimizes production, the
peers replicate): `type, team u16, turn i32, complex_count u16, complex_count ×
{complex_id u16, 6×i16}`.

**09 — team state** (`C→S multicast`, broadcast): `type u8 (0x59), team u16,
gold u32, gold_spent_on_upgrades u32, research_topics 96 B (8 × {research_level i32,
turns_to_complete i32, allocation i32}), team_name SmartString`. The sender is
`UpgradeMenu::CommitUpgradeChanges` (`upgrademenu.cpp:97-101`),
`ResearchMenu_OnClick_Done` (`researchmenu.cpp:558-560`), `OptionsMenu`
(`optionsmenu.cpp:558`) and the AI (`aiplayer.cpp:370/2518`); the transport is
`REMOTE_MULTICAST`. The receiver (`Remote_ReceiveNetPacket_09`, `remote.cpp:2088`)
checks the team index and assigns `gold` (`SetGold`), the absolute
`stats_gold_spent_on_upgrades` and the whole `research_topics` array, and writes
the string into `settings[menu_team_name_setting[team]]`.

The `gold`/`gold_spent_on_upgrades` fields are **absolute** values, not deltas.
In the port the packet is `Command::TeamState` (`max_types::input::Packet09TeamState`,
codec `max_net::wire::command`, bit-for-bit), applied by
`max_core::events::apply_packet_09`. The `allocation` field carries the **menu
goal** of the research (`ResearchMenu::Done`), and the receiver runs the same
`ResearchMenu_OnClick_Done` loop (`GameState::set_research_allocation`), so the
owner and the peers converge bit for bit (the gate
`max_app/tests/channel_equivalence.rs`); `research_level`/`turns_to_complete` are
informative — the loop recomputes them from the goal. In C++ the owner runs the
loop **before** sending and puts the result into the packet; the layout is the
same, and the receiver applies the goal/result identically (the loop is
idempotent for already distributed centers).

**10 — upgrade of a team unit type**: `type, team u16, unit_type u16`, then
13 `u16` values in a fixed order: `turns, hits, armor, attack, speed,
range, rounds, move_and_fire, scan, storage, ammo, attack_radius, agent_adjust`.
**20 — upgrade of a specific unit**: `type, unit_id u16` + the same 13 × u16.

**Turn end**: the client sends **06** (`type, team u16`) and the barrier **52**
(`type, team u16, counter u8` — incremented every turn; repeated every 3 s,
waiting for the others up to 30 s). The arbiter server does not send the barrier
itself: it waits for the consent of all teams (all have sent 52 with the same
counter). Then state synchronization (54) and the CRC barrier (**45**: `type, team u16,
next_turn_index u8, crc16 u16`; every owner sends the CRC of its own units; the
server compares it with its own simulation; a mismatch → **51**
`type, team u16, param u8` — "desync", the clients write desync reports).

**Chat (in game)**: **18** unicast to the addressee: `type, sender_team u16,
message SmartString`.

**Pause**: **39** (request, `type, team u16, param u8`), **40** (release, the
same), **46** (`type, team u16, state u8(bool), counter u32` — synchronization of
deferred reactions).

**Save**: **16** `type, team u16(=0), file_name SmartString, file_title
SmartString`; the name must match the pattern `save<1-3 digits>.<dta|tra|cam|hot|mlt|dmo|sce|mps>`
(otherwise it is rejected).

**Exit**: **07** `type, team u16, request_id u8, mode u8(bool)`; the recipient
replies **48** `type, team u16, request_id u8`. A disconnect without a warning:
after 30 s of barrier timeouts the team is marked ELIMINATED (the server does not
exclude it itself, but stops counting it).

### 8.5. State: audit and synchronization (a "snapshot" analogue)

**Packet23Data** — the canonical serialization of unit state (used in
23 and 54):

| Field | Type |
|---|---|
| orders | u8 |
| state | u8 |
| prior_orders | u8 |
| prior_state | u8 |
| disabled_reaction_fire | u8 (bool) |
| parent_unit_id | u16 (0 = none) |
| experience | i16 |
| move_to_grid_x, move_to_grid_y, fire_on_grid_x, fire_on_grid_y | i16 × 4 |
| enemy_unit_id | u16 (0 = none) |
| transfer_cargo | i16 |
| stealth_dice_roll | u8 |
| total_mining, raw_mining, fuel_mining, gold_mining | u8 × 4 |
| build_time | u8 |
| build_rate | u16 |
| unit_type | u16 (ResourceID) |
| unit_id | u8 |
| grid_x, grid_y | i16 × 2 |
| team | u8 |
| hits, speed | u16 × 2 |
| shots | u8 |
| storage | i16 |
| ammo | u8 |

**23** `S→C` (a desync audit, one unit at a time): `type, unit_id u16` +
Packet23Data. The client verifies against its own copy and replies **24**
`type, team u16, status u8(bool)`; on completion of the audit — **49**
`type, team u16, param u8`.

**54 — team state synchronization** (the owner sends the authoritative state of
its units on every desync check; the peers apply it on top of their world — this
is the closest "snapshot" analogue; there is no full map state):

| Field | Type |
|---|---|
| type | u8 (0x86) |
| team | u16 |
| sync_index | u8 — the check number (distinguishes rounds) |
| is_last | u8 (bool) — the last chunk of the team |
| count | u16 (≤ 32 units per chunk) |
| count × | {unit_id u16, Packet23Data} |
| if is_last: gold u32, gold_spent_on_upgrades u32, research_topics 96 B (8×{i32×3}), number_of_objects_created u16, unit_counters 372 B (93 × u32) | |

The receiver applies the differences (orders, positions, parent/target, hp,
etc.), removes the units that the owner does not have, and aligns the id
counters.

### 8.6. Barriers — summary

| Barrier | Packet | Fields | Repeat period | Wait timeout |
|---|---|---|---|---|
| Per-frame (real-time pacing) | 01 | `team u16, counter u8 (6 bits)` | every tick (~2 ms) | 30 s |
| Turn start | 00 | `team u16, counter u8` | 3 s | 30 s |
| Turn end | 52 | `team u16, counter u8` | 3 s | 30 s |
| CRC/desync | 45 | `team u16, next_turn_index u8, crc16 u16` | 3 s | 30 s |
| State synchronization | 54 | `team u16, sync_index u8, …` | 3 s | 30 s |
| Complex totals (turn start) | 53 | `team u16, turn i32, …` | — | 30 s |

The arbiter server does not take part in the barriers as a team: it waits until
**all** remote teams send the same counter value, strictly greater than the
value of the previous completed barrier (`Remote_ServerWaitBarrier`). The server
does not wait for the per-frame barrier at all (it runs on its own game timer).

## 9. Reconnect / SNAP

In fact: **there is no SNAP packet in the protocol**, and the C++ reference does
not implement in-game reconnect: `game_manager.cpp` does not contain
`HandleClientDisconnect`, the server does not keep a per-client snapshot and
does not send it on a repeated `TP 00`. A transport disconnect is carried
without losing the match, since the lockstep barriers do not let the match run
ahead without the team of the returned client.

### 9.1 What the Rust client does (`max_net/session.rs`, `max_app/net.rs`)

1. `SessionEvent::Disconnected` → `ReconnectPolicy` (`--reconnect-attempts`,
   `--reconnect-timeout`): a new ENet connect + `TP 00` **with the same ticket
   and the same `data_hash`** with which the server has already accepted the
   client. Horizon `JoinGame` is not called again; the lobby 28–34 is not
   repeated.
2. The state is not reset. This is correct for lockstep: while the client was
   offline, the peers/server waited for its barrier (00/52/54/45), so the local
   `turn_counter`, the indices and the units are the continuation point.
3. After `TP 00` the client immediately publishes **resume-54** — the full state
   of **its own** team (`state_sync_for`, the last completed `sync_index`, the
   units + the tail of the economy/counters). The server and the peers apply it
   as authoritative (`Remote_ReceiveNetPacket_54`); the oncoming 54 of the peers
   correct the remote teams at the returned client. The barrier packet of the
   current phase is re-sent by the regular 3-second tracker; after 52/54/45 the
   turn continues, `turn_counter` and `state_checksum` must match.
4. `reconnect_pending_state=false` in the final report means that the session was
   **continued**, and not only that the transport was restored.

### 9.2 Limits (important)

- **No full SNAP.** 54 contains only the units/gold/research/id counters of
  **one team**. The map, the complex buildings, the production queue and the
  missed orders 38/08 are not retransmitted as a separate snapshot. 53 restores
  the complex totals at the nearest turn start, 54 — the units and the economy.
- **One's own team is authoritative.** Resume-54 may roll back on the
  server/peers the changes of its own team that they managed to apply from the
  missed orders. This is a consequence of the "the owner dictates the state of
  its units" contract; the lost orders of **another** team are not reproduced,
  and their visible effect is removed by the 54 correction.
- **A window of ~30 s.** After `REMOTE_RESPONSE_TIMEOUT` the C++ peers mark the
  team `ELIMINATED` and stop waiting for its barriers; then 54 from the returned
  client is no longer accepted. The Rust peers do not exclude the team and wait
  longer, but for a mixed session with C++ the window is limited to 30 s.
- **A disconnect in the lobby** is not recovered: the server is no longer in
  `Remote_GameState=1`; the client ends the run with diagnostics. This is not an
  in-game reconnect.
- **No spectator.** There is no `TEAM_TYPE_SPECTATOR` type (`enums.hpp:164-168`),
  `Remote_SetupPlayers` requires `GameManager_PlayerTeam = player_team`, the
  lobby hands out only 4 team slots, and a late join does not get a snapshot. A
  client without a team will either take someone else's/computer slot or be
  unable to initialize the world. Server changes are needed (`team=-1`, a
  separate spectator flag, relaying 54/53 to the observer) — without them the
  item is not implementable.

### 9.3 How it was verified

- `max_app/src/net.rs::three_clients_survive_disconnect_and_converge_via_state_sync`
  — three clients, a mock relay: B is disconnected, A/C change the copy of its
  unit, after the return B publishes 54, A/C accept, the oncoming 54 corrects B;
  52/54/45 converge, the CRC and `turn_counter` match.
- `resume_state_sync_publishes_the_last_completed_index` — the index/composition
  of 54.
- The live `max-brh-cicd/scripts/live-smoke-3.sh` (3 clients × N, relay,
  00/52/54/45, CRC) and `live-smoke-mixed.sh` (Rust×2 + a C++ desync detector; a
  headless C++ client is unavailable — see §12).

## 10. Contract verification

**A smoke run through Horizon + headless (Docker or locally):**

1. Build/run Horizon (see `max-brh-server/README.Docker.md`,
   `Dockerfile`, `compose.yaml`). By default it listens for WS on `0.0.0.0:8081`,
   loads the `max_admin` and `max_lobby` plugins, reads `config.toml` (the `[max]`
   section: the path to the headless binary, `template_dir`, the port range, the
   secrets).
2. The WS driver: `python build/horizon-smoke.py create <name> [world]
   [min_players]`, `python build/horizon-smoke.py list`, `python build/
   horizon-smoke.py join <game_id> [password]` — prints the JSON replies
   (`game_created`, `game_list`, `game_joined`). The admin driver:
   `python build/horizon-admin.py`. An example of a successful run —
   `max-brh-server/horizon-smoke.log`.
3. Take `port` and `ticket` from `game_joined`, connect ENet to
   `<host>:<port>` and perform §7 + §8.2. Success markers in the headless logs
   (`sessions/<uuid>/ai_log.txt`, `stdout.txt`): `SERVER: entry`, the client's
   entry (packets 28/44/29/30/35/32/05/34), `Main game loop`.
4. GUI client automation (optional): `build/horizon-smoke-driver.ps1`
   (one client through the join screen), `build/horizon-pairtest.ps1` (two
   clients, turns up to N), `build/horizon-turns.ps1`, `build/server-pairtest.ps1`,
   `build/server-disconnecttest.ps1`, `build/server-aitest.ps1`.
5. Negative checks: a wrong `ticket` → `TP 03` reason 2 ("session
   ticket"), the client shows "The server rejected the session ticket";
   a wrong version → reason 1; foreign `MAX.RES/PATCHES.RES` → reason 3.
6. The Rust gate test: `max_session` (crates/max_session/src/lib.rs) launches a
   real headless when `MAX_SESSION_TEST_EXE` is set and waits for `ai_log.txt`
   up to 60 s.

**max_net self-check:** implement the ENet handshake (§7) and the lobby (§8.2) and
run them against a working headless; then the full scenario up to the first turn
(packets 12/14/08/52/45) and verify that `ai_log.txt` of the server contains no
"Desync check failed" and that no `desync-*.txt` has appeared.

## 11. Notes for max_net

- **Byte order:** the whole UDP protocol is little-endian (raw dumps of fields;
  on x86/x86-64 this coincides with the native one). There are no conversions in
  the code — max_net on any host must write LE explicitly.
- **No length prefix at the game level:** the length = the size of the ENet
  frame; parse strictly sequentially, any read past the end = malformed (C++
  marks the packet and ignores it). Strings: `std::string` — a u32 length without
  NUL, `SmartString` — a u16 length **with** NUL; distinguishing them is
  mandatory (in packets 33/35/36/44 — `std::string`; in 09/16/18/43 —
  `SmartString`).
- **ENet is mandatory, and specifically 1.3.18-compatible:** the handshake
  verifies `enet_version == 0x010312`. renet/WebRTC-like is not suitable.
  Channels: 0 — control, 1 — game; everything RELIABLE. MTU/packet: ≤ 1440 bytes
  — large data (the team state in 54) is split into chunks of 32 units.
- **Versions and data:** `game_version` (a u32 from the build), `protocol_version`
  (0x0004), `data_hash` (SHA256(MAX.RES)‖SHA256(PATCHES.RES), hex) must
  match — otherwise a hard rejection. max_net needs the same data files as the
  server; compute the hash once at startup.
- **Ticket:** the `ticket` field of the TP 00 packet is sent only by the client;
  the server replies with an empty string. An open session — the ticket `""`.
  Do not parse a signed ticket rigidly: the format `v1.<uuid>.<uuid>.<unix>.<64hex>`
  (TTL 24 h); it is enough for the client to store the string whole and forward
  it.
- **Security:** (a) the ticket goes in plain text over UDP — the channel to the
  headless must be trusted (VPN/local network); (b) the password of a protected
  game is the ticket — do not log it; (c) `game_joined.host` is currently
  hardcoded to `127.0.0.1` — for a remote server take the host from the address
  of the Horizon connection/config, and the port from the reply; (d) the ticket
  has no replay protection (only a TTL); (e) the admin token is
  HMAC-SHA256(secret, "max-admin") in hex; without the secret the admin console
  is unavailable.
- **Star and relay:** the client sends all packets to the server (the transport
  clears the address table at the client). The server relays game packets to all
  other verified peers (`TransportUdpDefault_RelayApplPacket`), does not echo
  them to the sender and does not relay lobby packets. Verified by
  `live-smoke.sh` (2 clients) and `live-smoke-3.sh` (3 clients).
- **Barriers:** after an order wait for the corresponding barrier/acknowledgement;
  repeat one's own barrier packets every 3 s; do not wait for one's own barrier
  packet from the server (the arbiter does not send them); the timeouts are 30 s
  — after them the team drops out.
- **Identifiers:** team ∈ [0,4); the node `entity_id` — a u16 from the server;
  the unit `unit_id` — u16; the Horizon `player_id` (UUID) appears nowhere in the
  UDP protocol.
- **Client determinism:** max_net must apply orders in the same order and in the
  same way as the C++ client, otherwise — a CRC desync (45/51). CRC verification
  is the best integration oracle.
- **Session crashes:** the headless may exit with an error or restart (watchdog):
  the port is preserved, but the game state starts anew (a new session) — the
  client must stay operational on a disconnect and go through §8.2 again.
- **Timings of the reference client:** the ENet service tick 10 ms; the per-frame
  barrier ~2 ms (a 24 FPS tick); the barrier repeats 3 s; the wait indicator —
  from 3 s; the barrier timeout 30 s; the WS request timeout (C++ client) 5 s.

## 12. Open questions

1. **Server relay (multiplayer through headless) — implemented.**
   `TransportUdpDefault_RelayApplPacket` forwards game packets to all
   verified peers except the sender, and does not relay lobby 05/26/28..37/44/47.
   Verified by `live-smoke.sh` (2×N) and `live-smoke-3.sh` (3×N: each client
   sees the 00 of the two other teams, the CRC converges).
2. **`game_joined.host` is hardcoded to `127.0.0.1`** in `max_lobby` — a
   solution is needed for remote servers (the address from the config/request
   header).
3. **In-game reconnect — partial, without SNAP.** The transport + resume-54 and
   the continuation of barriers are implemented (§9.1). There is no full
   map/economy snapshot and no replay of the missed orders; after 30 s the C++
   client marks the team ELIMINATED. An "ideal" reconnect needs a new SNAP
   packet (a full `GameState`/snapshot of all teams) or a server relay buffer for
   the duration of the disconnect.
4. **No lobby pushes:** the game list is static until the next `list_games`;
   the GORC replication of sessions from the plan is not implemented.
   A related problem: **there is no headless C++ client** (`src/main.cpp` only
   supports `--server`; the GUI client requires X11 and a manual menu), so a
   mixed Rust+C++ session is not automated for now and is verified through the
   C++ server as a desync oracle (`live-smoke-mixed.sh`, PARTIAL PASS).
5. **The `Complex` format in 11/53** is documented from the code (id + 6×i16), but
   the semantics of the "totals" (material/fuel/gold/power/workers/buildings)
   and the receiver's validation are the game logic of `teamunits.cpp`; for
   construction orders max_net must reproduce it exactly (otherwise a desync).
6. **Packet 17 — 38 i32 fields without a schema version:** adding/rearranging a
   field in C++ breaks compatibility without a warning; the constants
   `RESEARCH_TOPIC_COUNT=8`, `UNIT_END=93` are not on the wire — they are fixed by
   the array sizes.
7. **The `GAME_VERSION` of a specific build** is not fixed in the repo (the
   CMake cache); max_net needs the value from the built server.
8. **The default port differs:** the code — 32000–32100, the shipped
   `config.toml` — 31554–31600; the manual launch default is 31554.
9. **The legacy ticket = the password in plain text** in the WS reply and the
   session's `settings.json`; signed tickets are enabled only with
   `MAX_SESSION_SECRET`.
10. **The Horizon bitcode mode** (zstd/lz4, event table) is not needed for max_net
    (JSON is enough), but enabling it would require the exact version of the
    `bitcode` crate and the compression dictionary.
11. **One client per team?** Packet 35 allows taking a slot only if it is free;
    the behaviour on a repeated 35 from the same player is slot re-selection
    (not verified on two clients of one team).
