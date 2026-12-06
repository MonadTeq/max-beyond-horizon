# Project Restructuring Plan (discrepancy audit)

> Status: **ACCEPTED v1.0** (Architect, DeepSeek v4 Pro) — owner decisions
> 2026-12-05 on all 10 forks are recorded ([conventions.md](conventions.md)
> §7, the 3 base principles — §0). Phase 0 is done; below — the phase
> composition updated under the decisions.
>
> Amendment 2026-12-05 (final language rule, variant 1): `conventions.md` and
> `restructuring-plan.md` were translated to EN, UTF-8 without BOM **before
> Phase 1**; `AGENTS.md` — in Phase 2 (step 2.1), and the rule is in force
> since the moment it was fixed.
>
> Audit snapshot: the tree at commit `1dd50047` ("suspend dedicated server…"),
> the working tree clean (`git status --porcelain` empty), snapshot date —
> 2026-12-05. The audit compared the tree against the proposed conventions
> compendium `conventions.md`; canon sources — AGENTS.md, PLAN.md, glossary.md,
> rust-programming-rules.md, test-organization.md, agent-programmer.md,
> qa/README.md, remaster-hd.md, ai-plugin-design.md.

## 1. Audit methodology

Checked: the structure of top-level directories and key subdirectories;
git membership (tracked/untracked); the canonical documents against the
actual tree; test placement by type; the comment language (a run of
`cicd/scripts/check_comments_language.py` over the whole tree — the
same gate as ci.sh stage 0/4); the CI configuration; version and doc
consistency.

## 2. Discrepancy summary (findings)

Decisions on the findings and the closed forks — §4. The findings list
itself is a historical audit fact and does not change.

| # | Finding | Category | Tracked? | Risk assessment |
|---|---|---|---|---|
| 1 | **544 violations** of "comments not in English" in **829** scanned files (the script exited with code 1): Russian comments, double-encoding garbage (mojibake `РІР‚вЂќ` — an em dash, e.g. `max_app/src/render.rs`), Cyrillic gate/phase markers (now `G1`/`G2` in `art-bank`, `F1`/`F2` in `max_drivers`/`max_ai_llm`). The ci.sh stage 0/4 gate is currently **red** | comment language | yes | low (comments only) |
| 2 | `.github/workflows/ci.yml` has no `cargo fmt --check`/`clippy` gates (the requirement of Rust rule 7); the gates live only in `ci.sh` (local/Docker) | CI | yes | low |
| 3 | Leftovers of the suspended server: `max-brh-server/Cargo.lock`, `config.toml`, `horizon-smoke.log` are tracked; untracked `plugins/*.so` lie nearby. The code was removed by commit `1dd50047`, doc decisions — the server is suspended (2026-12-05) | structure | yes (3 files) | none |
| 4 | A nested garbage directory `game-client/crates/max_assets/crates/max_assets/tests/snapshots/` with two `*.snap.new` (insta artifacts; `*.snap.new` is already in .gitignore, but the nested path itself is a structural error) | structure | no | none |
| 5 | Two QA run output directories: `game-client/qa-out/` and `qa/out/` (both untracked) with overlapping content (duplicate runs of sp-full, panels, etc.) | structure | no | none |
| 6 | Root `preferences.ini` is **tracked** — a client runtime file (written next to the saves); it has no place in the repo root (.gitignore ignores only `origins/max-original/preferences.ini`) | structure | yes | none |
| 7 | `settings.jsonc` (tracked) — a client window config template with **Russian** comments; formally violates rule 6, but it is a user-facing file shipped with the game | comment language | yes | resolved (final rule, variant 1): `settings.jsonc` comments — EN; Cyrillic only in `settings.local.jsonc` (local, gitignored) |
| 8 | Integration tests in `src/` (clusters from PLAN.md §8, the "on touch" policy): `max_core/src/universe/scenario_tests/`, `max_app/src/net.rs` + `src/net/{p2p,dispatcher,audit}.rs`, `max_net/src/{host,session,wire}.rs`, `max_app/src/lib.rs`, UI menus | tests | yes | medium (during migration) |
| 9 | Docs outdated after the server suspension: `agent-programmer.md` §1 (server — "a separate project"), `build.md` §Horizon (server build), `README.md` ("docker compose up", the table of server rows), `release-checklist.md` (server stages/artifacts), the `ai-plugin-design.md` header (sources `max-brh-server/crates/max_session/*` — do not exist) | docs | yes | none |
| 10 | A project doc inside a crate: `game-client/crates/max_core/DESIGN.md` (the docs canon — `docs/development/`) | docs | yes | none |
| 11 | The version is scattered: README/bin — `0.1.28-alpha`, tag/installer/PLAN — `0.1.28a`, `bin/release` artifacts — `max_app-1.1.0-*`; no single source of version | release | — | resolved: `[workspace.package] version`; consistency — F4 (fork 9) |
| 12 | `qa/tools/*` — 5 standalone Cargo projects with their own `Cargo.lock`/`target/` (the norm was not recorded); in `max-resources-viewer` artifacts lie next to the sources (`dist/*.exe`, `report.txt`) | structure | partially | none |
| 13 | Root `tests/` contains only fixtures (`generate_patches_res.py` + `PATCHES.RES`); the directory's purpose is undocumented | docs/structure | yes | none |
| 14 | The wiki (`wiki/Almanac-*.md`) duplicates the canon (`Almanac-Testing` ↔ `test-organization.md`, etc.) — a risk of two sources drifting apart | docs | yes (submodule) | none |
| 15 | `game-client/tools/*_vectors/` — C++ reference-vector generators (not Cargo); build/rebuild rules — only in each README, no common norm | docs/structure | yes | none |
| 16 | Root `.gitignore` is not readable as UTF-8 (a CP1251 file with Russian comments) — violates rule 6 for configs and breaks tooling | language/configs | yes | none |
| 17 | `build/release-ui.bat` — the only tracked file in the scratch directory `build/`; it is a release script and belongs in `cicd/scripts/` | structure | yes | low |

