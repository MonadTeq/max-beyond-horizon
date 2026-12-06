# Wiki design — M.A.X. : Beyond Rust Horizon

> Status: **accepted** — the owner's decisions D1–D9 are recorded in §8.
> Date: 2026-12-06. Author-role: Technical Writer (DeepSeek v4 Flash);
> review — Architect (AR-1–AR-17, disposition at the end).
> Companion: [`wiki-design-migration.md`](wiki-design-migration.md) — the page
> catalogue, the migration phases M0–M7 and the gate procedures.
> Scope: the project Wiki (`wiki/`, the GitHub wiki submodule). The facts remain
> in the canon; this document fixes how the wiki points at them.

**Summary.** The wiki becomes a **managed entry point**: 33 pages in five sections
(Start, Player, Developer, Oracles, Reference), a `_Sidebar` **generated from the
page-name prefixes**, three hub pages and the page, hub and tombstone templates.
Every page carries a Canon block and links into `docs/`; no page restates a fact.
The ten existing pages are migrated in eight phases (M0–M7, migration document):
`Home` and `_Sidebar` are rewritten, `Hotkeys` becomes `Player-Controls`, the other
seven are split or retired. A single checker (written by the Developer, run in
`ci.yml` by the Release Engineer) enforces the link, sidebar, encoding, drift and
Snapshot rules; the release gate adds a human read-through.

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

`docs/conventions.md` §4.2 already fixes the rule "one fact — one source": the wiki
holds guides with links to the canon, not copies, and on a wiki/canon divergence the
wiki is fixed per the canon. This design **implements and sharpens** that rule: the
wiki moves from a retelling of facts to **navigation with links**, because a retelling
still duplicates values that drift (migration document §5).

`docs/restructuring-plan.md` step 2.4 (wiki deduplication: `Almanac-*` to the "guide
with links to the canon" mode) is the migration entry point. The old canon wording
called the wiki mode a "digest"; **decision D3** replaces it with "navigation", and the
wording is amended in `conventions.md` §4.2 and `restructuring-plan.md` step 2.4. Canon
ownership is unchanged: the canon keeps its owners, and this document points at it.

The wiki term is also **not** the simulation's CRC/state digest (`state_digest`,
`replay_digest`, `conventions.md` §2.4): `state_digest` is a value computed over the
canonical snapshot, while "digest" in the old wiki wording meant a retelling of facts.
D3 removes the collision; this document uses "navigation" for the wiki mode throughout.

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
| `_Sidebar.md` and `_Footer.md` are global, one pair for all pages | The sidebar is a complete map, not a per-section menu; it is generated from the page set, so a page change updates it without a hand edit |
| There are **no redirects** | A renamed page leaves a tombstone (WD-1.11) |
| Page links use `[[Label\|Page]]`; a page is a URL | Page names are stable public addresses; renames need the migration procedure |
| A wiki is indexed by search engines only under platform conditions (a repository of 500+ stars with public editing disabled) | Navigation must not rely on search; names must carry keywords |
| Anyone with write access to the repository can edit; public editing can be enabled separately | Edit rights are a process decision (D7) |

## 2. Principles

The identifiers `WD-1.x` are stable and citable in reviews and gates.

### WD-1.1 One canon

Facts live in `docs/`, `AGENTS.md`, `CHANGELOG.md` and the oracles. The wiki states
**where** a fact is, not **what** it is. A page that would duplicate a fact links to it
instead; if the link alone is not enough, the page explains the order and the reasoning,
not the values. Examples that stay in canon: enum variants, packet numbers, pin values,
field lists, function names, test counts, artifact names.

*Enforcement:* the Canon block (WD-1.3), the checker (§7.2) and review.

### WD-1.2 The wiki is a managed entry point

Three jobs only: orient, route, explain (§1.1). Content that is not one of the three
belongs to the canon. The test for a sentence: "if the canon changes, does this sentence
become false?" If yes, it is a fact — replace it with a link.

*Enforcement:* page review; the mirror budget (WD-1.8); the checker's drift rule (§7.2).

### WD-1.3 Mandatory canon link

Every live page carries a **Canon block** with at least one working link into the canon.
A page without it is not published; a page whose canon target disappears is a blocker
(the same severity as a dead link, `hard-requirements.md` HR-4.3). Hubs satisfy the rule
by linking the section's canonical index documents.

