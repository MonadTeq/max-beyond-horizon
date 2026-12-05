# Hard Requirements — Rust Code

> Status: **ACCEPTED v1.0** — the owner's non-negotiable requirements for
> Rust code, binding for humans and AI agents alike. Canonized by the
> Architect (DeepSeek v4 Pro) on 2026-12-06 from the owner's decisions of
> 2026-12-05 (`conventions.md` §7) and the existing canon.
>
> Every requirement has a stable ID (`HR-x.y`). On conflict with any other
> document, this document wins; the conflict is escalated to the owner.
> Changes — only by an owner decision.

This document is the single authoritative list of the hard requirements.
`conventions.md` §2.6 indexes it; `AGENTS.md` item 9 duplicates the short
blocker list, and the pre-commit checklist (HR-6.1) lives in both places.
Detailed guidance stays in the canonical documents cited per item.

## 1. Language and encoding

- **HR-1.1 English everywhere.** Source code, comments, doc comments,
  project documentation (`*.md`), CI scripts and configs are written in
  English. Cyrillic is allowed only in user-facing strings
  (UI/localization); Chinese is forbidden. Gate —
  `check_comments_language.py` in `ci.yml`; vendored third-party C/C++ is
  out of scope. (`AGENTS.md` item 6; `conventions.md` §2.3.)
- **HR-1.2 UTF-8 without BOM.** Every text file — source, docs, scripts,
  configs — is UTF-8 and has no byte order mark (`EF BB BF`). Files are
  never saved with a BOM; the CI gate rejects non-UTF-8/BOM files.
  Exception: `settings.local.jsonc` (local, not in git).
  (`conventions.md` §2.3, decision 2.)
- **HR-1.3 No mojibake.** No garbled or mis-decoded text (mojibake from
  wrong codepage conversions). Pasted or converted text is re-typed or
  re-encoded properly; legacy artifacts, once found, are fixed — never
  kept.
- **HR-1.4 Unicode typographic punctuation.** In prose (docs, comments,
  commit messages) use the proper Unicode glyphs: em dash `—` (U+2014),
  arrows `→` (U+2192) and `↔` (U+2194), multiplication sign `×` (U+00D7,
  for example `800×600`), section sign `§` (U+00A7). ASCII substitutes
  (`--`, `->`, `<->`, `x`/`*` for "by", `S.`/`sec.`) are prohibited in
  prose. Exception: Rust syntax and command-line output, where the ASCII
  form is literal (for example `->` in a function signature).

## 2. File structure

- **HR-2.1 One responsibility per file.** A file holds exactly one
  cohesive responsibility (one unit type, one menu, one subsystem, one
  protocol part). When a second responsibility becomes nameable, it moves
  to its own file; files do not accumulate unrelated items.
- **HR-2.2 800-line limit, excluding tests.** The non-test code of a
  source file must not exceed 800 lines. Test code — `#[cfg(test)]`
  regions and the side files they include (`*_tests.rs`) — does not count
  toward the limit; test-only files are exempt. New files enter below the
  limit. Existing files above it are grandfathered (§8, ticket
  `HARD-DEBT-1`, `PLAN.md` §8) and are split **on touch**,
  behavior-neutral (CRC/golden zero diff).
- **HR-2.3 Tests in the right place by type.** Unit tests — `#[cfg(test)]`
  next to the code in `src/`; integration tests — the crate's `tests/*.rs`,
  through the public API only, never in `src/`; golden/CRC — `qa/golden/`
  (committed references), not in `src/`. CI runs `cargo nextest`.
  (`docs/development/test-organization.md`; `conventions.md` §3.1.)
- **HR-2.4 Data vs behavior.** Data definitions (enums, structs,
  constants, the serializable state) and behavior (impl blocks, trait
  impls, functions) are kept clearly separate; classification is done with
  `enum`, behavior with traits — no "is-a" inheritance. The serialized
  state (snapshot/CRC-relevant) is isolated from logic.
  (`docs/development/rust-programming-rules.md` rule 1; `conventions.md`
  §2.1.)

## 3. Simulation invariants

- **HR-3.1 The oracles are read-only.** The Klei Oracle
  (`origins/max-cpp-port/`) and the Interplay Oracle
  (`origins/max-original/` + `origins/max-original-dasm/`) are never
  modified; no project files are written there and no edits are committed.
  (`AGENTS.md` item 2; `conventions.md` §1.)
