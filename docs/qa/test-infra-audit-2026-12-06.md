# Test infrastructure and telemetry audit — Wave 3 (Q1–Q9)

- **Date:** 2026-12-06
- **Role:** QA (DeepSeek v4 Flash)
- **Scope:** `game-client` (8 crates + the `tests/` integrator), `.github/workflows/ci.yml`,
  `cicd/ci.sh`, `cicd/scripts/test-report.sh` + `junit_to_html.py`,
  `qa/plans/golden-triage.md`, and the canon trio (`test-catalog.md`,
  `property-registry.md`, `telemetry-catalog.md`).
- **Status:** read-only audit. The only repository change is this report. The Q2
  negative probes were applied to working-copy files and reverted with
  `git checkout --`; `git status --short` was empty before the report commit.
- **Toolchain:** `cargo 1.94.0`, `cargo-nextest 0.9.152`, Python 3.13.3,
  Git Bash 5.1.16. Commands — Appendix A.

## 1. Summary (Q1–Q9)

| Q | Checked | Result | Open |
|---|---|---|---|
| Q1 | Separation audit: `src/` vs `tests/` vs `qa/`, the 5 recorded clusters and the 12 out-of-audit modules | **Partial.** 31 cluster files / 16 515 lines / 408 tests measured against 31 / 14 805 / 398 recorded; 12 extra modules 3 660 / 93 vs 3 104 / 93 recorded; 3 unlisted network-marker modules. The placement lock is green but skips every `*_tests.rs`. | The recorded volumes are stale (+1 710 lines, +10 tests; extra: +556 lines); no per-cluster ticket ids exist; unlisted modules need an Ar2 classification. |
| Q2 | Acceptance by criterion: 8 existing tests, production mutation, revert | **Pass.** 8/8 tests failed under the mutation (0 escaped). | None for these 8; the sampled set is not the whole suite. |
| Q3 | Flaky triage from nextest/CI and the plans | **Partial.** 12 named flaky groups/classes; 1 real flaky in the 3 390-case CI JUnit (`max_ai_llm` replay, 76 vs 77 ticks). | `gate_g` race not investigated; GATE_LOCK budget not fixed; a new `max_ai_llm` flake is unrecorded; QA-SOAK open. |
| Q4 | nextest profiles, filters, retries, JUnit | **Fail.** `report`/`ci`/`telemetry` config confirmed; the CI headless lane is red (79 errors). | `ci.sh`/release have no HTML report; the headless lane is a blocker. |
| Q5 | `golden-triage.md`: last 5 entries + the "no entry — rejected" rule | **Partial.** 5/5 entries have a reason and a classification; 0/5 have a commit hash (2 explicitly "working tree, no commit"). | The last 5 breaks the `commit / reason` column the document itself defines. |
| Q6 | JUnit → HTML report, fresh run, format, artifact | **Partial.** Works on 3 390 and 6-test JUnits; failure/skip tables and flaky count work. | Wall time is `0.00 s`; raw-XML links are broken in the CI layout; no property link; release has no report. |
| Q7 | Canon trio vs reality: 10 path/command checks | **Partial.** 7 pass, 3 fail. | `telemetry-catalog.md` is stale (all `planned`, no OTel crates, `GameState` sites); `property-registry.md` §2 is stale by +20 `#[test]`; `docs/qa/README.md` names `ci.sh` in the wrong place. |
| Q8 | Telemetry optionality, correctness, CRC neutrality | **Partial.** 6/6 telemetry tests green; optionality, span set, `commands_processed_total` +N and CRC neutrality are proven. | `units_active`, `game_tick_duration_seconds` and `ai_strategy_switches_total` have no test; metric/span attributes drift from the catalog. |
| Q9 | `--debug-trace --metrics-endpoint 7070` export and non-blocking | **Fail (path).** Export works: 3 POSTs at 5 ticks, 42+ at 100 000 ticks; without the flag 0 POSTs. Not blocking: 68.1 s vs 84.4 s with a 2 s-delay receiver. | The exporter posts to `/`, not `/v1/metrics`/`/v1/traces`; the Prometheus OTLP path is therefore broken. `PR-T-004` has no test. |

**Main numbers:** CI JUnit 3 390 cases, 0 failures, 13 skipped, 1 flaky, 76.091 s;
221 suites; 177 `*_tests.rs` files (63 706 lines, 1 922 tests); 8 mutation probes,
8 caught; 6 telemetry tests, 6 passed.

## 2. Q1 — separation audit

### 2.1 Method

- Enumerated every `game-client/crates/*/src/**/*_tests.rs` and every inline
  `#[cfg(test)]` module; counted lines and `#[test]`/`#[rstest]` attributes.
