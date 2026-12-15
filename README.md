# M.A.X. : Beyond Rust Horizon

**M.A.X. : Beyond Rust Horizon** — a remake of the game **M.A.X.: Mechanized Assault & Exploration**
(Interplay, 1996), rewritten in **Rust**, with the **Horizon** server infrastructure
(**suspended** — owner decision 2026-12-05) and **1:1 visual parity with the original**.

The remake is based on two **references** that are **not modified** during development
and serve for cross-checking the game mechanics:

- the original **M.A.X.** game (Interplay, 1996);
- the **M.A.X. Port** port (klei1984) — the canonical C++ code of the logic and the visuals.

**The project is called "M.A.X. : Beyond Rust Horizon"** (abbreviated **BRH** — from
*Beyond Rust Horizon*). The client workspace lives in `game-client/`; the client binary is
named `maxgame` (`maxgame(.exe)`) — the repository directory and the deliverable are named
separately. The full glossary of terms and abbreviations —
[docs/glossary.md](docs/glossary.md).

M.A.X. COPYRIGHT (C) 1996 INTERPLAY PRODUCTIONS. ALL RIGHTS RESERVED.
The game requires the original data (`MAX.RES`, `PATCHES.RES`, `COLOR.PAL`, `.WRL` maps, `.SPW` sounds) — they are not part of the repository.

---

## A remake on top of the original and M.A.X. Port