## 3. Restructuring phases

Ordering principle: first the safe mechanical edits (zero behavior risk),
then the docs, then the structural moves with compile risk; everything
touching CRC/golden/behavior is **not part of** the restructuring and goes
as separate tracks by owner decision (§5).

Gate of each phase: `ci.yml` ("CI is the only judge", compendium §0.3) +
locally `ci.sh` stages 0–2 (gates + `cargo check` + nextest CI-fast) at
minimum; for any code edits — the three configurations (default / `sound` /
`--no-default-features`); golden is **not re-pinned** (drift must stay
0 within the 1 % threshold). Each step is a separate commit (agent-programmer.md §5).

### Phase 0 — compendium approval (no code changes)

- **Done** (2026-12-05): the compendium was approved as a reference index
  beside the living detailed docs (decision 1); the `[N?]` marks were removed;
  decisions 1–10 and the 3 base principles are recorded in `conventions.md`
  §0/§7; no open items remain.
- **Done before Phase 1** (2026-12-05): `conventions.md` and
  `restructuring-plan.md` translated to EN, UTF-8 without BOM; `AGENTS.md`
  item 6 updated — project docs are EN, UTF-8 without BOM. **The language
  rule is in force from the moment it was fixed**; the full `AGENTS.md`
  translation — Phase 2 (step 2.1).

### Phase 1 — safe mechanical edits (risk: none/low; CRC/golden/behavior untouched)

| Step | Change (finding) | Risk | Check |
|---|---|---|---|
| 1.1 | Comments → EN (№ 1, decision 2): rewrite the 544 violations, **including the Cyrillic gate/phase markers now `G1/G2`, `F1/F2`**. Mojibake (`РІР‚вЂќ`) → ASCII (`-`/`--`); Cyrillic stays only in UI/localization strings and `settings.local.jsonc` (final rule, variant 1); the tracked `settings.jsonc` template comments — also EN (№ 7). **Only comments** are edited, code is untouched | low (large volume, zero code) | `check_comments_language.py` = 0; `cargo check` in all configurations |
| 1.2 | `.gitignore` → UTF-8 without BOM, EN comments; remove the `game-client/qa-out/` line (№ 16, decisions 2/5) | none | the file validates as UTF-8; `git check-ignore` probes |
| 1.3 | Remove the tracked server leftovers `max-brh-server/{Cargo.lock,config.toml,horizon-smoke.log}` (`git rm`) and the untracked `plugins/*.so` (№ 3, decision 4); the compendium entry already exists (`conventions.md` §1) | none (the server is suspended; history is in git; schemas — `game-client/proto/`) | `git status`; references to these paths in docs — step 1.9 |
| 1.4 | Remove the nested `game-client/crates/max_assets/crates/max_assets/` and all `*.snap.new` (№ 4) | none | the tree is clean, snapshots in `tests/snapshots/` intact |
| 1.5 | Remove root `preferences.ini` from the tree + a `/preferences.ini` line in .gitignore (№ 6) | none (a runtime file; stays locally with the owner) | `git ls-files preferences.ini` empty |
| 1.6 | `git mv build/release-ui.bat → cicd/scripts/` + update references to it (№ 17) | low (a UI build script; check the mentions) | `grep -r release-ui.bat` — only the new paths |
| 1.7 | Single QA output directory = **`qa/out/`** (№ 5, decision 5): remove the untracked `game-client/qa-out/`; update `qa/README.md`, command examples, `ci.sh`, `.gitignore` (with 1.2) | none (the directories are untracked) | one `.qa` run writes to `qa/out/` |
| 1.8 | Gates in `ci.yml` (№ 2, decision 3; compendium §0.3): `cargo fmt --check`, `cargo clippy` (default lints), `check_comments_language.py`, **the UTF-8/BOM gate** (decision 2), **the grep gate for new integration tests in `src/`** (baseline of the known clusters, PLAN §8; it narrows as the migration proceeds; decision 9). `ci.sh` stays a local convenience | low (clippy may surface accumulated warnings — triage needed) | `ci.yml` green; `ci.sh` stage 0/4 green |
| 1.9 | Update the server docs (№ 9): `agent-programmer.md` §1, `build.md`, `README.md`, `release-checklist.md`, the `ai-plugin-design.md` header — "suspended/historical" marks | none | cross-references do not lead to nonexistent paths |
| 1.10 | `CHANGELOG.md` `[Unreleased]`: a restructuring entry (compendium + phases) | none | — |
| 1.11 | `rust-toolchain.toml` in the root — rust **1.94.0** (decision 7); rustfmt/clippy — defaults without configs (no files exist, do not create) | none (ci.yml already pins 1.94.0) | build locally and in CI on 1.94.0; fmt/clippy without configs |

