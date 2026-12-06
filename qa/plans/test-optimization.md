# The test-time audit and the optimization plan

- **Project:** M.A.X. : Beyond Rust Horizon (BRH)
- **Date:** 2026-12-04
- **Role:** QA
- **Area:** the `game-client` workspace (8 crates, 211 test binaries), the external
  projects `max-brh-server`, `qa/tools/art-bank`, `qa/tools/remaster-encode`.
- **Status:** read-only; the code, the tests and the oracles were not changed, no commit
  was made. A measurement side effect: the report runs updated the gitignored files
  `qa/out/scripted-ai-cycle*/report.md` (the same tests, the same data).
- **The acceptance rules:** `docs/development/test-organization.md` (Q1–Q6,
  Ar3, D3, D6); the soak policy — `docs/development/release-checklist.md`
  §2.9; the QA layers — `qa/plans/qa-plan.md`.
- **The related quality audit:** `qa/plans/test-quality-audit.md`
  (2026-11-25: duplicates, silent skips). This document is about **time**, not about
  the assertion quality.

---

## 1. Summary

### 1.1. The numbers

| Set | Tests | Time (this machine, debug) |
|---|---:|---|
| `game-client`, "fast" (everything except `soak` and `bt_training`) | 3281 (+6 skip) | **644.8 s** sequentially (1 thread); 33 % of the time — 20 tests |
| `max_drivers::bt_training` | 39 | ≈**580 s** sequentially; **298.6 s** at 16 threads |
| `max_app::soak` | 2 | one test ran **> 49 min** and was stopped |
| The full `game-client` set (with the data) | 3322 | ≈**55 min** at 16 threads (soak dominates) |
| GitHub CI (without the licensed data, soak skip) | ≈2900 | 3 configurations × a set → **30–60 min** + the build |
| CI on a machine with the data | 3322 | 3 configurations × ≈55 min → **≈2.5–3 h** |

The heavy share: 41 tests (1.2 % of the set) give ≈**85 %** of the total time
(≈3510 s of ≈4150 s).

### 1.2. The answer to the owner (in short)

**Yes, this many tests are needed — but not in the default CI.** 3281 fast tests
and 39 AI tests as coverage are justified. The problem is not the count, but that
**the full matrix experiments** (the bt_training cycles 3–6, soak) stand in one
set with the regression gates and run in **three** CI configurations:

1. `soak` — one test > 49 min, that is a defect (the AI turn does not close), not the volume;
2. `bt_training` — 10 min sequentially, 5 min at 16 threads, while the 39 tests
   are started by nextest simultaneously and each spins up to 4 threads inside —
   on a 2-thread runner that is a multiplier, not parallelism;
3. the same matrices repeat under `--features sound` and `--no-default-features`, although
   sound/headless do not change the AI/simulation semantics.

The solution: the heavy matrices and soak — into nightly (and the release gate), the fast set —
into the PR CI; merge the duplicates (the "report ↔ determinism" pairs — one run);
keep smoke representatives of the matrices in CI, so a grid-path regression is caught
in seconds.

---

## 2. The inventory

### 2.1. `game-client` (the main workspace)

| Crate | Tests (nextest) | The main binaries |
|---|---:|---|
| `max_app` | 1382 (696 lib + 686 integration) | `app`, `qa_driver`, `hd_presentation`, `turn_based`, `local_sp`, `save_load`, `soak` |
| `max_core` | 1089 (577 lib + 512 integration) | `production`, `phase5_ai_determinism`, `ai_build_chain`, `phase4_*` |
| `max_render` | 339 (278 lib + 61 integration) | `hd_sprites`, `hd_chrome`, `hd_terrain`, `render_pure` |
| `max_net` | 107 lib | wire/lobby/state |
| `max_ai_llm` | 117 (98 lib + 19 integration) | `chat`, `llm_fallback`, `replay_without_llm` |
| `max_assets` | 137 (97 lib + 40 integration) | `asset_inventory`, `remaster`, `flic_assets` |
| `max_drivers` | 119 (33 lib + 86 integration) | `bt_training` (39), `ai_vs_ai` (6), `driver_host` |
| `max_types` | 32 lib | enums/geo/map |
| **Total** | **3322** (211 binaries) | |

