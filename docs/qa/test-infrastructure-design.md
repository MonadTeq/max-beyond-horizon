# Test infrastructure design — Ar1–Ar9

> Status: **ACCEPTED v1.0** (Architect, DeepSeek v4 Pro; 2026-12-06). Scope: the
> Ar-series of the test-infrastructure and telemetry program. The companion
> Analyst documents (the A-series: classification, registries, telemetry
> catalog) are [`test-catalog.md`](test-catalog.md),
> [`property-registry.md`](property-registry.md) and
> [`telemetry-catalog.md`](telemetry-catalog.md); the Developer/QA
> implementation tasks follow from §3–§11 of this document.
>
> Canon: [`../development/test-organization.md`](../development/test-organization.md)
> (Ar1–Ar6, Q1–Q6, D1–D10), [`../development/hard-requirements.md`](../development/hard-requirements.md)
> (HR-2.2, HR-3.x, HR-5.1), [`../conventions.md`](../conventions.md) (§3, §0.3),
> [`../../qa/plans/test-optimization.md`](../../qa/plans/test-optimization.md)
> (the lanes), [`../architecture/client/game-universe-facade.md`](../architecture/client/game-universe-facade.md)
> (the public API).

## 1. Summary

1. **Ar1 — structure.** The owner's `tests/{core,economy,ai,net,units,ui,telemetry}`
   tree is approved and realized as a **hybrid**: a new workspace-member
   integrator crate `max_tests` at the repository `tests/` (one explicit
   `[[test]]` target per category), while the existing per-crate
   `game-client/crates/*/tests/` integration tests **stay where they are**
   (D1, §3). Golden outputs — `qa/out/` (references — `qa/golden/`). Migration
   of the `src/` clusters stays **on touch** (owner decision 9), one cluster
   at a time, per the phase table §3.5.
2. **Ar2 — public API.** A test that cannot express itself through the public
   facade is a **missing-API signal**, escalated to the Architect; the answer
   is a documented public extension or a rewrite of the test — never
   `pub` for a test (D4, §4). The temporary `state()`/`state_mut()` accessors
   are removed in Stage B and must not be depended on.
3. **Ar3 — nextest.** `game-client/.config/nextest.toml` keeps `default`/`ci`/
   `nightly` and gains `report`, `ui`, `telemetry` profiles with exact
   retries/JUnit/filters (D5, §5); `ci.yml` is updated accordingly (D6).
4. **Ar4 — test tools.** `rstest` — only `#[case]`/`#[fixture]` (existing).
   `mockall` — **new**, dev-only, only at layer boundaries, never for the
   simulation, with an allowlist (D7, §6). `insta` — the existing Ar5 policy
   stands unchanged (§6.3).
5. **Ar5 — reporting.** `--profile report` → JUnit XML →
   `cicd/scripts/test-report.sh` → a self-contained HTML artifact in
   `ci.yml` (D8, §7).
6. **Ar6 — canon.** `test-catalog.md` / `property-registry.md` /
   `telemetry-catalog.md` are the canon trio; structure changes require a
   canon update and a review in the same change (D9, §8).
7. **Ar7 — locks.** `check_test_placement.py` keeps the `src/` grep lock and
   gains the category lock for the integrator (D10, §9).
8. **Ar8 — file sizes.** The 800-line rule is extended to test files (raw
   count) with grandfathering of the existing oversized files (D11, §10).
9. **Ar9 — telemetry.** `tracing` + `#[instrument(level = "debug", skip_all)]`
   on the **public** `tick`/`process_orders`/`evaluate_strategy`; the OTLP
   stack lives in `max_app` behind the `telemetry` feature and initializes
   **only** under `--debug-trace`; OTLP → Prometheus OTLP receiver is the
   preferred export, the Prometheus textfile the alternative; CRC neutrality
   is gated by a dedicated test (D12/D13, §11).

## 2. Decision summary (for the owner)