### Phase 2 — documentation and norms (risk: none)

Phase 2 = translation of all `*.md` to EN, UTF-8 without BOM. The rule is
**in force since the moment it was fixed** (2026-12-05, `AGENTS.md` item 6);
`conventions.md` and `restructuring-plan.md` were translated **before
Phase 1**. Step 2.1 — key docs, done by a human / the Architect; step 2.2 —
the rest, done by an agent + human review. `AGENTS.md` — in Phase 2
(step 2.1); until the full translation only item 6 has been updated, and the
rule already applies.

| Step | Change (finding) | Risk |
|---|---|---|
| 2.1 | EN migration of the **key docs** (decision 1, compendium §0.2/§4.1): `AGENTS.md`, `PLAN.md`, `glossary.md`, `style-guide.md`, `domain-map.md`, `object-classifier.md`, `unit-properties.md`, `unit-name-review.md`, the role rules `development/*` — done by a **human / the Architect** (v4 Pro); `conventions.md` and `restructuring-plan.md` are already EN (pre-F1) | none |
| 2.2 | EN migration of the **remaining `*.md`** (`analysis/*`, `architecture/*`, `qa/*`, the wiki navigation pages `wiki/Almanac-*` (after 2.4), READMEs, `DESIGN.md` (after 2.3)): **an agent (v4 Flash) + human review**; new docs are written in EN immediately; F3 is not blocked | none |
| 2.3 | Move `game-client/crates/max_core/DESIGN.md` into `docs/development/` (№ 10) with a link from the crate | none |
| 2.4 | Wiki deduplication (№ 14): switch `Almanac-*` to the "navigation guide with links to the canon" mode; owner — Technical Writer. The wiki mode is **"navigation"**, not "digest" (owner decision D3, 2026-12-06): "digest" denotes the simulation's CRC/state digest (`state_digest`, `replay_digest`), not a wiki page | none |
| 2.5 | Document the purpose of root `tests/` (№ 13) in `conventions.md` §1 and the fixtures README | none |
| 2.6 | Record the norm "`qa/tools/*` — standalone Cargo projects" (№ 12) and clean the artifacts next to the viewer sources (`report.txt` is already gitignored — re-check, `dist/` — scratch) | none |
| 2.7 | Add to `conventions.md` §1 a norm for the C++ vector generators `game-client/tools/*_vectors/` (№ 15): when and how they are rebuilt | none |
| 2.8 | Add status headers to key docs (draft/accepted/historical) per `conventions.md` §4.2 | none |
| 2.9 | "Clean tree" (compendium §0.1): verify that every committed derivative (`Cargo.lock`, `sources_x2/`, `meta/`) carries a recreation instruction; add to the bank README/`hd-art-production.md` where missing | none |
| 2.10 | "CI is the only judge" (compendium §0.3): check the compendium rules against `ci.yml` coverage; mark non-automatable norms "human process" | none |

### Phase 3 — structural moves (risk: medium — compilation, not behavior)

