# Project Conventions Compendium

> Status: **ACCEPTED v1.0** (Architect, DeepSeek v4 Pro) — owner decisions
> 2026-12-05 on all 10 forks (see §7) and the 3 base principles (§0).
> Amended 2026-12-05: final language rule (variant 1) — §2.3; this document
> and `restructuring-plan.md` were translated to EN, UTF-8 without BOM before
> Phase 1 (F1).
> Amended 2026-12-06: the owner's hard requirements are canonized —
> `development/hard-requirements.md` (§2.6); the grandfathered files over the
> 800-line limit — ticket `HARD-DEBT-1` (PLAN.md §8).
>
> The compendium's role: **a reference index** beside the living detailed docs
> (decision 1). Every item is a short norm + a link to the detailed source;
> details always live in the canonical documents — this file does not replace
> them, it ties them into a map.
>
> Source marking (the Latin letters replace the former Cyrillic `К`/`Н`/`Р` as
> part of the EN migration):
> - **[C]** — consolidated from the existing canon (the document is named);
> - **[N]** — formalized by the Architect, approved as part of the compendium 2026-12-05;
> - **[O]** — owner decision 2026-12-05 (a closed fork, see §7).
>
> Hierarchy of norms: owner (human) → `AGENTS.md` → this compendium → the
> role-specific rules (rust/architect/analyst/test-organization). On conflict —
> the higher level wins; the conflict is escalated to the owner.

## 0. Base principles (owner decisions 2026-12-05)

1. **Clean tree.** Git holds only sources and documented derivatives:
   `Cargo.lock`, `game-assets/hd/sources_x2/`, `game-assets/hd/meta/`.
   Every derivative must state how to recreate it: `Cargo.lock` —
   `cargo generate-lockfile`/`cargo update`; the art bank — `art-bank extract`/`encode`
   (`qa/tools/art-bank/README.md`, `hd-art-production.md`). Everything
   else generated — scratch outside git.
2. **Agent-readability.** Docs are EN, strictly UTF-8 without BOM, with
   cross-references to the canon; implicit knowledge is forbidden — a
   non-obvious fact either cites its source or is stated explicitly. The
   language rule is in force since it was fixed (2026-12-05, `AGENTS.md`
   item 6; §2.3); `conventions.md` and `restructuring-plan.md` were translated
   to EN before F1; migration of the remaining Russian docs — F2 steps 2.1/2.2
   ([restructuring-plan.md](restructuring-plan.md)).
3. **CI is the only judge.** No check in `ci.yml` — no rule: every automatable
   norm must have a gate in `.github/workflows/ci.yml`; `ci.sh` is a local
   convenience, not a substitute (decision 3). Non-automatable norms are marked
   "human process".

## 1. Repository structure

The full map — `glossary.md` §2, `README.md` "Repository structure". Below —
the compendium with refinements and new norms.