The original **M.A.X.** and the **M.A.X. Port** port ([klei1984/max](https://github.com/klei1984/max)) —
are two references that stay unchanged throughout development and serve for cross-checking the game
mechanics. The remake **is not a 1:1 port**, but a reimagining of the
client:

| Aspect | M.A.X. Port (reference) | Remake (BRH) |
|---|---|---|
| Client language | C++ (a port of the original code) | **Rust**, a clean modular architecture |
| Architecture | the port's monolith | `max_core` (simulation) / `max_net` / `max_assets` / `max_render` / `max_app` — strict boundaries |
| Network | P2P mesh, ENet | **a host-client star**: the native host mode (`--host`/`--connect`); the Horizon server (gRPC lobby, packet relay, signed tickets) is **suspended** (owner decision 2026-12-05) |
| Server infrastructure | — | **Horizon** (Rust): lobby and administration, sessions, scaling — **suspended** (owner decision 2026-12-05), the code is removed from the tree |
| Consistency | lockstep in its original form | lockstep with **bit-for-bit verification** (RNG vectors, CRC barriers, C++ reference outputs) |
| Quality | manual | **QA infrastructure**: Test-Suite (179 TC), a scripted driver, golden frames, CI, manual scenario recording |
| RE base | the author's private IDA base | an in-house RE base (`origins/max-original-dasm/`) + the C++ oracles |

The original and M.A.X. Port are used as **references** (canonical logic and visuals) and
**are not modified**; the headless arbiter for network sessions is built from `origins/max-cpp-port` (the `--server` mode).

## Fundamentally new

1. **A Rust rewrite with determinism**: the whole simulation (map, units, orders,
   combat, paths, AI with 44 task classes, victory/defeat) is ported bit-for-bit from
   C++ (RNG Xoshiro128\*\* 1:1, CRC16 barriers, a mini-replay matched byte-for-byte).
2. **Three game modes**: single-player against the AI, 2–4 player hot-seat on one PC,
   networked in the native host mode (Horizon is suspended).
3. **Binary protocols**: protobuf/gRPC for Horizon, flat LE packets for a session.
4. **1:1 visual parity**: map tiles, sprites, the FRAMEPIC window, panels,
   the original GNW fonts, cursors, menus — from the original resources.
5. **Automated QA**: 780+ tests, scripted UI scenarios (including
   `upgrade.qa`/`research.qa`), golden frames, a network smoke test in CI.

## Repository structure

| Directory | Purpose |
|---|---|
| `game-client/` | the Rust client (workspace: core/net/assets/render/app) |
| ~~`max-brh-server/`~~ | the dedicated server is **suspended** (owner decision 2026-12-05: focus on the client; gRPC schemas — `game-client/proto/`, docs — `docs/architecture/server/`) |
| `docs/` | project documentation: `architecture/`, `analysis/`, `qa/`, `development/` |
| `qa/` | QA: Test-Suite, scenarios, golden, drivers |
| `qa/tools/` | QA utilities: `max-resources-viewer`, `max-resources-exporter` |
| `game-assets/` | reference/remaster: `units/`, `effects/`, `ui/`, `misc/`, `text/`, `hd/` |
| `cicd/` | CI/CD: `ci.sh` + `scripts/` |
| `origins/max-cpp-port/` | an oracle: the canonical M.A.X. Port (a git submodule, immutable) |
| `origins/max-cpp-port-docs/` | the author's documentation (site, the V70 save format) |
| `origins/max-original/`, `origins/max-original-dasm/` | the original game and RE artifacts |
| `max-unity-client/` | the Unity prototype |
| `build/`, `bin/` | temporary builds, artifacts (`bin/` can be deleted) |

## Build

The short guide — [docs/development/build.md](docs/development/build.md). Main commands:

```sh
bash cicd/ci.sh                              # tests + QA + golden (Docker)
powershell -File cicd\scripts\build-windows-console.ps1   # Windows console client build (native MSVC, no Docker/mingw)
powershell -File cicd\scripts\build-windows-ui.ps1   # Windows game build (MSVC+vcpkg)
bash release.sh                              # Linux build + archive
# Horizon server (docker compose up -d --build): suspended (owner decision 2026-12-05);
# the server and its compose files are removed from the tree.
```

Docker is not required for the Windows builds: both builds are performed by a native MSVC build
on the host (the console client build —
`bin\release\max_app-0.1.28-alpha-windows-x86_64.zip`, the game build —
`…-windows-x86_64-ui.zip`).

The required tools and libraries are listed there as well (Rust 1.94, MSVC+vcpkg/SDL3, Docker,
Python 3; stack: tonic/prost, vendored ENet 1.3.18, SDL3, rodio).

## Run (how to play)

```powershell
# single-player / hot-seat (a window; without flags — GUI, --ui — a compatible alias):
bin\release\max_app-0.1.28-alpha-windows-x86_64-ui\maxgame.exe
#   New Game — single-player against the AI; Multiplayer Game → Hot Seat Game — 2–4 players.
#   After the Players screen: mobilization (buying units, cargo, upgrades —
#   the Buy Units/Upgrades toggle) → picking the landing point.
#   LMB — select a unit; RMB — movement; clicking an enemy — attack; T — chat; End Turn.
#   U — purchasable upgrades (form, gold); O — unit power (a Research Center
#   enables researching a topic); R — ResearchMenu (assigning centers to
#   topics); ? — help (GAME_SCREEN_SETUP); B — BuildMenu.
#   The ?/Help buttons in the menu and mobilization open help windows (OPTIONS_SETUP,
#   PLANET_SETUP, NEW_GAME_SETUP, CARGO_SETUP).

# networked: use Host/Join Network Game in the menu (the native host mode); the Horizon
# server and its docker compose setup are suspended (owner decision 2026-12-05).
```

The game build (`bin\release\max_app-*-windows-x86_64-ui\maxgame.exe`) — the Windows
(GUI) subsystem: a double click opens a window without a console; the `--help`/`--demo`
parameters are shown only when the output is redirected (`maxgame.exe --help > help.txt`).
Terminal and CI output is provided by the console client build
`bin\release\max_app-*-windows-x86_64.zip` (the Console subsystem).

### Debugging a crash (UAT)

Run with `--uat`: the client writes one `save<turn>.dta` per completed turn
(`qa-uat/saves/` in the game catalog, slot 10 is not touched) and appends a
panic report with a backtrace to `logs/maxgame.log`. A crash on turn 3 then
leaves the save of the turn before it on disk. The instruction:
[docs/development/uat-debugging.md](docs/development/uat-debugging.md).

Details: [docs/development/build.md](docs/development/build.md) (the "Run" section).

## Documentation

- **Architecture**: [docs/architecture/](docs/architecture/) — protocols, the state model, game modes, barriers.
- **Analysis**: [docs/analysis/](docs/analysis/) — visual parity, reverse engineering.
- **QA**: [docs/qa/](docs/qa/) and [qa/](qa/) — Test-Suite, drivers, golden.
- **Development**: [docs/development/](docs/development/) — plans, build, the release checklist.
- Change history: [CHANGELOG.md](CHANGELOG.md). License: [LICENSE](LICENSE).
