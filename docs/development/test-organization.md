# Test organization (role rules)

Canonical rules of test placement and acceptance. Tooling: `cargo test` +
`cargo-nextest` + `rstest` + (optionally) `insta`. Version 0.1 · 2026-11-25.

## Key principle

**Tests do not live in business-logic files, except unit tests.** Separation
of responsibility: unit tests — next to the private logic, integration tests —
through the public API in `tests/`, golden/CRC — in `qa/`. A test in a
logic file means test code in a production crate and masked regressions during
refactoring.

## Where tests live (by type)

| Type | Location | What it checks |
|---|---|---|
| unit | `#[cfg(test)] #[path = "foo_tests.rs"] mod tests;` in `src/foo.rs`, the body — `src/foo_tests.rs` | private functions/invariants unreachable through the public API |
| integration | the crate's `tests/*.rs`, **not** in `src/` | the public API, a scenario (`GameUniverse`, network, save/load) |
| golden/CRC | `qa/` or `tests/golden/`, **not** in `src/` | 1:1 visuals, digests |
| property-based | `tests/` or `#[cfg(test)]` with the "property" mark | invariants (round-trip, determinism, channel equivalence) |

## Why tests live in two places (the placement principle)

There are **two different kinds of tests**, and they compile differently:

1. **Unit tests** compile **inside** the crate as part of its module tree
   (`#[cfg(test)]`). Therefore they see **the private**: private functions,
   `pub(crate)` types, private fields. They live in `src/` — otherwise they
   would lose private access. `#[path = "foo_tests.rs"] mod tests;` gives
   **physical** separation (the test in a separate file, no "porridge" in
   `foo.rs`), but **logically** the module stays inside the crate — private
   access is kept, nothing is opened `pub`.

2. **Integration tests** compile as **separate binaries** linked to the crate
   and seeing **only the public API** (like an external consumer). They live
   in `tests/` because they check the whole public contract.

**Corollary:** "collect everything in `tests/`" is impossible — private items
are invisible from outside, and they would have to be opened `pub` (weakening
encapsulation). So two places is not duplication but **two verification
layers**: `src/` — the internals, `tests/` — the public contract.

**Placing a concrete test:**
- the test touches **the private** (a function/field/`pub(crate)`) → unit,
  `src/foo_tests.rs`;
- the test goes **only through the public API** (like external code) →
  integration, `tests/`;
- in doubt → integration, and if the public API is insufficient — that is a
  signal to the Architect (Ar2), not a reason to open `pub` for a test.

## Role requirements

### Analyst
- **A1.** The specification for each block states: unit tests (and in which
  module), integration tests (and in which `tests/*.rs`), golden/CRC (and
  whether the references need updating — with justification), property-based
  (which invariants).
- **A2.** States a **property**, not a tool: "starting from the registry is
  equivalent to starting directly by `snapshot_bytes`", "save/load round-trip
  byte-for-byte". The tool — the Developer's.
- **A3.** For each test — an acceptance criterion: "test X proves property Y;
  on regression it fails with message Z".
- **A4.** Flaky (timing/network) — a separate category: "needs
  `--retries`/`GATE_LOCK`".
- **A5.** No "tests for coverage's sake": no property — no test.

### Architect
- **Ar1.** Approves the structure: unit in `src/`, integration in `tests/`,
  golden in `qa/`.
- **Ar2.** The public API is the only entry point of integration tests; a
  `universe_mut()` request is a signal of a missing API, not a reason to add
  `pub` (regression C3).
- **Ar3.** `cargo-nextest` — the CI standard (with `--retries`), not
  `cargo test`.
- **Ar4.** `rstest` — only for tabular cases/shared fixtures.
- **Ar5.** `insta` — optional, only for new snapshots without golden
  infrastructure, marked "why not golden".
- **Ar6.** Integration tests in `src/` are forbidden
  (GameUniverse/network/save-load).

### QA
- **Q1.** Acceptance of a test by the criterion, not by "green": does the test
  fail on regression?
- **Q2.** Separation audit by grep: `src/` — only `#[cfg(test)]` unit;
  `tests/` — integration; `qa/` — golden.
- **Q3.** Flakes — triage like golden-triage; passes in isolation →
  `--retries`/`GATE_LOCK`.
- **Q4.** CI on nextest? `--retries` configured? JUnit XML generated?
- **Q5.** Golden/CRC — references are updated only with an entry in
  `golden-triage.md`.
- **Q6.** On review: does the test check a property or "call and not crash"?

