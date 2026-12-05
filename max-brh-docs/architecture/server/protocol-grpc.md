# Horizon protocol: lobby/admin over gRPC + protobuf

> Version: v1 (schema draft) · Status: DESIGNED, implementation — next stage.
> Source of truth: [`max-brh-server/proto/`](../max-brh-server/proto/) —
> `horizon.proto` (service) + `types.proto` (shared types).
> Base contract (WS JSON): [protocol.md](../client/protocol.md).

## 1. Goal

Today clients talk to Horizon (max-brh-server) over **WebSocket + JSON**
(`max-brh-docs/protocol.md` §5). Per PLAN v6.0 the lobby and the admin console
move to **gRPC + protobuf**:

- **binary encoding and typing** — no manual JSON parsing, no mismatches
  "the code writes one thing, the client reads another";
- **`.proto` as the single source of truth** — the server (Rust), the clients
  (C++, any language), the documentation and the tests are generated from one
  contract;
- **the game session (UDP/ENet) stays unchanged** — tickets, ports and the
  `TP 00`/`TP 03` handshakes do not change, `.proto` only *describes* them
  (the `Ticket` type), it does not replace them.

This document records the schema decisions and their correspondence to the old
WS contract.

## 2. Schema structure

The package is **`horizon.v1`**, two files:

| File | Contents |
|---|---|
| [`types.proto`](../max-brh-server/proto/types.proto) | Shared types: `GameStatus`, `GameInfo`, `AdminSession`, `SessionStatusInfo`, `Ticket`, `TicketKind`, `Error` |
| [`horizon.proto`](../max-brh-server/proto/horizon.proto) | The `Horizon` service + all `*Request`/`*Response` |

The split (rather than one file) was chosen because `types.proto` is reusable by
future Horizon services (metrics, chat bridge, GORC events for the lobby)
without copying, while `horizon.proto` stays short and readable as a table of
contents of the protocol. Both files share one package — the code is generated
into one module (`horizon::v1` in Rust, `horizon::v1::` in C++).

There are **no** dependencies on `google/protobuf/*.proto` (well-known types):
the schema compiles with a bare `protoc` without include paths (see
[`proto/README.md`](../max-brh-server/proto/README.md)).

## 3. Service and methods

One service `Horizon`, ten methods — exactly one for each WS "request→response"
pair. A method **replaces** the `{namespace, event}` pair and the response's
`event` field: the RPC name *is* the event.

| # | RPC | WS equivalent | Request | Response |
|---|---|---|---|---|
| 1 | `Hello` | `{"type":"hello"}` | `protocol_version`, `client`, `dictionary_id?` | `protocol_version`, `format`, `compression`, `dictionary_id?` |
| 2 | `ListGames` | `max_lobby:list_games` | `{}` | `games: GameInfo[]` |
| 3 | `CreateGame` | `max_lobby:create_game` | `name? world? timer? endturn? play_mode? start_gold? victory_type? victory_limit? min_players? password?` | `game: GameInfo`, `ticket: Ticket` |
| 4 | `JoinGame` | `max_lobby:join_game` | `game_id`, `password?` | `game_id`, `host`, `port`, `ticket: Ticket` |
| 5 | `AdminListSessions` | `max_admin:list_sessions` | `admin_token?` | `sessions: AdminSession[]` |
| 6 | `AdminSessionStatus` | `max_admin:session_status` | `game_id`, `admin_token?` | `game_id`, `status: {state}` |
| 7 | `AdminSessionStop` | `max_admin:stop_session` | `game_id`, `admin_token?` | `game_id`, `ok`, `error?` |
| 8 | `AdminSessionRestart` | `max_admin:restart_session` | `game_id`, `admin_token?` | `game_id`, `ok`, `new_game_id?`, `port?`, `error?` |
| 9 | `AdminSessionStart` | `max_admin:start_session` | `admin_token?`, `port?`, the same game options as in `CreateGameRequest` | `game_id?`, `port?`, `ok`, `error?` |
| 10 | `Ping` | `system:ping` | `payload?` (bytes) | `timestamp`, `message:"pong"` |

All methods are **unary** — the rationale is in §4.1.

## 4. Key decisions

### 4.1. Unary vs streaming

**Decision: in v1 all methods are unary.** The game list is returned as a
**snapshot** in `ListGames`; there is no separate `ListGamesStream`.

Rationale:

