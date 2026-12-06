# Wiki design — migration and gates

> Status: **accepted** — companion to [`wiki-design.md`](wiki-design.md);
> owner decisions D1–D9. Date: 2026-12-06. Author-role: Technical Writer
> (DeepSeek v4 Flash).
> Scope: the page catalogue, the migration of the ten legacy pages, and the
> weekly and pre-release gates. The design (principles, structure, templates)
> is in `wiki-design.md`; this document does not restate it.

## 1. Page catalogue — Start

| Page | Purpose | Canon sources | Owner-role | Cadence |
|---|---|---|---|---|
| `Home` | The portal: who the wiki is for, the three audience doors and the Snapshot. | `docs/PLAN.md` §1; `README.md` | Technical Writer | T + R |
| `Start-Quick-Start` | The 30-minute path from a clone to a running client and a first green check. | `README.md` Build/Run; `development/build.md`; `docs/PLAN.md` §1 | Technical Writer | T + R |
| `Start-Repo-Map` | One-screen map of the repository: what each top-level directory is and where it is documented. | `conventions.md` §1; `docs/glossary.md` §2; `docs/PLAN.md` §6 | Technical Writer | T + R |

## 2. Page catalogue — Player

| Page | Purpose | Canon sources | Owner-role | Cadence |
|---|---|---|---|---|
| `Player-Hub` | Router for players: what to read in which order. | `architecture/client/plan-modes.md`; `README.md` Run; `docs/PLAN.md` §1 | Technical Writer | T + R |
| `Player-Getting-Started` | Install the build, supply the original data, start the first match. | `README.md` Run; `development/distro-installers.md`; `development/build.md`; `docs/PLAN.md` §1 | Release Engineer | T + R |
| `Player-Game-Modes` | Single-player (the campaign and stand-alone missions), hot-seat and network play: what each mode needs and how a session is started. | `architecture/client/plan-modes.md`; `architecture/client/README.md`; `development/campaign-missions.md`; `docs/PLAN.md` §3 | Analyst | T + R |
| `Player-Interface` | The screen flow and the UI surfaces of a session, in player terms. | `analysis/visual-1to1-status.md`; `development/sdl-ui-integration.md`; `development/window-resolutions.md` | Analyst | T + Q |
| `Player-Controls` | Keyboard and mouse controls, hotkeys, and what the port restores or omits. | CG-1; interim: `analysis/gap-report-2026-12-05.md` §2.1 (the keyboard/control catalogue); `development/save-load.md` | Analyst | T + R (draft) |
| `Player-Economy` | Resources, production, research and upgrades as the player meets them. | `architecture/client/game-mechanics.md`; `docs/glossary.md` §6; `domain-map.md`; `unit-properties.md` | Analyst | T + Q |
| `Player-Combat` | Orders, combat resolution, grouping and victory conditions. | `architecture/client/game-mechanics.md`; `development/simulation-invariants.md`; `analysis/unit-name-group-select.md` | Analyst | T + Q |
| `Player-Network` | Joining a session: lobby, tickets, barriers and current availability. | `architecture/client/protocol.md`; `architecture/client/barrier-flow.md`; `architecture/server/lobby-ui.md`; `docs/PLAN.md` §3.2 | Architect | T + R |
| `Player-Troubleshooting` | Data files, options, logs, known defects and how to report one. | `docs/PLAN.md` §8; `qa/plans/qa-backlog.md`; `development/build.md`; `settings.jsonc` | QA | T + R |

The campaign has an entrance through `Player-Game-Modes` (AR-2): the page states which
modes exist and routes the reader to `development/campaign-missions.md` for the mission
model, the selection flow and the progression. A separate `Player-Campaign` page is not
needed while that document is the only canon source; a split is reconsidered when the
campaign gains a player-facing canon layer.

## 3. Page catalogue — Developer

