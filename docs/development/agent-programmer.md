# The programmer agent's guide

Rules and the working order for the code of **M.A.X. : Beyond Rust Horizon**
(BRH). Mandatory for any code changes.

## 1. The project and its structure

The full name — **M.A.X. : Beyond Rust Horizon** (abbreviated **BRH**, prefix
`game-client`). A remake on the basis of two immutable references — the original
M.A.X. game and the M.A.X. Port port.

| Directory | Purpose |
|---|---|
| `game-client/` | the game client (the Rust workspace: `max_core`/`max_net`/`max_assets`/`max_render`/`max_app`) |
| `max-brh-server/` | the dedicated game server — **suspended** (owner decision 2026-12-05); the code is removed from the tree, history in git, gRPC schemas — `game-client/proto/` |
| `docs/` | documentation (architecture, analysis, development, qa, glossary, style-guide) |
| `qa/` | the test suite; `qa/tools/` — QA tools |
| `cicd/` | CI/CD: `ci.sh` + `scripts/` |
| `game-assets/` | reference/remaster (resource export) |
| `origins/max-cpp-port/`, `origins/max-original/`, `origins/max-original-dasm/` | the references (not modified) |

Terms — [`glossary.md`](../glossary.md); style — [`style-guide.md`](../style-guide.md).

## 2. The reference oracles

- **Klei Oracle** — `origins/max-cpp-port/`: the C++ code of M.A.X. Port (klei1984, a
  git submodule). A secondary reference for structure/names/logic; contains
  "own inventions" — deviations from the original.
- **Interplay Oracle** — `origins/max-original/` (the original game) +
  `origins/max-original-dasm/` (reverse-engineering artifacts). **The primary source
  of truth** about the game's behavior.

These directories are **not modified** under any conditions. Priority on
mismatch: **Interplay Oracle → Klei Oracle → human** (rule 3 in
[`rust-programming-rules.md`](rust-programming-rules.md)); do not guess the
behavior.

## 3. Development principles

1. **The Interplay Oracle is the first source of truth.** The implementation
   is cross-checked with the original (`origins/max-original/` + `origins/max-original-dasm/`);
   structure/names are taken from the Klei Oracle (`origins/max-cpp-port/`), Klei's
   deviations from the original are not ported. The documentation records
   references to functions/lines.
2. **Determinism.** The simulation (`max_core`) matches C++ bit-for-bit (RNG,
   snapshot, CRC). Changes affecting the state are reflected in the
   snapshot/CRC and cross-checked with the C++ vectors
   (`game-client/tools/*_vectors`).
3. **1:1 visual parity.** Every screen — per the resources and layout of the
   C++ port.
4. **Do not break the mechanics contract.** The game rules are fixed in
   [`game-mechanics.md`](../architecture/client/game-mechanics.md); before
   editing economy/production/combat — cross-check with this document.

## 4. Validating changes

**The toolchain rule (Windows host).** The working machine is Windows with
native `rustup`/MSVC. Developer checks run **natively** (MSVC), without
Docker:

```powershell
# Quick logic check (headless, without SDL3):
cargo check --no-default-features
cargo test --no-default-features
```

**Docker is used only** for the full CI gate (`ci.sh`, Linux + SDL/X11
dependencies) and Linux builds (`release.sh`), and when a reference "green"
check of the default features (SDL3 from source) is needed. Quick dev runs in
Docker are not required.

The full gate that makes a change "ready":

```sh
bash cicd/ci.sh   # cargo check/test (default/sound/headless), QA, golden, soak
```

Mandatory checks:

- `cargo check`/`cargo test` in the three configurations (default,
  `--features sound`, `--no-default-features`) — finally via `ci.sh`;
- the QA scenarios `qa/scripts/*.qa` (any assert failure is a bug);
- the golden check (`qa_golden_check`) — drift 0 (threshold 1 %);
- soak (100/120 turns);
- the Windows builds: the game build (`build-windows-ui.ps1`) and the console
  build (`build-windows-console.ps1`) — native MSVC.

Golden frames are re-captured only deliberately, with an explanation in the
commit.

## 5. Working with git

- A commit — after each finished stage; the message describes the essence and
  the confirming tests.
- **Do not touch the oracles** — the "Klei Oracle" (`origins/max-cpp-port/`) and the
  "Interplay Oracle" (`origins/max-original/`, `origins/max-original-dasm/`).
- Restore test side files (`origins/max-original/save10.*`) with `git checkout` before
  committing.
- One commit — one logical task; documentation and code — together.

## 6. The QA process and closing goals

- **Goals are not closed without the human's explicit confirmation.** The
  "done" status is set only after the human confirms the found bugs are fixed
  and the goal can be closed. Automatic runs are a necessary but not
  sufficient condition (see [`qa/README.md`](../qa/README.md)).
- Bugs from manual testing are recorded and stay open until confirmation.

## 7. Documentation

Update after each change:

- [`CHANGELOG.md`](../../CHANGELOG.md) — an entry in `[Unreleased]`;
- [`visual-1to1-status.md`](../analysis/visual-1to1-status.md) — on
  visuals/mechanics changes;
- the plan/goal status ([`architecture/client/README.md`](../architecture/client/README.md)) —
  only the actual state, without a premature "done".

Documentation follows [`style-guide.md`](../style-guide.md): professional
style, terminology from [`glossary.md`](../glossary.md), no slang and no
emoji.

## 8. Builds and artifacts

- Artifacts — in `bin/` (`bin/release/` — the main builds, `bin/target/` —
  the intermediate cargo build); the directory can be removed entirely.
- Windows builds — native MSVC (without Docker/mingw); Docker — only for
  Linux builds and the CI gate.
- Build terms — [`glossary.md`](../glossary.md) §3.
