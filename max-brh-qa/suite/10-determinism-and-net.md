# 10 — Determinism and network (TC-10xx)

The bit-for-bit simulation parity and the network-exchange integrity.

| ID | Title | Steps | Expected | Automation |
|---|---|---|---|---|
| TC-1001 | RNG parity | vectors from the C++ generator | 32 544 bit-for-bit values | ✅ UNIT rng |
| TC-1002 | Map-generation parity | 6 planets × 3 × 6 seeds | the surfaces/resources/placements/RNG state match | ✅ UNIT setup (757 KB of vectors) |
| TC-1003 | Deployment parity | the starting units | the RNG order as in C++ | ✅ UNIT deploy |
| TC-1004 | The packet-45 CRC16 | known vectors | 0x1021/init 0xFFFF, "123456789"→0xA69D | ✅ UNIT crc |
| TC-1005 | The C++↔Rust mini-replay | the same parameters | the 4471-byte digest bit-for-bit + CRC 0xC923 | ✅ UNIT sim_vectors |
| TC-1006 | Two-run determinism | one scenario twice | snapshot_bytes/the digest are identical | ✅ UNIT; QA (a double visual run — 0 drift) |
| TC-1007 | No float in the simulation | clippy deny | no float_arithmetic in core | ✅ (lint) |
| TC-1008 | List order | the 5-list traversal | GroundCover→MobileLandSea→Stationary→MobileAir→Particles | ✅ UNIT |
| TC-1009 | The 00/52/45 barriers | a live smoke | the counters from 1, they converge without timeouts | ✅ SMOKE |
| TC-1010 | Client CRC agreement | 2 clients, 10 turns | state_checksum is the same (0x7035) | ✅ SMOKE |
| TC-1011 | Packet relay | the server star | all game packets are relayed, the lobby is not relayed | ✅ SMOKE (the Relayed log); UNIT? |
| TC-1012 | Desync detection | a CRC divergence | the server sends 51/restart | ⏭ not planned: there is no intentional-desync hook (the C++ mixed oracle checks the reverse — no divergence) |
| TC-1013 | The AI-reminder order | priority→normal→deferred | as C++ | ✅ UNIT ai |
| TC-1014 | A mixed Rust+C++ session | a Rust client + a C++ client | the bit-for-bit simulation match | ⏭ not planned (blocker): the headless `src/` only does `--server`; the C++ client requires X11. The reverse check — `live-smoke-mixed.sh` (PARTIAL PASS, the C++ desync oracle stays silent) |

Total: 14 TC, ✅ 12, 🟡 0, ⏭ 2.