| Page | Purpose | Canon sources | Owner-role | Cadence |
|---|---|---|---|---|
| `Dev-Hub` | Reading paths by role and by task; the entrance to the developer section. | `docs/PLAN.md` §6; `architecture/README.md`; `development/README.md` | Technical Writer | T + R |
| `Dev-Architecture` | Layers, crates and boundaries; where new code belongs. | `architecture/README.md`; `development/rust-programming-rules.md` rules 4–5; `development/architect-rules.md`; `conventions.md` §2.2 | Architect | T + Q |
| `Dev-Domain-Model` | The domain language: DSL, object classification, unit properties and names. | `domain-map.md`; `object-classifier.md`; `unit-properties.md`; `unit-name-review.md` | Analyst | T + Q |
| `Dev-Engine` | The simulation core: state, turn machine, orders, the facade and saves. | `architecture/client/state-model.md`; `architecture/client/game-universe-facade.md`; `development/game-universe-stage-a.md`, `development/game-universe-stage-b.md`, `development/game-universe-stage-c.md`; `development/save-load.md`; `docs/PLAN.md` §7 | Developer | T + Q |
| `Dev-Determinism` | Snapshot, CRC, replay, re-pins, the seeded RNG and the oracle priority. | `analysis/ai-port-status.md`; `development/simulation-invariants.md`; `development/diff-testing-headless.md`; `development/test-organization.md`; `qa/plans/golden-triage.md`; `docs/glossary.md` §7; `development/hard-requirements.md` HR-3.2, HR-3.4; `conventions.md` §2.4 | Architect | T + Q |
| `Dev-Network` | The session protocol, the barriers, Horizon and the host mode. | `architecture/client/protocol.md`; `architecture/client/packets-quickref.md`; `architecture/client/barrier-flow.md`; `architecture/server/protocol-grpc.md`; `architecture/server/dedicated-server-plan.md`; `development/PLAN-host-mode.md` | Architect | T + Q |
| `Dev-AI` | AI as an order source: drivers, observation, the LLM path and Fair Play. | `architecture/ai-plugin-design.md`; `analysis/ai-port-status.md`; `development/scripted-ai-training.md`; `development/hard-requirements.md` HR-3.3 | Architect | T + Q |
| `Dev-Remaster` | HD as a presentation layer: modes, pipeline, art bank and gates. | `development/remaster-hd.md`; `development/hd-art-production.md`; `development/asset-storage.md`; `development/gpu-aa-design.md`; `development/scaling-quality.md`; `development/bloom-design.md` | Graphics Programmer | T + Q |
| `Dev-Build` | Toolchain, features, the build matrix and the local CI. | `development/build.md`; `development/distro-installers.md`; `cicd/ci.sh`; `rust-toolchain.toml`; `conventions.md` §0.3 | Release Engineer | T + R |
| `Dev-QA-and-CI` | The test pyramid, the CI stages, the QA runner and the golden triage. | `development/test-organization.md`; `docs/qa/README.md`; `qa/plans/qa-plan.md`; `qa/plans/golden-triage.md`; `qa/plans/qa-backlog.md`; `.github/workflows/ci.yml` | QA | T + R |
| `Dev-Release` | The release path: versions, artifacts, installers, tags and licenses. | `development/release-checklist.md`; `development/distro-installers.md`; `conventions.md` §5.3; `installer/README.md`; `CHANGELOG.md` | Release Engineer | T + R |
| `Dev-Performance` | Profiling and the measurement gate. | `development/profiling.md`; `development/r0-measurements.md`; `development/hard-requirements.md` HR-5.3 | Developer | T + Q |
| `Dev-Analysis-and-RE` | The analysis-first fix cycle and the RE bench. | `conventions.md` §5.2; `development/analyst-rules.md`; `analysis/README.md`; `analysis/reverse-engineering.md`; `origins/max-original-dasm/README.md` | Analyst | T + Q |
| `Dev-Contributing` | Rules, workflow, commits and the pre-commit checklist for a contributor. | `AGENTS.md`; `development/hard-requirements.md`; `conventions.md` §5; `development/agent-programmer.md`; `docs/style-guide.md` | Technical Writer | T + R |
| `Dev-Documentation` | The documentation system: canon versus wiki, the document map, and how to update the wiki. | `conventions.md` §4; `docs/PLAN.md` §6; `docs/style-guide.md`; `development/wiki-design.md` | Technical Writer | T + R |

`Dev-Determinism` cites HR-3.2 (re-pin only against the oracle) and HR-3.4 (seeded RNG,
no `thread_rng`) because CRC re-pins and seeded randomness are exactly the facts the page
must point at (AR-3).

## 4. Page catalogue — Oracles and Reference