1. **Parity with the current contract.** The WS lobby today is strictly
   request/response: "there are no pushes: the lobby is request/response only
   (freshness — a repeated `list_games`)" (`protocol.md` §5.1). A unary snapshot
   reproduces this 1:1; streaming would be a *semantic change*, not a transport
   replacement.
2. **Data scale.** The lobby registry holds dozens of entries, each ~150 bytes.
   A snapshot fits into one frame; polling every 2–5 seconds is negligible in
   load. Server-streaming saves nothing substantial, yet it forces the server to
   keep an open stream and state for **every** idle client, and in Horizon
   `max_connections` is counted in thousands — this is a noticeable cost.
3. **Client simplicity.** Unary is the simplest and most portable gRPC pattern
   (grpc++, tonic, grpc-web, any load-balancer). For the project's C++ client
   this is an important factor.
4. **Reversibility.** Adding `rpc ListGamesStream(...) returns (stream
   GameInfo)` to `horizon.v1` (or a v1.1 service) is possible **without any
   changes** to the existing methods — gRPC explicitly allows it. Besides,
   Horizon already has GORC subscriptions (`gorc:*`): if live lobby updates are
   needed, they are better built on those rather than duplicated in the lobby
   service.

### 4.2. Error model: standard gRPC statuses + inline `Error`

**The decision is a hybrid that mirrors the two-layer nature of the WS
contract:**

1. **The main channel is the standard gRPC status (code + message).** All errors
   that WS returned as `error` / `admin_error` frames become gRPC statuses:
   `status.message` carries the **exact text** of the old `error` field,
   `status.code` — a machine-readable category. The client gets both in every
   frame, without checking "whether there is an error field in the response".
2. **`horizon.v1.Error` — only where WS returned an error *inline*** inside a
   normal response: `session_stopped.ok:false.error`,
   `session_restarted…`, `session_started…`. In these three responses the
   `ok`/`error` fields are preserved (JSON keys verbatim), so that admin tooling
   that reads `ok` works unchanged. `Error` = `{code: gRPC code int32,
   legacy_close_code: 4000–4008 or 0, message: string}`.

Why **not** a custom enum instead of gRPC statuses:

- the whole ecosystem understands the statuses: `grpcurl`, interceptors,
  retries, health-checks, grpc-web — they would not see a custom enum in a
  response field, and the client would have to check errors in two places;
- transport errors (a connection break, a deadline) still arrive as a status in
  gRPC — one error channel is inevitable, two channels only complicate
  diagnostics.

Detailed mapping tables — in §6.

### 4.3. Versioning: `horizon.v1`

- The contract version is baked into the **package** (`horizon.v1`), as is
  customary in the protobuf world. The `protocol_version` field remains only in
  `Hello` (parity with the WS handshake): the server verifies it as before and
  returns `FAILED_PRECONDITION` on a mismatch.
- Compatibility rules **inside** v1 (recorded by a comment in `types.proto`):
  - field numbers and service/method names are not changed and not reused;
  - new fields — by addition only (a new number, `optional`/default value);
    proto3 preserves and ignores unknown fields, so an old client stays
    compatible with a new server and vice versa;
  - new enum values — by addition only; new methods — by addition only;
  - a **breaking** change ⇒ a new package `horizon.v2` and parallel registration
    of the service during the transition (the same technique as with WS, §4.4).

### 4.4. Backward compatibility: WS and gRPC running in parallel

**The decision: WS (port 8081, as today) and gRPC (a new port, 8082 by default)
run simultaneously** for the whole transition period; WS is switched off by a
configuration flag after the clients migrate (rather than on the release day).

- The gRPC service is a thin adapter **on top of the same** `max_lobby` /
  `max_admin` / `max_session` / `max_auth`: the business logic, the game
  registry, the session manager and the secrets are shared, only serialization
  differs. Today each plugin keeps its own `SessionManager`; when implementing
  the gRPC adapter, the plugin state should be moved into a shared handle so
  that WS and gRPC see the same game registry (otherwise `ListGames` and the WS
  `list_games` will diverge). This is an implementation refactoring, not a
  schema change.
- Configuration (proposal): a `[server.grpc]` section in `config.toml`:
  `enabled = true`, `bind_address = "0.0.0.0:8082"`, TLS keys optional (as in
  `[server.websocket]`). The old `[server]`/`[max]` does not change.
- WS clients (the current max_net version, `horizon-smoke.py`) do not notice
  the changes until their own migration.

### 4.5. Field names and types: parity with the JSON keys