*Enforcement:* the checker, item 4 (§7.2).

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

*Enforcement:* the checker, item 4 (§7.2), and the release gate (migration §7.3).

### WD-1.8 Mirror budget

A page may be unusable without a command (quick start) or a short quotation (a rule).
A mirror is allowed under three conditions: verbatim, attributed to its canon source
with a visible line ("mirrored from `build.md` §Run; the canon wins"), and re-verified
at every gate. The budget is **one block per page**; player reference pages
(`Player-Controls`, `Player-Game-Modes`) may carry **one block per section, three per
page**, because a controls page is a fact sheet by nature (AR-16). Everything else is a
link.

*Enforcement:* the checker, item 6 (§7.2), and the review checklist (§6.6).

### WD-1.9 Language, encoding, style

English, UTF-8 without BOM, typographic `—`/`→`/`×`/`§`, no emoji, glossary terms, the
professional tone of `docs/style-guide.md`. The wiki is `*.md` inside the project, so
`hard-requirements.md` HR-1.1–HR-1.4 apply without exception; the CI language gate is
extended to the submodule (checker, item 3). The wiki is public: no tokens, API keys,
private paths or personal data; the configuration files are referenced, never quoted.

### WD-1.10 No orphans

The `_Sidebar` lists Home and every live page; only tombstones are omitted. A reader
reaches any page in one click; a hub page adds a curated reading order but is never the
only route. A page that is not in the sidebar fails the gate.

*Enforcement:* the sidebar is generated from the page set (§5.1); the checker item 2
fails on any difference.

### WD-1.11 Tombstones

A retired page leaves a one-line **tombstone** (title with the "(moved)" suffix, one
sentence, one link to the successor) for **one release cycle** (D4), because the
platform has no redirects and old bookmarks exist. Tombstones are exempt from WD-1.3
and WD-1.7, are not listed in the sidebar, and are removed on a scheduled date.

### WD-1.12 Small pages, scheduled review

A page is 60–200 lines. Pages are reviewed by trigger (a canon change) and on a
quarterly rotation; the page's git commit date is its age, and no "last updated" stamp
is written into the page (HR-5.6 forbids memos; a stamp is a memo).

## 3. Canon model and the link contract

### 3.1 Canon inventory

The complete register with owners is `docs/conventions.md` §4.1; `docs/PLAN.md` §6 maps
the areas to documents. The wiki treats the following as canon:

| Canon | What it governs | Canon owner |
|---|---|---|
| `AGENTS.md` | agents, roles, general rules | owner (human) |
| `docs/PLAN.md` | goals, state, roadmap, backlog | Coordinator |
| `docs/conventions.md` | the norm index | owner |
| `docs/glossary.md`, `docs/style-guide.md` | terms, style | owner + Technical Writer |
| `docs/domain-map.md`, `object-classifier.md`, `unit-properties.md`, `unit-name-review.md` | the domain | Analyst |
| `docs/development/hard-requirements.md` | non-negotiable requirements | owner (human) |
| `docs/development/test-organization.md` | test placement and channels | owner + QA |
| `docs/development/rust-programming-rules.md`, `architect-rules.md`, `analyst-rules.md` | role rules, applied by each role | owner (rules) |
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
| **M — mirror** | a command block or a one-sentence quotation needed for the page to work | WD-1.8 budget | `<!-- mirror: <path> §<n> -->` plus a visible attribution line |

A page is mostly N, some E, at most the mirror budget of M. If a draft page is mostly E
with dense facts, it is a canon document in the wrong place: propose it to the canon
owner instead.

### 3.4 Canon gaps

A page may be published without a complete canon only as a registered gap. The
register is maintained in this document.

| ID | Gap | Evidence | Resolution | Page status |
|---|---|---|---|---|
| **CG-1** | Player-visible controls and hotkeys have no consolidated canon document | `wiki/Hotkeys.md` is the only catalogue; the facts are scattered over `docs/analysis/gap-report-2026-12-05.md` §2.1 (the keyboard/control catalogue) and `docs/development/save-load.md` | The Analyst creates `docs/development/control-reference.md` (oracle citations per row); the catalogue moves there; the wiki keeps orientation only | `Player-Controls` is **draft** until the canon exists |
| **W-1** | Player-facing documentation has no canon layer of its own; player pages derive from developer-framed canon | The player pages of this design | Watch item, not blocking: player pages stay explanatory and link-heavy; if a player guide is ever needed, it is a new canon area, decided by the owner | Player pages are not blocked |