| Page | Purpose | Canon sources | Owner-role | Cadence |
|---|---|---|---|---|
| `Oracle-Hub` | What the oracles are, why they are read-only, and how the priority works. | `docs/glossary.md` §7; `AGENTS.md` item 2; `development/hard-requirements.md` HR-3.1 | Technical Writer | T + R |
| `Oracle-Interplay` | The original game and the RE bench: what is there and how to use it. | `docs/glossary.md` §7; `analysis/README.md`; `analysis/reverse-engineering.md`; `origins/max-original-dasm/README.md` | Reverse Engineer | T + Q |
| `Oracle-Klei` | The C++ port: what it is good for and where it deviates. | `docs/glossary.md` §7; `architecture/README.md`; `analysis/ai-port-status.md` | Analyst | T + Q |
| `Oracle-Cross-Check` | The mismatch procedure: record, verify, decide, escalate, re-pin. | `docs/glossary.md` §7; `development/rust-programming-rules.md` rule 3; `development/hard-requirements.md` HR-3.2; `conventions.md` §2.1 | Analyst | T + Q |
| `Ref-Glossary` | A term index that points into the glossary; no definitions. | `docs/glossary.md`; `docs/style-guide.md`; `domain-map.md` | Technical Writer | T + R |
| `Ref-Changelog` | How versions, the changelog and release notes are organized; no copied entries. | `CHANGELOG.md`; `conventions.md` §5.3; `development/release-checklist.md` | Release Engineer | T + R |

Paths are relative to `docs/` unless they start with `docs/`, `qa/`, `cicd/`, `origins/`,
`installer/`, `.github/`, or name a root file (`README.md`, `AGENTS.md`, `CHANGELOG.md`,
`rust-toolchain.toml`, `settings.jsonc`).

## 5. Current state and drift evidence

The wiki has 11 root Markdown files — `Home`, `_Sidebar`, `_Footer`, the
`Developer-Almanac`, six `Almanac-*` pages and `Hotkeys` — plus three 40-byte placeholder
files under `wiki/docs/` (`01-overview.md`, `02-development.md`, `03-game-engine.md`).

The pages are retellings: they repeat the canon, carry numbers, and **contain no links
into `docs/`** — the "Sources" lists are plain code paths, not hyperlinks. That is the
root cause of the drift found in the current tree:

| Evidence | Where | Why it happened |
|---|---|---|
| `build/release-ui.bat` is described as the tracked release script; the file is not in the tree (it lives in `cicd/scripts/release-ui.bat` after the restructuring) | `Developer-Almanac` §3, `Almanac-AI` §9, `Almanac-Release` §3.1/§6 (seven mentions in three pages) | a copied path, no link to check |
| `max-brh-server` is listed as "our code" and as CI stage 2/4 | `Developer-Almanac` §3, `Almanac-Testing` §2.1 | the server was suspended (2026-12-05) and removed; the retelling kept the table |
| "`ci.sh` is the single source of truth" | `Developer-Almanac` §2.4, `Almanac-Testing` §2.1 | contradicts `conventions.md` §0.3 ("CI is the only judge; `ci.sh` is a local convenience") |
| Version `0.1.28a` and artifact names are pinned in prose | `Home` (intro), `Almanac-Release` | every version bump invalidates the text |
| Three placeholder pages from the GitHub wiki template | `wiki/docs/*.md` | never used, unreachable, not in the sidebar |

The conclusion is not "the pages are wrong" — they were accurate when written. The
conclusion is that a retelling without links has no way to notice that the canon moved.

## 6. Target mapping of the ten legacy pages

### 6.1 The mapping