- **.proto field names = JSON keys** wherever the key exists: `game_id`,
  `name`, `world`, `status`, `port`, `players`, `min_players`,
  `password_protected`, `state`, `dir`, `ok`, `error`, `new_game_id`,
  `timestamp`, `message`, `protocol_version`, `client`, `dictionary_id`, `host`,
  `ticket`, `admin_token`, `password`. The exceptions are deliberate:
  - the `event` field of responses — not carried over, its role is played by the
    RPC name;
  - the request envelope `{namespace, event, data}` — not carried over, `data`
    becomes the body of the request message;
  - `ticket` — a string → the `Ticket` message (`.value` = the string), see
    §4.6.
- **Mismatches between JSON types and programming-language types are documented
  in the schema:**
  - `u16` (ports, version) → `uint32`: protobuf has no 16-bit integers, the
    server validates ≤ 65535 (comments in .proto);
  - `i64` (`world`, `timer`, …) → `int64` as in the Rust structures;
  - `players` (usize) → `uint32`;
  - UUID → `string` (lower case, with hyphens). `bytes` (16 bytes) would be more
    compact, but it would break parity and readability; if desired, this is a
    separate v2 optimization;
  - states → `enum GameStatus` with the values `STARTING/RUNNING/EXITED/
    STOPPED/UNKNOWN` (+ the proto3-mandatory zero value
    `GAME_STATUS_UNSPECIFIED`, which the server does not send). The "incorrect"
    zero element is a consequence of proto3 requirements; for C++/Rust it is not
    a problem, and for the JSON gateway a string mapping is enough.
- **A deliberately preserved WS asymmetry:** the lobby calls the status `status`
  (`GameInfo.status`), the admin console calls it `state` (`AdminSession.state`).
  The fields in .proto repeat the keys of the corresponding WS frames, so that
  the mapping is mechanical and searchable (`grep`) in both code bases.
- **`hello_ack`**: `format` is always `"protobuf"`, `compression` is the message
  compression negotiated by gRPC (`"none"`, `"gzip"`, `"zstd"`, …);
  `dictionary_id` is always unset. The fields are kept for key parity; their
  real role on the gRPC transport is an indicator that the client speaks over
  gRPC.

### 4.6. Ticket and `host`

- **`Ticket`** (in `types.proto`): `value` — the exact string for the ENet
  handshake `TP 00`; `kind` (`LEGACY`/`SIGNED`); for a signed ticket,
  additionally the parsed `session_id`, `player_id`, `expires_at_unix`. Both
  formats from `protocol.md` §6 are preserved verbatim: legacy (`""` for open
  games, the password for protected ones) and
  `v1.<session_id>.<player_id>.<unix_expiry>.<hex_hmac>`
  (TTL 24 h, constant-time verification in `max_auth`). The schema changes
  nothing in the cryptography — it only types what is already on the wire.
- **`host` is a separate `JoinGameResponse.host` field; its value can be
  corrected without a schema change.** Today the code hard-codes `127.0.0.1`
  (`protocol.md` §12); the field was fixed in the contract exactly so that it
  could later be filled from the configuration (the published server address)
  without breaking client compatibility.

## 5. JSON ↔ proto correspondence table

Legend: `opt` = proto3 `optional` (presence is tracked, like `Option<T>` in
Rust). "—" = the field is absent from the contract.

### 5.1. hello / hello_ack

| WS JSON | Proto (`HelloRequest`) |
|---|---|
| `protocol_version` (u16) | `uint32 protocol_version = 1` |
| `client` (string?) | `string client = 2` |
| `dictionary_id` (u32?) | `optional uint32 dictionary_id = 3` |

| WS JSON | Proto (`HelloAck`) |
|---|---|
| `type: "hello_ack"` | — (RPC name `Hello`) |
| `protocol_version` | `uint32 protocol_version = 1` |
| `format: "json"` | `string format = 2` = always `"protobuf"` |
| `compression` | `string compression = 3` = gRPC channel compression |
| `dictionary_id?` | `optional uint32 dictionary_id = 4` (always unset) |

### 5.2. game_list / game_created.game → `GameInfo`

| WS JSON | Proto (`GameInfo`) |
|---|---|
| `id` (UUID string) | `string id = 1` |
| `name` | `string name = 2` |
| `world` (i64) | `int64 world = 3` |
| `status` ("starting"\|…) | `GameStatus status = 4` |
| `port` (u16) | `uint32 port = 5` (≤ 65535) |
| `players` | `uint32 players = 6` |
| `min_players` (u32) | `uint32 min_players = 7` |
| `password_protected` | `bool password_protected = 8` |