### Developer
- **D1.** The test in the right place by type (the table above).
- **D2.** `#[test]` in `src/foo.rs` — only inside `#[cfg(test)] mod tests`.
- **D3.** `cargo nextest run` locally and in CI; `cargo test` — for doctests.
- **D4.** `rstest` — only `#[case]`/`#[fixture]`.
- **D5.** `insta` — only with the Architect's approval, `cargo insta review`.
- **D6.** Do not paper over flakes: no `#[ignore]` without a backlog entry; no
  "timeout to infinity"; state "timing-sensitive → retries/GATE_LOCK or
  rewrite".
- **D7.** A compile-time assert for constant "locks" (`const { assert!(!X) }`)
  — the regression is caught at build time.
- **D8.** The failure message explains the property: `assert_eq!(a, b,
  "registry start must equal direct start by snapshot_bytes; see ADR-...")`.
- **D9.** No `#[cfg(test)]` branches in production paths.
- **D10.** The review checklist before commit: place? property? fails on
  regression? flaky? does the message explain?

## Run channels: CI-fast and nightly

The suite is split into two channels (the audit and rationale —
`qa/plans/test-optimization.md` §5–§6). Configuration —
`game-client/.config/nextest.toml`.

| Channel | What runs | Command (from `game-client/`) |
|---|---|---|
| **CI-fast** (PR) | all regression gates, 30 focused AI-decision tests and one representative of each grid: `bt_training::the_cycle_grid_path_plays_one_cell`, `qa_driver::sp_full_script_passes_through_the_real_input_path`, HD fallback/identity/one terrain | `cargo nextest run --profile ci` |
| **Nightly** (depth) | the heavy `bt_training` grids (`#[ignore]` with a reason), the full `.qa` scenario bank, the HD bank/VRAM/soak, the `asset_inventory` manifest | `cargo nextest run --profile nightly --run-ignored all -E 'not binary(soak)'` |

The whole nightly channel (game-client + doctests + `art-bank`/`remaster-encode`)
runs with a single command `bash cicd/scripts/nightly.sh`; in GitHub
Actions — `.github/workflows/nightly.yml` (03:00 UTC and a manual trigger; the
licensed `origins/max-original/` data is restored from the Actions cache, an empty
cache is an explicit preflight failure).

Rules:
- a heavy/matrix test is marked `#[ignore = "nightly lane only: …"]` — the
  reason is visible in JUnit (`report-skipped = "ignored"`), the test stays
  reproducible;
- the full `.qa`/HD scenarios are **not** marked `#[ignore]` (they already
  have the data gate `cfg_attr(not(has_original_data), ignore = …)`): the
  CI-fast run excludes them via the `default-filter` of the `ci` profile by
  exact names;
- the heavy grids go into `test-groups.heavy` (`max-threads = 1`): each
  already brings up its own match pool; a parallel run oversubscribes the
  cores instead of speeding the run up;
- the `max_app::soak` soak repro tests are quarantined under
  `QA-SOAK-CLOSE-HANG` (`qa/plans/qa-backlog.md`) and do not enter
  nightly until the fix; the release soak gate — stage 4/4 of
  `cicd/ci.sh`.

When adding a heavy test: `#[ignore]` with a reason + the name in the
`default-filter` of the `ci` profile (if an explicit exclusion from the PR
channel is needed) + in `test-groups.heavy` where required; see D6.

## The process rule (owner)

The rule is fixed here and in `AGENTS.md`. **The audit of accumulated tests**
(moving integration tests from `src/` to `tests/`) — in the backlog, priority
"on touch of the modules".

## Integration tests in `src/` — cluster status (Phase 3.1)

Recorded 2026-12-05 (restructuring-plan.md step 3.1, finding № 8; owner
decision 9). **The policy is "on touch"**: a cluster moves only when its own
module changes, there is no forced phase, and **no cluster was moved when this
status was taken**. New integration tests in `src/` stay forbidden (Ar6,
`check_test_placement.py`).

Source of the cluster list — PLAN.md §8 "Test audit (integration tests in
src/)". Volume — the test modules only: files, total lines, `#[test]` +
`#[rstest]` functions (counted 2026-12-05; re-measured 2026-12-06 by the
wave-3 audit). Every cluster carries an "on touch" ticket; the ticket ids are
also listed in PLAN.md §8 under the same cluster names.