`#[ignore]` with the data: 6 tests (3 MVE + 3 FLC) — honest external data.
On a clean checkout without `origins/max-original/` the data gates give ≈415 skips (the JUnit
2026-11-28) — expected behavior, not a defect.

### 2.2. The external projects (own workspaces)

| Project | Tests | Where in CI |
|---|---:|---|
| `max-brh-server` | 371 | the `ci.sh` 2/4 stage |
| `art-bank` | 129 unit + 6 integration | nowhere (manual/nightly) |
| `remaster-encode` | 26 | nowhere (manual/nightly) |

### 2.3. The nextest configurations

`.config/nextest.toml`: `default` — retries 1, `ci` — retries 2 + JUnit
(`report-skipped = "ignored"`), 4 P2P gates get retries 3. There is **no**
"nightly" profile / heavy-test filter.

---

## 3. The measurement methodology

- The inventory: `cargo nextest list --workspace` (3322 tests, 211 binaries).
- **The isolated times**: `cargo nextest run --workspace -E 'not binary(soak)
  and not binary(bt_training)' --test-threads 1 --retries 0 --profile ci` —
  the JUnit with each test's time, 644.8 s, 0 failures (6 skip).
- **bt_training**: every heavy test separately (`--test-threads 1`), then
  the whole binary with the CI settings (`--test-threads` = cores), to measure
  the parallelism effect.
- **soak**: a separate run; the test did not finish in 49 min — stopped.
- **The external projects**: `cargo test --release` for art-bank, `cargo nextest run
  --workspace` for the server.
- **The caveats:** the debug profile (as in CI); i9-9900K 8C/16T, 128 GB, a warm build;
  retries off, to see the clean times; on a 2-thread GitHub runner
  the times are higher; soak depends on `origins/max-original/` being present.

The reproduction commands — Appendix A; the raw data — Appendix B.

---

## 4. The measurements

### 4.1. The fast set: where the time goes

The isolated per-binary sums (3281 tests, 644.4 s):

| Binary | Tests | Sum, s |
|---|---:|---:|
| `max_app::qa_driver` | 15 | 64.1 |
| `max_app::hd_presentation` | 15 | 53.2 |
| `max_app` (lib) | 696 | 49.2 |
| `max_app::turn_based` | 6 | 26.9 |
| `max_app::presentation_gate` | 11 | 23.6 |
| `max_app::mission_ai` | 3 | 21.3 |
| `max_assets::asset_inventory` | 4 | 21.0 |
| `max_drivers::ai_vs_ai` | 6 | 21.0 |
| `max_core` (lib) | 577 | 19.6 |
| `max_app::local_sp` | 15 | 15.0 |
| `max_app::app` | 21 | 14.7 |
| `max_app::save_load` | 13 | 12.6 |
| `max_app::channel_equivalence` | 9 | 11.7 |
| `max_render::hd_sprites` | 16 | 9.0 |
| … | … | … |

The tail of the fast set's 20 longest tests — 210 s (33 %); the other 3261
tests — 434 s. I.e. the "fast" set has grown too: `qa_driver` runs the full
`.qa` scenarios, `hd_presentation` renders 640×480 frames, `turn_based` and
`ai_vs_ai` run the live turn machines.

### 4.2. The top-20 by duration (all measured)

The time is isolated (1 thread), so the tests do not disturb each other; in parentheses —
the time at 16 threads, where it was measured.