### 5.3. create_game → `CreateGameRequest` / `CreateGameResponse`

| WS `data` | Proto |
|---|---|
| `name?` | `opt string name = 1` |
| `world?` (i64) | `opt int64 world = 2` |
| `timer?` (i64) | `opt int64 timer = 3` |
| `endturn?` (i64) | `opt int64 endturn = 4` |
| `play_mode?` (i64) | `opt int64 play_mode = 5` |
| `start_gold?` (i64) | `opt int64 start_gold = 6` |
| `victory_type?` (i64) | `opt int64 victory_type = 7` |
| `victory_limit?` (i64) | `opt int64 victory_limit = 8` |
| `min_players?` (u32) | `opt uint32 min_players = 9` |
| `password?` | `opt string password = 10` |

| WS response | Proto (`CreateGameResponse`) |
|---|---|
| `event: "game_created"` | — (RPC name) |
| `game: {…}` | `GameInfo game = 1` |
| `ticket: "<…>"` | `Ticket ticket = 2` (the string in `ticket.value`) |

### 5.4. join_game → `JoinGameRequest` / `JoinGameResponse`

| WS `data` | Proto |
|---|---|
| `game_id` | `string game_id = 1` |
| `password?` | `opt string password = 2` |

| WS response | Proto (`JoinGameResponse`) |
|---|---|
| `event: "game_joined"` | — (RPC name) |
| `game_id` | `string game_id = 1` |
| `host` (currently "127.0.0.1") | `string host = 2` |
| `port` (u16) | `uint32 port = 3` |
| `ticket: "<…>"` | `Ticket ticket = 4` |

### 5.5. sessions_listed / session_status / stop / restart / start

| WS | Proto |
|---|---|
| `data: {}` / `admin_token?` | `AdminListSessionsRequest { opt string admin_token = 1; }` |
| response `sessions: [{…}]` | `AdminListSessionsResponse { repeated AdminSession sessions = 1; }` |
| entry `{game_id, name, port, state, dir}` | `AdminSession { string game_id=1; string name=2; uint32 port=3; GameStatus state=4; string dir=5; }` |

| WS | Proto |
|---|---|
| `data: {game_id, admin_token?}` | `AdminSessionStatusRequest/AdminSessionStopRequest/AdminSessionRestartRequest { string game_id=1; opt string admin_token=2; }` |
| `{game_id, status:{state}}` | `AdminSessionStatusResponse { string game_id=1; SessionStatusInfo status=2; }` (`state` inside) |
| `{game_id, ok, error?}` | `AdminSessionStopResponse { string game_id=1; bool ok=2; opt Error error=3; }` |
| `{game_id, ok, new_game_id?, port?, error?}` | `AdminSessionRestartResponse { string game_id=1; bool ok=2; opt string new_game_id=3; opt uint32 port=4; opt Error error=5; }` |
| `data: {admin_token?, port?, name?, world?, …}` | `AdminSessionStartRequest { opt string admin_token=1; opt uint32 port=2; opt string name=3; opt int64 world=4; opt int64 timer=5; opt int64 endturn=6; opt int64 play_mode=7; opt int64 start_gold=8; opt int64 victory_type=9; opt int64 victory_limit=10; opt uint32 min_players=11; }` |
| success `{game_id, port}` / failure `{ok:false, error}` | `AdminSessionStartResponse { opt string game_id=1; opt uint32 port=2; bool ok=3; opt Error error=4; }` — success sets `ok=true` explicitly (the WS success frame has no `ok`) |

### 5.6. ping

| WS | Proto |
|---|---|
| `data`: any JSON | `PingRequest { opt bytes payload = 1; }` (raw bytes, not interpreted) |
| `{timestamp (u64 ms), message:"pong"}` | `PingResponse { uint64 timestamp = 1; string message = 2; }` |

## 6. Error model: mapping tables

### 6.1. `error` / `admin_error` texts → gRPC code

`status.message` = the old text verbatim (tools that grep logs/responses by
text will keep working).

