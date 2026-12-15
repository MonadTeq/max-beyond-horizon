# qa — the quality-assurance hub of the M.A.X. client

All QA in one directory: plans, test cases, scripts, golden frames, drivers, utilities.

## Structure

```
qa/
  README.md               this file
  plans/                  QA plans and the strategy (qa-plan.md and the like)
  suite/                  the test-case catalog (one file per area, TC-IDs)
  scripts/                .qa driver scenarios (sp-full.qa, hs-2.qa, upgrade.qa, research.qa, …)
  golden/                 benchmark screen frames (for drift comparison; production/, upgrade/, research/, cargo/, research-help/) plus the SDF coverage set (sdf/)
  drivers/                test drivers and instructions (qa_run, qa_golden_check, ui-tests)
  tools/                  utilities (vector generators, comparators)
  out/                    working run results (gitignored)
```

## How it works

1. **The `qa_run` driver** (an example in `game-client/crates/max_app/examples/qa_run.rs`) executes
   `.qa` scripts through the client's real input handlers (without SDL): the
   `click/rclick/key/type/wait/tick/shot/assert …` commands, the high-level `menu/setup/players/
   mobilize/landing/select/move/end_turn` ones. The format — in `plans/qa-plan.md` and
   `drivers/README.md`.
2. **The scripts** live in `scripts/`; each script covers one or more TCs from `suite/`.
3. **Golden** in `golden/` — frame benchmarks; drift is caught by `qa_golden_check` (the 1 % threshold).
4. **CI**: `ci.sh` runs all scripts + golden; a failure = a red build.
5. **P6 (v1.1.0)**: `scripts/upgrade.qa` — the `UpgradeMenu` screen (`U`),
   `scripts/research.qa` — powering a Research Center (`O`) and the topic level;
   golden — `golden/upgrade/`, `golden/research/`. **P7**: `scripts/cargo-full.qa`
   — the full `CargoMenu` (15 purchase types, the cargo slider, the upgrade mode,
   upgrade before landing), golden — `golden/cargo/`; the C++ vectors —
   `game-client/tools/cargo_vectors`. **P8**: `scripts/research-help.qa` —
   `ResearchMenu` (`R`, assigning Attack→Shots centers and `Done`) and the
   `HELPFRAM` windows (`OPTIONS_SETUP`/`PLANET_SETUP`/`NEW_GAME_SETUP`/`CARGO_SETUP`/
   `RESEARCH_SETUP`/`GAME_SCREEN_SETUP`), golden — `golden/research-help/`.
   **P9**: `scripts/unit-menu.qa` — the unit command menu (`GameManager_PopupButtons`),
   `scripts/allocate.qa` — the mine-output allocation (`AllocMenu`, `ALLOCFRM`,
   `Done` → `ORDER_NEW_ALLOCATE` 08/P5 → the complex's income),
   `scripts/xfer.qa` — X-FER (`TransferMenu` + `ProcessOrderTransfer`: transferring
   materials/fuel/gold, `Done` → `ORDER_TRANSFER` 08/P3), golden —
   `golden/unit-menu/`, `golden/allocate/`, `golden/xfer/`.
   The final matrix — `suite/README.md` (**193 ✅, 1 🟡, 16 ⏭ not planned**).

## The "Test Case → automation" mapping

Every TC in `suite/` has the `Automation` field: a reference to a `.qa` script, a unit/integration
test (`cargo test`), the native host smoke (`cicd/scripts/host-smoke.sh`), a windowed run
(`drivers/ui-test-*.ps1`) or `manual` with steps for a human.

## Quick start

```sh
# all qa scripts + golden (in docker):
bash cicd/ci.sh

cd game-client   # the examples are built in the game-client workspace

# one script (scenarios — in ../qa/scripts/, output — into ../qa/out/):
cargo run -p max_app --no-default-features --example qa_run -- ../qa/scripts/sp-full.qa ../qa/out/sp

# golden comparison / regeneration (<shots_dir> <golden_dir>):
cargo run -p max_app --no-default-features --example qa_golden_check -- ../qa/out/visual ../qa/golden
cargo run -p max_app --no-default-features --example qa_golden_check -- ../qa/out/visual ../qa/golden --update
```

The live GUI regression of the widescreen chain (`Setup` 1600x900 + filter linear
-> `Alt+Enter` fullscreen -> start game) is `cicd/scripts/ui-test-widescreen.ps1`.
It writes the real-window frames to `qa/out/widescreen-repro/` and checks that the
fullscreen filter-only change does not rebuild the window and that the session
frame is the wide 16:9 frame:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File cicd\scripts\ui-test-widescreen.ps1
```