- **HR-3.2 CRC/snapshot/golden — re-pin only against the oracle.** Any
  change that affects the state is reflected in snapshot/CRC, and
  references are re-pinned only deliberately and only after oracle
  verification, with an explanation in the commit. A "green" run without
  verifying the property is not acceptance; golden frames change only
  through `golden-triage.md`. (`conventions.md` §2.4, §3.3.)
- **HR-3.3 Fair Play.** The simulation plays by the same rules for every
  player: no hidden re-rolls, no outcome manipulation, no AI-specific
  advantages inside the simulation; observable behavior stays 1:1 with the
  Interplay Oracle. (`docs/development/simulation-invariants.md`.)
- **HR-3.4 Determinism without `thread_rng`.** The simulation's randomness
  comes only from the seeded match RNG (`match_seed` via the host);
  `rand::thread_rng`, OS randomness, wall-clock time and hash-map iteration
  order must not influence any state-affecting path. A replay without an
  LLM is reproducible. (`conventions.md` §6.2; `ai-plugin-design.md` N2.)
- **HR-3.5 `unsafe` — with justification only.** Every `unsafe` block
  carries an explicit safety invariant in a comment; `unsafe` without
  justification is forbidden, and a new `unsafe` block is reviewed before
  approval. (`docs/development/analyst-rules.md` rule 3; `conventions.md`
  §2.4.)

## 4. Quality gates

- **HR-4.1 `cargo fmt --check` clean.** No formatting changes; rustfmt
  defaults, no `rustfmt.toml`; the toolchain is pinned to rust 1.94.0
  (`rust-toolchain.toml`). The gate is in `ci.yml`.
  (`conventions.md` §2.3, decision 7.)
- **HR-4.2 Clippy — blocking.** `cargo clippy --workspace --all-targets
  -- -D warnings -A <allowlist>` is green. A new allowlist entry requires
  a reason in the CI step comment: design entries are permanent, debt
  entries reference `CLIPPY-DEBT-1` (`PLAN.md` §8) and are paid down on
  touch. A fresh `allow` for a defect introduced by a generation is a
  defect of the generation. (`conventions.md` §2.3, §6.3; decision 3.)
- **HR-4.3 No dead links.** Every cross-reference in `*.md` resolves; a
  change that moves or renames a document updates every link to it. The
  link check is a human process until a CI link gate exists.
  (`conventions.md` §0.2, §0.3.)
- **HR-4.4 Conventional Commits.** Commit messages — English, imperative,
  subject at most ~72 characters, a Conventional Commits type
  (`feat:`/`fix:`/`docs:`/…), a body when needed; one logical task per
  commit (HR-5.4). (`conventions.md` §5.3, decision 8.)

## 5. Rules specific to AI agents

The failure modes an AI agent must not fall into; humans hold themselves
to the same bar.

- **HR-5.1 Integration tests never in `src/`.** New integration tests go
  to the crate's `tests/*.rs` through the public API; they are not dropped
  next to the code in `src/`. The existing `src/` clusters are
  grandfathered and migrate "on touch"; the grep gate in `ci.yml` forbids
  new ones (`PLAN.md` §8). (`AGENTS.md` item 7; `conventions.md` §3.1,
  decision 9.)
- **HR-5.2 Do not improve the oracle.** Oracle-derived logic is not
  refactored, "fixed", beautified, or extended beyond the approved
  specification, and unclean oracle structure is not ported where a clean
  design is mandated. Known Interplay bugs are fixed only as a separate
  task with an explicit mark (goal 3.1).
  (`docs/development/rust-programming-rules.md` rule 2.)
- **HR-5.3 Performance — only with measurements.** A performance claim or
  a performance-motivated change requires a measurement or an oracle
  reference; without it the statement is a hypothesis and must be labeled
  as one. (`conventions.md` §2.4.)
- **HR-5.4 One commit — one task.** Unrelated tasks are never mixed in one
  commit; code, tests and documentation of one task go together in that
  task's commit. (`conventions.md` §5.3; `agent-programmer.md` §5.)
- **HR-5.5 Check the canon before approval.** Before approving, merging,
  or reporting work as done, re-check it against the canonical documents
  (this document, `AGENTS.md`, `conventions.md`, `PLAN.md`, the role
  rules). A violation found at approval time is fixed or escalated —
  never waived silently. (`AGENTS.md` items 1 and 3.)
- **HR-5.6 No memos in code.** Personal notes, reminders and "TODO later"
  memos are not left in code or docs. Unfinished items are tracked in the
  backlog (`PLAN.md` §8) or in a ticket, or are fixed immediately.

## 6. Pre-commit checklist