| № | Decision | Choice |
|---|---|---|
| D1 | Realization of `tests/` | **Hybrid (c)** — integrator crate `max_tests` at `tests/` with one `[[test]]` target per category (core/economy/ai/net/units/ui/telemetry); per-crate `tests/` unchanged; golden outputs = `qa/out/` (§3) |
| D2 | Placement rule for a new test | cross-crate scenario → `tests/<category>/`; crate-local through the crate's public API → the crate's `tests/`; private → `src/foo_tests.rs`; golden/CRC → `qa/` (§3.4) |
| D3 | Migration of `src/` clusters | on touch, one cluster at a time, by the table §3.5; the scenario facade is a **rewrite at Stage B**, not a move; production code untouched during a move |
| D4 | Public-API protocol | signal → Architect triage → documented extension or test rewrite; `pub` for a test is forbidden (regression C3); `state()`/`state_mut()` die in Stage B (§4) |
| D5 | nextest profiles | `default`/`ci`/`nightly` unchanged + new `report` (inherits `ci`, JUnit with success output), `ui` (category + UI module prefixes), `telemetry` (category binary, feature `telemetry`) (§5) |
| D6 | `ci.yml` | the main lane runs `--profile report`; new telemetry lane (`--features telemetry`, check + run + JUnit copy); new HTML report step + artifact (§5.3, §7.3) |
| D7 | mockall/rstest/insta | `mockall` — dev-only, boundaries only (drivers/LLM/net/app seams), never in `max_core`; `rstest` — tables/fixtures only; `insta` — the existing Ar5 policy unchanged (§6) |
| D8 | Reporting | `report` profile JUnit → `cicd/scripts/test-report.sh` → `index.html`; CI uploads it as the `test-report` artifact (§7) |
| D9 | Canon trio | `test-catalog.md` + `property-registry.md` + `telemetry-catalog.md` (all exist, Analyst); a structure change updates the canon + the locks in the same change (§8) |
| D10 | Placement locks | `check_test_placement.py` keeps the `src/` lock, gains the category lock (header declaration `//! Category: <cat>`) and telemetry terms; the `check_maxnet_boundary.sh` grandfather list shrinks as clusters move (§9) |
| D11 | 800-line test limit | raw line count for test files (`tests/*.rs`, `*_tests.rs`, integrator files); existing oversized files grandfathered, may only shrink (§10) |
| D12 | Telemetry dependency versions | `tracing` 0.1 (lock 0.1.44), `tracing-subscriber` 0.3 (0.3.23), `tracing-opentelemetry` 0.30, `opentelemetry` 0.29, `opentelemetry_sdk` 0.29 (`rt-tokio`, `trace`, `metrics`), `opentelemetry-otlp` 0.29 (`http-proto`, `reqwest-blocking-client`), `opentelemetry-stdout` 0.29 (the debug sink); `opentelemetry-prometheus` is not in the 2a graph and the textfile path stays deferred (§11.6) |
| D13 | Telemetry placement | `tracing` macros in `max_core` (and `max_drivers` for `evaluate_strategy`); the exporter stack in `max_app::telemetry` behind the feature `telemetry` (default OFF, the `--tracy` precedent); init only under `--debug-trace`; span/metric names — the [`telemetry-catalog.md`](telemetry-catalog.md) contract (§11) |
| D14 | Open forks | §12.2: the report lane profile, the shipped-build feature default, the local-only `ui` profile, the property-registry id scheme, the mockall start set |

## 3. Ar1 — the structure and its realization

### 3.1 The approved structure

```text
tests/                      # workspace member `max_tests` (the integrator crate)
├── Cargo.toml              # autotests = false; one [[test]] per category
├── src/lib.rs              # shared support (fixtures, helpers) — non-test code
├── core/main.rs            # [[test]] name = "core"   (binary(core))
├── economy/main.rs         # [[test]] name = "economy"
├── ai/main.rs              # [[test]] name = "ai"
├── net/main.rs             # [[test]] name = "net"
├── units/main.rs           # [[test]] name = "units"
├── ui/main.rs              # [[test]] name = "ui"
├── telemetry/main.rs       # [[test]] name = "telemetry"
└── fixtures/               # the existing synthetic data, untouched
                            # (fixtures/README.md, assets/PATCHES.RES)
```

The golden arm of the structure is **not** a `tests/` subdirectory: golden
references stay committed in `qa/golden/`, golden **outputs** (frames, diffs,
digests produced by tests) land in `qa/out/` — the single run-output directory,
gitignored (owner decision 5, [`../conventions.md`](../conventions.md) §0.1).
The integrator never writes into `tests/`; a category test that renders frames
writes them under `qa/out/<test-name>/`.

### 3.2 The three candidate realizations

| Criterion | (a) integrator crate at `tests/` | (b) categories inside every crate | (c) hybrid |
|---|---|---|---|
| Private-API access | none — integration binaries see only `pub` (true for **all** variants; the canon wants exactly this, §Ar2) | same | same |
| The owner's single `tests/` tree | exact | does not materialize (the axis crosses crates: economy is `max_core`, net is `max_net`+`max_app`, ai is `max_drivers`+`max_ai_llm`) | exact |
| Profile filters (`ui`/`telemetry`) | `binary(ui)` — one token | must enumerate dozens of binaries or name globs | `binary(<cat>)` |
| CRC/golden risk | zero for golden (outside the crate trees); CRC re-pins stay oracle-verified; the risk is behavioral for moved tests, mitigated per cluster | zero | zero |
| Migration cost | all 200+ per-crate test files would have to move for purity — churn with no signal | a rename per file inside each crate + duplicated category dirs | existing per-crate `tests/` stay; only `src/` clusters and **new** cross-crate tests enter the categories |
| Windowed (SDL) tests | cannot live here (`max_app` without default features) — they stay in `max_app` | unaffected | unaffected |

### 3.3 Decision — D1: hybrid (c)

The integrator crate `max_tests` carries **cross-crate scenarios** (a scenario
that drives two or more crates through their public APIs, or that is the
migration target of a `src/` cluster). **Crate-local integration** (one crate's
own public API) keeps living in that crate's `tests/` — this is the canon of
[`../development/test-organization.md`](../development/test-organization.md)
"Where tests live", it costs nothing to keep, and a forced move of 200+ files
is pure churn with no new signal. `(a)` pure was rejected on migration cost,
`(b)` on the missing owner tree and on the duplicated category axis.

The integrator manifest (excerpt):

```toml
[package]
name = "max_tests"
version.workspace = true
edition.workspace = true
license.workspace = true
autotests = false

[dependencies]
max_core = { path = "../game-client/crates/max_core" }
max_net = { path = "../game-client/crates/max_net" }
max_drivers = { path = "../game-client/crates/max_drivers" }
max_ai_llm = { path = "../game-client/crates/max_ai_llm" }
max_assets = { path = "../game-client/crates/max_assets" }
max_app = { path = "../game-client/crates/max_app", default-features = false }
tracing = "0.1"
tracing-subscriber = "0.3"

[dev-dependencies]
rstest.workspace = true

[features]
telemetry = ["max_app/telemetry"]

[[test]]
name = "core"
path = "core/main.rs"
# … one [[test]] per category (economy/ai/net/units/ui/telemetry)
```

