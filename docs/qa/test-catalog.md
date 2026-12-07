# Test Catalog — classification rules and the requirement catalog (A1, A7)

Author: Analyst (DeepSeek v4 Pro). Scope: the A-series (test infrastructure and
telemetry). This document fixes the **classification template** (A1) that every
test requirement must follow and is the catalog hub (A7) that links the QA
areas, the property registry and the telemetry catalog.

## 1. Canon

- Placement rules by test type:
  [`../development/test-organization.md`](../development/test-organization.md#L14);
  the Analyst duties A1–A5:
  [`../development/test-organization.md`](../development/test-organization.md#L52).
- The QA areas and the manual/automation markers:
  [`../../qa/suite/README.md`](../../qa/suite/README.md#L3).
- The property registry (A2/A4/A5/A6): [`property-registry.md`](property-registry.md).
- The telemetry catalog (A8/A9): [`telemetry-catalog.md`](telemetry-catalog.md).
- Hard requirements (placement, language, determinism):
  [`../development/hard-requirements.md`](../development/hard-requirements.md#L19).

## 2. Classification rules (A1) — the mandatory template

Every test requirement (a "requirement row") is classified by **six fields** before it
may be assigned to the Developer:

| # | Field | Meaning | Allowed values | Rule source |
|---|---|---|---|---|
| 1 | **Property** | what behavior is claimed, **not** which tool proves it | a testable statement ("starting from the registry is equivalent to starting from `snapshot_bytes`") | [`../development/test-organization.md`](../development/test-organization.md#L52) (A2) |
| 2 | **Category** | the test kind | `unit` / `integration` / `golden-crc` / `property` / `qa-scenario` / `manual` / `flaky-timing` | §3 below |
| 3 | **Where** | the exact location | `src/foo_tests.rs` (unit), `tests/foo.rs` (integration), `qa/scripts/*.qa` + `qa/golden/<name>` (golden/CRC), `qa/suite/*.md` (manual) | [`../development/test-organization.md`](../development/test-organization.md#L14) |
| 4 | **Tool** | how it runs in CI | the Developer's choice: `cargo nextest`, `qa_run`/`qa_golden_check` examples, `live-smoke.sh`, a windowed run | [`../development/test-organization.md`](../development/test-organization.md#L111) |
| 5 | **Acceptance criterion** | what proves the property and how a regression fails | "test X proves property Y; on regression it fails with message Z" | [`../development/test-organization.md`](../development/test-organization.md#L52) (A3) |
| 6 | **Telemetry checks** | which metric/span/log the test must assert, if the touched layer is instrumented | metric/span names from [`telemetry-catalog.md`](telemetry-catalog.md#L91) §6, or `—` when the layer is not instrumented | A8/A9 |

Decision rules:

1. A test touches the private API (`pub(crate)`, private fields) → **unit**,
   `src/foo_tests.rs`; a test goes only through the public API → **integration**,
   `tests/`; in doubt → integration, and an insufficient public API is a signal
   to the Architect, not a reason to open `pub`
   ([`../development/test-organization.md`](../development/test-organization.md#L23)).
2. A check of 1:1 visuals/digests → **golden-crc**, `qa/`, never `src/`
   ([`../development/test-organization.md`](../development/test-organization.md#L20)).
3. An invariant over a generated input space (round-trip, determinism, channel
   equivalence) → **property** (`tests/` or `#[cfg(test)]` with the "property"
   mark).
4. Timing/network-dependent behavior → **flaky-timing**: the row must state
   `--retries`/`GATE_LOCK` and the tolerance
   ([`../development/test-organization.md`](../development/test-organization.md#L52), A4).
5. No property → no test (A5); every row carries its acceptance criterion (A3).

### 2.1 The template row (copy for a new requirement)

```markdown
| `PR-<area>-NNN` short name | Property statement | Category | Where (file:line) | Tool | Acceptance criterion | Telemetry checks |
|---|---|---|---|---|---|---|
```

The row lands in [`property-registry.md`](property-registry.md) under its area
section (economy A4, units A5, layers A6); the `PR-<area>-NNN` id is unique
across the registry. The area letters (owner decision 2026-12-06,
[`test-infrastructure-design.md`](test-infrastructure-design.md#L430)) are
`C` core/CRC, `E` economy, `A` AI, `N` network, `U` units, `I` UI, `T`
telemetry, `G` golden/CRC roster; `cicd/scripts/check_property_ids.py` keeps
the ids in sync with the test code.

## 3. Categories and tools (normative)

| Category | Where | Tool | Proof shape |
|---|---|---|---|
| unit | `#[cfg(test)] #[path = "foo_tests.rs"] mod tests;` in `src/foo.rs` | `cargo nextest` | private logic/invariants, no fixture data |
| integration | the crate's `tests/*.rs` | `cargo nextest` | public API scenarios (`GameUniverse`, network, save/load) |
| golden-crc | `qa/scripts/*.qa`, `qa/golden/<name>`, CRC vectors | `qa_run`, `qa_golden_check` | 1:1 visuals, digests against the oracle |
| property | `tests/` or `#[cfg(test)]` with the "property" mark | `cargo nextest` (proptest-style or hand-rolled cases) | invariants over input families |
| qa-scenario | `qa/scripts/*.qa` | `qa_run` example (headless, `--no-default-features`) | scripted end-to-end play |
| manual | `qa/suite/xx-*.md` | a human pass | the deciding word per the QA rules ([`README.md`](README.md#L5)) |
| flaky-timing | any of the above + the timing harness | `--retries`/`GATE_LOCK` | bounded-tolerance assertions |

The marker vocabulary of the manual catalog (QA:/UNIT/SMOKE/WINDOW/MANUAL) —
[`../../qa/suite/README.md`](../../qa/suite/README.md#L3).

## 4. The catalog (A7)

### 4.1 QA areas ↔ automated coverage

| QA area | Manual catalog | Primary automated coverage (cluster, examples) | Registry rows |
|---|---|---|---|
| 01 Menus, 02 Setup | [`../../qa/suite/01-common-and-menus.md`](../../qa/suite/01-common-and-menus.md#L1), [`../../qa/suite/02-game-setup.md`](../../qa/suite/02-game-setup.md#L1) | `max_app` menu/setup tests (`setup_tests.rs`, `menu_tests.rs`, `preferences_tests.rs`), `max_core/tests/phase1_setup.rs` | `PR-I-001`, `PR-I-003` |
| 03 Single-player | [`../../qa/suite/03-single-player.md`](../../qa/suite/03-single-player.md#L1) | `max_core/tests/phase1_*`, `phase2_*`, `phase3_*`, `ai_*`, `mission_*` | `PR-U-001`, `PR-U-003` |
| 04 Hot-seat | [`../../qa/suite/04-hot-seat.md`](../../qa/suite/04-hot-seat.md#L1) | `max_app` `hotseat_tests.rs`, `tests/hot_seat.rs` | `PR-I-002` |
| 05 Network | [`../../qa/suite/05-network.md`](../../qa/suite/05-network.md#L1) | `max_net` (session/host/wire), `max_app/src/net/*`, `tests/net`, `tests/channel_equivalence.rs`, `live-smoke.sh` | `PR-N-001`, `PR-N-002`, `PR-N-003`, `PR-N-006` |
| 06 Input | [`../../qa/suite/06-in-game-input.md`](../../qa/suite/06-in-game-input.md#L1) | `max_app` input/order tests (`press_tests.rs`, `unit_menu_actions.rs`, `mouse_input_regressions.rs`) | `PR-I-003` |
| 07 Save/load | [`../../qa/suite/07-save-load.md`](../../qa/suite/07-save-load.md#L1) | `max_core` `phase4_save*`, `v70_save.rs`, `save_tests.rs`, `max_app/tests/save_load.rs` | `PR-C-001` |
| 08 Victory | [`../../qa/suite/08-victory-defeat.md`](../../qa/suite/08-victory-defeat.md#L1) | `max_core/tests/phase1_victory.rs`, `victory_tests.rs` | `PR-U-005` |
| 09 Visuals | [`../../qa/suite/09-visual-1to1.md`](../../qa/suite/09-visual-1to1.md#L1) | golden frames (`qa/golden/`), `max_render` hd/terrain/text tests, `max_app` animation/frame tests | `PR-G-001` |
| 10 Determinism/network | [`../../qa/suite/10-determinism-and-net.md`](../../qa/suite/10-determinism-and-net.md#L1) | `max_core/tests/phase4_crc.rs`, `p7.rs`, `invariants_*`, `max_app/tests/channel_equivalence.rs` | `PR-C-001`, `PR-N-002` |
| 11 Edge cases | [`../../qa/suite/11-edge-cases.md`](../../qa/suite/11-edge-cases.md#L1) | `max_app/tests/soak.rs`, `max_core/tests/enemy_halt.rs`, `turn_close_attack.rs` | `PR-I-004` |

The current state of every requirement the registry knows about — the
**Status** column of [`property-registry.md`](property-registry.md#L9); the
inventory of what already exists — its §2
([`property-registry.md`](property-registry.md#L26)).

### 4.2 Statuses and lifecycle

| Status | Meaning | Who moves it |
|---|---|---|
| `planned` | the property is specified (a registry row with canon refs), no test yet | Analyst |
| `covered` | a test exists and is green in CI | Developer → QA confirmation |
| `partial` | a test exists but not the whole property (say why in the row) | QA |
| `exempt` | consciously not tested now, the reason is in the row (the `⏭` policy of the manual catalog) | Analyst + owner |

The telemetry side has its own statuses in
[`telemetry-catalog.md`](telemetry-catalog.md#L91).

### 4.3 Registered clusters

The registry clusters registered at A2 (the full rows — the registry):

| Cluster | Registry section | Property families | Registry rows |
|---|---|---|---|
| Economy (A4) | [`property-registry.md`](property-registry.md#L73) §3 | exchange rates, storage limits, per-turn charges, production/consumption, mining | `PR-E-001`–`PR-E-020`, `PR-E-024` |
| Units (A5) | [`property-registry.md`](property-registry.md#L126) §4 | parameterized roster, type list, exceptions | `PR-U-001`–`PR-U-005` |
| AI / network / economy / UI layers (A6) | [`property-registry.md`](property-registry.md#L174) §5 | mocks and seams per layer | `PR-A-001`–`PR-A-017`, `PR-N-001`–`PR-N-003`, `PR-E-021`–`PR-E-023`, `PR-I-001`–`PR-I-004` |
| Core / telemetry / golden roster | [`property-registry.md`](property-registry.md) §7 | integrator scenarios, Ar9/Ar10 gates, roster policy | `PR-C-001`, `PR-T-001`–`PR-T-022`, `PR-G-001` |

## 5. Telemetry hook (A9)

Field 6 of the template is filled only from
[`telemetry-catalog.md`](telemetry-catalog.md) §6; the verification pattern is
the shipped telemetry suite (a scoped capture layer for spans, a `ManualReader`
for metrics, a local `TcpListener` for the OTLP export) — §7 of the catalog. A
row may not invent a metric name outside that catalog.

## 6. Open decisions (for the Architect/owner)

1. **Registry ids** — **resolved 2026-12-06 (owner):** `PR-<area>-NNN` with the
   area letters `C`/`E`/`A`/`N`/`U`/`I`/`T`/`G` (the plain `PR-xxx` scheme
   would collide across areas); the lock is `cicd/scripts/check_property_ids.py`.
2. **Flaky-timing tolerance**: the exact `GATE_LOCK` budget for timing rows is
   not fixed anywhere yet.
3. **Telemetry statuses in the template** — **resolved 2026-12-06:** the
   instrumentation has landed (A9, wave 2a) and the resource arm (Ar10) is
   implemented; field 6 is filled from the implemented rows of the catalog
   (§9 of [`telemetry-catalog.md`](telemetry-catalog.md)), and
   `PR-T-004`/`PR-T-007`–`PR-T-017`/`PR-T-019`–`PR-T-021` are tested. The
   planned rows are the driver-layer `ai.evaluate_strategy` span and
   `PR-T-018` (the NVML feature, deferred by the owner).