- **HR-6.1 The checklist — mandatory before every commit.** Duplicated in
  `AGENTS.md` (general rules); any failed item means the change is not
  ready (§7):
  1. Language and encoding — everything added is EN, UTF-8 without BOM, no
     mojibake, typographic `—`/`→`/`×`/`§` (HR-1.1–HR-1.4).
  2. Structure — the file keeps one responsibility and is at most 800
     non-test lines; tests are in the right place by type
     (HR-2.1–HR-2.4).
  3. Invariants — the oracles untouched; CRC/golden changed only
     deliberately and against the oracle; no `thread_rng` in the
     simulation; `unsafe` justified (HR-3.1–HR-3.5).
  4. Quality — `cargo fmt --check` and `cargo clippy --workspace
     --all-targets -- -D warnings -A <allowlist>` green; no dead links
     introduced (HR-4.1–HR-4.3).
  5. Commit — one task, Conventional Commits, EN imperative
     (HR-4.4, HR-5.4).
  6. Agent — the canon re-checked before approval; no memos left in code
     (HR-5.5, HR-5.6).

## 7. Blockers

A violation blocks the change (commit, PR, approval) until it is fixed.

| ID | Violation | Requirement | Consequence |
|---|---|---|---|
| HR-7.1 | Non-EN content in code, comments, docs, or scripts | HR-1.1 | Blocked; CI gate fails |
| HR-7.2 | BOM, non-UTF-8 file, or mojibake | HR-1.2, HR-1.3 | Blocked; CI gate fails |
| HR-7.3 | ASCII substitutes for `—`/`→`/`×`/`§` in prose | HR-1.4 | Blocked until fixed |
| HR-7.4 | A new file with more than 800 non-test lines | HR-2.2 | Blocked until split |
| HR-7.5 | A new integration test in `src/` | HR-5.1, HR-2.3 | Blocked; grep gate fails |
| HR-7.6 | A touched grandfathered file not split below the limit | HR-2.2, §8 | Blocked; split in the same change |
| HR-7.7 | The oracles modified | HR-3.1 | Blocked; escalation to the owner |
| HR-7.8 | A CRC/golden re-pin without oracle verification or an explanation | HR-3.2 | Blocked; the re-pin is reverted |
| HR-7.9 | `thread_rng`/wall-clock in a state-affecting path | HR-3.4 | Blocked until replaced with the seeded RNG |
| HR-7.10 | `unsafe` without a safety invariant | HR-3.5 | Blocked until justified |
| HR-7.11 | A fmt/clippy failure or an unexplained allowlist entry | HR-4.1, HR-4.2 | Blocked; CI gate fails |
| HR-7.12 | A dead link introduced | HR-4.3 | Blocked until fixed |
| HR-7.13 | A commit mixing tasks or breaking Conventional Commits | HR-4.4, HR-5.4 | The commit is rewritten or split |
| HR-7.14 | A performance change without a measurement | HR-5.3 | Reverted or labeled as a hypothesis |
| HR-7.15 | A memo left in code | HR-5.6 | Removed before the commit |
| HR-7.16 | Work approved without the canon check | HR-5.5 | The approval is invalid; re-check |

## 8. Grandfathered files (over the 800-line limit)

- The 92 files listed below exceed HR-2.2 today and are **grandfathered**:
  they are not split now. Ticket — `HARD-DEBT-1` (`PLAN.md` §8).
- **The review condition:** when a grandfathered file is touched (any
  change to its non-test code), it must be split below the limit in the
  same change, behavior-neutral (CRC/golden zero diff). Batch splitting is
  forbidden — the same policy as the B2 and CLIPPY debt items.
- **Measurement:** non-test line counts measured 2026-12-06 by skipping
  `#[cfg(test)]` regions and side files (`*_tests.rs`). Counts drift as the
  code changes; the grandfathered status is per file, and the split
  criterion is the live count at touch time. Test-only files (`tests/`,
  `*_tests.rs`, `scenario_tests/`) are exempt from HR-2.2.

### 8.1 `max_app` (32 files)