| # | Test | File | Time |
|---:|---|---|---:|
| 1 | `soak::short_headless_soak_completes_and_is_deterministic` | `max_app/tests/soak.rs:41` | **> 2940 s** (stopped) |
| 2 | `bt_training::cycle4_report` | `max_drivers/tests/bt_training.rs:6086` | 232.8 s (298.6) |
| 3 | `bt_training::cycle5_report` | `bt_training.rs:7418` | 123.1 s (192.2) |
| 4 | `bt_training::cycle4_seed_determinism` | `bt_training.rs:6041` | 54.0 s (115.3) |
| 5 | `bt_training::cycle6_long_soak_report` | `bt_training.rs:8180` | 44.6 s (98.3) |
| 6 | `qa_driver::research_help_script_passes_through_the_real_input_path` | `max_app/tests/qa_driver.rs:425` | 27.3 s |
| 7 | `bt_training::strategy_matrix_vs_builtin` | `bt_training.rs:2478` | 22.8 s (49.5) |
| 8 | `bt_training::cycle6_long_soak_determinism` | `bt_training.rs:8164` | 21.9 s (57.0) |
| 9 | `asset_inventory::real_distribution_manifest_matches_the_stage_one_gate` | `max_assets/tests/asset_inventory.rs` | 20.9 s |
| 10 | `turn_based::the_live_loop_visits_every_slot_in_oracle_order_for_eight_rounds` | `max_app/tests/turn_based.rs` | 17.4 s |
| 11 | `bt_training::cycle3_scenario_matrix` | `bt_training.rs:4651` | 16.6 s (49.9) |
| 12 | `mission_ai::mission_load_ai_produces_units_after_load` | `max_app/tests/mission_ai.rs:307` | 16.0 s |
| 13 | `net::p2p::tests::gate_h5_guest_standalone_reconnect_resumes_with_resume54` | `max_app/src/net/p2p_tests.rs` | 10.9 s |
| 14 | `presentation_gate::snapshot_bytes_and_digest_do_not_depend_on_the_presentation_profile` | `max_app/tests/presentation_gate.rs:199` | 10.5 s |
| 15 | `qa_driver::sp_full_script_passes_through_the_real_input_path` | `qa_driver.rs:172` | 8.9 s |
| 16 | `channel_equivalence::apply_now_and_submit_tick_are_equivalent_for_every_ui_command` | `max_app/tests/channel_equivalence.rs` | 8.6 s |
| 17 | `ai_vs_ai::gate5_command_order_is_keyed_not_wall_clock` | `max_drivers/tests/ai_vs_ai.rs` | 8.6 s |
| 18 | `net::p2p::tests::gate_v_killed_host_successor_plays_to_ten_turns` | `p2p_tests.rs` | 8.0 s |
| 19 | `hd_presentation::the_hd_terrain_follows_the_mission_map` | `max_app/tests/hd_presentation.rs` | 8.0 s |
| 20 | `hd_presentation::the_hd_terrain_follows_a_planet_switch` | `hd_presentation.rs` | 7.9 s |

`max_app::soak` — not a "slow test", but a **hang**: the regular `soak_headless`
at 120 turns in debug takes 21.8 s (`release-checklist.md` §2.9), and the test at
6 turns did not fit into 49 min. That is a separate defect (see 4.4).

### 4.3. `bt_training`: the grids and their cost

39 tests, but 9 of them are not property checks, but **grid runs** with a report
(`qa/out/scripted-ai-cycle*/report.md`); another 10 — match scenarios. The
match count per test:

| Test | Grid | Matches | Time |
|---|---|---:|---:|
| `cycle4_report` | 24 scenarios × 3 seeds × 2 modes (Full/FoW) + 3 strategies × 10 seeds + the fixes | ≈184 | 232.8 s |
| `cycle5_report` | a tournament of 10 seeds × 3 profiles × 60 rounds + a polish of 3 seeds × 7 | ≈51 | 123.1 s |
| `cycle4_seed_determinism` | 2 scenarios × 10 seeds × 2 repeats | 40 | 54.0 s |
| `cycle6_long_soak_report` | 3 seeds × (after/before) × 120 rounds | 6 | 44.6 s |
| `strategy_matrix_vs_builtin` | 10 strategies against builtin | ≈10+ | 22.8 s |
| `cycle6_long_soak_determinism` | 1 seed × 2 repeats × 120 rounds | 2 | 21.9 s |
| `cycle3_scenario_matrix` | 24 cells (scenario × strategy) × 3 seeds + 23 fixes × 3 | ≈141 | 16.6 s |
| `cycle5_tournament_determinism` | 2 seeds × 2 repeats × 60 rounds | 4 | 8.0 s |
| `baseline_vs_builtin` | 14 rounds | 1 | 2.6 s |
| the other 30 (focused) | 1–2 matches | — | < 1 s each |