| # | Current page | What it is now | Target | Action | Retire |
|---|---|---|---|---|---|
| 1 | `Home` | project intro + Almanac TOC + version | `Home` | **rewrite in place**: portal with three audience doors, the Snapshot block, five links; remove the TOC and the ad-hoc version claims (the Snapshot is the only status line) | no |
| 2 | `_Sidebar` | **9 links**, developer-only (Home, `Developer-Almanac`, six `Almanac-*`, `Hotkeys`) | `_Sidebar` | **regenerate** from the page prefixes (D1): five sections, complete list, ≤ 45 lines | no |
| 3 | `Developer-Almanac` | 9 sections: onboarding, repo map, build, rules, TOC, role router, status | `Start-Quick-Start`, `Start-Repo-Map`, `Dev-Contributing`, `Dev-Hub` | **split**: §1–§2 and §4 → Quick Start; §3 → Repo Map; §5 → Contributing; §6–§8 → Dev Hub; §9 status → the Snapshot on `Home` (decision AR-10); **delete the page** | yes — tombstone |
| 4 | `Almanac-Architecture` | layers, crate tables, `GameUniverse`, network, server, tools | `Dev-Architecture` | **rewrite**: keep the orientation and the "where new code goes" heuristics; drop the crate-content and boundary tables (canon links); move the network material to `Dev-Network`; Canon block | yes — tombstone |
| 5 | `Almanac-Determinism` | snapshot/CRC/replay, re-pin history, pin values, oracle table | `Dev-Determinism` | **rewrite**: keep the mental model, the invariant classes and the check order; drop the pin values, the abridged re-pin history and the duplicated oracle table; Canon block | yes — tombstone |
| 6 | `Almanac-Testing` | test pyramid, CI stages, QA layers, triage, backlog | `Dev-QA-and-CI` | **rewrite**: keep the reading order (unit → integration → golden → CI → QA) and the triage entry points; drop the stage table (stale server stage), the counts and the "single source" claim; Canon block | yes — tombstone |
| 7 | `Almanac-ArtRemaster` | R0–R7, palette/backend barriers, asset classes, art bank, commands | `Dev-Remaster` | **rewrite**: keep the "presentation only" model and the phase orientation; drop the tag tables, the art-bank command list and the classification details; Canon block | yes — tombstone |
| 8 | `Almanac-AI` | driver contracts, `PlayerView`, events, fallback ladder, prompt/reply, model setup | `Dev-AI` | **rewrite**: keep the problem framing ("an AI is an order source"), the layer orientation, the Fair Play invariants and the "plug your own model" route (link); drop the contract, prompt and reply details; Canon block | yes — tombstone |
| 9 | `Almanac-Release` | versions, pipeline, local build, installers, licenses, git rules | `Dev-Release` | **rewrite**: keep the release path orientation and the role split; drop the version, artifact, license and moved-script details; Canon block | yes — tombstone |
| 10 | `Hotkeys` | a 200-line catalogue with port-status sections | `Player-Controls` | **rewrite for players**: controls and hotkeys only; the catalogue stays as an approved draft under CG-1 with oracle citations per section; the port-status content moves out (canon/`PLAN`, not a player topic); Canon block | yes — tombstone |
| — | `_Footer` | the word "Releases" | `_Footer` | **rewrite** per `wiki-design.md` §5.4 | no |
| — | `wiki/docs/01-overview.md`, `02-development.md`, `03-game-engine.md` | GitHub wiki placeholders | — | **delete**; not a page, not in the sidebar | — |

### 6.2 Tombstones

Eight tombstones (`Developer-Almanac`, six `Almanac-*`, `Hotkeys`). Each is one line plus
a link, **without a Canon block** (D4), and lives **one release**: it is removed one
release after the migration completes, provided every inbound link has been updated. A
tombstone takes the old page name with the title suffix "(moved)" and is never listed in
the sidebar.

### 6.3 Inbound links

The canon references the wiki in two places and must be updated in phase M6 by the
document's owner (link targets and section numbers only; the analysis text is not
rewritten):

- `docs/analysis/gap-report-2026-12-05.md` — twenty-two links to `Hotkeys`,
  `Almanac-AI`, `Almanac-ArtRemaster`, `Almanac-Release`, `Almanac-Testing`, several of
  them with a `§` reference that the new pages must preserve or redirect;
- `docs/development/bloom-design.md` §7 "Owner forks", item 5 — a prose reference to
  `Hotkeys.md` §5.2.

The new links use the wiki URL form (`wiki-design.md` §3.2). After the update the
tombstones may be removed; until then they keep the historical document readable.

## 7. Phases and gates

### 7.1 Phases M0–M7

Each phase is one wiki commit (plus a submodule bump in the superproject) and ends with
the checker green on the touched pages.