| File | Non-test lines |
|---|---|
| `src/ui.rs` | 7295 |
| `src/lib.rs` | 6405 |
| `src/qa/runner.rs` | 5523 |
| `src/main.rs` | 4287 |
| `src/panels.rs` | 3675 |
| `src/preferences.rs` | 3528 |
| `src/render.rs` | 3348 |
| `src/mobilize.rs` | 3285 |
| `src/net.rs` | 3163 |
| `src/local.rs` | 2789 |
| `src/qa/script.rs` | 2687 |
| `src/hud.rs` | 2591 |
| `src/setup.rs` | 2450 |
| `src/saveload.rs` | 1825 |
| `src/net/p2p.rs` | 1759 |
| `src/settings.rs` | 1694 |
| `src/buildmenu.rs` | 1674 |
| `src/reports.rs` | 1625 |
| `src/unitmenu.rs` | 1559 |
| `src/menu.rs` | 1532 |
| `src/cursor.rs` | 1449 |
| `src/assets.rs` | 1345 |
| `src/overlays.rs` | 1307 |
| `src/host.rs` | 1259 |
| `src/upgrademenu.rs` | 1147 |
| `src/allocmenu.rs` | 1079 |
| `src/story.rs` | 1073 |
| `src/audio.rs` | 1009 |
| `src/qa/png.rs` | 978 |
| `src/transfermenu.rs` | 892 |
| `src/helpmenu.rs` | 846 |
| `src/researchmenu.rs` | 822 |

### 8.2 `max_core` (28 files)

| File | Non-test lines |
|---|---|
| `src/game.rs` | 4621 |
| `src/unit_order.rs` | 4489 |
| `src/ai/tasks/combat.rs` | 3653 |
| `src/ai/strategy.rs` | 3101 |
| `src/universe.rs` | 2676 |
| `src/access.rs` | 2596 |
| `src/ai/tasks/create.rs` | 2414 |
| `src/save.rs` | 2278 |
| `src/production.rs` | 2263 |
| `src/ai/tasks/mod.rs` | 2012 |
| `src/ai/tasks/build.rs` | 2000 |
| `src/ai/tasks/move_tasks.rs` | 1960 |
| `src/victory.rs` | 1563 |
| `src/ai/task_manager.rs` | 1392 |
| `src/setup.rs` | 1380 |
| `src/observer/events.rs` | 1340 |
| `src/events.rs` | 1304 |
| `src/combat.rs` | 1294 |
| `src/ai/tasks/search.rs` | 1294 |
| `src/ai/threat.rs` | 1272 |
| `src/ai/tasks/misc.rs` | 1231 |
| `src/ai/attack.rs` | 1201 |
| `src/pathfinding.rs` | 1128 |
| `src/power.rs` | 1074 |
| `src/ai/task.rs` | 994 |
| `src/ai/mod.rs` | 897 |
| `src/save_write.rs` | 869 |
| `src/classification.rs` | 842 |

### 8.3 `max_render` (7 files)

| File | Non-test lines |
|---|---|
| `src/sdl_window.rs` | 2034 |
| `src/gpu_present.rs` | 1724 |
| `src/hd_sprites.rs` | 1318 |
| `examples/gpu_aa.rs` | 1290 |
| `src/hd_chrome.rs` | 946 |
| `src/ui.rs` | 932 |
| `src/palette.rs` | 872 |

### 8.4 `max_assets` (4 files)

| File | Non-test lines |
|---|---|
| `src/mve.rs` | 2524 |
| `src/flic.rs` | 1140 |
| `src/inventory.rs` | 1073 |
| `src/sprite.rs` | 940 |

### 8.5 `max_net` (3 files)

| File | Non-test lines |
|---|---|
| `src/host.rs` | 1203 |
| `src/session.rs` | 939 |
| `src/wire/command.rs` | 874 |

### 8.6 `max_drivers` (3 files)

| File | Non-test lines |
|---|---|
| `src/bt/tree.rs` | 2946 |
| `src/bt/profile.rs` | 1320 |
| `src/bt/heuristics.rs` | 828 |

### 8.7 `max_ai_llm` (4 files)

| File | Non-test lines |
|---|---|
| `src/prompt.rs` | 1069 |
| `src/driver.rs` | 1007 |
| `src/client.rs` | 883 |
| `src/reply.rs` | 814 |

### 8.8 `max_types` (1 file)

| File | Non-test lines |
|---|---|
| `src/enums.rs` | 1075 |

### 8.9 `qa/tools` (10 files)

| File | Non-test lines |
|---|---|
| `art-bank/src/main.rs` | 1679 |
| `max-resources-exporter/src/export.rs` | 1505 |
| `art-bank/src/check.rs` | 1286 |
| `max-resources-exporter/src/png.rs` | 1087 |
| `max-resources-viewer/src/png.rs` | 1080 |
| `art-bank/src/tile_scale.rs` | 1016 |
| `max-resources-viewer/src/model.rs` | 963 |
| `max-resources-viewer/src/ui.rs` | 904 |
| `art-bank/src/extract.rs` | 843 |
| `art-bank/src/scale.rs` | 807 |