The total ≈580 s sequentially; when the whole binary is run by nextest (the 39 tests
simultaneously, each up to 4 internal threads) — 298.6 s at 16 threads and
1024.8 s of the time sum: **the thread oversubscription eats the win**, and on a 2-thread
runner it turns into a multiplier.

### 4.4. `soak`: the hang breakdown

- The test `short_headless_soak_completes_and_is_deterministic` (`tests/soak.rs:41`):
  2 identical 6-turn runs, `human_ticks = 5`, 2 AIs, `world = 0`,
  `seed = 0`, `TurnBased`.
- The observation: 49 min of wall time, ≈2940 s of CPU (a full core), the process alive;
  stopped manually.
- The `run_soak` fuse — `frame_limit_per_turn × turns` = 50 000 × 6 =
  300 000 frames (`soak.rs:363`). At the observed rate (≈10 ms/frame in this
  scene) that is ≈50 min — i.e. the test runs **at the fuse boundary**, not
  "computing slowly".
- The same debug binary, `soak_headless --turns 120`: 362 502 frames in 21.8 s
  (`release-checklist.md` §2.9). Six turns take >49 min against 21.8 s for 120
  turns — at a 20× smaller turn count that is ≈135× longer; so the issue
  is not the work volume, but a looped builtin-AI turn in this scene (the owner
  already recorded the "builtin turn-close defect").
- The consequence: the test cannot stay in the default CI until the defect is closed; and it
  gives no useful signal — it fails/hangs on the timer, not on the property.

### 4.5. The CI model

Now (`.github/workflows/ci.yml`, `cicd/ci.sh`):

- 3 test runs: default, `--features sound`, `--no-default-features`;
- `cargo test --doc` after each;
- the QA layer (`.qa` + golden) and soak — separate `ci.sh` stages (Docker).

The cost:

| Scenario | Estimate |
|---|---|
| GitHub, without the data (soak skip, ≈415 skips) | the fast 644 s + bt ≈580 s of CPU per configuration; at 2 vCPU ≥ 612 s + the tail/oversubscription → **15–20 min × 3 = 45–60 min** + the build |
| A machine with the data | + soak ≈50 min per configuration → **≈55 min × 3 ≈ 2.5–3 h** |
| The `ci.sh` QA/golden/soak stages | separately; P8 (2026-11-16) — 566 s on the old set |

The three configurations give no new coverage for the AI/simulation: `sound` and headless
change only the audio/entry point. That is pure time multiplication.

The control measurement of the full set **without soak** (3320 tests, 16 threads):
**356.8 s** of wall at a 2382 s time sum (the contention inflates every test,
so the sum does not equal the wall). With soak the full set ≈ 356.8 + ≈2940 s ≈
**55 min**. This one fact explains the "hours": soak does not parallelize, and
there are three configurations.