| Cluster | Ticket | Files (`crates/*/src/`) | Volume | Touch when | Lock |
|---|---|---|---|---|---|
| **max_core — scenario facade** | `TEST-AUDIT-1` | `max_core/src/universe/scenario_tests/{mod,gate3,load_resume,turn,universe}.rs` | 5 files, **2781** lines, 41 tests | `GameUniverse` (`enqueue`/`tick`) or a `GameState` mutator changes. The scenarios drive the facade against the legacy `GameState` path and reach the private `GameUniverse::state` field, so a move needs new public API first — the Architect (Ar2) | `check_test_placement.py` `BASELINE` |
| **max_app — network** | `TEST-AUDIT-2` | `max_app/src/net_tests.rs`, `src/net/{dispatcher,p2p,audit}_tests.rs` | 4 files, **3130** lines, 63 tests | `max_app/src/net.rs`, `src/net/{dispatcher,p2p,audit}.rs`, `NetworkDispatcher`, or the packet protocol (`max_net::wire`) changes | unit modules (`*_tests.rs` convention); the facade access in them is the migration risk (Ar2) |
| **max_net — transport** | `TEST-AUDIT-3` | `max_net/src/host_tests.rs`, `src/session_tests.rs`, `src/wire/{state,wire,network,reader,lobby}_tests.rs` | 7 files, **2963** lines, 81 tests | a wire projection (`state_sync_for`, `state_sync_tail`, `crc_barrier_for`, `complex_summary_for`, `UnitState::from_unit`), `Session`/`PeerLink`, or the packet codec changes | `check_maxnet_boundary.sh` `KNOWN_TESTS` grandfathers only `session_tests.rs` + `wire/state_tests.rs` (2 files, 429 lines, 14 tests, they build a real `GameUniverse`); the other 5 modules are plain unit tests of the crate's own API and stay in `src/` (D1) |
| **max_app — app level** | `TEST-AUDIT-4` | `max_app/src/lib_tests.rs` (wired from `lib.rs` by `#[cfg(test)] #[path = "lib_tests.rs"] mod tests;`) | 1 file, **256** lines, 7 tests | `App`, `AppDigest`, or the app-level wiring in `lib.rs` changes. The tests read `GameUniverse::default().snapshot()` as a digest fixture | none (passes the placement lock as a unit module) |
| **max_app — UI menus/panels** | `TEST-AUDIT-5` | `allocmenu`, `buildmenu`, `buildsite`, `panels`, `unitmenu`, `researchmenu`, `transfermenu`, `repairshopmenu`, `reports`, `unitstats`, `hud`, `winloss`, `render`, `drivers` — each `<name>_tests.rs` | 14 files, **7385** lines, 216 tests | the corresponding menu/panel/dialog module changes, or a menu test needs the rendering fixture. Borderline by PLAN.md §8: `GameUniverse::default()` is a rendering fixture here, so the move pays off only together with the fixture access becoming public (Ar2) | none (unit modules) |
| **Total** | 5 tickets | 5 clusters | **31 files, 16515 lines, 408 tests** | | split: 26 integration-style modules (14031 lines, 341 tests) + 5 unit modules (2484 lines, 67 tests) |

Notes:

- The clusters are an **audit list, not an exhaustive grep**: a further 12 test
  modules in `src/` reference `GameUniverse` outside PLAN.md §8 (`max_ai_llm`
  5, `max_core` 3, `max_drivers` 4; **3660** lines, 93 tests, re-measured
  2026-12-06). They exercise their own crate's public API (the driver, the
  observer, the BT), so they are unit tests by D1 and are outside this audit;
  reclassifying them is the Architect's call, not a mechanical move.
- Three more modules carry integration markers (`max_net::`/`Session`) but are
  in neither table: `max_app/src/host_tests.rs` (340 lines, 8 tests),
  `menu_tests.rs` (454, 10) and `ui_tests.rs` (931, 20). The four
  `max_app/src/qa/*_tests.rs` modules (1276 lines, 39 tests) drive the QA
  runner without an integration marker. Their classification is
  `TEST-AUDIT-6` (Ar2); they stay put until the Architect rules.
- The placement lock skips every `*_tests.rs` file
  ([`check_test_placement.py`](../../cicd/scripts/check_test_placement.py#L72)),
  so a new integration-style `max_app/src/net/rogue_tests.rs` using
  `GameUniverse` would pass; closing that structural gap is part of
  `TEST-AUDIT-6`.
- A move is not a file rename: the modules lose `pub(crate)` access, so the
  compile risk is real (restructuring-plan.md step 3.1, risk "medium"). The
  mitigation stays as recorded there — move without editing production code,
  stop and escalate to the Architect (Ar2) if new `pub` is needed, and run
  `cargo nextest run --profile ci` after each cluster.