| Directory | What it holds | Source/novelty |
|---|---|---|
| `game-client/` | the client Rust workspace: `crates/{max_types, max_assets, max_net, max_core, max_render, max_drivers, max_ai_llm, max_app}`, `proto/` (Horizon gRPC schemas), `tools/` (data generators + C++ reference-vector generators `*_vectors/`), `build-support/`, `.config/nextest.toml`; `qa-out/` — **removed in F1** (decision 5) | [C] glossary.md, README.md; [O] fork 5 |
| `game-client/crates/…/vendor/` | vendored third-party C code inside a crate: **ENet stays in `max_net/vendor/`** (network stability, risk 0); SDL — in `vendor/` | [C] fact; [O] fork 6 |
| `max-brh-server/` | the dedicated Horizon server — **suspended** (owner decision 2026-12-05); the code was removed; **the leftovers (`Cargo.lock`, `config.toml`, `horizon-smoke.log`, `plugins/*.so`) are removed in F1** (decision 4); gRPC schemas — `game-client/proto/`, docs — `architecture/server/` (historical) | [C] glossary.md, PLAN.md §3; [O] fork 4 |
| `docs/` | project documentation; subdirectories: `architecture/` (designs/ADR/protocols), `analysis/` (behavior analysis reports with oracle references), `development/` (role rules, build, tests, remaster), `qa/` (the QA process) | [C] PLAN.md §6 |
| `qa/` | QA: `golden/` (references, **committed**), `scripts/` (`.qa`), `suite/` (TC), `plans/`, `drivers/`, `out/` — **the single run-output directory** (decision 5), **untracked** | [C] qa/README.md; [O] fork 5 |
| `qa/tools/` | 5 standalone Cargo projects (`art-bank`, `remaster-encode`, `r0-measure`, `max-resources-exporter`, `max-resources-viewer`), each with its own `Cargo.lock`/`target/`; **not part** of the `game-client` workspace | [C] fact; the "standalone projects" norm — [N] |
| `cicd/` | CI/CD: `ci.sh` (the local gate in Docker), `scripts/` (Windows/Linux builds, nightlies, UI tests, gates) | [C] README.md |
| `installer/` | the Windows NSIS installer + Linux distro (AppImage/tar.xz); `dist/` — artifacts, untracked | [C] distro-installers.md |
| `game-dsh-plugin/` | a plugin for the DSH harness (JS, not part of the game) — **an external project**: only a link in the compendium, no norms introduced | [O] fork 10 |
| `vendor/` | vendor: the `SDL` submodule (MonadTeq/mtq-sdl), forks `sdl3-fork`/`sdl3-src-fork` | [C] PLAN.md §7 |
| `game-assets/` | exported resources/remaster: `units/`, `effects/`, `ui/` (`panels/`, `controls/`, `fonts/`), `misc/`, `text/`, `hd/` (`sources_x2/` + `meta/` — documented derivatives, §0.1) | [C] README.md |
| `wiki/` | the wiki submodule (GitHub wiki): Home/_Sidebar, Almanac-* | [C] AGENTS.md |
| `origins/max-cpp-port/` + `origins/max-cpp-port-docs/` | the Klei Oracle (submodule) + the author's site | [C] glossary.md §7 |
| `origins/max-original/` + `origins/max-original-dasm/` | the Interplay Oracle: the owner's licensed data (not in git, except README) + the RE bench | [C] glossary.md §7, .gitignore |
| `tests/` (root) | shared test fixtures (`PATCHES.RES` generation); the purpose is documented in F2 (step 2.5) | [O] |
| `bin/`, `build/`, `tools/` (root), `target/`, `.tmp/` | local artifacts/scratch: `bin/` — builds and SDL development (removable entirely), `build/` — debug runs/screenshots (only scripts in git), `tools/` — the local toolset (upscalers, models) | [C] agent-programmer.md §8, README.md; the scratch norm — [N] |
| Root | `AGENTS.md`, `README.md`, `CHANGELOG.md`, `LICENSE`, `.gitignore` (**UTF-8 without BOM**, EN comments), `.gitmodules`, `rust-toolchain.toml` (**rust 1.94.0**, created in F1), `settings.jsonc` (the client window config template, tracked; **comments — EN**, final rule), `preferences.ini` (a client runtime artifact — remove from the tree in F1) | [C] + [O] |

Norms (new, summary):

1. [N] **Oracle** directories (`origins/max-cpp-port/`, `origins/max-original/`,
   `origins/max-original-dasm/`, `origins/max-cpp-port-docs/`) — read-only; no project files
   are written there, no edits are committed ([C] AGENTS.md item 2).
2. [N] A new crate — only with a layer justification (see §2, "Layers") and
   the Architect's consent; name — `max_*`, snake_case ([C] glossary.md §2).
3. [N] Everything generated/downloaded (builds, QA runs, AI models, SDKs)
   lives in the listed scratch directories and never reaches git; git holds
   only sources, references (`qa/golden/`), test data, allowed
   `.spv` shaders ([C] bloom-design.md — "`.spv` files are committed"; §0.1).
4. [O] `.qa` run artifacts — into the single canonical output directory
   `qa/out/`; `game-client/qa-out/` is removed in F1 (decision 5).

## 2. Code (Rust)

### 2.1 Architectural style

- [C] Classification — `enum`; behavior — behavioral `trait`s
  (`CanMove`, `CanAttack`, `CanBuild`); "is-a" inheritance and marker
  traits without implementations are forbidden (`rust-programming-rules.md`
  rule 1).
- [C] C++ bit flags exist **only** in the serializable state
  (snapshot/CRC) for bit-for-bit parity; logic sits on top, via enum methods
  (rule 1).
- [C] A clean solution instead of porting unclean oracle code; observable
  behavior is 1:1 with the Interplay Oracle; the Klei Oracle's own inventions
  are not ported; known Interplay bugs are fixed as a separate task
  (goal 3.1) with an explicit mark and a reference re-pin (rule 2).
- [C] Oracle priority: **Interplay → Klei → human**; on mismatch — stop,
  record, verify, and if ambiguous — ask the owner
  (rule 3, glossary.md §7).
- [O] **Oracle-faithful by default (owner decision 2026-12-07):** the
  Interplay oracle is the first source of truth for FACTS and NAMES; but
  where the original has a known BUG (dead lock, exploitable hole, broken
  UX), the port may deliberately diverge — each such deviation requires:
  (a) the oracle's buggy behaviour documented with `file:line`, (b) the fix
  rationale, (c) owner approval recorded in
  [ai-port-status.md](analysis/ai-port-status.md) or the defect doc (the
  C1/C2/R1/R4 and AWAIT_TAPE_POSITIONING precedent).

