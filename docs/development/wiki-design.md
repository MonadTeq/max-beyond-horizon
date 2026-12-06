# Wiki design — M.A.X. : Beyond Rust Horizon

> Status: **draft** — a design for the owner's review. This document changes no wiki
> page; it fixes how the `wiki/` submodule is organized.
> Date: 2026-12-06. Author-role: Technical Writer (DeepSeek v4 Flash).
> Scope: the project Wiki (`wiki/`, the GitHub wiki submodule). The facts remain in
> the canon; this document only fixes how the wiki points at them.

**Summary.** The wiki becomes a **managed entry point**: 33 pages in five sections
(Start, Player, Developer, Oracles, Reference), a complete `_Sidebar`, three hub pages
and the page, hub and tombstone templates. Every page carries a Canon block and links
into `docs/`; no page restates a fact. The ten existing pages are migrated in eight
phases: `Home` and `_Sidebar` are rewritten in place, `Hotkeys` is rewritten for players
under the new name `Player-Controls`, and the other seven pages are split or retired. Two
gates protect the result: a weekly automated link and reachability check, and a
pre-release read-through.

## 1. Purpose and scope

### 1.1 What the wiki is for

The wiki is the **entry layer** of the project documentation. A reader arrives with a
question — "what is this", "how do I start", "where is the network protocol", "what is
an oracle" — and the wiki answers with orientation and links. The three jobs:

1. **Orient.** What the project is, what state it is in, which document answers which
   question.
2. **Route.** By audience (player, developer, analyst) and by task ("I want to build",
   "I want to change the AI").
3. **Explain.** Why the project is built this way, in what order to read the canon, and
   which mistakes are common.

### 1.2 What the wiki is not

- **Not a second canon.** No fact is authored here. A fact that exists in `docs/`,
  `AGENTS.md`, `CHANGELOG.md` or the oracles is linked, never copied.
- **Not an archive.** Historical analysis reports, ad-hoc measurements and release
  evidence stay in `docs/analysis/` and `docs/development/`.
- **Not a changelog mirror.** Release history is `CHANGELOG.md` and the GitHub
  Releases; the wiki explains their conventions and links to them.
- **Not an RE bench.** Disassembly notes, addresses and format tables stay in
  `origins/max-original-dasm/` and `docs/analysis/`.

### 1.3 Relation to the existing canon

`docs/conventions.md` §4.2 already fixes the rule "one fact — one source": the wiki holds
digest guides with links to the canon, not copies, and on a wiki/canon divergence the wiki
is fixed per the canon. This design **implements and sharpens** that rule:
the wiki moves from "digest with links" to "navigation with links", because a digest
still duplicates values that drift (see §7.1). `docs/restructuring-plan.md` step 2.4
(wiki deduplication: `Almanac-*` to the "guide with links to the canon" mode) is the
migration entry point; this document supersedes its wording "digest" with "managed entry
point".

The design does not change canon ownership: `docs/` remains owned by the roles listed
in `conventions.md` §4.1; `wiki/*` remains owned by the Technical Writer.

### 1.4 Platform facts that shape the design

