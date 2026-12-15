# Project glossary

Canonical names, terms and abbreviations of the project. If a term appears in a
different spelling — fix it here and reference from here. The correspondence
between the domain language and the oracles (code object names) — in
[domain-map.md](domain-map.md); the system taxonomy of game objects — in
[object-classifier.md](object-classifier.md); producing-unit properties — in
[unit-properties.md](unit-properties.md); the unit-name review — in
[unit-name-review.md](unit-name-review.md).

## 1. Project name

**M.A.X. : Beyond Rust Horizon** — the full name of the remake of
M.A.X. (Mechanized Assault & Exploration, Interplay 1996).

Abbreviation: **BRH** = *Beyond Rust Horizon*.

## 2. Naming convention (the `game-client/` directory, the `maxgame` binary)

The client workspace directory is `game-client/`. The client binary is named `maxgame`
(`maxgame(.exe)`): the binary and the release artifacts (`maxgame-<ver>-linux.*`,
`MAXGAME-<ver>-x86_64.AppImage`, `MAXGAME-<ver>-setup.exe`) are the product's identity,
while `game-client` names the repository directory. The `max-brh-*` spelling survives
only in historical names (the former `max-brh-assets/`, now `game-assets/`) and in
historical records.

| Name | Purpose |
|---|---|
| `game-client/` | the game client (the Rust workspace: `max_core`/`max_net`/`max_assets`/`max_render`/`max_app`) |
| `docs/` | project documentation |
| `qa/` | the test suite (scenarios, golden, suite, plans) |
| `qa/tools/` | QA tools (`max-resources-viewer`, `max-resources-exporter`) |
| `game-assets/` | reference/remaster: exported resources (`units/`, `effects/`, `ui/`, `misc/`, `text/`) and the `hd/` art bank |
| `cicd/` | CI/CD: `ci.sh` + `scripts/` |
| `installer/` | installers: the NSIS script, the Linux packaging scripts |
| `wiki/` | the project Wiki (a git submodule) |
| `vendor/` | vendored SDL3: the forks and the `vendor/SDL` submodule |
| `origins/` | the read-only oracles: `max-cpp-port/`, `max-cpp-port-docs/`, `max-original/`, `max-original-dasm/` |
| `maxgame.exe` | the client binary (game and console builds) |

Outside the client workspace (third-party/original artifacts, not our code):
`origins/max-cpp-port/` (an oracle), `origins/max-cpp-port-docs/`, `origins/max-original/`,
`origins/max-original-dasm/`, `max-unity-client/`.

## 3. Build and artifact terms

| Term | Meaning |
|---|---|
| **game build** | the client artifact with a window: `max_app-<ver>-windows-x86_64-ui` (SDL3+sound, PE Subsystem=2). The only "product" client artifact. |
| **console client build** | the windowless client (`--no-default-features`), `max_app-<ver>-windows-x86_64` (PE Subsystem=3): `--demo`/`--new-game`/`--connect`. A test/smoke artifact, not a release. |
| **native MSVC build** | the Windows build method: MSVC on the host (`vswhere`→`vcvars64`), `x86_64-pc-windows-msvc`; no Docker/mingw/wine. |
| **binary** | only the `maxgame(.exe)` file; a directory/archive — "build"/"artifact". |
| **headless** | no UI (the console client build and the QA driver): the `--host`/`--connect` network mode and the automated runs. Does not apply to the game build. |

## 4. Network terms

| Term | Meaning |
|---|---|
| **host** | the player that runs the session authority in the native host mode (`--host`) and relays the packets in the host-client star |
| **guest** | a client that connects directly to a host (`--connect`) |
| **host migration** | the deterministic succession to the next host (the smallest `player_node`) after a host loss, with the `host_epoch` counter |
| **quorum** | the minimum number of reachable players for the session to continue (`floor(N_active/2) + 1`) |
| **relay** | the host's deterministic copy-forward of packets, without interpretation or reordering |

## 5. Other terms

- **oracle** — immutable canonical code/data for cross-checking; the two named
  oracles are the **Klei Oracle** (`origins/max-cpp-port/`) and the **Interplay
  Oracle** (`origins/max-original/` + `origins/max-original-dasm/`), see §7.
- **golden** — a reference frame/vector for regression comparison (QA).
- **lockstep** — deterministic synchronous simulation; only orders/events
  travel over the network.
- **RE** — reverse engineering of the original game.

## 6. Game resources (DSL)

The canonical name of a resource is the English term of the original (and the
`Rust` identifier); the gloss — English. C++ tokens with "false friends" are
marked separately.

| Canon (DSL) | Gloss | Rust | C++ token | Note |
|---|---|---|---|---|
| **raw** | materials | `Cargo.raw`, `Complex.raw` | `CARGO_TYPE_RAW`, `raw`≡`material` | one resource; the manual writes "Raw Materials"/"Materials" equally |
| **fuel** | fuel | `Cargo.fuel`, `Complex.fuel` | `CARGO_TYPE_FUEL` | not to be confused with `ATTRIB_FUEL` (a vehicle's own fuel reserve) |
| **gold** | gold (ore) | `Cargo.gold`, `Complex.gold` | `CARGO_TYPE_GOLD` | not to be confused with `credits` |
| **power** | power / energy | `Complex.power` | `Complex.power` | the complex's flow, not stored in warehouses |
| **workers** | workers | `Complex.workers` | `Cargo.life` (a false friend) | canon per the original: "workers"; C++ `life` ≠ hit points `hits` |
| **credits** | credits | `TeamUnits::gold` | `TeamUnits::gold` | refined gold on the team's account; not to be confused with `gold` |

## 7. Oracles and the trust priority

| Name | Directory(-ies) | What it is | Role |
|---|---|---|---|
| **Klei Oracle** | `origins/max-cpp-port/` | the C++ port of M.A.X. Port (klei1984) | a secondary reference: structures, names, logic; contains "own inventions" — deviations from the original |
| **Interplay Oracle** | `origins/max-original/` + `origins/max-original-dasm/` | the original game (MAXRUN.EXE, Interplay) + the disassembler | the **primary source of truth** about the game's behavior; the RE work is based on it |

**Priority on mismatch:** Interplay Oracle → Klei Oracle → human.

Procedure (details — `rust-programming-rules.md` rule 3):

1. Record the mismatch "Klei Oracle ↔ Interplay Oracle".
2. Verify against the Interplay Oracle (the original + disassembler, RE).
3. Interplay is unambiguous → truth = Interplay; the Klei deviation is an
   "own invention" and is not ported.
4. Interplay is ambiguous or the data is scarce → escalation to the owner
   (the human).