### 2.2 Layers and boundaries

- [C] Strict layering `UI → Application → Infrastructure`, dependencies
  only downward; an upward boundary violation is a bug and is fixed
  immediately (rule 5).
- [C] The application layer **never** depends on presentation (rule 4).
- [C] The crate-to-layer map: UI — `max_app`, `max_render`; Application —
  `max_core`; Infrastructure — `max_net`, `max_assets` (rules 4/5).
- [N] Map refinement for the new crates: `max_types` — base domain types
  (the foundation, depends on nothing); `max_drivers` — the command-injection
  layer between the match runtime and the sources (does not depend on
  `max_app`); `max_ai_llm` — an LLM adapter on top of `max_drivers`
  (see the layer diagram in `ai-plugin-design.md`).
- [C] The public API is the only entry point for integration tests;
  widening `pub` "for a test" is a signal to the Architect (`test-organization.md`
  Ar2).
- [C] `max_net → max_core` — a read-only projection only (5 functions + 2
  data imports); gate `check_maxnet_boundary.sh` (ci.sh stage 0/4). The known
  `max_net` src test cluster is allowlisted with documented fixtures only (§3.1).
  The render layer is read-only — `check_render_readonly.py` (ci.sh stage 0/4).

### 2.3 Naming and language

- [C] Names — per Rust standards to the maximum (RFC 0430): types/variants
  `UpperCamelCase`, functions/fields/modules `snake_case`, constants
  `SCREAMING_SNAKE_CASE` (rule 7).
- [C] Public names are domain-pure (DSL); the C++ correspondence lives in a
  doc comment `/// C++: <ours> ↔ <C++ name>, <file>:<line>.` and in
  `domain-map.md`, not in the name (rule 6). Only the Analyst updates
  `domain-map.md` (`analyst-rules.md` rule 1).
- [C] Comments in code and scripts (`.rs`, `.sh`, `.ps1`, `.bat`, `.py`,
  `.c`, `.h`, `.cpp`, `.hpp`, `.cc`, configs) — **strictly English**
  (AGENTS.md item 6, rule 7). Gate — `check_comments_language.py`,
  **in `ci.yml`** (decision 3; locally — ci.sh stage 0/4); vendored
  third-party C/C++ (`max_net/vendor/`, `vendor/`) is out of scope.
- [O] Comments and doc comments — **EN only**, including gate/phase markers
  (`G1/G2`, `F1/F2`); everything — strictly **UTF-8 without
  BOM**. **Language (final rule, variant 1):** everything in the repository
  is EN, UTF-8 without BOM — source, comments, project docs (`*.md`), CI
  scripts, configs (except `settings.local.jsonc`, local and not in git);
  Cyrillic only in user-facing strings (UI/localization); Chinese forbidden.
  Reasons: AI generation artifacts, token economy, language stability for
  agents. The CI gate for non-UTF-8/BOM — in `ci.yml` (decision 2).
- [C] Tooling gates: `cargo fmt --check` (no changes) and
  `cargo clippy` (no warnings, default lints) are mandatory
  (rule 7); the gate is **in `ci.yml`** (decision 3). Clippy is a
  **blocking gate**: `cargo clippy --workspace --all-targets -- -D warnings
  -A <allowlist>` (decision 3; in force 2026-12-06). The allowlist is the
  explicit exception ledger — **only conscious exceptions with a reason in
  the CI step comment**, split into debt (tracked by `CLIPPY-DEBT-1`,
  `PLAN.md` §8; pay down on touch) and design entries (permanent unless the
  design changes). Adding an entry without a reason and, for debt, a ticket
  is a violation. The pre-gate state (report-only) is closed: the 6
  deny-level hits are fixed and the warning debt triaged.
- [O] `rustfmt`/`clippy` — clean defaults, **without** `rustfmt.toml`/
  `clippy.toml`; the toolchain is pinned by `rust-toolchain.toml` — **rust 1.94.0**.
  Introducing configs — only by an owner decision (decision 7).

### 2.4 Errors, logs, determinism

- [C] `max_core` — a deterministic pure simulation **without I/O** and
  without any dependency on presentation (rule 4); it cannot contain
  logs/timers/files.
- [N] Errors: domain/crate errors — typed (`thiserror` already in the
  stack); panic — only for internal invariant violations; an
  `assert*`/`panic!` message must explain the property (why it is an
  invariant) — consolidated from `test-organization.md` D8.