| Phase | Content | Exit criterion |
|---|---|---|
| **M0 — baseline** | Implement the checker and the sidebar generator (Developer) and the `wiki-gate` workflow in `.github/workflows/wiki-gate.yml` (Release Engineer); record the inbound links; no content change. Checker scope — root `*.md` as pages; nested `.md` files are reported for deletion in M6 (AR-13) | The checker reports the current state (expected: no canon links, no orphans among the pages; the three `wiki/docs/` placeholders are reported as nested files) |
| **M1 — skeleton** | `_Footer`, `Home`, the generated `_Sidebar` v2 (Home + Start), `Start-Quick-Start`, `Start-Repo-Map` | A reader reaches the start pages in one click; no dead links |
| **M2 — developer core** | `Dev-Hub`, `Dev-Architecture`, `Dev-Domain-Model`, `Dev-Engine`, `Dev-Determinism`, `Dev-Contributing`; retire `Developer-Almanac` and `Almanac-Architecture`/`Almanac-Determinism` | The hub and five pages are reviewed by their owner-roles; the sidebar lists the developer section; tombstones in place |
| **M3 — developer rest** | `Dev-Network`, `Dev-AI`, `Dev-Remaster`, `Dev-Build`, `Dev-QA-and-CI`, `Dev-Release`, `Dev-Performance`, `Dev-Analysis-and-RE`, `Dev-Documentation`; retire the remaining `Almanac-*` | The developer section is complete; the sidebar lists it |
| **M4 — player** | `Player-Hub`, `Player-Getting-Started`, `Player-Game-Modes`, `Player-Interface`, `Player-Economy`, `Player-Combat`, `Player-Network`, `Player-Troubleshooting`, `Player-Controls` (draft); retire `Hotkeys` | The player section is complete; CG-1 is either resolved or the draft is approved |
| **M5 — oracles and reference** | `Oracle-Hub`, `Oracle-Interplay`, `Oracle-Klei`, `Oracle-Cross-Check`, `Ref-Glossary`, `Ref-Changelog` | Every canon area index is covered (`wiki-design.md` §4.4) |
| **M6 — retirement** | Update the inbound canon links; verify every tombstone; delete `wiki/docs/*.md` | Zero live references to retired names; the checker is green on the whole wiki |
| **M7 — gates on** | Enable the weekly schedule in `.github/workflows/wiki-gate.yml` (Release Engineer); add the wiki gate to `release-checklist.md` (D6); run the first full read-through | The first weekly run and the first pre-release pass are recorded |

Order rationale: navigation before content (no page is born an orphan), the developer
section before the player section (the player pages depend on the developer canon), and
retirement last (no coverage gap at any moment).

### 7.2 The weekly gate

Run by the Technical Writer every week by the scheduled workflow
`.github/workflows/wiki-gate.yml` (the `wiki-gate` job, written by the Release
Engineer; M7); it also runs on a `v*` release tag and can be started with
`workflow_dispatch`:

| # | Check | Fail action |
|---|---|---|
| 1 | Every canon URL resolves to an existing file at `master` | issue to the page owner; fix within the week |
| 2 | Every `[[Page]]` target exists (a live page or a tombstone) | same |
| 3 | The sidebar equals the generated output (D1); every live page is in it; no tombstone is | the generator rewrites `_Sidebar.md`; the Technical Writer commits it |
| 4 | Every page has a Canon block with ≥ 1 canon link (tombstones exempt) | the page is unpublished until fixed |
| 5 | Coverage: every canon area index is linked (`wiki-design.md` §4.4) | the Technical Writer adds the link or escalates the area |
| 6 | Encoding: EN, UTF-8 without BOM, no mojibake, no emoji, typographic punctuation; no version-shaped string outside a Snapshot block; the four Snapshot blocks are present | the page owner fixes; a BOM or non-UTF-8 file blocks the next wiki commit |
| 7 | Size and structure: ≤ 200 lines, no `H4`, name matches `Section-Topic`; tombstones are one line and dated | split, rename or fix the tombstone |
| 8 | Snapshot and drafts at the release gate: the four blocks carry the released version and date; at most one draft is approved | the Technical Writer refreshes the Snapshot and the draft register before the tag |
| 9 | Submodule reconciliation: the wiki default branch equals the pinned commit | `docs(wiki): sync the wiki submodule` |

The weekly run also includes a **two-page manual read** (rotation by the oldest commit
date): two pages a week is about 104 reads a year, so every page is read in full about
three times a year (AR-9).

#### 7.2.1 Implementation (M0)

`cicd/scripts/check_wiki.py` (Developer, M0) implements the mechanical part of the
gate. It runs with `wiki/` as the working directory and reads the root `*.md` pages;
`--self-test` exercises the built-in fixtures, `--write-sidebar` regenerates
`_Sidebar.md`, `--json <path>` writes the machine-readable report and `--wiki <path>`
overrides the page root.

| # | Implemented check | Failure |
|---|---|---|
| 1 | Canon block: `## Canon` (or the `**Canon:**` block under the H1) with at least one canon link; every canon URL resolves at `master` against the tracked files (`git ls-files`, no network); a tombstone (H1 ending in "(moved)") has none. | yes |
| 2 | `_Sidebar.md` equals the generated output, lists every live page and no tombstone, and fits 45 lines. | yes |
| 3 | UTF-8 without BOM and mojibake-free; the check reuses `check_utf8_bom.check_file`. | yes |
| 4 | No version-shaped string, ISO date, status word or `N tests` outside a Snapshot block; `N tests` is allowed only on the four Snapshot pages. | yes |
| 5 | A Snapshot block appears only on `Home`, `Dev-QA-and-CI`, `Dev-Release`, `Ref-Changelog` (decision AR-10; this is the implemented `SNAPSHOT_PAGES`); a missing block on one of them is a warning until the release gate. | yes (scope) |
| 6 | Every `[[Page]]` target is an existing root page. | yes |
| 7 | Root-only flat ASCII `Section-Topic` names; nested `.md` files are reported. | yes |
| 8 | `git submodule status` is clean and the wiki working tree has no uncommitted changes. | warning |