`game-client/Cargo.toml` adds `"../tests"` to `members`. Each category is one
nextest binary, so the Ar3 filters are single tokens. The existing
`tests/fixtures/` stays a plain data directory — the relative
`tests/fixtures/assets/PATCHES.RES` paths used across `max_app` tests keep
resolving unchanged.

### 3.4 The placement rule (normative)

1. A test touches the private (`pub(crate)`, private fields) → unit,
   `#[cfg(test)] #[path = "foo_tests.rs"] mod tests;` in `src/`.
2. A test drives **several crates** through their public APIs, or is a
   `src/`-cluster migrant → integration, `tests/<category>/` of the
   integrator.
3. A test drives **one crate's own** public API → integration, that crate's
   `tests/` (unchanged rule).
4. 1:1 visuals/digests → `qa/` (references `qa/golden/`, outputs `qa/out/`).
5. In doubt → integration; an insufficient public API is an **Ar2 signal**, not
   a reason to open `pub` (§4).

Category map:

| Category | Typical subjects |
|---|---|
| `core` | `GameUniverse` scenarios (tick machine, save/load, CRC/snapshot gates) that cross crates |
| `economy` | production/research/storage/transfer economy scenarios |
| `ai` | driver/LLM/strategy scenarios (the future `evaluate_strategy` gates) |
| `net` | session/transport/dispatcher scenarios (max_net + max_app net seams) |
| `units` | unit roster, orders, combat at the unit level |
| `ui` | menu/panel/input logic that is headless-capable |
| `telemetry` | tracing/OTLP gates of §11 (feature `telemetry`) |

### 3.5 Migration phases (on touch, owner decision 9)

The cluster inventory is canonical in
[`../development/test-organization.md`](../development/test-organization.md)
"Integration tests in `src/` — cluster status" (31 files, 14 805 lines,
398 tests, recorded 2026-12-05). No forced phase; a cluster moves only when
its module changes. The rule: move without editing production code; if the
move needs new `pub` — stop, escalate to the Architect (Ar2); run
`cargo nextest run --profile ci` after each cluster; shrink the lock
grandfathers in the same change (§9).

| # | Cluster | Moves when | Target | Precondition |
|---|---|---|---|---|
| 1 | `max_core/src/universe/scenario_tests/` (5 files, 41 tests) | Stage B of the facade (`../development/game-universe-stage-b.md` §7 removes `state()`/`state_mut()` and makes the mutators `pub(crate)`) | `tests/core/` | **A rewrite, not a move**: the scenarios compare the facade with the legacy `GameState` path that needs the private `state` field; after Stage B that reference path is inexpressible from outside, so the cluster is replaced by public-API scenario tests (`GameUniverse` enqueue/tick vs the documented contract), and the old comparison dies with Stage B. `check_test_placement.py` `BASELINE` shrinks to empty |
| 2 | `max_app` network (`src/net_tests.rs`, `src/net/{dispatcher,p2p,audit}_tests.rs`; 4 files, 53 tests) | `src/net.rs`, the dispatcher, or `max_net::wire` changes | `tests/net/` | the needed facade surface is public or added per Ar2; the timing-sensitive P2P gates keep their `default`/`ci` retry overrides (§5) |
| 3 | `max_net` transport (`src/session_tests.rs`, `src/wire/state_tests.rs`; 2 files, 14 tests) | `Session`/`PeerLink` or the packet codec changes | `tests/net/` | the other 5 `max_net` `src/*_tests.rs` modules are plain unit tests of the crate's own API and stay (D1); `check_maxnet_boundary.sh` `KNOWN_TESTS` shrinks accordingly |
| 4 | `max_app` app level (`src/lib_tests.rs`; 7 tests) | `App`/`AppDigest` or the wiring in `lib.rs` changes | `tests/core/` | the digest fixture (`GameUniverse::default().snapshot()`) must be expressible publicly — it already is via the facade |
| 5 | `max_app` UI menus/panels (14 modules, 216 tests) | the corresponding menu/panel module changes | `tests/ui/` (headless-capable part) or stays | the `GameUniverse::default()` rendering fixture must be public (Ar2); windowed-only tests stay in `max_app` |
| — | the further 12 `src/` modules referencing `GameUniverse` (3104 lines, 93 tests) | — | stay | they exercise their own crate's public API and are unit tests by D1; reclassification is the Architect's call, not a mechanical move |

New integration tests in `src/` remain forbidden (Ar6, §9).

### 3.6 Golden = `qa/out`

Frames/diffs produced by `tests/ui` and `tests/core` CRC gates are written
under `qa/out/<scenario>/` (untracked). References live in `qa/golden/` and
move only through [`../../qa/plans/golden-triage.md`](../../qa/plans/golden-triage.md)
with an owner decision ([`../conventions.md`](../conventions.md) §3.3). The
integrator contains **no** golden references and **no** `.snap` files — the
`insta` policy of §6.3 is unchanged.

## 4. Ar2 — the public API is the only entry

### 4.1 The protocol

1. A test cannot express its scenario through the public facade →
   the [`test-catalog.md`](test-catalog.md) row records it as `Missing API:` —
   this is a **signal**, not a blocker hack.
2. The Architect triages:
   - **legitimate capability** (a facade pillar or a documented cross-crate
     operation) → a documented public extension on `GameUniverse`/`max_net`
     (the [`../architecture/client/game-universe-facade.md`](../architecture/client/game-universe-facade.md)
     contract), its unit test, and then the test;
   - **internals inspection** → the test is a unit test in `src/foo_tests.rs`
     (private access is legitimate there);
   - **neither** → split the scenario: the public part stays integration, the
     internals part becomes a unit test.