- [N] Logs/tracing: `tracing` (already in the stack) — for `max_app`/`max_net`;
  it does not leak into the simulation.
- [C] Determinism: the simulation state is covered by `snapshot_bytes`/
  `state_digest`/CRC16; reference vectors are verified against the C++
  generators `game-client/tools/*_vectors/` (agent-programmer.md §3, README.md).
- [C] Any change affecting the state is reflected in the snapshot/CRC
  and is re-pinned only against the oracle, never "accepted as new"
  (ai-plugin-design.md §9.5, "Against", item 2).
- [C] The simulation invariant catalog (E1–E7, C1–C8) —
  `development/simulation-invariants.md`; "no property — no test".
- [C] `unsafe` — only with an explicit safety invariant
  (analyst-rules.md rule 3); performance claims — only with a measurement
  or an oracle reference, otherwise a "hypothesis".
- [C] `#[cfg(test)]` branches in production paths are forbidden; lock
  constants — via compile-time `const { assert!(…) }` (test-organization.md D7/D9).

### 2.5 Presentation vs simulation

- [C] **HD/remaster is presentation only**: `snapshot_bytes`/CRC and 1:1
  golden do not change by a single byte; texture substitution is an optional
  layer with per-asset fallback; `S=1` PixelPerfect is the byte-for-byte
  reference (`remaster-hd.md` "Key principle").
- [C] All window/AA/bloom/scale parameters are presentation-only, outside
  the snapshot (`settings.jsonc` header, `sdl-ui-integration.md` §4).
