# UI lobby of the dedicated server

A separate interface surface that serves the **dedicated server**
(`max-brh-server`, the Horizon protocol). This is **not a game** and not part of
the game client `game-client`: the lobby manages sessions (list/create/join/admin),
while the game itself runs in the game client over an ENet session. The two
layers must not be mixed — they have different lifecycles, different transports
and different users.

## 1. Boundaries

```
UI lobby (separate surface)               Game (game-client + max-brh-server arbiter)
───────────────────────────────────────── ───────────────────────────────────────
- list games, create/join/leave           - lockstep simulation, frame, input
- admin: status/stop/restart/start        - session tickets, packet relay
- runs until joining a match              - runs inside a match
- transport: gRPC horizon.v1 (WS parity)  - transport: ENet/UDP + gRPC ticket
```

The lobby **does not know** the game state and does not modify it; it only
orchestrates the session lifecycle. Everything related to the progress of a
match belongs to the game.

## 2. Two lobby surfaces

### 2.1 Game lobby (player)

For the player who is looking for/creating a match:

- `ListGames` — a list of open matches (title, map, teams, slots);
- `CreateGame` — create a match with settings (world, teams, mode, timers);
- `JoinGame` — join a slot; the server returns a **ticket** (ENet host/port +
  session key), with which the game client brings up a UDP session.

After `JoinGame` the lobby hands control over to the game client; the lobby
itself no longer takes part until the end of the match.

### 2.2 Admin console (operator)

For the owner/administrator of the server:

- `AdminListSessions` / `AdminSessionStatus` — active sessions and their state;
- `AdminSessionStart` / `AdminSessionRestart` — bring up/restart a session;
- `AdminSessionStop` — take down a session.

The admin console is a separate surface from the game lobby (a different set of
methods, a different admission through the `admin` secret). It must not be mixed
with the player's lobby or with the game.

## 3. API

The RPC schema — `max-brh-server/proto/horizon.proto`, the service `horizon.v1.Horizon`:

| Method | Surface | Purpose |
|---|---|---|
| `Hello` | common | handshake, server capabilities |
| `ListGames` | game | list of open matches |
| `CreateGame` | game | create a match |
| `JoinGame` | game | join a slot → ENet ticket |
| `AdminListSessions` | admin | list of active sessions |
| `AdminSessionStatus` | admin | state of one session |
| `AdminSessionStop` | admin | stop a session |
| `AdminSessionRestart` | admin | restart a session |
| `AdminSessionStart` | admin | start a session |
| `Ping` | common | keep-alive |

The gRPC contract mirrors the Horizon WebSocket-JSON protocol (one RPC per
request/response pair, the JSON keys repeat the proto fields). Details — in
[protocol-grpc.md](protocol-grpc.md) and [protocol.md](../client/protocol.md).

## 4. The «lobby → game» flow

1. The player opens the **lobby** and gets a list of matches (`ListGames`).
2. Selects a slot / creates a match (`CreateGame`, then `JoinGame`).
3. `JoinGame` issues a **ticket**: `host:port` ENet + session key/token.
4. The game client (`game-client`) connects over UDP (ENet) and enters the
   lockstep session; the barriers and CRC — inside the game (see
   [barrier-flow.md](../client/barrier-flow.md)).
5. When the match ends, the client returns to the lobby.

## 5. Current state and plan

- **Implemented (server):** the entire RPC surface of the lobby and of the admin in
  `max-brh-server` (gRPC + WS parity), the tickets and the spawning of the
  C++ headless arbiter — [dedicated-server-plan.md](dedicated-server-plan.md).
- **Implemented (client):** the **Multiplayer** game menu in `game-client`
  calls `ListGames`/`JoinGame` — this is an intermediate «lobby client»
  embedded in the game.
- **Goal (a separate surface):** extract the UI lobby into a standalone
  artifact/client (the game lobby + the admin console), not tied to the game
  window, so that the «before the match / outside the match» lifecycle is not
  mixed with the game loop.

Order: first fix the lobby contract (the proto already exists), then the admin
console as a separate UI, then, if needed, a separate game lobby.