Rules for a draft page: it is registered here with an owner-role and a decision; it
carries a one-line `> Status: draft — canon gap CG-1` note; it is listed at the release
gate; more than one open draft at a release needs the owner's approval.

### 3.5 The Snapshot block

Allowed on exactly four pages: `Home`, `Dev-QA-and-CI`, `Dev-Release`, `Ref-Changelog`.
**Decision (AR-10, retained at the owner's request):** the whitelist is fixed at these
four pages, equals `SNAPSHOT_PAGES` in `cicd/scripts/check_wiki.py`, and every document
that repeats the list follows it. The earlier draft named `Start-Quick-Start` and
`Player-Getting-Started`; that draft is superseded and is not a second whitelist. Form:

```
> **Snapshot as of 0.1.28a** (2026-12-06): pre-alpha; single-player and hot-seat
> playable; network play through Horizon; the dedicated server is suspended.
> Canon: [PLAN §1](…/docs/PLAN.md) §1, [PLAN §3.2](…/docs/PLAN.md) §3.2.
```

It is refreshed at every release gate (migration §7.3), and it is the **only** place on
the wiki where a version number or a status word may appear.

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
│   ├── Player-Game-Modes          (campaign, stand-alone missions, hot-seat, network)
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
only in the names, the sidebar and the hubs. The campaign and the stand-alone missions
are covered by `Player-Game-Modes` (AR-2); they need no separate page while
`development/campaign-missions.md` is the canon entry.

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
| **R** | *release*: verified at the release gate (migration §7.3) |
| **Q** | *quarterly*: a full read by the page owner, on the quarterly rotation |

All pages also pass the automated checker in every weekly run (migration §7.2).

### 4.4 Coverage rule

The wiki is exhaustive in the **navigation** sense: every canon area has an entrance,
and every page points at canon. Exhaustiveness is measured on the **area indexes**, not
on every file — otherwise the pages turn into lists of links and the links themselves
become the drift.

The checker verifies:

1. every Canon-block link resolves to an existing file;
2. every page has at least one canon link;
3. every canon area index is linked by at least one page:
   `docs/architecture/README.md`, `docs/analysis/README.md`,
   `docs/development/README.md`, `docs/qa/README.md`, `qa/README.md`,
   `docs/PLAN.md`, `docs/conventions.md`, `docs/glossary.md`, `docs/style-guide.md`,
   `AGENTS.md`, `CHANGELOG.md`, and the four domain documents
   (`domain-map.md`, `object-classifier.md`, `unit-properties.md`,
   `unit-name-review.md`);
4. a document named in a Canon block exists and is the document that governs the claim
   (spot-checked at the pre-release read-through).

A new canon area (a new top-level directory or index document) is added to the list in
the same change that creates it, and the Technical Writer assigns its entrance page.

### 4.5 Size and split rules

- 60–200 lines per page; a page over 200 lines is split, not trimmed.
- At most 3 heading levels (`H1`, `H2`, `H3`); numbered `H2` sections (`## 1.`) so that a
  chat message can cite "`Dev-Network` §4".
- A table is allowed for navigation (page ↔ task, role ↔ path) or a short comparison;
  tables of values or formats belong to the canon.
- One page uses at most its mirror budget (WD-1.8).

## 5. Navigation

### 5.1 The sidebar is generated

`_Sidebar.md` is the complete map: Home, then every live page, grouped by section in
audience order. It is **generated from the page-name prefixes** by the checker/generator
(D1, §7.2) and is never edited by hand. The generator:

1. reads the root `*.md` files of the wiki repository (§7.2, item 7 — `wiki/docs/` is
   not a page set);
2. groups them by prefix in the fixed order Home → `Start-` → `Player-` → `Dev-` →
   `Oracle-` → `Ref-`, alphabetically inside a group; the group heading comes from the
   prefix (`Start-` → **Start**, `Dev-` → **Developer**, and so on);
3. takes the label from the page's H1 and falls back to the name with hyphens replaced
   by spaces; `Home` is the first entry with the fixed label `Home`;
4. skips `_Sidebar`, `_Footer` and tombstones (H1 ending in "(moved)");
5. writes the file deterministically, so a diff shows either a new page or a new title.

The order is the audience order; the narrative reading order lives in the hubs (§5.2),
not in the sidebar. A page is added to the sidebar by existing; a rename or a retirement
changes it through the generator in the same commit. The result fits the 45-line cap.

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

## By task
| I want to ... | Read ... |
|---|---|

## By role
| Role | Path |
|---|---|

## All pages in this section
- [[...|...]] — one line.

## See also
```

### 6.3 The tombstone skeleton

```
# <Old title> (moved)

This page moved to [[<New title>|<New-Page>]].
It stays only while inbound links exist; it is removed one release after
<the migration release>.
```

Tombstones are exempt from the Canon rule and from WD-1.7 (D4), are not in the sidebar,
and are listed in the migration table (`wiki-design-migration.md` §6).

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
  `wiki/assets/`, and names its source; ASCII is preferred (§9, open question 3).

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
4. At most one mirror block, attributed and marked (the player allowance of WD-1.8).
5. 60–200 lines; `H2` sections numbered; no `H4`.
6. Content pages: 3–6 FAQ entries, each ending in a canon link. A hub page carries the
   hub contract instead (§5.2).
7. 2–5 "see also" links with reasons, including one cross-section link.
8. EN, UTF-8 without BOM, typographic punctuation, no emoji, glossary terms.
9. The page is in the generated sidebar; no orphan; no dead link.
10. The name follows `Section-Topic`; the H1 is the human title.

## 7. Process and automation

### 7.1 Roles

| Activity | Technical Writer | Role owners | Coordinator | Owner |
|---|---|---|---|---|
| Page tree, names, Home, Footer | **R/A** | C | I | A (structure changes) |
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

The Technical Writer writes no code (`AGENTS.md`), so the automation is split (D5):
the **Developer** writes the checker and the sidebar generator; the **Release Engineer**
owns the CI wiring in `.github/workflows/ci.yml` (a `wiki-gate` job, also on the weekly
schedule; no orphan workflow). The Technical Writer owns the rules the checker enforces,
the page content and the wiki overall — the RACI rows for role owners delegate review,
not the wiki's accountability (AR-12).

### 7.2 The checker and the sidebar generator

One script, `cicd/scripts/check_wiki.py` (Developer), with `--write-sidebar`; it runs in
`ci.yml` (Release Engineer) and is the single mechanical gate. Its scope is the root
`*.md` files of the wiki repository; `wiki/docs/*.md` is not a page set and is deleted in
M6 (AR-13). The composition (D5):

| # | Check | Severity |
|---|---|---|
| 1 | Canon block present; at least one canon link; every canon URL resolves at `master` | failure |
| 2 | The sidebar equals the generated output (generated from the prefixes, §5.1); every live page listed; no tombstone listed | failure |
| 3 | EN and UTF-8 without BOM; no mojibake; typographic `—`/`→`/`×`/`§` outside code blocks; no emoji | failure |
| 4 | Drifting facts: version-, count-, date- and status-shaped strings outside the Snapshot blocks on the four whitelisted pages | warning on a PR; failure at the weekly and release gates |
| 5 | Snapshot block present on `Home`, `Dev-QA-and-CI`, `Dev-Release`, `Ref-Changelog` (decision AR-10; the implemented `SNAPSHOT_PAGES`); its date and version are the released ones | failure at the release gate |
| 6 | Structure: 60–200 lines, no `H4`, `Section-Topic` names, `[[...]]` targets exist, tombstones are one line and dated, no orphan | failure |
| 7 | Scope and submodule: only root `*.md`; the wiki default branch equals the pinned submodule commit (weekly run) | warning / failure at the release gate |

The checker writes a JSON report and a non-zero exit on failure. It never edits a page;
`--write-sidebar` edits only `_Sidebar.md`.

### 7.3 The change flow

1. A canon change is proposed or merged by its owner (normal canon process).
2. Every change that touches `docs/` carries a **wiki impact line** in the pull request
   body (or the commit body when there is no PR): `Wiki impact: <Page>, <Page>` or
   `Wiki impact: none` with a one-line reason. The rule is `conventions.md` §5.4; CI
   emits a **warning** when the line is absent — a nudge, not a blocker (D8).
3. The page owner updates the pages within 5 working days (T).
4. The Technical Writer reviews the result against §6.6, commits to the wiki repository
   with a Conventional Commit (`docs(wiki): ...`), then commits the submodule bump that
   points the superproject at the new wiki commit. The two commits are one task: the
   superproject commit message and the PR description name the wiki commit.
5. The checker verifies links, the generated sidebar and coverage.
6. At the release gate the changed pages are re-read; the Snapshot block is refreshed.

A wiki edit made in the GitHub web UI commits to the wiki repository only. The weekly
run reconciles the wiki's default branch with the pinned submodule commit and asks the
Technical Writer to bump it.

### 7.4 The gates

Two gates, both specified in `wiki-design-migration.md` §7:

- **Weekly** — the automated checker plus a two-page manual read: links, sidebar,
  encoding, drift, orphans and coverage.
- **Release** — the full checker, a re-read of the pages changed since the previous
  release, the Snapshot refresh, the draft register and the tombstones; recorded in
  `docs/development/release-checklist.md` (D6, migration §7.3).

Routine merges run only the automated checks; the full read-through is a release gate,
not a per-merge gate (AR-7).

### 7.5 Escalation

- A page conflicts with its canon → the canon wins; the page owner fixes it; if the
  owner disagrees with the canon, the conflict goes to the canon owner and then to the
  Coordinator (normal escalation order).
- A structural question (new section, rename, retirement) → the Technical Writer
  proposes, the owner approves.
- A missing canon (CG-1) → the Analyst, then the owner.
- A gate that cannot pass because of the platform (a forbidden character, a
  non-resolving URL) → the Technical Writer reports it; the workaround is recorded in
  this document.

### 7.6 Metrics

Tracked at the release gate, not in the pages:

| Metric | Target |
|---|---|
| Dead canon links and dead wiki links | 0 |
| Pages without canon | 0 |
| Orphans (not in the generated sidebar) | 0 |
| Canon coverage | 100 % of the canon area indexes (§4.4) |
| Open drafts | ≤ 1, approved |
| Pages over 200 lines | 0 |
| Mirrored blocks | ≤ 1 per page; ≤ 3 on `Player-Controls` and `Player-Game-Modes` |
| Page age (since the last review) | ≤ 2 quarters |

### 7.7 Change control

This document is canon for the wiki's organization. It is amended by the Technical
Writer with the owner's approval; the identifiers `WD-*` and `CG-*` are stable, and a
removed rule keeps its identifier with a "withdrawn" mark rather than being reused.

## 8. Owner decisions D1–D9

Decisions of 2026-12-06; all accepted. They are binding for this design and for the
migration document.

| ID | Decision | Effect in the documents |
|---|---|---|
| **D1** | The `_Sidebar` is **generated** from the page-name prefixes, never edited by hand | §5.1; checker item 2 (§7.2); migration §7.2 |
| **D2** | Adopt the 33-page tree, the `Section-Topic` naming and the five prefixes | §4.1–§4.2; the campaign is covered by `Player-Game-Modes` (AR-2) |
| **D3** | Term: the wiki "digest" (a retelling) → **"navigation"**; explicitly distinct from the CRC/state digest | §1.3; `conventions.md` §4.2; `restructuring-plan.md` step 2.4 |
| **D4** | Tombstones live **one release**, one line, **no Canon block** | WD-1.11; §6.3; migration §6 |
| **D5** | The checker is written by the Developer; the CI wiring by the Release Engineer; the checker composition is fixed | §7.1–§7.2; migration §7.2 |
| **D6** | A wiki gate is added to the release checklist: Snapshot refreshed, links live, tombstones reviewed | migration §7.3; `release-checklist.md` |
| **D7** | Wiki edit rights: repository write access only; public editing stays disabled | §1.4; process |
| **D8** | Every canon PR (`docs/`) states `Wiki impact: <pages>` or `none`; CI warns when absent | §7.3; `conventions.md` §5.4; `ci.yml` |
| **D9** | Split the design and the migration into two documents (AR-1) | this document; `wiki-design-migration.md` |

## 9. Open questions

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
- `docs/conventions.md` §0.3, §1, §2.4, §4.1, §4.2, §5.4 — the base principles, the
  tree, the determinism, the canon register, the "one fact — one source" rule, the wiki
  impact line.
- `docs/development/hard-requirements.md` HR-1.1–HR-1.4, HR-3.1, HR-3.2, HR-4.3,
  HR-5.6 — language, encoding, oracles, dead links, memos.
- `docs/PLAN.md` §1, §3.2, §6, §7, §8 — the state, the server status, the document map.
- `docs/glossary.md` §2, §6, §7 — the repository terms, the resources, the oracles.
- `docs/style-guide.md` — the professional style.
- `docs/restructuring-plan.md` finding 14, step 2.4 — the wiki duplication finding.
- `docs/development/campaign-missions.md` — the campaign and mission canon (AR-2).
- `docs/development/release-checklist.md` — the release gate (D6).
- `.github/workflows/ci.yml` — the checker wiring and the wiki impact warning (D5, D8).
- [`wiki-design-migration.md`](wiki-design-migration.md) — the catalogue, phases and
  gates.
- The current wiki pages (`wiki/*.md`) — the migration input.
- GitHub Docs, "Adding or editing wiki pages" and "About wikis" — the platform
  constraints of §1.4
  (https://docs.github.com/en/communities/documenting-your-project-with-wikis/adding-or-editing-wiki-pages,
  https://docs.github.com/en/communities/documenting-your-project-with-wikis/about-wikis).

## Architect review — disposition

The Architect's review (2026-12-06) is **conditionally approved** on AR-1–AR-8 and the
owner's decisions; all blocking corrections are now applied and verified.

**Verified, unchanged:** the `wiki` submodule/`master` contract, the current tree (11 root
pages and three placeholders), the drift evidence and the inbound-link inventory, every
canon path cited in the catalogue, and the counts (33 pages, 10 migrated, 8 tombstones,
M0–M7).

| AR | Correction | Disposition |
|---|---|---|
| AR-1 | The document exceeded 800 lines | **Resolved by D9**: split into this design and `wiki-design-migration.md`; both are within the limit |
| AR-2 | The campaign had no entrance | **Resolved**: `development/campaign-missions.md` is a canon source of `Player-Game-Modes` (§4.2; migration §2) |
| AR-3 | `Dev-Determinism` omitted the determinism hard requirements | **Resolved**: HR-3.2, HR-3.4 and `conventions.md` §2.4 added to its Canon block (migration §3) |
| AR-4 | No implementer for the checker and the workflow | **Resolved by D5**: Developer writes the checker, Release Engineer wires the `wiki-gate` job into `ci.yml` (§7.1–§7.2) |
| AR-5 | The text amended the canon before the owner's approval | **Resolved**: §1.3 records the amendment as decision D3 (accepted); the canon wording is amended in the same change |
| AR-6 | "reachable from `Home` in one click" contradicted the five-link Home | **Resolved**: acceptance criterion is "in the sidebar and reachable in one click from it; `Home` routes via the audience doors and five links" (migration §8) |
| AR-7 | The pre-release gate read as a per-merge gate | **Resolved**: §7.4 — routine merges run the automated checks only; the full gate is a release gate |
| AR-8 | The current `_Sidebar` was counted as 7 links | **Resolved**: it has **9** (Home, `Developer-Almanac`, six `Almanac-*`, `Hotkeys`); fixed in migration §6 |

**Recommended corrections:** AR-9 (arithmetic corrected to ~3 full reads per page per
year), AR-11 (role-rule rows aligned with `conventions.md` §4.1), AR-12 (Technical
Writer's overall accountability stated), AR-13 (checker scope is root `*.md` only),
AR-14 (CG-1 re-pinned to `gap-report-2026-12-05.md` §2.1), AR-15 (the four domain
documents added to coverage) and AR-16 (mirror allowance for player reference pages) are
applied. AR-10 is **retained at the owner's request**: the Snapshot block stays on four
pages. AR-17 no longer applies: the owner's D9 is the split decision.