3. `pub` solely for a test is forbidden (regression C3,
   [`../development/test-organization.md`](../development/test-organization.md) Ar2).
   The concrete example: a test asking for `universe_mut()` — the facade's
   mutation surface is `submit`/`tick`/`apply_now`/`submit_remote`; a raw
   mutable accessor would be a second, unaccounted mutation path and is not
   added.
4. The temporary `GameUniverse::state()`/`state_mut()` accessors
   (`../../game-client/crates/max_core/src/universe.rs` §Stages) are scheduled
   for removal in Stage B — new tests must not depend on them, and the
   `scenario_tests` cluster (phase 1 of §3.5) is their last consumer.

### 4.2 Locks

- `check_test_placement.py` — the grep lock for new integration tests in
  `src/` (§9.1).
- `check_maxnet_boundary.sh` — the max_net → max_core read-only boundary
  (five projections + two data imports); any new cross-boundary call fails
  there.
- The review checklist HR-6.1 item 6 (the canon check before approval) and
  D9 (no `#[cfg(test)]` branches in production paths).

## 5. Ar3 — nextest profiles

### 5.1 The profile matrix

| Profile | Retries | JUnit | Filter | Purpose |
|---|---|---|---|---|
| `default` | 1 (P2P gates 3) | — | — | local runs |
| `ci` | 2 | `junit.xml`, skipped = `ignored` | the PR-fast `default-filter`, heavy override, `slow-timeout` | PR CI (unchanged) |
| `nightly` | 1 | `junit-nightly.xml` | `--run-ignored all -E 'not binary(soak)'` | depth lane (unchanged) |
| `report` | 2 (inherits `ci`) | `junit-report.xml`, `store-success-output = true` | inherits the `ci` filter | the reporting lane (§7) |
| `ui` | 2 | `junit-ui.xml` | `binary(ui)` + the `max_app` UI module prefixes | fast local UI loop |
| `telemetry` | 1 | `junit-telemetry.xml` | `binary(telemetry)` | the telemetry gates (§11), run with `--features telemetry` |

### 5.2 The exact additions to `game-client/.config/nextest.toml`

```toml
# Reporting lane (docs/qa/test-infrastructure-design.md Ar5): the same suite
# as `ci` (inherited filter/retries/slow-timeout), but the JUnit keeps the
# stdout of passing tests so the HTML report (cicd/scripts/test-report.sh)
# can show the diagnostic context. The transitive inheritance needs a recent
# nextest (CI installs the latest via taiki-e/install-action).
[profile.report]
inherits = "ci"
junit = { path = "junit-report.xml", report-skipped = "ignored", store-success-output = true }

# Fast UI loop (Ar3): the ui category of the tests/ integrator plus the
# max_app lib UI modules (the cluster list of test-organization.md
# "max_app — UI menus/panels"). The prefixes are module paths as reported by
# `cargo nextest list`; QA verifies them against the list at implementation.
[profile.ui]
inherits = "default"
retries = 2
fail-fast = false
junit = { path = "junit-ui.xml", report-skipped = "ignored" }
default-filter = 'binary(ui) | test(allocmenu::) | test(buildmenu::) | test(buildsite::) | test(panels::) | test(unitmenu::) | test(researchmenu::) | test(transfermenu::) | test(repairshopmenu::) | test(reports::) | test(unitstats::) | test(hud::) | test(winloss::) | test(render::) | test(drivers::)'

# Telemetry gates (Ar9): the tests/telemetry category binary; run with
# `cargo nextest run --profile telemetry --features telemetry` — the feature
# enables max_app/telemetry (and the integrator's passthrough).
[profile.telemetry]
inherits = "default"
retries = 1
fail-fast = false
junit = { path = "junit-telemetry.xml", report-skipped = "ignored" }
default-filter = 'binary(telemetry)'
```

### 5.3 `ci.yml` update

1. **Main lane** — the `cargo nextest run --profile ci` step changes to
   `--profile report`; the JUnit copy becomes
   `cp target/nextest/report/junit-report.xml target/nextest/junit-default.xml`;
   the `LD_LIBRARY_PATH` env stays, and the upload path list adds
   `game-client/target/nextest/report/junit-report.xml` as the live report of
   the current run (the `report` profile inherits the `ci` selection, so the
   gates are identical).
2. **Telemetry lane** (new step, after the headless lane):
   `cargo check --features telemetry --all-targets`, then
   `cargo nextest run --profile telemetry --features telemetry`, then
   `cp target/nextest/telemetry/junit-telemetry.xml target/nextest/junit-telemetry.xml`
   (the same `LD_LIBRARY_PATH` env).
3. **Report step** (new, Ar5): `bash cicd/scripts/test-report.sh …` (§7.3).
4. The `ui` profile is **not** a CI step — its content already runs in the
   `report` lane; it exists for the local loop.

## 6. Ar4 — rstest / mockall / insta

### 6.1 rstest