| Old text (WS) | gRPC code | Comment |
|---|---|---|
| `max_lobby is not configured` | `UNAVAILABLE` (14) | the service is not started (no `MAX_SERVER_EXE`/`MAX_TEMPLATE_DIR`) |
| `game not found` (lobby: not a UUID / not in the registry) | `NOT_FOUND` (5) | |
| `invalid password` | `PERMISSION_DENIED` (7) | the password of a protected game did not match |
| `game is not running (status: …)` / `game is not running` | `FAILED_PRECONDITION` (9) | join only into `Running` |
| `a network game needs at least 2 players` | `INVALID_ARGUMENT` (3) | |
| process start errors (except the port), e.g. a spawn failure | `INTERNAL` (13) / `UNAVAILABLE` (14) | depending on where the error occurs |
| `no free UDP port left in the configured range` | `RESOURCE_EXHAUSTED` (8) | |
| `max_admin is not configured` | `UNAVAILABLE` (14) | |
| `admin authorization is disabled: no admin_secret is configured` | `UNAUTHENTICATED` (16) | fail-closed |
| `missing admin_token` | `UNAUTHENTICATED` (16) | |
| `invalid admin_token` | `UNAUTHENTICATED` (16) | wrong credentials |
| `invalid max_admin:<event> payload: …` | `INVALID_ARGUMENT` (3) | |
| `invalid game_id …: expected a UUID` (admin) | `INVALID_ARGUMENT` (3) | |
| `requested port … is outside the configured MAX_PORT_RANGE …` | `INVALID_ARGUMENT` (3) | (in WS this is `admin_error`) |
| `port … is already used by session …` | `ALREADY_EXISTS` (6) / `INVALID_ARGUMENT` (3) | proposal: `ALREADY_EXISTS`; if 1:1 with the old frame matters — see below |

**Inline responses are preserved** only for `ok:false` in
`AdminSessionStopResponse` / `AdminSessionRestartResponse` /
`AdminSessionStartResponse`: there `Error { code, legacy_close_code=0,
message }` is filled in — exactly the old `{ok:false, error:"…"}` pair plus a
code.

### 6.2. WS close codes 4000–4008 → gRPC

These are **connection**-level codes; their analogue in gRPC is the HTTP/2
transport (GOAWAY, trailers) and statuses. The table is needed by
gateways/adapters so that old client code that understands 4000–4008 gets the
same behavior:

| WS close | Reason (old) | gRPC equivalent |
|---|---|---|
| 4000 | protocol version not supported | `FAILED_PRECONDITION` (9) — in the `Hello` response |
| 4001 | frames do not match the listener's settings | `INTERNAL` (13) — invalid server configuration |
| 4002 | compression dictionary mismatch | `FAILED_PRECONDITION` (9) — in the `Hello` response |
| 4003 | too many invalid frames | `ABORTED` (10) — the transport breaks the connection |
| 4004 | message too large | `RESOURCE_EXHAUSTED` (8) — gRPC itself limits the message size |
| 4005 | kicked by server | `PERMISSION_DENIED` (7) |
| 4006 | idle timeout | `DEADLINE_EXCEEDED` (4) — gRPC keepalive/timeouts |
| 4007 | server full | `RESOURCE_EXHAUSTED` (8) / `UNAVAILABLE` (14) |
| 4008 | client not reading fast enough | `RESOURCE_EXHAUSTED` (8) — HTTP/2 flow control |

gRPC has no direct analogue of "closing the connection with a code"; at the
application level these conditions are translated into the statuses above, and
the break itself (if needed) is made by the transport.

## 7. Examples: JSON ↔ proto

### 7.1. hello

```json
{"type":"hello","protocol_version":1,"client":"max_net/0.1","dictionary_id":null}
```

```proto
HelloRequest { protocol_version: 1  client: "max_net/0.1" }
HelloAck     { protocol_version: 1  format: "protobuf"  compression: "none" }
```

### 7.2. list_games

```json
{"event":"game_list","games":[{"id":"5e2f9f3a-8b4d-4c1e-9a7b-2d0e6f8a1c3b",
  "name":"Friday 2v2","world":3,"status":"running","port":31554,
  "players":2,"min_players":4,"password_protected":false}]}
```

```proto
ListGamesResponse {
  games: [ GameInfo { id: "5e2f9f3a-8b4d-4c1e-9a7b-2d0e6f8a1c3b"
                      name: "Friday 2v2"  world: 3  status: RUNNING
                      port: 31554  players: 2  min_players: 4
                      password_protected: false } ]
}
```

### 7.3. create_game (a protected game)

