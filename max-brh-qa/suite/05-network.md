# 05 — Network game (TC-05xx)

A session through Horizon (gRPC) + the headless C++ (ENet, relay).

| ID | Title | Steps | Expected | Automation |
|---|---|---|---|---|
| TC-0501 | Horizon is up | docker compose up | healthy, WS 8080, gRPC 8082, UDP 32000–32100 | ✅ SMOKE (healthcheck) |
| TC-0502 | gRPC hello/list/create/join | horizon_probe | protocol v1, the game list, creation, a signed ticket | ✅ SMOKE; UNIT max_net |
| TC-0503 | The lobby sequence | 2 clients join | 28→44→29→47→30→36/35→32→05→34 at both | ✅ SMOKE |
| TC-0504 | The TP 00/TP 03 handshake | connecting to headless | versions/ticket/data_hash; rejections by 1/2/3 | ✅ UNIT handshake; SMOKE |
| TC-0505 | The data_hash fallback | a server without PATCHES.RES in game_data | the full hash → reject → MAX-only → accepted, without flags | ✅ SMOKE (two runs) |
| TC-0506 | Retry after Create game | Create from the UI | the session warms up 10–15 s → auto-retry → InSession | ✅ UNIT; SMOKE |
| TC-0507 | A 2-client game | two clients, 10 turns | turn_counter in sync, the CRC (45) matches, 0 barrier timeouts | ✅ SMOKE 2×10 |
| TC-0508 | Orders through the relay | move/attack from a client | packet 38/08 reaches the server and the other clients | ✅ SMOKE `live-smoke.sh`/`live-smoke-3.sh` (relay, CRC converges); in `ci.sh` the smoke is a separate `--smoke`/`--smoke3` stage |
| TC-0509 | Chat through the relay | send 18 | the message at both clients | ✅ UNIT; WINDOW (a manual check was done) |
| TC-0510 | End Turn synchronously | both clients End Turn | 06+52+45, the turn closed at both | ✅ SMOKE |
| TC-0511 | Divergence/desync | an intentional desync (if a hook exists) | the server sends 51/restart (as C++) | ⏭ not planned: there is no intentional-desync hook; the reverse check — `live-smoke-mixed.sh` (the C++ `GameManager_CheckDesync` stays silent) |
| TC-0512 | Connection drop | kill a client's network | the reconnect policy (retry, status), no panic; the game continues | ✅ UNIT/in-process: `three_clients_survive_disconnect_and_converge_via_state_sync` + `resume_state_sync_*`; ⏭ not planned — a live pause/proxy scenario is not automated |
| TC-0513 | Connecting with 3+ clients | 3 clients, min_players=3 | relay to everyone, the 00/52/54/45 barriers across all teams, the CRC matches | ✅ SMOKE `max-brh-cicd/scripts/live-smoke-3.sh` (3×10 PASS, CRC `0x34D5`) |
| TC-0514 | A spectator | a client without a team | the observer sees the game | ⏭ not planned (blocker): no `TEAM_TYPE_SPECTATOR`, `Remote_SetupPlayers` requires a team, a late join without a snapshot (protocol.md §9.2) |
| TC-0515 | Leaving a session | Esc/Menu from a session | a clean disconnect, the session alive for the rest | ⏭ not planned: requires a live network scenario; the in-process `run_network` ends on Esc without panics (smoke) |

Total: 15 TC, ✅ 12, 🟡 0, ⏭ 3 (TC-0511, TC-0514, TC-0515); TC-0512 ✅ in-process, a live drop — not planned.