Already in `[workspace.dependencies]` (0.29, dev-only). Rules: only
`#[case]` (table-driven cases) and `#[fixture]` (shared setup); never a
substitute for a property statement (A2 — a row states the property, the tool
is the Developer's). Consumers declare `rstest.workspace = true` in their
`[dev-dependencies]`.

### 6.2 mockall — new, boundaries only

`mockall` is **not** in the workspace yet. Rules:

1. Dev-dependency only; added once to `[workspace.dependencies]`
   (`mockall = "0.13"`) and per approved consumer.
2. Only at layer boundaries, never for the simulation: the `Driver` trait and
   the host seams of `max_drivers`, the LLM client boundary of `max_ai_llm`,
   the transport seams of `max_net`, the slot wiring of `max_app`.
   **Forbidden in `max_core`**: the simulation must stay real — a mock of
   `GameUniverse`/`GameState` would break the determinism discipline and mask
   regressions (HR-3.x, the bit-for-bit port).
3. A mock never appears in a production path (`#[cfg(test)]`-only; D9).
4. Every new consumer needs the Architect's approval and an entry in the
   allowlist of this document (the `insta` precedent,
   [`../conventions.md`](../conventions.md) §3.4). The start set: `max_drivers`,
   `max_ai_llm`, `max_net`, `max_app` (D14.5). A `check_mockall_policy.py`
   lock mirrors `check_insta_policy.py` when the first consumer lands.

### 6.3 insta — unchanged

The Ar5 policy of [`../conventions.md`](../conventions.md) §3.4 stands: one
approved consumer (`max_assets`), the "why not golden" mark,
`check_insta_policy.py`, no review artifacts. The integrator is **not** an
insta consumer in this design; if it ever becomes one, the approval must also
extend the `SNAPSHOT_DIR` pattern of
`../../cicd/scripts/check_insta_policy.py` (today it matches only
`game-client/crates/<crate>/tests/snapshots/`).

## 7. Ar5 — reporting

### 7.1 The report profile

`--profile report` (§5.2) produces
`target/nextest/report/junit-report.xml` with `store-success-output = true`
(the same suite and retries as `ci`). Local flow:

```sh
cd game-client
cargo nextest run --profile report
bash ../cicd/scripts/test-report.sh target/nextest/report/junit-report.xml
# → target/nextest/report/index.html
```

### 7.2 `cicd/scripts/test-report.sh`

A bash wrapper (the `nightly.sh` style) around a stdlib-only Python converter
(`cicd/scripts/junit_to_html.py`, the `check_*.py` style — no new
dependencies): it takes one or more JUnit XML files plus an output directory
and writes a single self-contained `index.html` (inline CSS, no JS): per-suite
summary (pass/fail/skip/retried-FLAKY counts and wall times), the failure
table (suite, test, message, tail of the captured output), the skipped table
with the `#[ignore]` reasons, and a link back to the raw XML. Exit code 0 with
an empty `index.html` summary section when no XML is given (the CI
`if-no-files-found: warn` behavior stays meaningful).

### 7.3 The CI artifact

New `ci.yml` step after the JUnit upload:

```yaml
- name: Test report (HTML)
  if: always()
  run: |
    bash cicd/scripts/test-report.sh \
      game-client/target/nextest/report \
      game-client/target/nextest/junit-default.xml \
      game-client/target/nextest/junit-sound.xml \
      game-client/target/nextest/junit-headless.xml \
      game-client/target/nextest/junit-telemetry.xml
- name: Upload the test report
  if: always()
  uses: actions/upload-artifact@v4
  with:
    name: test-report
    path: game-client/target/nextest/report/index.html
    if-no-files-found: warn
```

## 8. Ar6 — the canon trio

1. [`test-catalog.md`](test-catalog.md) — exists (Analyst): the
   classification template (six fields), the category table, the QA-area
   coverage, the catalog hub.
2. [`property-registry.md`](property-registry.md) — exists (Analyst): the
   requirement rows under area sections (economy §3, units §4, layers §5)
   with the status lifecycle `planned`/`covered`/`partial`/`exempt` (per
   `test-catalog.md` §4.2).
3. [`telemetry-catalog.md`](telemetry-catalog.md) — exists (Analyst): §3 —
   the four owner-given metric names, §4 — the span names, §6 — the canonical
   name/attribute table, §7 — the verification pattern. §11 of this document
   implements it and answers its §8 open decisions (§11.8).

Review rule: a **structure change** (a new category, a category rename, a
profile filter change, a span/metric rename, a template field change) updates
the canon **and** the locks in the same change — `check_test_placement.py`
(§9), `nextest.toml` (§5), `ci.yml`, `check_insta_policy.py` where relevant.
The Architect approves category/layer changes, QA approves status flips, the
owner resolves canon conflicts (HR-5.5).

The three open decisions of `test-catalog.md` §6 are answered here:

1. **Registry ids** — keep `PR-` with an area letter: `PR-E-` economy,
   `PR-U-` units, `PR-A-` AI/net layers, `PR-C-` core/CRC, `PR-T-` telemetry
   (the plain `PR-xxx` scheme would collide across areas).
2. **Flaky budget** — the retries already live in the profiles (§5); a test
   that needs more than the profile's retries to pass is a **defect**, not a
   configuration request (D6 of
   [`../development/test-organization.md`](../development/test-organization.md)).
3. **Telemetry pre-fill** — field 6 may be pre-filled only from a
   [`telemetry-catalog.md`](telemetry-catalog.md) entry with status `planned`;
   the test gates on that entry id and is honest-skipped until the metric
   exists.

## 9. Ar7 — the placement locks

### 9.1 `check_test_placement.py` — verified and extended

Today (`../../cicd/scripts/check_test_placement.py`): scans
`game-client/crates/*/src/**/*.rs`, skips `*_tests.rs` (the unit convention),
grandfathers the `scenario_tests/` `BASELINE`, flags any test module touching
`GameUniverse`/`NetworkDispatcher`/`max_net::`/`PeerLink`/`Session`/
save-load terms. This lock stays as is (the `BASELINE` shrinks per §3.5).

The extension — a **category lock** for the integrator:

1. Known categories: `core`, `economy`, `ai`, `net`, `units`, `ui`,
   `telemetry`; a `.rs` file under an unknown `tests/` subdirectory is a
   violation.
2. Every integrator test file declares its category in the header —
   `//! Category: core` (first doc line); a mismatch between the declaration
   and the directory is a violation. The declaration is authoritative; the
   checker does not guess by keywords.
3. The `INTEGRATION` regex gains the telemetry terms (`opentelemetry`,
   `tracing_subscriber`, `OTLP`) so a telemetry integration test misplaced in
   `src/` is caught by the existing scan.
4. The scan roots become: `game-client/crates/*/src/` (unchanged lock) and
   `tests/{core,economy,ai,net,units,ui,telemetry}/` (category lock).

### 9.2 The boundary grandfathers

`check_maxnet_boundary.sh` `KNOWN_TESTS` (2 files, 429 lines, 14 tests) and
`check_test_placement.py` `BASELINE` (1 directory) shrink in the same change
that migrates their clusters (§3.5 phases 1 and 3); a stale grandfather entry
is already a violation in `check_file_sizes.py` (the `missing` check) — the
same hygiene applies to the new lists.

## 10. Ar8 — the 800-line test-file limit

### 10.1 What the lock covers today (verified)

`../../cicd/scripts/check_file_sizes.py` counts **non-test** lines (it masks
`#[cfg(test)]` items) with the limit 800 (HR-2.2). `is_test_only` exempts
everything under a `tests`/`scenario_tests` directory **and** every
`*_tests.rs` side file — i.e. test files are **not** limited today. Measured
on this checkout, the top oversized test files include
`max_drivers/tests/bt_training.rs` (7645), `max_core/src/unit_order_tests.rs`
(2394), `max_app/tests/app.rs` (1823), `max_core/tests/production.rs` (1816),
`max_app/tests/hd_presentation.rs` (1450), `max_app/src/settings_tests.rs`
(1409) and dozens more above 800.

### 10.2 The extension

1. **Test files get a raw 800-line limit** (no `#[cfg(test)]` masking — a test
   file is test code end to end): the crate `tests/*.rs` + `tests/support/`,
   the crate `src/*_tests.rs`, and the integrator's category files. The
   production masker stays unchanged for non-test files.
2. The integrator's `src/lib.rs` (support code) is **not** a test file: it is
   counted by the existing non-test 800 rule.
3. **Grandfathering:** a `TEST_GRANDFATHERED` set in the script lists every
   existing test file above 800 (generated at implementation with a
   `--list-test-over` mode); it may only shrink, on touch of the file — the
   same discipline as `HARD-DEBT-1` ([`../conventions.md`](../conventions.md)
   §2.6). A new test file enters below 800; a split updates the set in the
   same change.
4. `qa/tools/*` workspaces keep their own rules (they are separate Cargo
   projects, not the `game-client` workspace).

### 10.3 Why raw counting

`#[cfg(test)]` masking makes sense only where test code sits inside a
production file; in a dedicated test file the mask would count near-zero
lines and the limit would stop enforcing anything. The raw count also keeps
the rule trivially reviewable by hand.

## 11. Ar9 — telemetry

### 11.1 Optionality — `--debug-trace`

The flag (and `MAXBRH_DEBUG_TRACE=1`, the `--tracy`/`MAXBRH_TRACY` precedent
of `../../game-client/crates/max_app/src/cli.rs`) joins the hand-rolled `Cli`.
**Without the flag OTLP is never initialized**: the init is a single call
site in `main.rs` after parsing —

```rust
let _telemetry = if cli.debug_trace { max_app::telemetry::init(cli.trace_exporter()) } else { None };
```

`max_app::telemetry::init` returns `None` when the build lacks the `telemetry`
feature (then the run reports it and continues — the `--tracy` message
pattern). The returned guard shuts the pipeline down (flush + drop) at exit.
No exporter, no background task, no socket when the flag is absent.

### 11.2 Export paths

The instrumented surface is the [`telemetry-catalog.md`](telemetry-catalog.md)
contract: the four owner-given metrics of its §3
(`game_tick_duration_seconds`, `units_active`, `commands_processed_total`,
`ai_strategy_switches_total`), recorded through the OpenTelemetry SDK meter at
the catalog's update points, plus the `#[instrument]` spans of §11.3 exported
as traces. Both ride the same exporter:

- **Preferred — OTLP → Prometheus.** `opentelemetry-otlp` pushes metrics over
  HTTP/protobuf to the Prometheus OTLP receiver
  (`--web.enable-otlp-receiver` on the Prometheus side; default endpoint
  `http://localhost:4318/v1/metrics`, `MAXBRH_OTLP_ENDPOINT` to override); the
  spans go to the same endpoint as OTLP traces for any OTLP-capable trace UI.
  No collector hop is required.
- **Alternative — textfile.** The same SDK metrics exported in the Prometheus
  text exposition format into a file (`--debug-trace textfile:<path>`),
  scraped via the node_exporter textfile collector or inspected by hand —
  the offline/QA-machine path with no network stack.

### 11.3 Isolation — public methods only

`#[tracing::instrument(level = "debug", skip_all)]` lands on exactly three
**public** methods and nowhere else:

| Span (the catalog name, §4) | Where | Status |
|---|---|---|
| `game.tick` | `GameUniverse::tick` (`max_core`, `universe_lifecycle.rs`) — the **public facade** method | exists — public |
| `game.process_orders` | `GameUniverse::process_orders` (`max_core`, `universe_turn.rs`) — the **public facade** method | exists — public; not called by `max_app`, so the span/`orders` phase stays planned on the client path (§11.2) |
| `ai.evaluate_strategy` | the strategic layer (`max_drivers/src/strategy/`, D7 of [`../ai/strategic-layer-design.md`](../ai/strategic-layer-design.md)) | lands with that layer |

**Catalog correction (the Architect's ruling):** the catalog's §4 "Where"
column currently points at the private `GameState::tick`/`process_orders`
(`game/turn.rs`, `game/orders.rs`); per the owner's Ar9 isolation rule the
instrumentation lives on the **public facade methods** with the same span
names — the Analyst updates the §4 rows accordingly. Private methods, helper
functions and the whole internal call tree are **not** instrumented.
`skip_all` means no field is formatted — in particular the
`GameUniverse`/`GameState` state is never `Debug`-formatted (size and
determinism). The span attributes (`turn_counter`, `seq`, `team`,
`order_count`) are recorded explicitly at the facade call site, only from the
catalog's §4 attribute list; no name may be invented outside the catalog
(`test-catalog.md` §5).

The four metrics of the catalog §3 are recorded **at the catalog's update
points** — the facade around `tick` (wall time, outside the deterministic
core), the dispatcher apply/reject path, spawn/destroy + turn end, the
strategy assignment — never inside `GameState` (the catalog's rule 2 of §2,
HR-3.4).

`commands_processed_total` carries `type` — the **command** discriminator
(`order_unit`/`move_with_path`/`seed`/`state_sync`/`finished_turn`/…) — and
`accepted`. The label names the command, not the actor: the shipped counter has
no `source` attribute and therefore **no `human`/`ai` values**. The local turn
close (`GameUniverse::end_local_turn`) feeds the same counter as
`type=finished_turn`, because it applies packet `06` inside the facade outside
the command queue.

The `orders` phase of `game_tick_duration_seconds` and the
`game.process_orders` span exist in the facade and are exercised directly by
the telemetry gates, but `max_app` never calls `GameUniverse::process_orders`:
the application ticks through `GameUniverse::tick`, whose `begin` sample covers
the internal `GameState::process_orders`. The `orders` phase therefore stays
**planned for the client** (catalog §3.2).

### 11.4 CRC neutrality

1. Spans are `DEBUG`-level and are constructed **only** when a subscriber
   enables `DEBUG`; the default `fmt` subscriber runs at `INFO`
   (`parse_util::log_level`), so a normal run builds no span at all — its
   output is byte-identical to today's.
2. Tracing never reads or writes simulation state; wall time is used only by
   the exporter for duration metrics — outside the snapshot path (HR-3.4
   binds the simulation, not the observer).
3. The gate (category `telemetry`): the same seeded scenario twice — plain
   vs `DEBUG` subscriber + exporter — must yield equal `snapshot_bytes`
   (the [`../../game-client/crates/max_app/tests/presentation_gate.rs`](../../game-client/crates/max_app/tests/presentation_gate.rs)
   precedent: `snapshot_bytes_and_digest_do_not_depend_on_the_presentation_profile`).

### 11.5 Crate placement — D13

- `tracing` (the macro + the no-op core) in **`max_core`** — `tracing`,
  `tracing-core`, `tracing-attributes` are pure, no_std-capable and already in
  `Cargo.lock` via `max_app`: zero new transitive code into the core, zero
  runtime cost when no subscriber enables the level, no CRC impact. The same
  dependency lands in `max_drivers` when the strategy layer arrives.
- The exporter stack (tracing-opentelemetry, the OTLP/textfile exporters, the
  SDK) in **`max_app`** behind the feature `telemetry` (**default OFF** — the
  `profile-tracy` precedent): the default build, the CI base lane and the
  release build stay free of the stack; `cargo build -p max_app --features
  telemetry` + `--debug-trace` is the measurement build. The init lives in
  `max_app::telemetry` (a library module, so the tests of §11.7 can call it);
  `main.rs` is only the flag site.
- A separate `telemetry` crate is **rejected**: it would have to wrap or
  re-export every public method to add spans — a second facade and permanent
  churn, while attributes are compile-time. Putting exporters into `max_core`
  is rejected: the core stays deterministic and dependency-minimal; exporters
  are application infrastructure (the layers rule).

### 11.6 D12 — the dependency versions

No D12 exists in the canon yet — this document assigns the number to the
telemetry dependency set, per the owner's Ar9 reference. The paired minor
versions are not a simple "+1": wave 2a resolved `tracing-opentelemetry` 0.30
against `opentelemetry` 0.29 (0.28 pairs with 0.27, which the original draft
used). The exact versions are locked by `game-client/Cargo.lock` (the single
source of version truth, restructuring decision 9), and the Developer
re-resolves against crates.io. A version bump requires this D12 row to be
revised **and** the neutrality gate of §11.4 to pass.

**Sync with the 2a implementation (2026-12-06):** the shipped graph is
`tracing-opentelemetry` 0.30, `opentelemetry`/`opentelemetry_sdk` /
`opentelemetry-otlp` / `opentelemetry-stdout` 0.29. The OTLP client is
`reqwest-blocking-client`, not `reqwest-client`: the SDK's batch span processor
and periodic metric reader call the exporter from their own threads via
`futures_executor::block_on`, where the async reqwest client has no Tokio
reactor; the blocking client drives the same plain-HTTP path without one.
`opentelemetry-prometheus` is **not** in the 2a graph — the textfile alternative
of §11.2 stays deferred, and the debug sink is `opentelemetry-stdout`.

```toml
# game-client/Cargo.toml [workspace.dependencies] — the feature `telemetry`
# (default OFF), wired into max_app:
tracing-opentelemetry = "0.30"                                  # spans → OTLP traces
opentelemetry = { version = "0.29", features = ["trace", "metrics"] }  # the meter for the §3 metrics
opentelemetry_sdk = { version = "0.29", features = ["rt-tokio", "trace", "metrics"] }
opentelemetry-otlp = { version = "0.29", default-features = false,
                       features = ["http-proto", "reqwest-blocking-client"] }  # HTTP/protobuf, no tonic/grpc
opentelemetry-stdout = "0.29"                                   # the debug sink

# max_app (already present):
tracing-subscriber = "0.3"     # Cargo.lock: 0.3.23 — the registry + the INFO default

# max_core / max_drivers [dependencies] (always):
tracing = "0.1"                # Cargo.lock: 0.1.44 — the macro only
```

Note: the blocking `reqwest` client is used for plain-HTTP localhost export
(the default endpoint); TLS is needed only if the owner points at a remote
collector — the `telemetry` CI lane builds the plain path and needs no extra
system dependencies.

**`tonic` codegen note (2a):** `max_net` owns the only tonic stack of the
workspace (its Horizon gRPC client, generated by `tonic-prost-build` in
`max_net/build.rs` with a vendored `protoc`). The telemetry feature never
compiles a generated tonic client: `opentelemetry-otlp` is built with
`default-features = false`, so the OTLP transport is plain HTTP/protobuf and
`tonic`/`prost` do not enter the telemetry dependency edge. A future gRPC
export would have to add the tonic stack deliberately and re-run the §11.4
neutrality gate.

### 11.7 The telemetry gates (category `telemetry`)

1. `default_run_emits_no_spans` — an `INFO` subscriber with a capture layer:
   `tick` + `process_orders` produce **zero** spans (proves normal runs are
   unchanged, §11.4.1).
2. `debug_run_emits_exactly_the_cataloged_spans` — a `DEBUG` capture layer:
   the recorded span-name set equals the catalog §4 list
   (`game.tick`, `game.process_orders`, and `ai.evaluate_strategy` once the
   layer lands) — isolation, §11.3, no private methods.
3. `tracing_is_neutral_to_the_crc` — §11.4.3 (the with/without
   `snapshot_bytes` equality).
4. `otlp_export_reaches_a_local_receiver` — feature `telemetry`; a local
   `TcpListener` capture asserts at least one POST to `/v1/metrics` carrying
   `game_tick_duration_seconds`; `#[cfg(feature = "telemetry")]` with an
   honest skip otherwise.
5. `init_never_runs_without_the_flag` — `max_app::telemetry::init(None)`
   returns `None` and starts nothing (optionality, §11.1).
6. The per-metric verification rows of the catalog §6 follow the same
   recorder pattern (the catalog's §7 test hook) and land in the same
   category.

### 11.8 Answers to `telemetry-catalog.md` §8 (the open decisions)

1. **Backend** — `tracing-opentelemetry` + OTLP (D13), not a hand-rolled
   recorder: the spans and the four metrics ride the standard SDK; the
   dependency cost is confined to the feature `telemetry` (default OFF), so
   the C0 dependency concern is satisfied by the feature gate, not by a custom
   stack.
2. **Metric names** — confirmed verbatim: `game_tick_duration_seconds`,
   `units_active`, `commands_processed_total`, `ai_strategy_switches_total`
   (the OpenTelemetry naming convention: unit suffix, `_total` counters).
3. **The client flag** — `--debug-trace` / `MAXBRH_DEBUG_TRACE=1` (the
   owner's Ar9 name, superseding the tentative `MAXBRH_TELEMETRY`); a headless
   run without it never starts an exporter and needs no collector.
4. **The tick phase split** — `begin` is implemented (the whole facade `tick`).
   `orders` is **planned for the client**: the facade `process_orders` records
   it, but `max_app` ticks through the internal `GameState::tick` and never
   calls the facade method (§11.2, catalog §3.2). `economy` and `end` stay
   planned until the tick reports sub-phases; the names are fixed in the
   catalog §3, not invented per site.

## 12. Gates and open questions

### 12.1 The gate checklist (this document)

- [x] EN, UTF-8 without BOM, no mojibake; typographic `—`/`→`/`×`/`§` in prose (HR-1.1–HR-1.4).
- [x] At most 800 lines (HR-2.2).
- [x] All links resolve, including the canon trio (`test-catalog.md`, `property-registry.md`, `telemetry-catalog.md`).
- [x] One commit, Conventional Commits, EN imperative (HR-4.4/HR-5.4).
- [x] The canon re-checked: test-organization.md, hard-requirements.md, conventions.md §3, test-catalog.md.
- [ ] Implementation steps (Developer/QA): §5.2–§5.3, §7, §9, §10, §11 — each with its own Conventional commit.

### 12.2 Open forks for the owner (D14)

1. **The report lane**: the CI main lane runs `--profile report` (this
   design, per the Ar5 letter). The zero-churn alternative — keep
   `--profile ci` and build the HTML from its JUnit (no success output).
2. **The shipped build**: the `telemetry` feature is default OFF (the
   `profile-tracy` precedent). Flipping it to default in shipped builds needs
   an owner decision after the exporter stack passes an audit.
3. **The `ui` profile** stays local-only; CI covers its content through the
   `report` lane. Confirm, or add a dedicated CI step.
4. **Property-registry ids**: `PR-<area>-NNN` (§8.3.1) — confirm before the
   first rows land.
5. **mockall start set**: `max_drivers`/`max_ai_llm`/`max_net`/`max_app`
   (§6.2.4) — confirm before the first consumer.