```json
// request: {"namespace":"max_lobby","event":"create_game",
//          "data":{"name":"2v2","world":3,"password":"sesame"}}
{"event":"game_created","game":{/* GameInfo, see 7.2 */},
 "ticket":"sesame"}
```

```proto
CreateGameRequest  { name: "2v2"  world: 3  password: "sesame" }
CreateGameResponse { game: GameInfo{...}
                     ticket: Ticket { value: "sesame"  kind: LEGACY } }
```

### 7.4. join_game (a signed ticket, `MAX_SESSION_SECRET` is configured)

```json
{"event":"game_joined",
 "game_id":"5e2f9f3a-8b4d-4c1e-9a7b-2d0e6f8a1c3b",
 "host":"127.0.0.1","port":31554,
 "ticket":"v1.5e2f9f3a-8b4d-4c1e-9a7b-2d0e6f8a1c3b.7d0f1a2b-3c4d-4e5f-8a9b-0c1d2e3f4a5b.1772341200.0a1b…ff"}
```

```proto
JoinGameResponse {
  game_id: "5e2f9f3a-8b4d-4c1e-9a7b-2d0e6f8a1c3b"
  host: "127.0.0.1"  port: 31554
  ticket: Ticket {
    value: "v1.5e2f9f3a-….0a1b…ff"
    session_id: "5e2f9f3a-8b4d-4c1e-9a7b-2d0e6f8a1c3b"
    player_id: "7d0f1a2b-3c4d-4e5f-8a9b-0c1d2e3f4a5b"
    expires_at_unix: 1772341200
    kind: SIGNED
  }
}
```

### 7.5. Errors

A lobby error (WS: `{"event":"error","error":"invalid password"}`):

```proto
// not a "response" but a gRPC status:
//   code    = PERMISSION_DENIED (7)
//   message = "invalid password"
```

The admin operation failed (WS: `{"event":"session_started","ok":false,
"error":"no free UDP port left in the configured range"}`):

```proto
AdminSessionStartResponse {
  ok: false
  error: Error { code: 8 /* RESOURCE_EXHAUSTED */
                 legacy_close_code: 0
                 message: "no free UDP port left in the configured range" }
}
```

The admin is not authorized (WS: `{"event":"admin_error","error":"invalid
admin_token"}`):

```proto
// gRPC status: code = UNAUTHENTICATED (16), message = "invalid admin_token"
```

## 8. Transition plan (backward compatibility)

| Phase | Content | Compatibility impact |
|---|---|---|
| 0 (done by this document) | `.proto` + README + this document | nothing |
| 1 | Server: a `tonic` service `Horizon` in the `horizon` crate — an adapter over `max_lobby`/`max_admin`/`max_session`/`max_auth`; a shared plugin state handle (WS and gRPC see one registry); `[server.grpc]` in `config.toml`, port 8082; grpc reflection and a health service (`grpc.health.v1.Health`) for tooling | none: WS keeps its previous behavior |
| 2 | Pilot: `horizon-smoke.py`/`grpcurl` check both transports, responses compared 1:1 | none |
| 3 | Clients (max_net and others) move to gRPC; WS stays enabled | none until the flag day |
| 4 | Flag day: the WS listener is switched off by a flag; removal if necessary | old WS clients |

Notes:

- tickets and the UDP part do not change at any phase — gRPC returns the same
  `host`/`port`/`ticket.value` as WS;
- grpc-web (browser admin consoles) is supported by a tonic-web/Envoy proxy
  without changing `.proto`;
- `Hello` is optional in gRPC too — the server must answer any method without a
  preliminary `Hello` (just as WS accepts the first event without hello).

## 9. Open questions

1. **`host`**: the published server address (config) instead of `127.0.0.1` —
   decided in phase 1, the schema is ready (the field already exists).
2. **`AdminSessionStartResponse.ok`**: in WS the success frame does not contain
   `ok`; in proto it is always `true` on success. If strict 1:1 is needed by
   tools — discuss, but the schema does not need to change (this is a codec
   rule).
3. **Metadata vs the `admin_token` field**: the schema keeps the token as a
   field (parity); moving to gRPC metadata is an additive improvement later.
4. **`ListGamesStream`**: not in v1 (see §4.1); if dynamic lobby updates appear —
   first evaluate GORC subscriptions, otherwise add the method to v1 without
   breaking compatibility.
5. **grpc reflection/health**: not part of the contract, but recommended in
   phase 1 for debugging (`grpcurl list horizon`).