The workflow `.github/workflows/wiki-gate.yml` (job `wiki-gate`) checks out the
superproject with `submodules: recursive` and runs:

```sh
cd wiki
python ../cicd/scripts/check_wiki.py
```

The schedule is weekly (`0 6 * * 1`); `workflow_dispatch` starts it by hand, and a
`v*` tag push runs it for the release. The job is blocking: a non-zero exit fails the
workflow. The Snapshot whitelist above is the M0 input and the implemented set
(`SNAPSHOT_PAGES` in the checker); `wiki-design.md` §3.5, this table and
`release-checklist.md` G5.3 are reconciled to it (decision AR-10: the block stays on
four pages).

### 7.3 The pre-release gate

The full gate runs **for a release**, not before every merge into `master` (AR-7);
routine merges run only the automated checks of §7.2. Before a release:

1. The automated checks of §7.2 run in full; zero failures are allowed.
2. The pages changed since the previous release are re-read by their owner-roles.
3. The Snapshot block on the four whitelisted pages is refreshed and links to the
   current `PLAN.md` sections.
4. The draft register (`wiki-design.md` §3.4) is reviewed: every draft is resolved or
   approved again.
5. The tombstones are reviewed: every tombstone whose inbound links are gone and whose
   one-release lifetime has expired is deleted; every remaining one carries a date.
6. The sign-off is recorded in `docs/development/release-checklist.md` — **Gate G5.3,
   the wiki gate** (D6), owned by the Release Engineer and the Technical Writer: the
   Snapshot is current, every link is live and every tombstone is accounted for.

During the release window — from the release-candidate tag to the publication — the
wiki accepts only factual fixes; new pages wait.

## 8. Acceptance criteria

The migration is complete when:

1. 33 live pages exist, all in the sidebar and reachable in one click from it; `Home`
   routes to the three audience doors and carries its five links (AR-6).
2. Every page has a Canon block with working links; zero pages without canon.
3. Zero dead links, zero orphans, zero placeholder files.
4. All ten legacy pages are migrated; the eight retired ones carry a dated tombstone.
5. The canon coverage check is green: every area index of `wiki-design.md` §4.4 is
   linked.
6. At most one page is a draft, and it has an owner-approved gap entry.
7. No page exceeds 200 lines; no page has a `H4`.
8. The weekly and pre-release gates are scheduled and have run once.

## 9. Risks

| Risk | Effect | Mitigation |
|---|---|---|
| 33 pages are too many for a pre-alpha team | partial migration, half-empty pages | thin-page minimum (purpose + canon + 3 sections + FAQ); phases ship independently; a page may start at 60 lines |
| Duplication creeps back | the same drift as today | the 200-line cap, the mirror budget, the review checklist, the Canon-block gate |
| The wiki drifts from the submodule pointer | the tree and the live wiki disagree | the weekly reconciliation (§7.2, item 8) and a `docs(wiki): sync` commit |
| Section anchors in canon links break | dead links | page-level links only, section numbers in text (`wiki-design.md` §3.2) |
| Owner-roles do not review | stale pages, no gate evidence | time-boxed review (15 min/page), a two-page weekly rotation, the release gate escalation |
| The platform's flat namespace becomes cramped | names grow, meaning blurs | one prefix, one topic, at most five pages per prefix beyond the current set; a new section needs the owner's approval |

## Sources

- [`wiki-design.md`](wiki-design.md) — the design: principles, structure, templates,
  process, owner decisions D1–D9.
- `docs/analysis/gap-report-2026-12-05.md` §2.1 — the keyboard/control catalogue (CG-1
  interim source).
- `docs/development/campaign-missions.md` — the campaign and mission canon.
- `docs/development/release-checklist.md` — the release gate (D6).
- `.github/workflows/wiki-gate.yml` — the `wiki-gate` job and the weekly schedule (D5).
- The current wiki pages (`wiki/*.md`) — the migration input (§5).