- Grouped the files by the 5 clusters of
  [`test-organization.md`](../development/test-organization.md#L166) and by the
  12 "further modules" of its note
  ([`test-organization.md`](../development/test-organization.md#L177)).
- Cross-checked the placement lock `check_test_placement.py` (normal run and
  `--self-test`), the integrator category headers, `qa/out` ignore status and
  the `tests/ui` `#[ignore]`.

### 2.2 The 5 recorded clusters — recorded vs measured

| Cluster | Files | Lines (recorded → measured) | Tests (recorded → measured) | Delta |
|---|---:|---:|---:|---|
| 1 `max_core` scenario facade | 5 | 2 502 → **2 781** | 41 → **41** | +279 lines |
| 2 `max_app` network | 4 | 2 854 → **3 130** | 53 → **63** | +276 lines, +10 tests |
| 3 `max_net` transport | 7 | 2 713 → **2 963** | 81 → **81** | +250 lines |
| 4 `max_app` app level | 1 | 228 → **256** | 7 → **7** | +28 lines |
| 5 `max_app` UI menus/panels | 14 | 6 508 → **7 385** | 216 → **216** | +877 lines |
| **Total** | **31** | **14 805 → 16 515** | **398 → 408** | **+1 710 lines, +10 tests** |

The split the table gives (26 integration-style modules, 12 521 lines, 331
tests; 5 unit modules, 2 284 lines, 67 tests) is also stale: the 5 `max_net`
plain-unit modules alone measure 2 484 lines / 67 tests, and the integration
side is 14 031 lines / 341 tests. The +10 tests are entirely in cluster 2
(`net_tests.rs` has 27, not the recorded 17).

### 2.3 The 12 out-of-audit modules

| Group | Files | Lines (recorded → measured) | Tests |
|---|---:|---:|---:|
| `max_ai_llm` (`driver`, `hybrid`, `prompt`, `replay`, `reply`) | 5 | 1 986 → **1 986** | 54 |
| `max_core` (`observer_tests`, `order_build_tests`, `observer/events_tests`) | 3 | 1 097 → **1 097** | 24 |
| `max_drivers` (`host`, `ownership`, `scripted`, `bt/blackboard`) | 4 | 577 → **577** | 15 |
| **Total** | **12** | **3 104 → 3 660** | **93** |

The per-group lines above sum to 3 660 (the recorded total was 3 104; the
difference is +556 lines, tests unchanged at 93).

### 2.4 Unlisted modules with integration markers

The following `src/*_tests.rs` modules carry integration markers
(`max_net::`/`Session`) but are in **neither** the 5-cluster table nor the
12-module note:

| Module | Lines | Tests | Marker | Classification |
|---|---:|---:|---|---|
| `max_app/src/host_tests.rs` | 340 | 8 | `max_net::` | host lobby FSM; likely unit by D1 — Architect confirmation needed |
| `max_app/src/menu_tests.rs` | 454 | 10 | `max_net::` | Horizon/menu state; likely unit by D1 |
| `max_app/src/ui_tests.rs` | 931 | 20 | `max_net::` | UI routing/Horizon menu; likely unit by D1 |

`max_app/src/qa/*_tests.rs` (4 files, 1 276 lines, 39 tests) drive the QA runner
but carry no integration marker, so they are outside both lists. The table is
an audit list, not an exhaustive grep — but the three unlisted modules mean the
"all remaining clusters" statement cannot be taken as complete.

### 2.5 "`src/` contains only unit tests" — verdict

Not true. The audit list alone is **43 files / 20 175 lines / 501 tests**, of
which 26 modules (14 031 lines, 341 tests) are integration-style and 5
`max_net` modules are unit (2 484 / 67). The other 134 `*_tests.rs` files are
unit modules by D1. The grep lock confirms the current tree is green
(`check_test_placement.py` → OK; `--self-test` → 3 category + 2 src violations
on the synthetic tree), **but** the lock skips `path.name.endswith("_tests.rs")`
([`check_test_placement.py`](../../cicd/scripts/check_test_placement.py#L72)):
a new integration-style `max_app/src/net/rogue_tests.rs` using `GameUniverse`
would pass. This is the structural gap behind the two-place rule.

### 2.6 The rest of the Q1 checklist

| Check | Result | Evidence |
|---|---|---|
| `tests/` by category | **Pass.** 7 categories (`core`, `economy`, `ai`, `net`, `units`, `ui`, `telemetry`) + `fixtures`/`src`; every category file declares `//! Category: <cat>`; the lock self-test passes. | `check_test_placement.py`; `tests/Cargo.toml` `[[test]]` targets |
| Golden outputs in `qa/out/` | **Pass.** `qa/out/` is gitignored (`.gitignore:111`), 0 tracked files; `qa/golden/` has 187 tracked reference files. | `git check-ignore -v qa/out/...`; `git ls-files` |
| `tests/ui` `#[ignore]` | **Pass.** 1 ignored test: `local_ui_loop_is_the_ui_nextest_profile`, reason "local UI loop: run `cargo nextest run --profile ui`…". | [`tests/ui/main.rs`](../../tests/ui/main.rs#L18) |
| Clusters carry tickets | **Fail.** No per-cluster ticket id exists in `test-organization.md`, `PLAN.md` §8 or `qa-backlog.md`; the only test ticket is `QA-SOAK-CLOSE-HANG` (soak). | `qa/plans/qa-backlog.md` §5 |

**Q1 numbers:** 177 `*_tests.rs` files / 63 706 lines / 1 922 test attributes;
43 audit-list files / 20 175 lines / 501 tests; 3 unlisted network-marker
modules; 5 recorded clusters; 12 further modules; 1 lock skip.

## 3. Q2 — acceptance by criterion (negative probes)

Eight existing tests were selected across crates. For each, a production
regression was introduced in the working copy (not in the test), the targeted
test was run with `--retries 0`, the failure was recorded, and the file was
reverted with `git checkout --`. The tree was clean after every probe.

| # | Test | Property | Negative probe | Result |
|---:|---|---|---|---|
| 1 | `max_render::text::gnw::tests::button_caption_offsets_shrink_the_area_instead_of_shifting_the_text` | `Button::SetCaption` centers in the shrunk area; `y` is not an offset (`button.cpp:433`) | `button_caption_position` adds `offset_y` back | **FAIL** — `left: 4, right: 2`; caught |
| 2 | `max_net::wire::tests::packet_38_ground_path_is_exact` | Packet 38 encodes the exact C++ byte sequence | `write_packet_38` writes `steps.len() + 1` | **FAIL** — `UnexpectedEof { offset: 22 }`; caught |
| 3 | `max_assets::flic::tests::decodes_color_chunks_into_palette` | `COLOR_256` palette components are `>> 2` | palette shift `2 → 3` in `decode_chunk` | **FAIL** — `[31, 0, 0]` vs `[63, 0, 0]`; caught |
| 4 | `max_tests::units::attributes_equal_the_registry_row` (`PR-U-002`, 4 cases) | Spawned attributes equal the clan registry row | `unit.hits = 0` in `spawn` | **FAIL** — all 4 cases, `0` vs `16`; caught |
| 5 | `max_core::v70_save::save1_round_trip_is_byte_identical` | V70 serialization is byte-identical to `SAVE1.CAM` | `SaveFile::to_bytes` appends one byte | **FAIL** — 183 048 vs 183 047; caught |
| 6 | `max_app::telemetry::commands_counter_grows_by_n` (`PR-T-006`) | `commands_processed_total` grows by exactly the submitted count | `record_command_processed` adds 2 per command | **FAIL** — 14 vs 7; caught |
| 7 | `max_app::telemetry::debug_run_emits_exactly_the_cataloged_spans` (`PR-T-002`) | The DEBUG span set is exactly `game.tick` + `game.process_orders` | rename `game.tick` → `game.tick.mutated` | **FAIL** — span-set mismatch; caught |
| 8 | `max_app::telemetry::tracing_is_neutral_to_the_crc` (`PR-T-003`) | DEBUG telemetry leaves `snapshot_bytes` and `state_digest` equal | mutate `turn_counter` only when `tracing::enabled!(DEBUG)` | **FAIL** — snapshot bytes differ; caught |

**Q2 numbers:** 8 probes, 8 caught, 0 escaped; 8 production mutations reverted;
0 test edits committed.

## 4. Q3 — flaky triage

### 4.1 Known flaky groups

| Test / group | Symptom | Classification | Where retries / GATE_LOCK | Status |
|---|---|---|---|---|
| `net::p2p::tests::gate_g_split_brain_pauses_both_sides_and_resumes_after_merge` | Under a full parallel run: "guest 11 resumed: left 5, right 6" | timing / load | `retries = 3` (default override) + `GATE_LOCK` | **Open** — the race is not investigated (test-optimization.md §5.4) |
| `gate_h5_guest_standalone_reconnect_resumes_with_resume54` | 10.9 s; reconnect/resume-54 timing | timing / load | `retries = 3` + `GATE_LOCK` | Covered |
| `gate_v_killed_host_successor_plays_to_ten_turns` | 8.0 s; takeover timing | timing / load | `retries = 3` + `GATE_LOCK` | Covered |
| `gate_d_three_players_eliminate_the_silent_guest_with_quorum` / `gate_d_two_players_pause_without_elimination` | Quorum/pause window | timing / load | `retries = 3` (`test(gate_d_)`) + `GATE_LOCK` | Covered |
| `gate_smoke_two_clients_three_turns` | Three-turn transport smoke | timing / load | `retries = 3` + `GATE_LOCK` | Covered |
| `ai_turn_timer`, `turn_based`, `presentation_gate` groups | real timers/clocks | timing | `ci` retries 2; no GATE_LOCK | Covered; "watch the nightly" |
| `max_app::soak::short_headless_soak_completes_and_is_deterministic` / `soak_budget_helper_reports_a_fraction_of_the_frame` | > 49 min (builtin turn does not close) | defect / hang | `#[ignore]` + `QA-SOAK-CLOSE-HANG` | **Open** (quarantined) |
| `max_ai_llm::replay_without_llm::the_scripted_llm_is_reproducible_run_to_run` | CI 2026-12-06: `left: 76, right: 77` ticks; passed on the next attempt | timing / network (real `TcpHttpTransport` + mock server + driver thread) | Only the generic `ci` retries 2; no targeted override, no `GATE_LOCK` | **Open** — not in any list, no ticket |

The retry configuration lives in
[`game-client/.config/nextest.toml`](../../game-client/.config/nextest.toml#L41)
(`retries = 3` for `gate_g_split_brain`, `gate_v_killed_host`, `gate_d_`,
`gate_h5_`, `gate_smoke_`; `default` 1; `ci`/`report` 2; `nightly` 1). The
serialization lives in
[`p2p_tests.rs`](../../game-client/crates/max_app/src/net/p2p_tests.rs#L642)
(`static GATE_LOCK: Mutex<()>`, acquired in `run_gate`, 90 s `tokio::time::timeout`).

### 4.2 The observed flaky

The CI JUnit of 2026-12-06 (3 390 cases) has exactly **one** `<flakyFailure>`:
`max_ai_llm::replay_without_llm::the_scripted_llm_is_reproducible_run_to_run`,
failed at `crates/max_ai_llm/tests/replay_without_llm.rs:104` with `left: 76,
right: 77`, then passed. The test builds a real local HTTP mock and runs the
LLM driver on its own thread; the number of ticks depends on when the replies
arrive. This is a **timing/network** flake, not a simulation bug. It is not
recorded in `test-optimization.md` §5.4, `qa-backlog.md` or any gate list.

### 4.3 What is open

1. `gate_g` split-brain race: no RCA, no reproducer at `--retries 0` (the
   recorded failure only appears under load); "investigate the race separately"
   (test-optimization.md §5.4).
2. The `GATE_LOCK`/`--retries` budget is not fixed anywhere (test-catalog.md
   §6.2: "the exact GATE_LOCK budget … is not fixed anywhere yet").
3. `QA-SOAK-CLOSE-HANG` is open; the soak tests stay ignored.
4. The `max_ai_llm` replay flake has no ticket and no targeted retry; if the
   generic 2 retries are not enough, it will fail CI.

**Q3 numbers:** 12 named flaky groups/classes (6 P2P functions in 1 file, 3
timer groups, 2 soak, 1 replay); 5 retry-override tokens covering the 6 P2P
functions; 1 unique `GATE_LOCK`; 1 observed flaky in 3 390 cases (0.03 %); 0
open tickets for the replay flake.

## 5. Q4 — nextest audit

### 5.1 Confirmed configuration

- `ci.yml` runs `cargo nextest run --profile report`
  ([`ci.yml`](../../.github/workflows/ci.yml#L170)); `report` inherits `ci`
  (`retries = 2`, `fail-fast = false`, the `default-filter`, `slow-timeout`)
  and adds `junit = { path = "junit-report.xml", report-skipped = "ignored",
  store-success-output = true }`
  ([`nextest.toml`](../../game-client/.config/nextest.toml#L81)).
- `ci.yml` copies the live report to `target/nextest/junit-default.xml` and
  uploads the per-configuration JUnit files
  ([`ci.yml`](../../.github/workflows/ci.yml#L240)).
- Timing-sensitive retries are configured: `default` 1, the P2P overrides 3,
  `ci`/`report` 2, `nightly` 1, `telemetry` 1
  ([`nextest.toml`](../../game-client/.config/nextest.toml#L31)).
- The heavy group is inherited by `report`: `cargo nextest show-config
  test-groups --profile report` reports `group: heavy (max threads = 1)` with
  the `ci` override, so profile inheritance works.
- `ci.sh` still uses `--profile ci` and copies `junit.xml` to
  `build/ci-artifacts/junit-default.xml`
  ([`ci.sh`](../../cicd/ci.sh#L141)).
- The telemetry lane runs `cargo check --features telemetry --all-targets` and
  `cargo nextest run --profile telemetry --features telemetry`
  ([`ci.yml`](../../.github/workflows/ci.yml#L206)); the 6 tests pass.

### 5.2 Nonconformities

1. **BLOCKER — the headless lane is red.** `cargo check
   --no-default-features --all-targets` fails with **79 errors** (exit 101);
   the first is `unresolved import self::hd_setup::bloom_regions_for` at
   `crates/max_app/src/main.rs:102`, where `#[cfg(feature = "sdl")]` items are
   re-exported unconditionally. Both `ci.yml` (headless lane) and `ci.sh`
   (stage 1) run this exact command, so the current CI cannot be green.
2. **IMPORTANT — `ci.sh` has no HTML report.** It runs `--profile ci` and
   copies `junit.xml`; it never calls `test-report.sh`, so the local/release
   gate produces no `index.html`.
3. **IMPORTANT — the release pipeline has no test report.** `release.yml`
   builds/packages but runs no nextest and uploads no `test-report` artifact;
   the HTML report exists only in `ci.yml`.
4. **NOTE — the checked local `report` JUnit is partial.** The
   `target/nextest/report/junit-report.xml` present on the audit machine has
   only 29 `max_tests` cases, i.e. it was produced by a filtered run; it is not
   a full-suite sample. (The CI command itself is correct.)

**Q4 numbers:** 1 report profile (`--profile report`), 1 `ci` profile in
`ci.sh`, 3 main configurations + 1 telemetry lane; 5 P2P retry-override tokens
covering 6 test functions; 79 headless errors; 0 HTML reports from `ci.sh` or
`release.yml`.

## 6. Q5 — golden triage

### 6.1 The last 5 entries

| Entry (file line) | Commit | Reason | Classification |
|---|---|---|---|
| 2026-12-06, unit-roster grid ([`golden-triage.md`](../../qa/plans/golden-triage.md#L717)) | **None** | The roster grid is split by lane; `ci` one clan, `nightly` all clans | Deliberate lane split (`PR-G-001`) |
| 2026-12-05, glow / clan / landing ([`golden-triage.md`](../../qa/plans/golden-triage.md#L628)) | **"working tree, no commit"** | Quantizer tie-break, `StrategyProfile::for_clan`, AI landing | Deliberate behavior change; no re-pin |
| 2026-12-04 (evening, 4), speed per shot ([`golden-triage.md`](../../qa/plans/golden-triage.md#L577)) | **None** | `prepare_fire` speed formula; A/B isolates 177 px / 103 px | Deliberate re-pin of `combat-tb` + `missile-line` |
| 2026-12-04 (evening, 2), TB freezing ([`golden-triage.md`](../../qa/plans/golden-triage.md#L526)) | **None** | Foreign-team freeze / slot order / full volley | Deliberate; no new re-pin |
| 2026-12-04 (evening), AI site + turn drain ([`golden-triage.md`](../../qa/plans/golden-triage.md#L494)) | **None** | `site_covers_builder`, `apply_packet_08`, turn-drain predicate | Deliberate; no new re-pin |

**Counts:** commit hash 0/5; reason 5/5; classification 5/5; explicit "working
tree, no commit" 2/5; entries that omit a commit field 3/5.

### 6.2 The rule "no entry — rejected"

The rule is recorded in the canon:
[`conventions.md`](../conventions.md#L313) §3.3 ("reference updates — only with
an entry in `golden-triage.md`") and
[`test-organization.md`](../development/test-organization.md#L90) Q5. The
document itself restates the "which commit, what changed" rule and "a real
drift — do not update the benchmark, fix it"
([`golden-triage.md`](../../qa/plans/golden-triage.md#L21)). It does **not**
restate the literal rejection wording; the rejection is only in the canon.

**Q5 numbers:** 5 entries checked, 0 commit hashes, 5 reasons, 5
classifications, 2 "no commit" notes; the rule is fixed in 2 canon locations.

## 7. Q6 — reporting

### 7.1 The format

`test-report.sh` wraps the stdlib-only `junit_to_html.py`
([`test-report.sh`](../../cicd/scripts/test-report.sh#L32)). It takes a
directory (output + scan) and/or XML files and writes a self-contained
`index.html` (inline CSS, no JS). The converter emits: the overall result,
summary counts (tests/passed/failed/skipped/flaky/wall time), a per-suite
table, a failure table (suite, test, kind, message, output tail), a skipped
table with `#[ignore]` reasons, and links to the raw XML
([`junit_to_html.py`](../../cicd/scripts/junit_to_html.py#L174)).

### 7.2 Fresh runs

| Input | Result | Observations |
|---|---|---|
| `target/nextest/telemetry/junit-telemetry.xml` (6 tests, fresh 2026-12-06) | 2 suites, 6 tests, 0 failures; PASS | Wall time `0.00 s` (actual 0.243 s) |
| `target/nextest/ci/junit.xml` (3 390 tests, 2026-12-06) | 221 suites, 3 390 tests, 3 376 passed, 13 skipped, 1 flaky, 0 failures; PASS | Wall time `0.00 s`; every suite time `0.00` |
| Synthetic JUnit with 1 failure + 1 skip | FAIL; failure row shows message + output tail; skipped row shows the reason | Confirms the failure/skip tables |

### 7.3 Defects

1. **Wall time is wrong.** The converter sums `testsuite/@time`
   ([`junit_to_html.py`](../../cicd/scripts/junit_to_html.py#L90)); nextest puts
   the time on `<testsuites>` and on `<testcase>`, not on `<testsuite>`, so the
   report prints `0.00 s` for every suite and for the total.
2. **The raw-XML links are broken in the CI layout.** The link is
   `Path(source).name` ([`junit_to_html.py`](../../cicd/scripts/junit_to_html.py#L300));
   the report is written to `target/nextest/report/`, while
   `junit-default.xml`, `junit-sound.xml`, `junit-headless.xml` and
   `junit-telemetry.xml` live in `target/nextest/` or `target/nextest/telemetry/`.
   Only `junit-report.xml` happens to be in the report directory.
3. **No property link.** The format has no property-id column or link; a test's
   property is not discoverable from the report. A property id appears only if
   it was typed into the failure message.
4. **Time per test is absent.** The failure table has no `time` column; the
   suite table's time is the broken value above.
5. **Artifact coverage.** `ci.yml` uploads `test-report` with `if: always()`
   ([`ci.yml`](../../.github/workflows/ci.yml#L232)); `release.yml` and `ci.sh`
   do not produce or attach it.

**Q6 numbers:** 3 report runs, 3 exit 0; 3 390 + 6 + 3 test cases; 0.00 s
reported vs 76.091 s / 0.243 s actual; 1 broken raw-XML link set; 0 property
links; 1 CI artifact, 0 release artifacts.

## 8. Q7 — the catalogs vs reality

### 8.1 Ten path / command checks

| # | Claim | Check | Result |
|---:|---|---|---|
| 1 | `docs/qa/README.md`: `bash ci.sh` | root `ci.sh` | **Fail** — no root file; the script is `cicd/ci.sh` |
| 2 | `test-catalog.md` §4.1 `qa/suite/01-common-and-menus.md` | file exists | Pass |
| 3 | `test-catalog.md` §4.1 `max_core/tests/phase1_victory.rs` | file exists | Pass |
| 4 | `test-catalog.md` §4.1 `max_core/tests/p7.rs` | file exists | Pass |
| 5 | `test-catalog.md` §4.1 `tests/channel_equivalence.rs` | actual `max_app/tests/channel_equivalence.rs` | Pass (path shorthand) |
| 6 | `property-registry.md` `PR-U-001` `max_core/src/game/spawn.rs#L112` | file + anchor | Pass (line 112 is the storage init) |
| 7 | `property-registry.md` `PR-E-001` `max_core/src/victory/consumption.rs#L62` | file + anchor | Pass |
| 8 | `property-registry.md` §7 `tests/core/main.rs` / `PR-C-001` | file + test | Pass |
| 9 | `telemetry-catalog.md` §4 `max_core/src/game/turn.rs#L505` | file/anchor | **Fail (semantic)** — the file/anchor exist, but the span is on `GameUniverse::tick`, not `GameState::tick` |
| 10 | `telemetry-catalog.md` §1 "no OpenTelemetry … crates yet" | `game-client/Cargo.toml` | **Fail** — the OTel stack is in `[workspace.dependencies]` and `max_app`'s `telemetry` feature |

### 8.2 Discrepancies

1. **`telemetry-catalog.md` is stale.** It still says "all rows `planned` — no
   instrumentation beyond the Tracy zones exists yet", "There are no
   OpenTelemetry metrics/exporter crates yet", and points the spans at
   `GameState::tick`/`process_orders`
   ([`telemetry-catalog.md`](telemetry-catalog.md#L3),
   [`telemetry-catalog.md`](telemetry-catalog.md#L25),
   [`telemetry-catalog.md`](telemetry-catalog.md#L63)). The 2a implementation
   exists, the OTel stack is in the workspace, and the spans are on the public
   `GameUniverse` facade.
2. **The catalog and the registry disagree on status.** `property-registry.md`
   marks `PR-T-001`, `PR-T-002`, `PR-T-003`, `PR-T-005`, `PR-T-006` as
   `covered` ([`property-registry.md`](property-registry.md#L245)); the
   telemetry catalog marks the same rows `planned`. Only `PR-T-004` is
   `planned` in both (and it has no test).
3. **The attribute sets drift.** The catalog asks `game_tick_duration_seconds`
   for `phase`, `play_mode`, `turn_counter`; the code records only `phase`
   ([`max_core/src/telemetry.rs`](../../game-client/crates/max_core/src/telemetry.rs#L100)).
   `units_active` asks `team`, `unit_class`; the code records only `team`
   (`:118`). `commands_processed_total` asks `command_kind`, `source`,
   `accepted`; the code records only `command_kind`, `accepted` (`:131`). The
   `game.tick` span fields are `tick_number`/`active_team`, not
   `turn_counter`/`seq`; `game.process_orders` uses
   `tick_number`/`active_team`/`list_kind`, not `team`/`order_count`
   ([`universe_lifecycle.rs`](../../game-client/crates/max_core/src/universe/universe_lifecycle.rs#L158),
   [`universe_turn.rs`](../../game-client/crates/max_core/src/universe/universe_turn.rs#L134)).
4. **The inventory counts are stale by +20 `#[test]` attributes.** The registry
   §2 says 3 256 (1 955 src + 1 301 tests); the current tree has 3 276
   (1 970 + 1 306): `max_app` +17 (731/625 vs 719/620) and `max_net` +3
   (100 vs 97). The other crates match exactly
   ([`property-registry.md`](property-registry.md#L32)).
5. **`docs/qa/README.md` quick start is wrong.** `bash ci.sh` should be
   `bash cicd/ci.sh` ([`docs/qa/README.md`](README.md#L27)).
6. **The design's area letters lag the owner decision.** `test-catalog.md`
   §2.1 lists `C/E/A/N/U/I/T/G`; `test-infrastructure-design.md` §8.3.1 lists
   only `E/U/A/C/T` (no `N/I/G`)
   ([`test-infrastructure-design.md`](test-infrastructure-design.md#L430)).

**Q7 numbers:** 10 checks → 7 pass / 3 fail; 130 local links checked, 0
broken; 187 tracked golden files; 3 276 current test attributes vs 3 256
recorded.

## 9. Q8 — telemetry optionality, correctness, CRC neutrality

### 9.1 Optionality

| Check | Result | Evidence |
|---|---|---|
| `init(None)` returns `None` and does not activate | **Pass** | `max_app::telemetry::init_never_runs_without_the_flag` green |
| A run without `--debug-trace` starts no exporter/socket | **Pass** | `maxgame --demo … --turns 5` with a live local receiver produced **0** POSTs; with `--debug-trace` it produced 3 |
| The build without the feature reports and continues | Code path present (`init` without `feature = "telemetry"` prints and returns `None`); not executed because the headless build is broken (Q4) | [`max_app/src/telemetry.rs`](../../game-client/crates/max_app/src/telemetry.rs#L184) |

### 9.2 Correctness gates

| Gate | Result | Evidence |
|---|---|---|
| Default `INFO` run builds no spans | **Pass** | `default_run_emits_no_spans` |
| `DEBUG` run builds exactly `game.tick` + `game.process_orders` | **Pass** | `debug_run_emits_exactly_the_cataloged_spans` |
| `game.tick` span duration > 0 | **Pass** | the same test asserts `tick.duration > Duration::ZERO`; the capture layer records a positive duration |
| `commands_processed_total` grows by N | **Pass** | 7 submitted → +7; the `command_kind`/`accepted` attributes are present |
| `tracing` is neutral to the CRC | **Pass** | `tracing_is_neutral_to_the_crc` green; the Q2 probe proves it fails on a DEBUG-conditional state write |
| `ai_strategy_switches_total` | **Implemented, untested** | `record_strategy_switch` is called in `AiPlayer::SelectStrategy` (`strategy_choice.rs:371-380`); no test references the metric, no `PR-T` row |
| `units_active` | **Implemented, untested** | recorded at `universe_lifecycle.rs:239`; no test |
| `game_tick_duration_seconds` | **Implemented, untested** | recorded at `universe_lifecycle.rs:226` (`begin`) and `universe_turn.rs:149` (`orders`); no test; only the `phase` attribute |
| Attribute contract | **Partial** | `play_mode`/`turn_counter`, `unit_class`, `source` are missing (Q7 §8.2.3) |

The 2a suite is green: `cargo nextest run --profile telemetry --features
telemetry` → **6/6 passed** (5 gates + the `max_tests::telemetry` pointer).

**Q8 numbers:** 6 telemetry tests, 6 pass; 4 metrics implemented; 2 span gates
green; 1 counter tested; 0 tests for `units_active`/tick histogram/strategy
counter; 4 documented attributes missing.

## 10. Q9 — telemetry export

### 10.1 Export probe (local, no external network)

A stdlib Python OTLP/HTTP receiver (`.tmp/qa-audit/otlp_receiver.py`, not
committed) listened on `127.0.0.1:7070` and logged every request. The run:
`maxgame --demo origins/max-original/SAVE1.CAM --turns 5 --debug-trace
--metrics-endpoint 7070` with `MAXBRH_OTLP_ENDPOINT=http://127.0.0.1:7070`.

| Probe | Result |
|---|---|
| 5 ticks, `--debug-trace` | **3 POSTs**: two 872-byte span batches and one 14 695-byte metric batch |
| 100 000 ticks, `--debug-trace` | **42 request batches** on the slow receiver (~1.4 MB span batches) plus small metric batches; the fast receiver sends more (no back-pressure) |
| 5 ticks, without `--debug-trace` | **0 POSTs** |
| Endpoint path | **Defect:** every request is `POST /`; no `/v1/metrics` or `/v1/traces` |

### 10.2 The path defect

Both exporters are built with `.with_endpoint(config.endpoint)` and the same
base string ([`max_app/src/telemetry.rs`](../../game-client/crates/max_app/src/telemetry.rs#L207));
the OTLP HTTP exporter therefore uses the base as the full URL, i.e. `/`. The
design and the code comment claim the exporter appends `/v1/metrics` and
`/v1/traces` (`telemetry.rs:37-40`,
[`test-infrastructure-design.md`](test-infrastructure-design.md#L544)). A
Prometheus OTLP receiver listens on `/v1/metrics`; the current build would be
rejected (404) by the documented receiver. This blocks the preferred
OTLP → Prometheus path; a full endpoint per signal is needed (or the base must
be joined with the signal path explicitly).

### 10.3 Non-blocking

A second receiver on `127.0.0.1:7071` slept **2 s** before every response. The
same 100 000-tick run:

| Receiver | Wall time | Requests |
|---|---:|---:|
| Fast receiver (no delay) | **68.1 s** | many 1.4 MB batches |
| Slow receiver (2 s delay) | **84.4 s** | 42 |

If the tick loop blocked on each export, the 42 requests × 2 s would add at
least 84 s to the 68.1 s baseline (≥ 152 s). The measured 84.4 s is consistent
with the exports running on the SDK's `BatchSpanProcessor`/`PeriodicReader`
threads while the tick thread continues; the +16.3 s (24 %) is exporter-thread
CPU/contention plus the final flush at shutdown, not a per-tick stall. The
`record_*` calls themselves are in-memory SDK operations with no network I/O.

**Q9 numbers:** 3 POSTs / 5 ticks; 42 request batches / 100 000 ticks (slow
receiver); 0 POSTs without the flag; 68.1 s fast vs 84.4 s slow (+16.3 s); 0
requests to `/v1/*` (all to `/`); `PR-T-004` absent.

## 11. Nonconformities for escalation

| # | Severity | Finding | Evidence |
|---:|---|---|---|
| 1 | **BLOCKER** | The CI headless lane is red: `cargo check --no-default-features --all-targets` → 79 errors (exit 101). | `ci.yml` headless step; `ci.sh` stage 1; `crates/max_app/src/main.rs:102` |
| 2 | **BLOCKER** | The OTLP exporter posts to `/`, not `/v1/metrics`/`/v1/traces`; the documented Prometheus OTLP receiver would reject it. | Q9 probe; `max_app/src/telemetry.rs:207` |
| 3 | **IMPORTANT** | `telemetry-catalog.md` is stale: all rows `planned`, "no OTel crates", `GameState` instrumentation points. | Q7 §8.2.1–8.2.3 |
| 4 | **IMPORTANT** | Metric/span attributes drift from the catalog; `units_active`, the tick histogram and `ai_strategy_switches_total` have no verification test. | Q8 §9.2 |
| 5 | **IMPORTANT** | The `src/` cluster table is stale (+1 710 lines, +10 tests; extra +556 lines); 3 unlisted network-marker modules; the placement lock skips `*_tests.rs`. | Q1 §2.2–2.5 |
| 6 | **IMPORTANT** | The last 5 `golden-triage.md` entries carry 0 commit hashes; 2 are "working tree, no commit". | Q5 §6.1 |
| 7 | **IMPORTANT** | The HTML report's wall time is `0.00 s`, the raw-XML links are broken, and there is no property link. | Q6 §7.3 |
| 8 | **IMPORTANT** | `ci.sh` and `release.yml` produce/attach no HTML test report. | Q4 §5.2, Q6 §7.3 item 5 |
| 9 | **MINOR** | `docs/qa/README.md` says `bash ci.sh`; the script is `cicd/ci.sh`. | Q7 §8.1.1 |
| 10 | **MINOR** | The registry §2 inventory is stale by +20 `#[test]` attributes (`max_app` +17, `max_net` +3). | Q7 §8.2.4 |
| 11 | **MINOR** | The `max_ai_llm` replay flake is unrecorded and has no targeted retry. | Q3 §4.2 |
| 12 | **MINOR** | The `on touch` clusters carry no ticket ids; only `QA-SOAK-CLOSE-HANG` has a ticket. | Q1 §2.6 |

## 12. Conclusion

The wave-3 audit is **partial**. The strongest parts are Q2 (8/8 tests caught
their mutation, so the sampled acceptance criterion is real) and Q8 (the 2a
telemetry suite is green, optionality is proven twice — by test and by 0 POSTs
without the flag — and CRC neutrality is live). The export itself works and is
non-blocking under a 2 s-delay receiver.

The blockers are the **red headless lane** (the current CI cannot be green) and
the **OTLP endpoint path** (the documented Prometheus OTLP path cannot work as
built). The canon and reporting layers need a sync: the telemetry catalog still
describes a planned state; the cluster/inventory counts are stale; the golden
triage's last entries lost the commit column; the HTML report lacks a correct
wall time, working raw-XML links and a property link; and the report is
attached to PR only, not to a release.

No goal is closed by this audit; the owner's confirmation is required
(`AGENTS.md` rule 4, `qa/README.md` rule 1).

## Appendix A — commands

```sh
# Q1 inventory / clusters / anchors / counts
python .tmp/qa-audit/q1_placement.py
python .tmp/qa-audit/q1_clusters.py
python .tmp/qa-audit/q7_links.py
python .tmp/qa-audit/q7_anchors.py
python .tmp/qa-audit/q7_counts.py
python .tmp/qa-audit/q7_test_attrs.py
python cicd/scripts/check_test_placement.py
python cicd/scripts/check_test_placement.py --self-test

# Q2 probes (production mutation, then revert)
cargo nextest run -p max_render --profile default --retries 0 -E 'test(button_caption_offsets_shrink_the_area_instead_of_shifting_the_text)'
cargo nextest run -p max_net --profile default --retries 0 -E 'test(packet_38_ground_path_is_exact)'
cargo nextest run -p max_assets --profile default --retries 0 -E 'test(decodes_color_chunks_into_palette)'
cargo nextest run -p max_tests --profile default --retries 0 -E 'test(attributes_equal_the_registry_row)'
cargo nextest run -p max_core --profile default --retries 0 -E 'test(save1_round_trip_is_byte_identical)'
cargo nextest run -p max_app --features telemetry --profile telemetry --retries 0 -E 'test(commands_counter_grows_by_n)'
cargo nextest run -p max_app --features telemetry --profile telemetry --retries 0 -E 'test(debug_run_emits_exactly_the_cataloged_spans)'
cargo nextest run -p max_app --features telemetry --profile telemetry --retries 0 -E 'test(tracing_is_neutral_to_the_crc)'
git checkout -- <mutated-file>   # after each probe

# Q4/Q8 telemetry lane
cargo nextest run --profile telemetry --features telemetry
cargo nextest show-config test-groups --profile ci
cargo nextest show-config test-groups --profile report
cargo check --no-default-features --all-targets   # 79 errors, exit 101

# Q6 report
bash cicd/scripts/test-report.sh .tmp/qa-audit/report-telemetry game-client/target/nextest/telemetry/junit-telemetry.xml
bash cicd/scripts/test-report.sh .tmp/qa-audit/report-ci game-client/target/nextest/ci/junit.xml
bash cicd/scripts/test-report.sh .tmp/qa-audit/report-synthetic .tmp/qa-audit/synthetic-junit.xml

# Q9 local OTLP probe
python .tmp/qa-audit/otlp_receiver.py --port 7070 --delay 0
python .tmp/qa-audit/otlp_receiver.py --port 7071 --delay 2
MAXBRH_OTLP_ENDPOINT=http://127.0.0.1:7070 maxgame --demo origins/max-original/SAVE1.CAM --turns 5 --debug-trace --metrics-endpoint 7070
MAXBRH_OTLP_ENDPOINT=http://127.0.0.1:7071 maxgame --demo origins/max-original/SAVE1.CAM --turns 100000 --debug-trace --metrics-endpoint 7071
MAXBRH_OTLP_ENDPOINT=http://127.0.0.1:7070 maxgame --demo origins/max-original/SAVE1.CAM --turns 100000 --debug-trace --metrics-endpoint 7070
maxgame --demo origins/max-original/SAVE1.CAM --turns 5   # no --debug-trace: 0 POSTs
```

## Appendix B — artifacts and caveats

- The audit helper scripts and the local OTLP receiver live under `.tmp/qa-audit/`
  (gitignored); they are not part of the deliverable.
- The Q2 mutations were temporary and are not in the tree; the probe commands
  above are not reproducible without re-applying the described one-line change.
- The 100 000-tick runs use `SAVE1.CAM` and a local receiver; the 2 s-delay
  figures are wall-clock on this machine, not a CI measurement.
- The CI JUnit (3 390 cases) and the nightly JUnit (3 324 cases) are the
  artifacts on the audit machine; the nightly file is from 2026-12-04.