The wiki is a GitHub wiki, registered as the `wiki` submodule
(`https://github.com/MonadTeq/max-beyond-horizon.wiki.git`). The platform constraints
below are not preferences; the design must live within them (GitHub Docs, "Adding or
editing wiki pages", "About wikis"):

| Constraint | Consequence for this design |
|---|---|
| The **filename is the page title**; the characters `\ / : * ? " < > \|` are forbidden in a title | **No directories and no nested pages.** A flat namespace; the logical tree is built from name prefixes and hub pages |
| `_Sidebar.md` and `_Footer.md` are global, one pair for all pages | The sidebar is a complete map, not a per-section menu; every page change touches one file |
| There are **no redirects** | A renamed page leaves a tombstone (WD-1.11) |
| Page links use `[[Label\|Page]]`; a page is a URL | Page names are stable public addresses; renames need the migration procedure |
| A wiki is indexed by search engines only under platform conditions (a repository of 500+ stars with public editing disabled) | Navigation must not rely on search; names must carry keywords |
| Anyone with write access to the repository can edit; public editing can be enabled separately | Edit rights are a process decision (D7) |

## 2. Principles

The identifiers `WD-1.x` are stable and citable in reviews and gates.

### WD-1.1 One canon

Facts live in `docs/`, `AGENTS.md`, `CHANGELOG.md` and the oracles. The wiki states
**where** a fact is, not **what** it is. A page that would duplicate a fact links to it
instead; if the link alone is not enough for the reader, the page explains the order and
the reasoning, not the values. Examples that stay in canon: enum variants, packet
numbers, pin values, field lists, function names, test counts, artifact names.

*Enforcement:* the Canon block (WD-1.3) and review.

### WD-1.2 The wiki is a managed entry point

Three jobs only: orient, route, explain (§1.1). Content that is not one of the three
belongs to the canon. The test for a sentence: "if the canon changes, does this sentence
become false?" If yes, it is a fact — replace it with a link.

*Enforcement:* page review; the mirror budget (WD-1.8).

### WD-1.3 Mandatory canon link

Every live page carries a **Canon block** with at least one working link into the canon.
A page without it is not published; a page whose canon target disappears is a blocker
(the same severity as a dead link, `hard-requirements.md` HR-4.3). Hubs satisfy the rule
by linking the section's canonical index documents.

*Enforcement:* the weekly gate (§8.3), item 4.

### WD-1.4 One page — one topic

One page answers one question, and its title names that question. Sections inside the
page are steps of that answer, not separate topics. When a second topic appears — a
different audience, a different subsystem, a different task — the page is split.

*Enforcement:* the 200-line cap and the review checklist (§6.6).

### WD-1.5 Audience first

Four audiences:

1. **Player** — has a build, no repository.
2. **Developer** — has the repository, writes code, tests or docs.
3. **Analyst / reverse engineer** — works with the oracles.
4. **Reference** — terms and history, audience-neutral.

Every page names its audience in the first sentence. A page that serves two audiences
is split; cross-links replace the mixed page.

### WD-1.6 Stable addresses

The page name is a URL and a bookmark. Names use the `Section-Topic` scheme (§4.1), are
ASCII, hyphen-separated and unchanged by content edits. A rename is a migration event
with a tombstone and updated inbound links, not a routine edit.

### WD-1.7 No drifting facts

Versions, dates, test counts, artifact names, file paths in prose, statuses ("works",
"suspended", "planned") are volatile: they change without the wiki being touched. They
are forbidden, with **one exception**: the Snapshot block (§3.5) on four whitelisted
pages, refreshed at the release gate. A page may quote a **stable norm** (for example
the 800-line limit or the oracle priority) in one sentence, with a canon link.

*Enforcement:* the weekly gate, item 6 (version-shaped strings outside the whitelist).

### WD-1.8 Mirror budget

Some pages are unusable without a command (quick start) or a short quotation (a rule).
A mirror is allowed under three conditions: at most **one block per page**, verbatim,
and attributed to its canon source with a visible line ("mirrored from `build.md` §Run;
the canon wins"). The block is re-verified at every gate. Everything else is a link.

### WD-1.9 Language, encoding, style

English, UTF-8 without BOM, typographic `—`/`→`/`×`/`§`, no emoji, glossary terms, the
professional tone of `docs/style-guide.md`. The wiki is `*.md` inside the project, so
`hard-requirements.md` HR-1.1–HR-1.4 apply without exception; the CI language gate must
be extended to the submodule (gate item 6). The wiki is public: no tokens, API keys,
private paths or personal data; the configuration files are referenced, never quoted.

### WD-1.10 No orphans

The `_Sidebar` lists Home and every live page; only tombstones are omitted. A reader
reaches any page in one click; a hub page adds a curated reading order but is never the
only route. A page that is not in the sidebar fails the gate.

### WD-1.11 Tombstones

A retired page leaves a one-line **tombstone** (title with the "(moved)" suffix, one
sentence, one link to the successor) for one release cycle, because the platform has no
redirects and old bookmarks exist. Tombstones are exempt from WD-1.3, are not listed in
the sidebar, and are removed on a scheduled date.

### WD-1.12 Small pages, scheduled review

A page is 60–200 lines. Pages are reviewed by trigger (a canon change) and on a
quarterly rotation; the page's git commit date is its age, and no "last updated" stamp
is written into the page (HR-5.6 forbids memos; a stamp is a memo).

## 3. Canon model and the link contract

### 3.1 Canon inventory

The complete register with owners is `docs/conventions.md` §4.1 and `docs/PLAN.md` §6.
The wiki treats the following as canon:

| Canon | What it governs | Canon owner |
|---|---|---|
| `AGENTS.md` | agents, roles, general rules | owner (human) |
| `docs/PLAN.md` | goals, state, roadmap, backlog | Coordinator |
| `docs/conventions.md` | the norm index | owner |
| `docs/glossary.md`, `docs/style-guide.md` | terms, style | owner + Technical Writer |
| `docs/domain-map.md`, `object-classifier.md`, `unit-properties.md`, `unit-name-review.md` | the domain | Analyst |
| `docs/development/hard-requirements.md`, the role rules | non-negotiable requirements | owner |
| `docs/architecture/*` | architecture, protocols, designs | Architect |
| `docs/analysis/*` | behaviour analyses with oracle references | Analyst / Reverse Engineer |
| `docs/development/release-checklist.md`, `distro-installers.md` | release | Release Engineer |
| `qa/plans/*`, `qa/suite/*` | QA | QA |
| `CHANGELOG.md` | history | agents; history is not rewritten |
| `origins/max-cpp-port/`, `origins/max-original/`, `origins/max-original-dasm/` | the oracles, read-only | nobody may edit |

### 3.2 Link forms

The wiki is a **separate git repository**. A relative link such as `../docs/PLAN.md`
does not resolve on the rendered wiki, so canon links are **absolute URLs** to the main
repository. The link contract:

| From | To | Form | Example |
|---|---|---|---|
| wiki page | canon file | absolute `blob` URL on the `master` branch | `[build.md](https://github.com/MonadTeq/max-beyond-horizon/blob/master/docs/development/build.md)` |
| wiki page | canon directory | absolute `tree` URL | `https://github.com/MonadTeq/max-beyond-horizon/tree/master/docs/architecture` |
| wiki page | wiki page | `[[Label\|Page-Name]]` | `[[Determinism\|Dev-Determinism]]` |
| wiki page | oracle entry | plain code citation, no URL | `` `game_manager.cpp:4032` `` |
| canon document | wiki page | absolute wiki URL | `https://github.com/MonadTeq/max-beyond-horizon/wiki/Player-Controls` |
| any | a section | page-level link, the section number in text | `[PLAN §8](…/PLAN.md) §8` |

Rules:

1. **No line anchors** (`#L12-L30`): line numbers drift on every edit. **No heading
   anchors** either, except on long pages where the target section is stable; an anchor
   is a second failure point. The section number is written in the text (`§3`), where it
   can be corrected without touching the URL.
2. The branch name `master` is part of the contract and is fixed in one place in the
   checker; a branch rename is one bulk edit.
3. A canon link names the document; a sentence next to it says what the document
   governs. A bare list of links is not a Canon block.
4. The Canon block sits directly under the H1, before the first section: the reader sees
   the boundary between "entry" and "facts" immediately.

### 3.3 Content classes

| Class | Allowed content | Limit | Marking |
|---|---|---|---|
| **N — navigation** | links, hubs, reading orders, "see also" | unlimited | — |
| **E — explanation** | why the design is so, in what order to read, common mistakes, decision heuristics | every factual claim carries a canon link | link inline |
| **M — mirror** | a command block or a one-sentence quotation needed for the page to work | one block per page | `<!-- mirror: <path> §<n> -->` plus a visible attribution line |

A page is mostly N, some E, at most one M. If a draft page is mostly E with dense
facts, it is a canon document in the wrong place: propose it to the canon owner instead.

### 3.4 Canon gaps

A page may be published without a complete canon only as a registered gap. The
register is maintained in this document.

| ID | Gap | Evidence | Resolution | Page status |
|---|---|---|---|---|
| **CG-1** | Player-visible controls and hotkeys have no consolidated canon document | `wiki/Hotkeys.md` is the only catalogue; the facts are scattered over `docs/analysis/visual-1to1-status.md` §18, `docs/development/save-load.md`, `docs/analysis/gap-report-2026-12-05.md` §2.1 | The Analyst creates `docs/development/control-reference.md` (oracle citations per row); the catalogue moves there; the wiki keeps orientation only | `Player-Controls` is **draft** until the canon exists |
| **W-1** | Player-facing documentation has no canon layer of its own; player pages derive from developer-framed canon | The player pages of this design | Watch item, not blocking: player pages stay explanatory and link-heavy; if a player guide is ever needed, it is a new canon area, decided by the owner | Player pages are not blocked |

Rules for a draft page: it is registered here with an owner-role and a decision; it
carries a one-line `> Status: draft — canon gap CG-1` note; it is listed at the release
gate; more than one open draft at a release needs the owner's approval.

### 3.5 The Snapshot block

Allowed on exactly four pages: `Home`, `Start-Quick-Start`, `Player-Getting-Started`,
`Ref-Changelog`. Form:

```
> **Snapshot as of 0.1.28a** (2026-12-06): pre-alpha; single-player and hot-seat
> playable; network play through Horizon; the dedicated server is suspended.
> Canon: [PLAN §1](…/docs/PLAN.md) §1, [PLAN §3.2](…/docs/PLAN.md) §3.2.
```

It is refreshed at every release gate (§8.4), and it is the **only** place on the wiki
where a version number or a status word may appear.

## 4. Structure

### 4.1 Flat namespace and naming

Five section prefixes, one reserved home page:

| Prefix | Section | Audience | Example |
|---|---|---|---|
| — | Home | everyone | `Home` |
| `Start-` | Start here | a new contributor | `Start-Quick-Start` |
| `Player-` | Player | player | `Player-Combat` |
| `Dev-` | Developer | developer, architect, QA, release | `Dev-Network` |
| `Oracle-` | Oracles | analyst, reverse engineer | `Oracle-Interplay` |
| `Ref-` | Reference | everyone | `Ref-Glossary` |

Naming rules:

1. ASCII letters, digits and hyphens only; no spaces, no underscores, no dates.
2. `Section-Topic`, singular topic, at most 40 characters; the topic carries the search
   keyword (`Determinism`, not `Misc`).
3. The H1 is the **human title**, sentence case, without the prefix:
   `# Controls and hotkeys` for `Player-Controls`.
4. Reserved names: `Home`, `_Sidebar`, `_Footer`; a tombstone takes the old name and the
   title suffix "(moved)".
5. No page is named after a version, a person or an acronym that the glossary lacks.

### 4.2 The tree

```
Home
├── Start-Quick-Start
├── Start-Repo-Map
│
├── Player-Hub
│   ├── Player-Getting-Started
│   ├── Player-Game-Modes
│   ├── Player-Interface
│   ├── Player-Controls            (draft — CG-1)
│   ├── Player-Economy
│   ├── Player-Combat
│   ├── Player-Network
│   └── Player-Troubleshooting
│
├── Dev-Hub
│   ├── Dev-Architecture
│   ├── Dev-Domain-Model
│   ├── Dev-Engine
│   ├── Dev-Determinism
│   ├── Dev-Network
│   ├── Dev-AI
│   ├── Dev-Remaster
│   ├── Dev-Build
│   ├── Dev-QA-and-CI
│   ├── Dev-Release
│   ├── Dev-Performance
│   ├── Dev-Analysis-and-RE
│   ├── Dev-Contributing
│   └── Dev-Documentation
│
├── Oracle-Hub
│   ├── Oracle-Interplay
│   ├── Oracle-Klei
│   └── Oracle-Cross-Check
│
├── Ref-Glossary
└── Ref-Changelog
```

Thirty-three pages, three levels, and — because the platform is flat — the tree exists
only in the names, the sidebar and the hubs.

Four pages extend the owner's brief because their canon areas have no other entrance:
`Dev-Domain-Model` (the DSL and the taxonomy, the Analyst's canon), `Dev-Build`
(distinct from release: toolchain, features, the build matrix), `Dev-Performance`
(`profiling.md` and the measurement gate, HR-5.3), `Dev-Analysis-and-RE` (the fix cycle
and the RE bench). `Start-Repo-Map`, `Dev-Contributing` and `Dev-Documentation` are the
navigation and meta pages; `Player-Controls` is the only page with a registered canon
gap (CG-1).

### 4.3 Cadence codes

| Code | Meaning |
|---|---|
| **T** | *trigger*: the page owner updates the page within 5 working days after a canon change to any document in its Canon block |
| **R** | *release*: verified at the release gate (§8.4) |
| **Q** | *quarterly*: a full read by the page owner, on the quarterly rotation |

All pages also pass the weekly automated gate (§8.3).

### 4.4 Page catalogue — Start

| Page | Purpose | Canon sources | Owner-role | Cadence |
|---|---|---|---|---|
| `Home` | The portal: who the wiki is for, the three audience doors and the Snapshot. | `docs/PLAN.md` §1; `README.md` | Technical Writer | T + R |
| `Start-Quick-Start` | The 30-minute path from a clone to a running client and a first green check. | `README.md` Build/Run; `development/build.md`; `docs/PLAN.md` §1 | Technical Writer | T + R |
| `Start-Repo-Map` | One-screen map of the repository: what each top-level directory is and where it is documented. | `conventions.md` §1; `docs/glossary.md` §2; `docs/PLAN.md` §6 | Technical Writer | T + R |

### 4.5 Page catalogue — Player

| Page | Purpose | Canon sources | Owner-role | Cadence |
|---|---|---|---|---|
| `Player-Hub` | Router for players: what to read in which order. | `architecture/client/plan-modes.md`; `README.md` Run; `docs/PLAN.md` §1 | Technical Writer | T + R |
| `Player-Getting-Started` | Install the build, supply the original data, start the first match. | `README.md` Run; `development/distro-installers.md`; `development/build.md`; `docs/PLAN.md` §1 | Release Engineer | T + R |
| `Player-Game-Modes` | Single-player, hot-seat and network play: what each mode needs and how a session is started. | `architecture/client/plan-modes.md`; `architecture/client/README.md`; `docs/PLAN.md` §3 | Analyst | T + R |
| `Player-Interface` | The screen flow and the UI surfaces of a session, in player terms. | `analysis/visual-1to1-status.md`; `development/sdl-ui-integration.md`; `development/window-resolutions.md` | Analyst | T + Q |
| `Player-Controls` | Keyboard and mouse controls, hotkeys, and what the port restores or omits. | CG-1; interim: `analysis/visual-1to1-status.md` §18; `development/save-load.md`; `analysis/gap-report-2026-12-05.md` §2.1 | Analyst | T + R (draft) |
| `Player-Economy` | Resources, production, research and upgrades as the player meets them. | `architecture/client/game-mechanics.md`; `docs/glossary.md` §6; `domain-map.md`; `unit-properties.md` | Analyst | T + Q |
| `Player-Combat` | Orders, combat resolution, grouping and victory conditions. | `architecture/client/game-mechanics.md`; `development/simulation-invariants.md`; `analysis/unit-name-group-select.md` | Analyst | T + Q |
| `Player-Network` | Joining a session: lobby, tickets, barriers and current availability. | `architecture/client/protocol.md`; `architecture/client/barrier-flow.md`; `architecture/server/lobby-ui.md`; `docs/PLAN.md` §3.2 | Architect | T + R |
| `Player-Troubleshooting` | Data files, options, logs, known defects and how to report one. | `docs/PLAN.md` §8; `qa/plans/qa-backlog.md`; `development/build.md`; `settings.jsonc` | QA | T + R |

### 4.6 Page catalogue — Developer

| Page | Purpose | Canon sources | Owner-role | Cadence |
|---|---|---|---|---|
| `Dev-Hub` | Reading paths by role and by task; the entrance to the developer section. | `docs/PLAN.md` §6; `architecture/README.md`; `development/README.md` | Technical Writer | T + R |
| `Dev-Architecture` | Layers, crates and boundaries; where new code belongs. | `architecture/README.md`; `development/rust-programming-rules.md` rules 4–5; `development/architect-rules.md`; `conventions.md` §2.2 | Architect | T + Q |
| `Dev-Domain-Model` | The domain language: DSL, object classification, unit properties and names. | `domain-map.md`; `object-classifier.md`; `unit-properties.md`; `unit-name-review.md` | Analyst | T + Q |
| `Dev-Engine` | The simulation core: state, turn machine, orders, the facade and saves. | `architecture/client/state-model.md`; `architecture/client/game-universe-facade.md`; `development/game-universe-stage-a.md`, `development/game-universe-stage-b.md`, `development/game-universe-stage-c.md`; `development/save-load.md`; `docs/PLAN.md` §7 | Developer | T + Q |
| `Dev-Determinism` | Snapshot, CRC, replay, re-pins and the oracle priority. | `analysis/ai-port-status.md`; `development/simulation-invariants.md`; `development/diff-testing-headless.md`; `development/test-organization.md`; `qa/plans/golden-triage.md`; `docs/glossary.md` §7 | Architect | T + Q |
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

### 4.7 Page catalogue — Oracles and Reference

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

### 4.8 Coverage rule

The wiki is exhaustive in the **navigation** sense: every canon area has an entrance,
and every page points at canon. Exhaustiveness is measured on the **area indexes**, not
on every file — otherwise the pages turn into lists of links and the links themselves
become the drift.

The weekly gate checks:

1. every Canon-block link resolves to an existing file;
2. every page has at least one canon link;
3. every canon area index is linked by at least one page:
   `docs/architecture/README.md`, `docs/analysis/README.md`,
   `docs/development/README.md`, `docs/qa/README.md`, `qa/README.md`,
   `docs/PLAN.md`, `docs/conventions.md`, `docs/glossary.md`, `docs/style-guide.md`,
   `AGENTS.md`, `CHANGELOG.md`;
4. a document named in a Canon block exists and is the document that governs the claim
   (spot-checked at the pre-release read-through).

A new canon area (a new top-level directory or index document) is added to the list in
the same change that creates it, and the Technical Writer assigns its entrance page.

### 4.9 Size and split rules

- 60–200 lines per page; a page over 200 lines is split, not trimmed.
- At most 3 heading levels (`H1`, `H2`, `H3`); numbered `H2` sections (`## 1.`) so that a
  chat message can cite "`Dev-Network` §4".
- A table is allowed for navigation (page ↔ task, role ↔ path) or a short comparison;
  tables of values or formats belong to the canon.
- One page mirrors at most one block (WD-1.8).

## 5. Navigation

### 5.1 The sidebar

`_Sidebar.md` is the complete map: Home, then every live page, grouped by section in
audience order. Entries are links only (no descriptions — the hubs carry them); labels
are short; no statuses, no dates, no counts.

Proposed content:

```
M.A.X. : Beyond Rust Horizon

* [[Home|Home]]
* [[Quick start|Start-Quick-Start]]
* [[Repository map|Start-Repo-Map]]

**Player**
* [[Player hub|Player-Hub]]
* [[Getting started|Player-Getting-Started]]
* [[Game modes|Player-Game-Modes]]
* [[Interface|Player-Interface]]
* [[Controls and hotkeys|Player-Controls]]
* [[Economy and research|Player-Economy]]
* [[Combat|Player-Combat]]
* [[Network play|Player-Network]]
* [[Troubleshooting|Player-Troubleshooting]]

**Developer**
* [[Developer hub|Dev-Hub]]
* [[Architecture|Dev-Architecture]]
* [[Domain model|Dev-Domain-Model]]
* [[Engine|Dev-Engine]]
* [[Determinism|Dev-Determinism]]
* [[Network and protocol|Dev-Network]]
* [[AI and LLM|Dev-AI]]
* [[Remaster|Dev-Remaster]]
* [[Build|Dev-Build]]
* [[QA and CI|Dev-QA-and-CI]]
* [[Release|Dev-Release]]
* [[Performance|Dev-Performance]]
* [[Analysis and RE|Dev-Analysis-and-RE]]
* [[Contributing|Dev-Contributing]]
* [[Documentation|Dev-Documentation]]

**Oracles**
* [[Oracles|Oracle-Hub]]
* [[Interplay Oracle|Oracle-Interplay]]
* [[Klei Oracle|Oracle-Klei]]
* [[Cross-check procedure|Oracle-Cross-Check]]

**Reference**
* [[Glossary|Ref-Glossary]]
* [[Changelog|Ref-Changelog]]
```

Rules: at most 45 lines; the order is Home → Start → Player → Developer → Oracles →
Reference; a page is added to the sidebar in the same commit that creates it (the gate
would fail on a missing page either way); tombstones are never listed.

### 5.2 Hub pages

A hub is a **curated route**, not a copy of the sidebar. Its contract:

1. Opening paragraph: who the section is for and what it covers.
2. **Start here**: 3–5 ordered links for a first-time reader.
3. **By task**: a table "I want to … → read …".
4. **By role**: a table "role → path" where the section serves several roles.
5. **All pages in this section**: the completeness list (duplicates the sidebar on
   purpose — the hub must be self-sufficient).
6. **Canon index**: links to the canonical index documents of the area.
7. **See also**: bridges to other sections.

Hubs exist for Player, Developer and Oracles; `Start-Quick-Start` acts as the Start hub,
and `Home` is the site portal.

### 5.3 "See also" grammar

Every page ends with 2–5 links:

- `[[Label|Page]] — why to read it.` — the reason is mandatory; a bare list is not useful.
- At least one link crosses a boundary where one exists: Player ↔ Developer (for
  example `Player-Combat` → `Dev-Determinism`), Developer ↔ Oracles (`Dev-Determinism`
  → `Oracle-Cross-Check`).
- No self-links, no links back to the sidebar, no "see also: the whole wiki".

### 5.4 The footer

`_Footer.md` appears on every page. It carries identity and the canon boundary, nothing
else:

```
M.A.X. : Beyond Rust Horizon — the facts live in
[docs/](https://github.com/MonadTeq/max-beyond-horizon/tree/master/docs).
The wiki is the managed entry point; on divergence the canon wins.
[[How the wiki is maintained|Dev-Documentation]].
```

### 5.5 Search and naming

Search is not a navigation tool here (§1.4). A reader finds a page by the sidebar, by a
hub, or by a keyword in the name. Names therefore carry the term a reader would type
(`Determinism`, `Protocol`, `Controls`), not an internal codename.

## 6. Templates

### 6.1 The page skeleton

```
# <Human title>

<Purpose: 2–4 sentences. Who the page is for; the question it answers; what it does
not cover. Written so that it stays true when the canon changes.>

**Canon:** [<document> §<n>](<absolute URL>) — <what it governs>;
[<document>](<absolute URL>) — <what it governs>.

## 1. <First step of the answer>

...

## FAQ

**<Question as a reader would ask it>?**
<Answer in one or two sentences, ending in a canon link.>

## See also

- [[<Label>|<Page>]] — <why>.
```

Rules:

1. The H1 is the human title, sentence case, no prefix, no "Almanac".
2. The purpose paragraph never contains a version, a count or a status.
3. The Canon block has 1–6 links; each link carries the "what it governs" phrase. When
   an area has more than six governing documents, the block links the area index and
   the two or three primary documents.
4. Sections are numbered `## 1.`; `###` may follow but not `####`.
5. The FAQ holds 3–6 real questions, each answer ending in a canon link. The FAQ is not
   a glossary and not a second article.
6. The page ends with "See also" (§5.3). No "Sources" section: the Canon block is the
   source list; an oracle citation sits inline where it is used.

### 6.2 The hub skeleton

```
# <Section> hub

<Who this section serves; what it does not contain.>

**Canon:** <the area's index documents>

## Start here
1. [[...|...]] — ...
...

## By task
| I want to ... | Read ... |
|---|---|

## By role
| Role | Path |
|---|---|

## All pages in this section
- [[...|...]] — one line.
...

## See also
```

### 6.3 The tombstone skeleton

```
# <Old title> (moved)

This page moved to [[<New title>|<New-Page>]].
It stays only while inbound links exist; it is removed on <date or release>.
```

Tombstones are exempt from the Canon rule, are not in the sidebar, and are listed in
the migration table (§7.2).

### 6.4 Writing rules

- Headings are nouns ("The turn machine", not "How the turn machine works").
- Active voice, present tense, impersonal ("the build produces", not "we build").
- No jokes, no emoji, no exclamation marks, no "simply", "just", "obviously".
- Paths, commands and identifiers in code font; a command appears only inside a mirror
  block or a link; a version appears only inside a Snapshot block.
- One idea per paragraph; paragraphs of 2–5 sentences.
- A page has one H1 and no horizontal rules; the structure is carried by headings.
- **No screenshots.** A game frame goes stale with the next UI change and is a fact
  without a canon home. A diagram is allowed only as a navigation aid, is committed under
  `wiki/assets/`, and names its source; ASCII is preferred (§10, open question 3).

### 6.5 The actualization rule: the canon link outlives the text

This is the operative rule the owner asked for, stated as a test:

> **Write so that the page remains true when the canon changes.**
> A sentence that would become false after a canon edit is a fact; replace it with a
> link, or move it to the canon.

Consequences:

1. Prefer "the version is defined in `game-client/Cargo.toml`" to "the version is
   `0.1.28a`".
2. Prefer "the CI stages are listed in `ci.yml`" to a stage table.
3. Prefer "the layers are defined in `architecture/README.md`" to a diagram of crates
   that will drift.
4. When the canon changes, the page is **re-read, not rewritten**: most edits remove a
   sentence and add a link.
5. On a conflict between a page and its canon, the canon wins and the page is fixed
   within 5 working days (WD-1.1, `conventions.md` §4.2).

### 6.6 The review checklist

Applied by the page owner before a page is published, and by the Technical Writer at the
gates:

1. One topic; the title matches it; the audience is named in the first sentence.
2. A Canon block with 1–6 working links; no fact without a link.
3. No version, count, date or status outside an approved Snapshot block.
4. At most one mirror block, attributed and marked.
5. 60–200 lines; `H2` sections numbered; no `H4`.
6. Content pages: 3–6 FAQ entries, each ending in a canon link. A hub page carries the
   hub contract instead (§5.2).
7. 2–5 "see also" links with reasons, including one cross-section link.
8. EN, UTF-8 without BOM, typographic punctuation, no emoji, glossary terms.
9. The page is in the sidebar; no orphan; no dead link.
10. The name follows `Section-Topic`; the H1 is the human title.

## 7. Migration of the existing wiki

### 7.1 Current state

The wiki has 11 root Markdown files — `Home`, `_Sidebar`, `_Footer`, the
`Developer-Almanac`, six `Almanac-*` pages and `Hotkeys` — plus three 40-byte placeholder
files under `wiki/docs/` (`01-overview.md`, `02-development.md`, `03-game-engine.md`).

The pages are digests: they retell the canon, carry numbers, and **contain no links into
`docs/`** — the "Sources" lists are plain code paths, not hyperlinks. That is the root
cause of the drift found in the current tree:

| Evidence | Where | Why it happened |
|---|---|---|
| `build/release-ui.bat` is described as the tracked release script; the file is not in the tree (it lives in `cicd/scripts/release-ui.bat` after the restructuring) | `Developer-Almanac` §3, `Almanac-AI` §9, `Almanac-Release` §3.1/§6 (seven mentions in three pages) | a copied path, no link to check |
| `max-brh-server` is listed as "our code" and as CI stage 2/4 | `Developer-Almanac` §3, `Almanac-Testing` §2.1 | the server was suspended (2026-12-05) and removed; the digest kept the table |
| "`ci.sh` is the single source of truth" | `Developer-Almanac` §2.4, `Almanac-Testing` §2.1 | contradicts `conventions.md` §0.3 ("CI is the only judge; `ci.sh` is a local convenience") |
| Version `0.1.28a` and artifact names are pinned in prose | `Home` (intro), `Almanac-Release` | every version bump invalidates the text |
| Three placeholder pages from the GitHub wiki template | `wiki/docs/*.md` | never used, unreachable, not in the sidebar |

The conclusion is not "the pages are wrong" — they were accurate when written. The
conclusion is that a digest without links has no way to notice that the canon moved.

### 7.2 Target mapping of the ten pages

| # | Current page | What it is now | Target | Action | Retire |
|---|---|---|---|---|---|
| 1 | `Home` | project intro + Almanac TOC + version | `Home` | **rewrite in place**: portal with three audience doors, the Snapshot block, five links; remove the TOC and the ad-hoc version claims (the Snapshot is the only status line) | no |
| 2 | `_Sidebar` | 7 links, developer-only | `_Sidebar` | **rewrite**: five sections, complete list, ≤ 45 lines | no |
| 3 | `Developer-Almanac` | 9 sections: onboarding, repo map, build, rules, TOC, role router, status | `Start-Quick-Start`, `Start-Repo-Map`, `Dev-Contributing`, `Dev-Hub` | **split**: §1–§2 and §4 → Quick Start; §3 → Repo Map; §5 → Contributing; §6–§8 → Dev Hub; §9 status → Snapshot on `Player-Getting-Started`; **delete the page** | yes — tombstone |
| 4 | `Almanac-Architecture` | layers, crate tables, `GameUniverse`, network, server, tools | `Dev-Architecture` | **rewrite**: keep the orientation and the "where new code goes" heuristics; drop the crate-content and boundary tables (canon links); move the network material to `Dev-Network`; Canon block | yes — tombstone |
| 5 | `Almanac-Determinism` | snapshot/CRC/replay, re-pin history, pin values, oracle table | `Dev-Determinism` | **rewrite**: keep the mental model, the invariant classes and the check order; drop the pin values, the abridged re-pin history and the duplicated oracle table; Canon block | yes — tombstone |
| 6 | `Almanac-Testing` | test pyramid, CI stages, QA layers, triage, backlog | `Dev-QA-and-CI` | **rewrite**: keep the reading order (unit → integration → golden → CI → QA) and the triage entry points; drop the stage table (stale server stage), the counts and the "single source" claim; Canon block | yes — tombstone |
| 7 | `Almanac-ArtRemaster` | R0–R7, palette/backend barriers, asset classes, art bank, commands | `Dev-Remaster` | **rewrite**: keep the "presentation only" model and the phase orientation; drop the tag tables, the art-bank command list and the classification details; Canon block | yes — tombstone |
| 8 | `Almanac-AI` | driver contracts, `PlayerView`, events, fallback ladder, prompt/reply, model setup | `Dev-AI` | **rewrite**: keep the problem framing ("an AI is an order source"), the layer orientation, the Fair Play invariants and the "plug your own model" route (link); drop the contract, prompt and reply details; Canon block | yes — tombstone |
| 9 | `Almanac-Release` | versions, pipeline, local build, installers, licenses, git rules | `Dev-Release` | **rewrite**: keep the release path orientation and the role split; drop the version, artifact, license and moved-script details; Canon block | yes — tombstone |
| 10 | `Hotkeys` | a 200-line catalogue with port-status sections | `Player-Controls` | **rewrite for players**: controls and hotkeys only; the catalogue stays as an approved draft under CG-1 with oracle citations per section; the port-status content moves out (canon/`PLAN`, not a player topic); Canon block | yes — tombstone |
| — | `_Footer` | the word "Releases" | `_Footer` | **rewrite** per §5.4 | no |
| — | `wiki/docs/01-overview.md`, `02-development.md`, `03-game-engine.md` | GitHub wiki placeholders | — | **delete**; not a page, not in the sidebar | — |

Tombstones: eight (`Developer-Almanac`, six `Almanac-*`, `Hotkeys`). They are removed one
release after the migration completes, provided every inbound link has been updated.

### 7.3 Inbound links

The canon references the wiki in two places and must be updated in phase M6 by the
document's owner (link targets and section numbers only; the analysis text is not
rewritten):

- `docs/analysis/gap-report-2026-12-05.md` — twenty-two links to `Hotkeys`,
  `Almanac-AI`, `Almanac-ArtRemaster`, `Almanac-Release`, `Almanac-Testing`, several of
  them with a `§` reference that the new pages must preserve or redirect;
- `docs/development/bloom-design.md` §7 "Owner forks", item 5 — a prose reference to
  `Hotkeys.md` §5.2.

The new links use the wiki URL form (§3.2). After the update the tombstones may be
removed; until then they keep the historical document readable.

### 7.4 Phases

Each phase is one wiki commit (plus a submodule bump in the superproject) and ends with
the gate green on the touched pages.

| Phase | Content | Exit criterion |
|---|---|---|
| **M0 — baseline** | Implement the link/reachability checker; record the inbound links; no content change | The checker reports the current state (expected: no canon links, no orphans — everything is reachable from the current sidebar) |
| **M1 — skeleton** | `_Footer`, `Home`, `_Sidebar` v2 (Home + Start), `Start-Quick-Start`, `Start-Repo-Map` | A reader reaches the start pages in one click; no dead links |
| **M2 — developer core** | `Dev-Hub`, `Dev-Architecture`, `Dev-Domain-Model`, `Dev-Engine`, `Dev-Determinism`, `Dev-Contributing`; retire `Developer-Almanac` and `Almanac-Architecture`/`Almanac-Determinism` | The hub and five pages are reviewed by their owner-roles; the sidebar lists the developer section; tombstones in place |
| **M3 — developer rest** | `Dev-Network`, `Dev-AI`, `Dev-Remaster`, `Dev-Build`, `Dev-QA-and-CI`, `Dev-Release`, `Dev-Performance`, `Dev-Analysis-and-RE`, `Dev-Documentation`; retire the remaining `Almanac-*` | The developer section is complete; the sidebar lists it |
| **M4 — player** | `Player-Hub`, `Player-Getting-Started`, `Player-Game-Modes`, `Player-Interface`, `Player-Economy`, `Player-Combat`, `Player-Network`, `Player-Troubleshooting`, `Player-Controls` (draft); retire `Hotkeys` | The player section is complete; CG-1 is either resolved or the draft is approved |
| **M5 — oracles and reference** | `Oracle-Hub`, `Oracle-Interplay`, `Oracle-Klei`, `Oracle-Cross-Check`, `Ref-Glossary`, `Ref-Changelog` | Every canon area index is covered (§4.8, gate rule 3) |
| **M6 — retirement** | Update the inbound canon links; verify every tombstone; delete `wiki/docs/*.md` | Zero live references to retired names; the checker is green on the whole wiki |
| **M7 — gates on** | Enable the weekly workflow; add the pre-release item to the release checklist; run the first full read-through | The first weekly run and the first pre-release pass are recorded |

Order rationale: navigation before content (no page is born an orphan), the developer
section before the player section (the player pages depend on the developer canon), and
retirement last (no coverage gap at any moment).

### 7.5 Acceptance criteria

The migration is complete when:

1. 33 live pages exist, all in the sidebar, all reachable from `Home` in one click.
2. Every page has a Canon block with working links; zero pages without canon.
3. Zero dead links, zero orphans, zero placeholder files.
4. All ten legacy pages are migrated; the eight retired ones carry a dated tombstone.
5. The canon coverage check is green: every area index of §4.8 is linked.
6. At most one page is a draft, and it has an owner-approved gap entry.
7. No page exceeds 200 lines; no page has a `H4`.
8. The weekly and pre-release gates are scheduled and have run once.

### 7.6 Risks

| Risk | Effect | Mitigation |
|---|---|---|
| 33 pages are too many for a pre-alpha team | partial migration, half-empty pages | thin-page minimum (purpose + canon + 3 sections + FAQ); phases ship independently; a page may start at 60 lines |
| Duplication creeps back | the same drift as today | the 200-line cap, the mirror budget, the review checklist, the Canon-block gate |
| The wiki drifts from the submodule pointer | the tree and the live wiki disagree | the weekly reconciliation (§8.3, item 8) and a `docs(wiki): sync` commit |
| Section anchors in canon links break | dead links | page-level links only, section numbers in text (§3.2) |
| Owner-roles do not review | stale pages, no gate evidence | time-boxed review (15 min/page), a two-page weekly rotation, the release gate escalation |
| The platform's flat namespace becomes cramped | names grow, meaning blurs | one prefix, one topic, at most five pages per prefix beyond the current set; a new section needs the owner's approval |

## 8. Process

### 8.1 Roles

| Activity | Technical Writer | Role owners | Coordinator | Owner |
|---|---|---|---|---|
| Page tree, names, sidebar, Home, Footer | **R/A** | C | I | A (structure changes) |
| Content correctness of a section page | C | **R/A** | I | I |
| Canon change → wiki update | R | **A** | C | I |
| Weekly gate | **R/A** | C (fixes their pages) | I | I |
| Pre-release gate | **R** | **R** | C | **A** |
| New page or section | **R** | C | C | **A** (new section only) |
| Draft exception | **R** | C | I | **A** |
| Retiring a page | **R** | C | I | I |

Role owners are the roles of `AGENTS.md`: Architect, Analyst, Reverse Engineer,
Developer, QA, Release Engineer, Graphics Programmer. `R` — responsible, `A` —
accountable/approves, `C` — consulted, `I` — informed.

### 8.2 The change flow

1. A canon change is proposed or merged by its owner (normal canon process).
2. The same change carries a **wiki impact line** in the commit or PR: `Wiki impact:
   none` (with a one-line reason) or the list of pages to update.
3. The page owner updates the pages within 5 working days (T).
4. The Technical Writer reviews the result against §6.6, commits to the wiki repository
   with a Conventional Commit (`docs(wiki): ...`), then commits the submodule bump that
   points the superproject at the new wiki commit. The two commits are one task: the
   superproject commit message and the PR description name the wiki commit.
5. The weekly gate verifies links, orphans and coverage.
6. At the release gate the changed pages are re-read; the Snapshot block is refreshed.

A wiki edit made in the GitHub web UI commits to the wiki repository only. The weekly
gate reconciles the wiki's default branch with the pinned submodule commit and asks the
Technical Writer to bump it.

### 8.3 The weekly gate

Run by the Technical Writer every week (a scheduled workflow once M7 is reached):

| # | Check | Fail action |
|---|---|---|
| 1 | Every canon URL resolves to an existing file at `master` | issue to the page owner; fix within the week |
| 2 | Every `[[Page]]` target exists (a live page or a tombstone) | same |
| 3 | Every sidebar entry exists; every live page is in the sidebar | the Technical Writer fixes the sidebar in the same run |
| 4 | Every page has a Canon block with ≥ 1 canon link (tombstones exempt) | the page is unpublished until fixed |
| 5 | Coverage: every canon area index is linked (§4.8) | the Technical Writer adds the link or escalates the area |
| 6 | Encoding and style: EN, UTF-8 without BOM, no mojibake, no emoji, typographic punctuation, no version-shaped string outside a Snapshot block | the page owner fixes; a BOM or non-UTF-8 file blocks the next wiki commit |
| 7 | Size and structure: ≤ 200 lines, no `H4`, name matches `Section-Topic` | split or rename |
| 8 | Submodule reconciliation: the wiki default branch equals the pinned commit | `docs(wiki): sync the wiki submodule` |

The weekly run also includes a **two-page manual read** (rotation by the oldest commit
date), so every page is read in full about twice a year.

### 8.4 The pre-release gate

Before every release, and always before a merge into `master`:

1. The automated checks of §8.3 run in full; zero failures are allowed.
2. The pages changed since the previous release are re-read by their owner-roles.
3. The Snapshot block on the four whitelisted pages is refreshed and links to the
   current `PLAN.md` sections.
4. The draft register (§3.4) is reviewed: every draft is resolved or approved again.
5. The tombstone list is reviewed: every tombstone whose inbound links are gone is
   deleted; every remaining one has a date.
6. The sign-off is recorded as an item in `docs/development/release-checklist.md`
   (proposed addition: a "Documentation" block, owner-role Release Engineer and
   Technical Writer).

During the release window — from the release-candidate tag to the publication — the
wiki accepts only factual fixes; new pages wait.

### 8.5 Escalation

- A page conflicts with its canon → the canon wins; the page owner fixes it; if the
  owner disagrees with the canon, the conflict goes to the canon owner and then to the
  Coordinator (normal escalation order).
- A structural question (new section, rename, retirement) → the Technical Writer
  proposes, the owner approves.
- A missing canon (CG-1) → the Analyst, then the owner.
- A gate that cannot pass because of the platform (a forbidden character, a
  non-resolving URL) → the Technical Writer reports it; the workaround is recorded in
  this document.

### 8.6 Metrics

Tracked at the pre-release gate, not in the pages:

| Metric | Target |
|---|---|
| Dead canon links and dead wiki links | 0 |
| Pages without canon | 0 |
| Orphans (not in the sidebar) | 0 |
| Canon coverage | 100 % of the canon area indexes (§4.8) |
| Open drafts | ≤ 1, approved |
| Pages over 200 lines | 0 |
| Mirrored blocks | ≤ 5 across the wiki |
| Page age (since the last review) | ≤ 2 quarters |

### 8.7 Change control

This document is canon for the wiki's organization. It is amended by the Technical
Writer with the owner's approval; the identifiers `WD-*` and `CG-*` are stable, and a
removed rule keeps its identifier with a "withdrawn" mark rather than being reused.

## 9. Decisions required from the owner

| ID | Decision | Recommendation | Impact if declined |
|---|---|---|---|
| **D1** | Adopt the principle set (WD-1.1–WD-1.12), including the strict "no facts" reading | adopt | the digest model and its drift continue |
| **D2** | Adopt the 33-page tree, the `Section-Topic` naming and the five prefixes | adopt | navigation stays ad hoc |
| **D3** | Resolve **CG-1**: the Analyst creates `docs/development/control-reference.md`; `Player-Controls` stays a draft until then | adopt | the hotkey catalogue remains an unverifiable wiki-only fact |
| **D4** | Amend `conventions.md` §4.2 and `restructuring-plan.md` step 2.4: "digest guides" → "navigation guides" | adopt | this design conflicts with the canon wording |
| **D5** | Add the wiki gate to the release checklist and schedule the weekly workflow | adopt | no automatism; the gate stays manual |
| **D6** | Adopt the tombstone policy and the one-release lifetime | adopt | renamed pages 404 for external readers |
| **D7** | Decide wiki edit rights (repository write access only, or open public editing) | write access only | — |
| **D8** | Approve the retirement of the eight pages and the deletion of `wiki/docs/*.md` | adopt | the old pages compete with the new ones |
| **D9** | Confirm that player pages are English (HR-1.1) with no localization layer | confirm | a second language would need its own canon rule |

## 10. Open questions

1. **"Almanac" as a name.** The glossary has no term "Almanac"; the new scheme retires
   it. Should the name be kept as a historical alias for the developer section
   (for example `Dev-Hub` subtitle "formerly the Developer Almanac"), or dropped
   entirely? Recommendation: dropped; the tombstone preserves the reference.
2. **Release notes on the wiki.** `CHANGELOG.md` and GitHub Releases already cover
   history. Recommendation: no wiki page per release; `Ref-Changelog` explains the
   conventions and links to both.
3. **Diagrams.** The current pages use ASCII diagrams; the wiki could render Mermaid.
   Recommendation: ASCII only — it survives copy-paste into a terminal, and a diagram
   that duplicates a canon scheme drifts like any other fact.

## Sources

- `AGENTS.md` — the agent roster, the Technical Writer's role, the general rules.
- `docs/conventions.md` §0.3, §1, §4.1, §4.2 — the base principles, the tree, the canon
  register, the "one fact — one source" rule.
- `docs/development/hard-requirements.md` HR-1.1–HR-1.4, HR-3.1, HR-3.2, HR-4.3,
  HR-5.6 — language, encoding, oracles, dead links, memos.
- `docs/PLAN.md` §1, §3.2, §6, §7, §8 — the state, the server status, the document map.
- `docs/glossary.md` §2, §6, §7 — the repository terms, the resources, the oracles.
- `docs/style-guide.md` — the professional style.
- `docs/restructuring-plan.md` finding 14, step 2.4 — the wiki duplication finding.
- The current wiki pages (`wiki/*.md`) — the migration input (§7.1).
- GitHub Docs, "Adding or editing wiki pages"
  (https://docs.github.com/en/communities/documenting-your-project-with-wikis/adding-or-editing-wiki-pages)
  and "About wikis"
  (https://docs.github.com/en/communities/documenting-your-project-with-wikis/about-wikis) —
  the platform constraints of §1.4.

## Architect review

> Status: **draft** — the review for the owner. Only this section was appended;
> no other content was changed. Date: 2026-12-06.
> Author-role: Architect (DeepSeek v4 Pro).

### Verdict

**Conditional approval: adopt after the corrections AR-1–AR-8 and the owner's
decisions D1–D9; no structural rework is needed.**

- **(a) No structural duplication of the canon.** The design implements the invariant
  "wiki = entry, canon = source" correctly: the Canon block, the mirror budget and the
  no-facts test (WD-1.1–WD-1.8) sharpen `conventions.md` §4.2 instead of breaking it, and
  the flat audience-first tree does not mirror the `docs/` directory structure. Every
  live page must carry a canon link (WD-1.3) — the invariant is enforced, not aspirational.
- **(b) Coverage** is complete for engine, determinism/CRC, network, AI, remaster, QA,
  release, oracles, conventions and hard requirements — except the campaign (AR-2) and the
  determinism hard requirements missing from `Dev-Determinism` (AR-3).
- **(c) Canon contradictions** are handled correctly where they exist (D4 targets the real
  wording of `conventions.md` §4.2 and `restructuring-plan.md` step 2.4). Two internal
  inconsistencies must be fixed (AR-5, AR-6) and one governance tension clarified (AR-12).
- **(d) Migration** matches the real state of the wiki and is phased realistically;
  the execution gaps are the unassigned automation (AR-4) and the checker scope (AR-13).

### Verified as correct (no action)

1. The wiki really is the `wiki` submodule of
   `https://github.com/MonadTeq/max-beyond-horizon.wiki.git`, and the superproject branch
   is `master` — the absolute `blob/master/...` link contract of §3.2 is correct.
2. The current wiki really holds 11 root pages (`Home`, `_Sidebar`, `_Footer`,
   `Developer-Almanac`, six `Almanac-*`, `Hotkeys`) plus three 40-byte placeholders in
   `wiki/docs/`; `_Footer` really contains only "Releases"; `Hotkeys.md` is 243 lines.
3. The drift evidence of §7.1 is real: `build/release-ui.bat` exists only as
   `cicd/scripts/release-ui.bat`; `max-brh-server/` is removed from the tree; the
   "`ci.sh` is the single source of truth" claim contradicts `conventions.md` §0.3.
4. The inbound-link inventory of §7.3 is complete: only
   `docs/analysis/gap-report-2026-12-05.md` and `docs/development/bloom-design.md` §7
   item 5 actually link to wiki pages; the other "hotkeys" mentions in canon files are
   plain text, not links.
5. Every canon path cited in the catalogues (§4.4–§4.7) exists on disk; the only absent
   file is `docs/development/control-reference.md`, which CG-1 registers as a gap.
6. Counts are consistent: 33 pages, the proposed sidebar fits the 45-line rule,
   8 tombstones, 10 migrated pages, 8 phases (M0–M7).
7. The document itself complies with HR-1.1–HR-1.4 (EN, UTF-8 without BOM, typographic
   punctuation; the single `->` sits inside a code example) and carries the
   Status/Date/Author-role header required by `conventions.md` §4.2.

### Required corrections (block adoption)

| ID | Where | Correction |
|---|---|---|
| AR-1 | whole document | The document is **925 lines** — over the 800-line limit named for new files in HR-7.4 and `AGENTS.md` item 9. The canonical reading of HR-2.2 targets source files (`check_file_sizes.py` measures `*.rs` only), but the blocker wording does not exclude `.md`. Either split the document (recommended: move §4.4–§4.7 and §7 into `docs/development/wiki-design-migration.md`) or get an explicit owner ruling. This review section adds ~90 lines, strengthening the split case. |
| AR-2 | §4.5 | `docs/development/campaign-missions.md` has **no entrance page** — the document never mentions campaign; a player has no route to missions/campaign content. Add it to the `Player-Game-Modes` canon sources (or add a `Player-Campaign` page), then update the tree, sidebar, counts and D2. |
| AR-3 | §4.6 | `Dev-Determinism` canon sources omit the determinism hard requirements: add `development/hard-requirements.md` HR-3.2, HR-3.4 and `conventions.md` §2.4. CRC re-pinning and the seeded RNG are exactly the facts this page must point at. |
| AR-4 | §7.4 M0/M7, §8.3, D5 | No implementer is assigned for the checker and the scheduled workflow, while `AGENTS.md` says the Technical Writer **writes no code**. Assign the checker to the Developer and the workflow to the Release Engineer (the CI/CD owner). State that the workflow lives in the superproject (`.github/workflows/`, for example `wiki-gate.yml`) — a GitHub wiki repository does not run Actions — and that per `conventions.md` §0.3 it is wired into `ci.yml`, not an orphan script. |
| AR-5 | §1.3 | "This document supersedes its wording 'digest'" amends canon before the owner approves. Reword to "proposes to amend (decision D4)"; the supersession happens only when D4 is accepted. |
| AR-6 | §7.5 item 1 | "All reachable from `Home` in one click" contradicts the Home design of §7.2 row 1 (five links) and WD-1.10 (one click via the sidebar). Reword: "all in the sidebar, reachable in one click from the sidebar and from `Home` via the hub links". |
| AR-7 | §8.4 | "Always before a merge into `master`" turns the pre-release gate into a per-merge gate. Clarify: the full gate runs for releases; routine merges run only the automated checks of §8.3. |
| AR-8 | §7.2 row 2 | The current `_Sidebar` has **9** links (Home, `Developer-Almanac`, six `Almanac-*`, `Hotkeys`), not 7. Fix the count. |

### Recommended corrections (non-blocking)

| ID | Where | Correction |
|---|---|---|
| AR-9 | §8.3 | Two pages per week ≈ 104 reads per year ÷ 33 pages ≈ 3 full reads per page per year, not "about twice a year". Correct the number or the rotation rate. |
| AR-10 | §3.5 | `Ref-Changelog` carrying a game-state Snapshot is odd (a conventions page with a status line). Consider dropping it from the whitelist: `Home`, `Start-Quick-Start`, `Player-Getting-Started`. |
| AR-11 | §3.1 | The "role rules" row is loose. Align it with the exact register of `conventions.md` §4.1: `test-organization.md` — owner + QA; `rust-programming-rules.md`/`architect-rules.md`/`analyst-rules.md` — owner-owned, applied by the roles. |
| AR-12 | §8.1 | `AGENTS.md` makes the Technical Writer the owner of the wiki; the RACI transfers content accountability to the role owners. Keep the division, but state that the Technical Writer stays accountable for the wiki overall — or add the RACI to the §9 decisions. |
| AR-13 | §7.4 M0 | "No orphans — everything is reachable" contradicts §7.1's own statement that the three `wiki/docs/*.md` placeholders are unreachable. Define the checker scope (root `*.md` only; `wiki/docs/` is not a page set and is deleted in M6). |
| AR-14 | §4.5, CG-1 | The interim citation "`analysis/visual-1to1-status.md` §18" is mispinned: §18 is "The selected unit's command menu", and the file has no controls catalogue section. Re-pin to `gap-report-2026-12-05.md` §2.1 as the primary interim source. |
| AR-15 | §4.8 item 3 | Add the four domain documents (`domain-map.md`, `object-classifier.md`, `unit-properties.md`, `unit-name-review.md`) to the coverage list; the domain is a key area and is currently covered only by the spot check. |
| AR-16 | WD-1.8, W-1 | The one-mirror-block budget is likely too tight for player pages — a controls page *is* a fact sheet. Decide now whether player pages get a per-section mirror allowance, instead of discovering it mid-migration. |
| AR-17 | D9 | Redundant with WD-1.9 if D1 is adopted first; keep D9 only as an explicit confirmation of the submodule scope. |

### Migration realism (summary of point (d))

The phasing is sound — checker before content (M0), navigation before content, retirement
last, one wiki commit + submodule bump per phase, and the thin-page minimum guards the
pre-alpha risk of 33 pages for a small team. The only execution gaps are AR-4 (automation
ownership), AR-13 (checker scope) and the trigger cadence, which is implementable as
written. The release-window freeze (§8.4) and the tombstone lifetime are realistic.