In the same run at `--retries 0`,
`net::p2p::tests::gate_g_split_brain...` failed (`p2p_tests.rs:985`, "guest 11
resumed: left 5, right 6") — a race under load; in CI the retries 3 save it,
but this confirms category (d).

### 4.6. The external projects

| Project | What was measured | Time |
|---|---|---:|
| `max-brh-server` | 371 tests (the whole workspace) | 3.2 s of tests; 136.6 s with a cold build |
| `art-bank`, unit | 129 tests | 5.6 s (release) |
| `art-bank`, `full_bank` | 1 test: 1530 frames × 2 scales through the client loaders | 19.0 s (release) |
| `art-bank`, `reproduce` | the ×4 bank from the frozen sources | **skip** on this checkout (no `game-assets/hd/sources_x4`); ≈700 s per the owner's measurement |

`art-bank` is not part of any CI pipeline — those 700 s block nobody, but
protect nothing either: their place is the nightly/release gate.

---

## 5. The classification

### 5.1. (a) CI-fast — the PR-CI core (after P2)

| Group | Tests | Time | Why it is a gate |
|---|---:|---:|---|
| The unit tests of all crates | ≈1920 | ≈87 s | the private invariants, CRC/formats |
| The `max_app` integration scenarios (`qa_driver`, `hd_presentation`, `turn_based`, `app`, `save_load`, …) | ≈684 | ≈452 s | the public contract and the player path |
| The core/render/net/assets/drivers integration | ≈682 | ≈106 s | the properties through the public API |

Inside the rows: the 4 P2P gates — 34 s (the `max_app` unit), the 30 focused AI tests —
≈18 s (`max_drivers`).

Of the 452 s of the `max_app` scenarios, P2 moves ≈ 50 s of `qa_driver` and ≈ 35 s of
`hd_presentation` to nightly; the goal — 5–7 min at 2 vCPU with a warm build.

### 5.2. (b) Nightly / on demand

| What | Tests | Time | Command |
|---|---:|---:|---|
| the `bt_training` grids/reports/determinism | 9 | ≈525 s | `nextest --profile nightly --run-ignored -E 'not binary(soak)'` |
| `soak` (after the fix) | 2 | ≤ 30 s (the goal) | the same |
| the full `qa_driver` scenarios (`sp-full`, `cargo-full`, `move-input`, `research-help`, `recorded`, `edge-cases`) | 6 | ≈60 s | nightly (they duplicate the `ci.sh` stage 3) |
| the full `hd_presentation` bank/VRAM/soak | ≈10 | ≈45 s | nightly |
| the `asset_inventory` manifest | 1 | 21 s | nightly (the data) |
| `art-bank` (`full_bank`, `reproduce`, transport) | 6 | ≈19 s + ≈700 s | a separate nightly step |
| `max-brh-server` | 371 | 3 s | a separate nightly step |
| the `ci.sh` QA/golden/soak (stages 3–4) | — | minutes | the release gate |

### 5.3. (c) The duplicates / redundant ones

| Pairs/groups | The duplication | The saving |
|---|---|---:|
| `cycle4_report` ↔ `cycle4_seed_determinism` | the determinism repeats the 40 matches already played in the report grid | ≈54 s |
| `cycle5_report` ↔ `cycle5_tournament_determinism` | 4 matches from the same tournament grid | ≈8 s |
| `cycle6_long_soak_report` ↔ `cycle6_long_soak_determinism` | 2 runs of seed 0, already part of the report (6 runs) | ≈22 s |
| `cycle3_scenario_matrix` ↔ `cycle4_report` | the cycle-3 grid's Full mode is part of the cycle-4 FoW grid | ≈17 s |
| `baseline_vs_builtin` + `strategy_matrix_vs_builtin` ↔ `cycle5_report` | three "tree against builtin" matrices on the same topic | ≈25 s (in CI) |
| the full `qa_driver` scenarios ↔ the `ci.sh` stage 3 (`qa_run` on the same `.qa`) | the same scenario runs twice — in the test and in the QA stage | ≈50 s |
| `hd_presentation` (15) ↔ the `max_render` hd-units | the same render path on two levels; 5 tests ≈ 35 s repeat each other | ≈35 s |
| the `asset_inventory` manifest ↔ `art-bank check` | both compare the manifest/tags | 21 s (in nightly) |

Important: nextest starts **every test in its own process**, so the cache
(`OnceLock`) inside a binary does not help. Merging a pair into one test is the only
way to remove the re-run; otherwise it is two processes with two grids.

### 5.4. (d) Flaky / hanging

| Test | Symptom | Action |
|---|---|---|
| `soak::short_headless_soak_completes_and_is_deterministic` | > 49 min, the builtin turn does not close | `#[ignore]` + a ticket; fix the defect separately (P3) |
| `soak::soak_budget_helper_reports_a_fraction_of_the_frame` | depends on the same path; 2 turns | `#[ignore]` together with the first, restore after the fix |
| `net::p2p::tests::gate_*` (4) | timing-sensitive under load; in a full parallel run `gate_g` failed at `p2p_tests.rs:985` (guest 11: 5 instead of 6) | already retries 3; keep, but do not run in 3 configurations; investigate the race separately |
| `max_ai_llm::replay_without_llm::the_scripted_llm_is_reproducible_run_to_run` (`QA-FLAKE-REPLAY`) | CI 2026-12-06: `left: 76, right: 77` ticks; passed on the next attempt. A real `TcpHttpTransport` + local mock server + driver thread, so the reply arrival time changes the tick count | targeted `retries = 3` override in `.config/nextest.toml` (`test(the_scripted_llm_is_reproducible_run_to_run)`); the generic `ci` retries 2 were not enough. A deterministic fix needs a virtual clock in the driver loop — separate item |
| `ai_turn_timer`, `turn_based`, `presentation_gate` | real timers/clocks | retries 2 (ci) is enough; watch the nightly |

---

## 6. The plan

### 6.1. P0 — today (unblock CI)

1. **The soak quarantine.** One `#[ignore]` with the reason `BLOCKER QA-SOAK-CLOSE-HANG:
   builtin turn does not close in the soak scenario (>49 min for 6 turns); fix
   pending` instead of `cfg_attr(not(has_original_data), ignore)` (the attribute
   duplication only gives a `warning: unused attribute` and keeps the wrong reason —
   do not mix them). The test stays in the tree as a reproducer; it is **not** run
   in nightly until the fix. File the `QA-SOAK-CLOSE-HANG` ticket in
   `qa/plans/qa-backlog.md` when executing the plan.
2. **Split the set with the nextest profiles** (no test-code edits):
   `ci` — without `binary(bt_training)`/`binary(soak)`; `nightly` — everything, the heavy
   tests in `test-group = "heavy"` (`max-threads = 1`), so the 39 tests do not
   spin up 156 threads.
3. **CI: do not run the full set three times.** default — the full fast set;
   `--features sound` — only the sound binaries; `--no-default-features` —
   only `binary(maxgame)` + `main_thread_stack`; the rest — `cargo check`.
4. **A wall-clock fuse in `run_soak`**: if the run's total time
   exceeds, say, 120 s — `Err` with a clear message (now the frame
   fuse allows up to 50 min).

The expectation: the PR CI 45–60 min → **≤ 8 min** (one run) + 2–3 min of the feature configs.

### 6.2. P1 — the nightly script and workflow

`cicd/scripts/nightly.sh` (bash, like the other scripts):

```bash
#!/usr/bin/env bash
# Nightly depth run: heavy AI grids, external projects, full QA/soak.
set -euo pipefail
ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT/game-client"
cargo nextest run --profile nightly --run-ignored -E 'not binary(soak)'
cargo test --doc
cd "$ROOT/max-brh-server"      && cargo nextest run --workspace --retries 2
cd "$ROOT/qa/tools/art-bank" && cargo test --release
cd "$ROOT/qa/tools/remaster-encode" && cargo test --release
# P4: soak remains a release gate (ci.sh stage 4/4) until the builtin close-hang is fixed.
```

`.github/workflows/nightly.yml` — `schedule` (03:00) + `workflow_dispatch`;
the runner — a self-hosted 8+ core one or `ubuntu-latest` with `timeout-minutes: 120`;
the artifacts — `junit-nightly.xml`, the `qa/out/scripted-ai-cycle*/` reports.
The `origins/max-original/` data — from a cache/artifact (as in the commit 357822f1), otherwise
the nightly loses half the gates.

### 6.3. P2 — merging the duplicates (1–3 days, Developer + QA)

1. `cycle4_report` + `cycle4_seed_determinism` → one test: the grid is computed once,
   the determinism is checked by repeating one seed of the already played ones.
2. `cycle5_report` + `cycle5_tournament_determinism` → one test (the tournament already
   contains all the seeds).
3. `cycle6_long_soak_report` + `cycle6_long_soak_determinism` → one test
   (the determinism — a seed-0 repeat inside the report).
4. Fold `cycle3_scenario_matrix` into `cycle4_report` as a historical section
   (the Full mode is already in the FoW grid).
5. `baseline_vs_builtin` and `strategy_matrix_vs_builtin` — keep in nightly as
   historical reports, remove from the PR CI.
6. `qa_driver`: in CI — the parser, the assert failure, V70 and `sp-full`; the full
   `cargo-full`/`move-input`/`research-help`/`recorded`/`edge-cases` — nightly.
7. `hd_presentation`: in CI — the fallback/identity/one terrain; the rest — nightly.
8. In `bt_training` raise the `cycle3_workers` limit (now `clamp(1,4)`) for
   nightly: one test in `test-group = "heavy"` may take all the cores.

The expected saving: ≈215 s of the 644 s of the fast set; bt in CI — 0 s (nightly).

### 6.4. P3 — the soak defect (mandatory before the release)

- The reproduction: `cargo test -p max_app --test soak
  short_headless_soak_completes_and_is_deterministic` (the data present); the
  `QA-SOAK-CLOSE-HANG` ticket.
- The closing criteria: 6 turns < 5 s, frames per turn < 5 000 (now ≈50 000),
  both runs give one digest; add `max_wall` to `SoakOptions` and the check
  into the test.
- Until it is closed: the test `#[ignore]` with the ticket, the release soak gate — the `ci.sh` 4/4 stage
  (100+120 turns, `release-checklist.md` §2.9); per the checklist it passes.
  The owner decides whether it stays mandatory until the defect fix.
- The owner's decision: **do not block the release with the test**, but block the release
  with the defect (the AI turn does not close) — that is a P4 gate, not a "long test".

### 6.5. The proposed `.config/nextest.toml`

```toml
[test-groups.heavy]
max-threads = 1

[profile.ci]
retries = 2
fail-fast = false
junit = { path = "junit.xml", report-skipped = "ignored" }
default-filter = 'not (binary(bt_training) | binary(soak))'

[[profile.ci.overrides]]
filter = 'binary(bt_training) | binary(soak)'
test-group = 'heavy'

[profile.nightly]
retries = 1
fail-fast = false
junit = { path = "junit-nightly.xml", report-skipped = "ignored" }

[[profile.nightly.overrides]]
filter = 'binary(bt_training)'
test-group = 'heavy'
```

Plus `slow-timeout = { period = "120s", terminate-after = 3 }` in `ci` — so a
future "silent hour" is caught as a failure in 6 min, not as a hung job.

### 6.6. The target times

| Lane | Contents | Machine | Goal | Now |
|---|---|---|---:|---:|
| PR CI (default) | the fast set ≈3280 | 2 vCPU, cache | **≤ 8 min** total | 15–20 min (×3 configurations 45–60) |
| PR CI (sound/headless) | ≈100 tests + `cargo check` | 2 vCPU | ≤ 3 min each | the full set ×2 |
| Nightly | + bt 39, art-bank 135, server 371, soak | 16T, the data | **≤ 60 min** | ≈55 min of `game-client` alone |
| Release | the full CI + QA/golden + soak-100/120 + smoke | 8 Docker cores | **≤ 2 h** | P8: 566 s (the old set) |

The PR-CI budget after P2: 644 − 215 ≈ 430 s of the sum; at 2 vCPU ≈ 4–5 min + the tail and
the build ≈ 7–8 min.

---

## 7. The answer to the owner's question: "is this many really needed?"

**Yes, as coverage — needed; as the default CI — no.** The arguments:

1. **The count ≠ the cost.** The 3322 tests are justified for a bit-for-bit port; but
   41 tests (1.2 %) give ≈85 % of the time. The problem is not the test count, but that
   the experiments stand in one row with the gates.
2. **The matrices give no new per-commit signal.** bt_training is deterministic:
   the same seeds give the same numbers; a run on every commit is a repetition
   of yesterday's report, not a property check. Their value — on a decision-tree
   change (rare) and at a release.
3. **They are already duplicated.** The "report ↔ determinism" pairs — two runs of one
   grid; the cycle-3 grid is part of cycle-4; `qa_driver` duplicates `ci.sh`.
   The merging saves ≈215 s without a coverage loss.
4. **The three configurations multiply, not deepen.** `sound`/headless do not change
   the AI/simulation; running the matrices there is a triple pay for a zero signal.
5. **Nightly keeps the depth.** The same tests, the same seeds, the same report; the difference
   is only the schedule. An AI regression is caught within a day, not 45 minutes
   before the merge.
6. **A smoke representative in CI is mandatory.** One "1 scenario × 1 seed ×
   1 mode" run (≈2–4 s) checks that the grid path is alive; the full matrix — at night.
7. **Risk management.** The only risk — a detection delay of a balance/tree
   change; it is covered by nightly + the release gate and the report reviews. The
   "CI hangs for 3 hours and gets disabled" risk — already a reality today.

---

## 8. The owner's decisions / open questions

1. **Soak:** confirm the `#[ignore]` quarantine + the ticket and the fix priority
   (the P4 gate). The alternative — fix right away, but then the PR CI stays red/
   hung for the fix duration.
2. **The nightly runner:** a self-hosted 8+ core one (with the data) or `ubuntu-latest`
   (without the data, some gates skip)? That decides where `origins/max-original/`
   and the report artifacts live.
3. **The CI threshold:** "≤8 min" at 2 vCPU or "≤10 min" at 4 vCPU? The P2 budget is computed
   for 8 min.
4. **The M1–M5 thresholds** for the bt grids (`scripted-ai-training.md` §5) — until
   they are fixed, the grids stay reports, not gates; this strengthens the nightly
   argument.
5. **The fate of `baseline_vs_builtin`/`strategy_matrix`** — historical reports or
   live gates? The proposal: nightly, no PR thresholds.

---

## Appendix A. The reproduction commands

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cd game-client

# the inventory
cargo nextest list --workspace

# the fast set, the isolated times (the JUnit: target/nextest/ci/junit.xml)
cargo nextest run --workspace -E 'not binary(soak) and not binary(bt_training)' `
  --test-threads 1 --retries 0 --profile ci --no-fail-fast

# bt_training whole with the CI settings (the oversubscription effect)
cargo nextest run -p max_drivers -E 'binary(bt_training)' --retries 0 --profile ci

# one heavy test
cargo nextest run -p max_drivers -E 'test(=cycle4_report)' `
  --test-threads 1 --retries 0 --profile ci

# soak (careful: before the fix it may run > 49 min)
cargo nextest run -p max_app -E 'binary(soak)'

# the external projects
cd ../max-brh-server;            cargo nextest run --workspace
cd ../qa/tools/art-bank; cargo test --release
```

## Appendix B. The raw data and caveats

- `qa/out/test-audit-2026-12-04/` — the JUnit/logs of the measurements:
  `fastsuite.junit.xml` (3281 run + 6 skip), `bt_parallel.junit.xml` (39 tests,
  298.6 s), `bt-serial-results.csv` (the 19 heavy ones separately),
  `full_parallel.log` (the full set without soak, 16 threads), `server.log`,
  `artbank-*.log`.
- The times — the debug profile, a warm build, retries=0; on a 2-vCPU CI runner they
  are higher (the lower bound — the sum/2). The JUnit records the **test time**, not the build.
- `max_app::soak` was stopped forcibly; no JUnit was produced for it —
  "> 49 min" is recorded by the wall clock.
- `art-bank::reproduce` is skipped on this checkout (no
  `game-assets/hd/sources_x4`); the ≈700 s figure — the owner's measurement on a machine with
  the frozen bank.