| Step | Change (finding) | Risk and mitigation |
|---|---|---|
| 3.1 | Move integration tests from `src/` to `tests/` by the PLAN §8 clusters (№ 8): `max_core/src/universe/scenario_tests/` → `tests/`, `max_app/src/net*`, `max_net/src/{host,session,wire}`, `max_app/src/lib.rs`, UI menus. Policy — **"on touch"** (decision 9): move only when the module changes; there is no forced phase; the grep gate from step 1.8 keeps new ones out | medium: tests may stop compiling (they lose `pub(crate)` access); production code is not changed, CRC/golden are untouched. Mitigation: move without editing production code; if `pub` is needed — stop and the Architect (Ar2); run `nextest --profile ci` after each cluster |
| 3.2 | insta policy (№ 4, follow-up): remove `.snap.new`, allow insta only per Ar5 (or move the snapshots to the golden infrastructure) | low |

**Status 3.1/3.2 (2026-12-05):**

- **3.1 — done, no move performed.** The cluster status is recorded in
  `development/test-organization.md` ("Integration tests in `src/` — cluster
  status"): 5 clusters, 31 test modules, 14805 lines, 398 tests, of which 26
  modules (12521 lines, 331 tests) are the audited integration-style set.
  **No cluster was moved** — the "on touch" policy stands, and both
  grandfathered locks (`check_test_placement.py`,
  `check_maxnet_boundary.sh`) are unchanged.
- **3.2 — done, the snapshots stay.** The decision and its rationale are
  recorded in `conventions.md` §3.4: the two `max_assets` snapshots are kept
  under Ar5 (the mandatory "why not golden" mark); moving them into
  `qa/golden/` was rejected because golden references change only via
  `golden-triage.md` and an owner decision (§5). 0 `*.snap.new` in the tree;
  the new lock `cicd/scripts/check_insta_policy.py` is wired into
  `ci.yml` and `ci.sh` stage 0/4.

### Phase 4 — outside the restructuring (separate tracks, only by owner decision)

- **The single source of version is fixed** (decision 9): `[workspace.package]
  version` in `game-client/Cargo.toml` + `version.workspace = true` in all crates
  (already so). Rolling it out to README/builds/installer/artifacts/the `v*`
  tag (№ 11) — the Release Engineer's release track.
- Any CRC/golden re-pins, the turn model (PLAN §8), `AiPlayer` migration to
  the command channel (ai-plugin-design.md §9.5) — touch the references and
  require oracle verification; they are not part of the mechanical
  restructuring.

## 4. Owner decisions (2026-12-05)

| # | Fork | Decision |
|---|---|---|
| 1 | Role of the compendium | a reference index beside the living detailed docs; all docs — EN, UTF-8 without BOM (rule in force since fixation 2026-12-05; `conventions.md`/`restructuring-plan.md` translated pre-F1; the rest — F2 steps 2.1/2.2) |
| 2 | Language policy (final, variant 1) | everything in the repository — EN, UTF-8 without BOM: source, comments, docs `*.md`, CI scripts, configs (except `settings.local.jsonc`, local and not in git); Cyrillic — only user-facing strings (UI/localization); Chinese — forbidden; reasons: AI generation artifacts, token economy, language stability for agents; the gate/phase markers `G1/G2`, `F1/F2`; CI gate for non-UTF-8/BOM (step 1.8) |
| 3 | CI strictness | `fmt --check`/`clippy`/comments — gates in `ci.yml` (step 1.8); `ci.sh` — local convenience, not a substitute |
| 4 | `max-brh-server` leftovers | remove in F1 (step 1.3); entry in the compendium |
| 5 | QA output directory | single `qa/out/` (step 1.7); `.gitignore` — UTF-8 (step 1.2) |
| 6 | ENet vendor | stays in `max_net/vendor/` (network stability); SDL — in `vendor/`; no move is performed |
| 7 | Toolchain | rust 1.94.0 in `rust-toolchain.toml` (step 1.11); rustfmt/clippy — defaults without configs |
| 8 | Commit style | EN imperative + Conventional Commits |
| 9 | Tests and version | `src → tests` "on touch" (step 3.1) + a grep gate for new integration tests in `src/` (step 1.8); version — `[workspace.package] version` in `game-client/Cargo.toml`, all crates `version.workspace = true`; artifact consistency — F4 |
| 10 | `game-dsh-plugin` | external project; only a link in the compendium |

Additionally, 3 base principles were adopted (`conventions.md` §0): "clean
tree" (step 2.9), "agent-readability" (steps 2.1/2.2), "CI as the only judge"
(steps 1.8, 2.10).

## 5. What the restructuring does NOT touch

- The oracles (`origins/max-cpp-port/`, `origins/max-original/`, `origins/max-original-dasm/`,
  `origins/max-cpp-port-docs/`) — read-only (AGENTS.md item 2).
- `qa/golden/` — references; any change — only via
  `golden-triage.md` and an owner decision.
- CRC/sim vectors — re-pin only against the oracle.
- The soak quarantine (`QA-SOAK-CLOSE-HANG`) — until the fix.
- Game behavior, the turn model, AI paths — separate PLAN.md tracks.