- [C] "Presentation vs simulation" is the defect classification criterion:
  animation/frame/color — presentation (frame tests + golden), state/CRC —
  simulation (invariants/vectors) (`simulation-invariants.md` "Coverage of
  manual defects").
- [C] The `presentation_gate` gate — the HD frame is a function of the
  source bytes (remaster-hd.md; `max_app/tests/presentation_gate.rs`).

### 2.6 Hard requirements (non-negotiable)

- [O] The owner's hard requirements for Rust code — binding for humans and
  AI agents alike — are canonized in `development/hard-requirements.md`
  (stable IDs HR-1.1–HR-7.x): language/encoding (EN, UTF-8 without BOM, no
  mojibake, Unicode typographic punctuation `—`/`→`/`×`/`§`), file
  structure (one responsibility, at most 800 non-test lines, tests in the
  right place, data vs behavior), simulation invariants (oracles
  read-only, CRC re-pin only against the oracle, Fair Play, no
  `thread_rng`, `unsafe` with justification), quality gates (fmt, clippy
  `-D warnings`, no dead links, Conventional Commits), agent rules
  (integration tests never in `src/`, no oracle "improvement", performance
  only with measurements, one commit — one task, the canon check before
  approval, no memos in code), the pre-commit checklist (HR-6.1,
  duplicated in `AGENTS.md`), and the blocker table (§7). On conflict with
  any other norm — the hard requirements win; the conflict is escalated to
  the owner.
- [O] The document is owned by the owner (human); changes — only by an
  owner decision. The existing files over the 800-line limit are
  **grandfathered** (`hard-requirements.md` §8, ticket `HARD-DEBT-1` in
  `PLAN.md` §8): they are split **on touch** (when their non-test code
  changes), never as a batch — except by an explicit owner decision (batch 1
  — `max_core`, `PLAN.md` `HARD-DEBT-1`) — behavior-neutral (CRC/golden zero
  diff).

### 2.7 Module map (`FILES.md`)

- [N] Every crate under `game-client/crates/*` has a `FILES.md` — the module
  map of its `src/` tree: per `.rs` module, the file path, the module path and
  one line of purpose; the test modules (`*_tests.rs`, `tests/`) get a short
  note instead of a row each. The map is the first reference when a module or
  its responsibility is unclear.
- [N] A new module or file enters `FILES.md` in the same commit that adds it;
  a module whose responsibility changes updates its line. A file split under
  HR-2.2 updates the map in the same change: the map is part of the file
  structure, not optional documentation.

### 2.7 Module map (`FILES.md`)

- [N] Every crate under `game-client/crates/*` has a `FILES.md` — the module
  map of its `src/` tree: per `.rs` module, the file path, the module path and
  one line of purpose; the test modules (`*_tests.rs`, `tests/`) get a short
  note instead of a row each. The map is the first reference when a module or
  its responsibility is unclear.
- [N] A new module or file enters `FILES.md` in the same commit that adds it;
  a module whose responsibility changes updates its line. A file split under
  HR-2.2 updates the map in the same change: the map is part of the file
  structure, not optional documentation.

## 3. Tests

### 3.1 Pyramid and placement

- [C] Three places by type (table — `test-organization.md`):
  - unit — `#[cfg(test)] #[path = "foo_tests.rs"] mod tests;` next to the
    private logic, in `src/`;
  - integration — the crate's `tests/*.rs`, **only** the public API,
    **not** in `src/` (Ar6);
  - golden/CRC — `qa/golden/` (references are committed) or
    `tests/golden/`; **not** in `src/`.
- [N] The pyramid is stated explicitly: unit >> integration >>
  golden/scripted `.qa` >> soak/network smoke (decreasing count, rising
  cost/fragility). Consolidated practice (`~1200+` tests,
  `test-optimization.md`).
- [C] Placement criterion: a test touching private parts → unit; going only
  through the public API → integration; in doubt → integration, and a
  missing API is a signal to the Architect (Ar2).
- [O] Migration of integration tests `src/ → tests/` — **"on touch"**
  (only when the module that contains them changes); there is no forced
  phase. New integration tests in `src/` are forbidden by a **grep gate in
  `ci.yml`** (baseline of the known clusters, PLAN §8; it narrows as the
  migration proceeds) (decision 9).
- [C] Known cluster enforced by the boundary lock: the **`max_net` src test
  cluster** — `src/session_tests.rs` and `src/wire/state_tests.rs` build a
  real `GameUniverse` for the wire projections. It is grandfathered
  (PLAN.md §8): migration — "on touch" (`src/ → tests/`); the lock allows
  only the documented `GameUniverse`/`TeamUnits` fixtures there, while a NEW
  test file or any new `max_core::` access is red
  (`check_maxnet_boundary.sh`).
- [C] **Status of the PLAN.md §8 clusters (2026-12-05, step 3.1):** five
  clusters, 31 test modules in `src/` (14805 lines, 398 tests), of which 26
  modules (12521 lines, 331 tests) are the audited integration-style set and
  5 are plain unit tests; **no cluster was moved** — the "on touch" policy
  stands. The table "cluster | files | volume | touch when | lock" —
  `development/test-organization.md`, "Integration tests in `src/` — cluster
  status".
- [C] Property-based testing — for invariants (round-trip, determinism,
  equivalence); tools: `rstest` only with `#[case]`/`#[fixture]`, `insta` —
  only per the Ar5 policy (§3.4).
- [C] Prohibitions: "tests for coverage's sake" (A5), `#[ignore]` without a
  reason and a backlog entry (D6), integration tests in `src/` (Ar6).

### 3.2 Run channels

- [C] CI-fast (PR, `nextest --profile ci`): all regression gates +
  focused AI tests + grid representatives; heavy tests — `#[ignore]` and
  `default-filter` (`test-organization.md` "Channels").
- [C] Nightly (03:00 UTC, `nightly.sh`, `nightly.yml`): heavy grids
  (`--run-ignored all`), the full `.qa` bank, HD/VRAM/soak; licensed data
  `origins/max-original/` — from the Actions cache; an empty cache fails the preflight.
- [C] `cargo nextest` — the CI standard (Ar3); `cargo test` — doctests only;
  JUnit XML is mandatory (Q4); retries — in `game-client/.config/nextest.toml`
  (flakes are marked `FLAKY`, not "pass").
- [C] The soak repro (`max_app::soak`) — in the `QA-SOAK-CLOSE-HANG`
  quarantine, not part of nightly; the release soak gate — `ci.sh` stage 4/4
  (`qa-backlog.md`).
- [C] Full local gate: `bash cicd/ci.sh` (stages 0–4: gates → client →
  Horizon → QA/golden → soak) plus `--smoke` when needed; the judge is
  `ci.yml` (§0.3).

### 3.3 Golden/CRC: re-pinning and acceptance

- [C] Golden frames are re-captured only deliberately, with an explanation
  in the commit; drift threshold 1 %; reference updates — only with an entry
  in `golden-triage.md` (agent-programmer.md §4/§5, test-organization.md Q5).
- [C] CRC/sim references are re-pinned only against the oracle; a "green"
  run without verifying the property is not acceptance (Q1); a goal is
  closed only after the owner's explicit confirmation (qa/README.md rule 1).
- [C] Data gates: `cfg_attr(not(has_original_data), ignore = …)` — tests
  that require licensed data are honestly "skipped" without it
  (test-organization.md).
- [C] A test failure message explains the property and its source
  (D8, `assert_eq!(…, "…see ADR-…")`).

### 3.4 `insta` snapshots (Ar5 policy)

- [C] **Decision (2026-12-05, restructuring step 3.2; follow-up of finding
  № 4): the snapshots stay.** `insta` is used in exactly one place — the
  `max_assets` dev-dependency, two assertions in
  `game-client/crates/max_assets/tests/mission_registry.rs` pinning the
  `PATCHES.RES` mission-registry descriptor inventory
  (`tests/snapshots/mission_registry__*.snap`). Ar5 allows it: the snapshots
  cover a fact the golden infrastructure does not — `qa/golden/` holds
  rendered QA frames and CRC references, not `PATCHES.RES` descriptors.
  Moving them into the golden bank was rejected: golden references change only
  through `golden-triage.md` and an owner decision (restructuring-plan.md §5),
  which is outside Phase 3.
- [C] **"Why not golden" is mandatory** (Ar5): the test module states in its
  header why the golden infrastructure does not cover the fact, and the crate
  `Cargo.toml` repeats the reason at the dev-dependency. The lock
  `check_insta_policy.py` fails a snapshot test without the mark.
- [C] **The consumers are allowlisted:** `insta` is declared once in
  `game-client/Cargo.toml` (`[workspace.dependencies]`, dev-only) and consumed by
  `max_assets` only. A new consumer or a new `.snap` needs the Architect's
  approval (Ar5/D5) plus an update of the allowlist in
  `check_insta_policy.py`.
- [C] **Review artifacts never enter git:** `*.snap.new` and `*.snap.pending`
  are gitignored review artifacts and are deleted after the review (0 in the
  tree as of 2026-12-05; the nested `max_assets/crates/max_assets/tests/
  snapshots/` garbage is gone — F1 step 1.4). Only `*.snap` is committed, and
  the lock fails the build when a review artifact appears.
- [C] **Recreating a snapshot:** (1) change the code or the fixture; (2)
  `INSTA_UPDATE=always cargo nextest run -p max_assets --test
  mission_registry` from `game-client/` writes the new `.snap` in place; (3) read
  the `crates/max_assets/tests/snapshots/*.snap` diff and commit it with the
  change, stating in the commit message why the reference moved (the same
  discipline as a golden re-pin, §3.3); (4) interactive review is optional —
  `cargo install cargo-insta`, then `cargo insta review`. In CI (`CI=true`,
  GitHub Actions) `insta` never writes: a mismatch fails the test instead of
  producing `.snap.new`.

## 4. Documentation

### 4.1 Canon (register and owners)

- [C] The canonical register — PLAN.md §6; general rules — AGENTS.md.
  Compendium:
  | Document | Owner (who updates it) |
  |---|---|
  | `AGENTS.md` | owner (human) |
  | `PLAN.md` (goals/status/map) | Coordinator (status — facts only) |
  | `glossary.md`, `style-guide.md` | owner + Technical Writer |
  | `domain-map.md`, `object-classifier.md`, `unit-properties.md`, `unit-name-review.md` | Analyst (the only one) |
  | `development/rust-programming-rules.md` | owner (rules) |
  | `development/hard-requirements.md` | owner (human) |
  | `development/architect-rules.md` | owner (rules); applied by the Architect |
  | `development/analyst-rules.md` | owner (rules); applied by the Analyst |
  | `development/test-organization.md` | owner + QA |
  | `architecture/*` | Architect |
  | `analysis/*` | Analyst / Reverse Engineer |
  | `development/release-checklist.md`, `distro-installers.md` | Release Engineer |
  | `qa/plans/*`, `suite/*` | QA |
  | `wiki/*` | Technical Writer |
  | `CHANGELOG.md` | Developer/agents (`[Unreleased]` entries); history must not be rewritten |
- [O] This compendium (`conventions.md`) is the canon index (decision 1);
  norms are changed only through the owner, and the compendium is updated
  accordingly.

### 4.2 Style and language

- [O] The working language of `*.md` — **EN, strictly UTF-8 without BOM**
  (final rule, variant 1; in force since fixation 2026-12-05, §2.3).
- [C] Professional style per `style-guide.md`: glossary terms, no
  slang/jokes/emoji, passive constructions, exact preservation of
  paths/commands/hashes/names.
- [O] In force (decision 1, §0.2, §2.3): all docs — **EN, strictly UTF-8
  without BOM**, with cross-references to the canon; `conventions.md` and
  `restructuring-plan.md` were translated before F1; the remaining `*.md` —
  F2 step 2.1 key docs (human/Architect), step 2.2 the rest (agent + human
  review) ([restructuring-plan.md](restructuring-plan.md)).
- [C] `CHANGELOG.md` is a chronicle of facts; history is not rewritten
  retroactively, only new entries are styled (style-guide.md "What not to touch").
- [N] A new document's header: `# Title`, a `> Status/Version/Date/
  Author-role` block, a sources section; statuses: "draft", "accepted",
  "implemented", "historical".
- [N] An outdated document is marked "historical" in its header with a link
  to the current one; renaming with the `.hist` suffix (example —
  `architecture/server/README.Docker.md.hist`) is allowed as an exception.
- [N] One fact — one source: the wiki (`wiki/`, Almanac-*)
  contains **navigation guides with links** to the canon in `docs/`, not
  copies; on wiki/canon divergence the wiki is fixed per the canon. The term
  "navigation guide" replaces the earlier wording "digest guide" (owner
  decision D3, 2026-12-06): "digest" is reserved for the simulation's
  CRC/state digest (`state_digest`, `replay_digest`, §2.4, §3.3) and never
  denotes a wiki page. Design — `development/wiki-design.md` §1.3.
- [O] `settings.jsonc` (header) — the shipped client config template;
  **comments — EN** (UTF-8 without BOM); Cyrillic stays only in
  `settings.local.jsonc` (local, gitignored) — final rule, variant 1.

## 5. Process

### 5.1 Roles and delegation

- [C] Roles/models — AGENTS.md: the Coordinator delegates by competence;
  the Architect — layers/boundaries; the Analyst — domain/DSL; the Reverse
  Engineer — DOS/RE; the Graphics Programmer — HD design only
  (implementation — the Developer); the Developer — code; QA — tests/defects;
  the Release Engineer — delivery; the Technical Writer — documentation;
  the User — visual inspection.
- [C] Escalation: agent → Coordinator → (if no competence is found or the
  delegate failed) → owner; the decision is awaited, not guessed
  (AGENTS.md, PLAN.md §5).
- [C] Uncertainty — stop and ask (architect-rules.md rule 2;
  rust-programming-rules.md "Mandatory").

### 5.2 The fix cycle ("Analyst before the fix")

- [N, formalization of existing practice] Any **behavior** fix
  (not typos/style) starts with an analysis document in `docs/analysis/`:
  symptom → oracle trace (`file:line`) → root cause → fix plan →
  tests/invariants → CRC/golden impact assessment. The Developer implements
  per that document; examples — `analysis/playtest-*.md`,
  `analysis/mechanics-*.md`, `analysis/glow-clan-landing.md`.
- [C] Doubts about domain/naming — the Analyst; about layer/boundary — the
  Architect (Rust rule 8).
- [C] A fix must carry tests (unit/integration/frame) and documentation
  updates in the same commit (agent-programmer.md §5/§7).

### 5.3 Versions, commits, messages

- [C] One commit — one logical task; code and documentation together;
  the message describes the essence and the confirming tests (agent-programmer.md §5).
- [O] The commit message — **EN, imperative**, subject ≤ ~72 characters, body
  when needed; types — **Conventional Commits** (`feat:`/`fix:`/`docs:`/…)
  (decision 8).
- [C] Before committing: do not touch the oracles; restore side files
  (`origins/max-original/save10.*`) with `git checkout`; golden —
  with an explanation.
- [C] Release: the single pipeline `.github/workflows/release.yml` on an
  annotated `v*` tag (manual `workflow_dispatch`); a tag only on a clean
  tree with green `ci.yml` + `ci.sh` (stages 1–4) on the tagged commit;
  the version in code/installer matches the tag (distro-installers.md G5.2).
- [O] The single source of version — `[workspace.package] version` in
  `game-client/Cargo.toml` (manifest `0.1.28-alpha`; display form `0.1.28a`
  — `max_app::version`); all crates — `version.workspace = true` (already so).
  README/builds/installer/artifacts/tag consistency — a separate release
  track **F4**, outside the restructuring (decision 9).
- [C] Artifacts — `bin/release/`; integrity — SHA256SUMS/signature;
  release decisions (licenses, channels, signature, uninstaller) — only with
  the owner; failed releases — RCA (AGENTS.md, Release Engineer).

### 5.4 Wiki impact

- [O] A pull request that touches the canon (`docs/`, `AGENTS.md`,
  `CHANGELOG.md`) states a **wiki impact line** in its description, or in the
  commit body when there is no pull request: `Wiki impact: <Page>, <Page>`
  naming the wiki pages to update, or `Wiki impact: none` with a one-line
  reason (owner decision D8, 2026-12-06). CI emits a warning when the line is
  absent — a nudge, not a merge blocker. The impact line is consumed by the
  wiki process: `development/wiki-design.md` §7.3,
  `development/wiki-design-migration.md` §7.2.

## 6. AI / remaster / LLM

### 6.1 Remaster (HD)

- [C] Principles — `remaster-hd.md`: HD is presentation only (§2.5 above);
  KTX2 + Basis Universal (UASTC for sprites/UI, ETC1S for backgrounds);
  pipeline `lossless → basisu (pinned, one CI machine) → .ktx2 + manifest
  (content-hash) → target/remaster/ → pure-Rust transcoder → substitution in
  `sdl_window` → fallback to MAX.RES`; per-asset fallback; ×2/×4;
  default 1:1 (owner decision 2026-12-10; HD is opt-in); shader `.spv` files are
  committed.
- [C] HD design — Graphics Programmer (v4 Pro), implementation —
  Developer (v4 Flash); forks go to the owner (AGENTS.md).

### 6.2 AI as a swappable module

- [C] The contract — `ai-plugin-design.md`: AI = a `Command` provider on the
  same channel as a human; the engine knows nothing about plugins; the
  built-in `AiPlayer` — bit-for-bit as before (N1); `PlayerView` — FogOfWar
  by default, Full — dev flag only; fallback ladder
  `Pass → BuiltinForTurn → BuiltinForMatch`.
- [C] Owner decisions 2026-12-01 (§9.0): LLM — an option only (C0);
  default TB fallback — `BuiltinForTurn`; LLM chat allowed (rate limit
  and host-side sanitization); provider — OpenAI-compatible API, swappable,
  DeepSeek first; provider/model configuration — per slot/command (N11);
  bot name in the UI — the model name. `AiPlayer` migration to the command
  channel — open (owner decision pending).
- [C] Driver determinism: the seed comes from `match_seed` via the host,
  **not** from `GameState`; 0 `GameState` accesses from the AI thread; a
  replay without an LLM is reproducible (N2, F2 gates).

### 6.3 LLM hygiene

- [C] Secrets (`api_key`) — only `settings.local.jsonc`/`settings.secret.jsonc`
  (gitignored); never in the repository (.gitignore, ai-plugin-design.md).
- [C] Prompt budgets, `Pass` on exhaustion, chat rate limit — per
  F2 gates (`max_ai_llm`).
- [N] **Generated code hygiene.** LLM-generated Rust must pass the blocking
  clippy gate (§2.3) with no new `-A` entries: a fresh `allow` for a lint
  that a generation introduced is a defect of the generation, not a
  convention. The allowlist (`ci.yml`) is the only place for conscious
  exceptions, each with a reason; debt entries reference `CLIPPY-DEBT-1`
  (`PLAN.md` §8).
- [O] Gate/phase markers in comments — Latin script: `G1/G2`, `F1/F2`
  (decision 2). The phase letter is **`F`** (`F1`, `F2`, …), never `P`: the
  Phase 1.1 pass wrongly wrote `Ф1/Ф2 → P1/P2`, corrected to `F1/F2`.
  `P1–P5` are order-payload levels and `P2P` is the host mode — separate
  namespaces, not phase markers. Cyrillic identifier tags in
  strings/manifests — do not touch without a separate decision.

## 7. Owner decisions (2026-12-05)

| # | Fork | Decision |
|---|---|---|
| 1 | Role of the compendium | a reference index beside the living detailed docs; all docs — EN, UTF-8 without BOM (rule in force since fixation 2026-12-05; `conventions.md`/`restructuring-plan.md` translated pre-F1; the rest — F2 steps 2.1/2.2) |
| 2 | Language (final, variant 1) | everything in the repository — EN, UTF-8 without BOM: source, comments, docs `*.md`, CI scripts, configs (except `settings.local.jsonc`, local and not in git); Cyrillic — only user-facing strings (UI/localization); Chinese — forbidden; reasons: AI generation artifacts, token economy, language stability for agents; markers `G1/G2`; CI gate for non-UTF-8/BOM |
| 3 | CI strictness | `fmt`/`clippy`/comments — gates in `ci.yml`; `ci.sh` — local convenience, not a substitute |
| 4 | `max-brh-server` leftovers | removed in F1; entry in the compendium (§1) |
| 5 | QA output directory | single `qa/out/`; `.gitignore` — UTF-8 |
| 6 | ENet vendor | stays in `max_net/vendor/` (network stability); SDL — in `vendor/` |
| 7 | Toolchain | rust 1.94.0 in `rust-toolchain.toml`; rustfmt/clippy — defaults without configs |
| 8 | Commit style | EN imperative + Conventional Commits |
| 9 | Tests and version | `src → tests` "on touch" + a grep gate for new integration tests in `src/`; version — `[workspace.package] version` in `game-client/Cargo.toml`, all crates `version.workspace = true`; artifact consistency — F4 (a separate track) |
| 10 | `game-dsh-plugin` | external project; only a link in the compendium |

Additionally, 3 base principles were adopted — §0 ("clean tree",
"agent-readability", "CI as the only judge").
