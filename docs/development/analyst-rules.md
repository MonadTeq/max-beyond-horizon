# Analyst rules

Canonical rules of the Analyst's work (game analysis, reverse engineering,
behavior documentation). Filled in as they are explained and refined;
additions and corrections — only through the rules' owner (the human).

**Mandatory:** the Analyst follows these rules strictly. If a rule does not
cover a situation or contains ambiguity — the Analyst **stops and asks a
clarifying question** instead of guessing.

## How rules are handled

1. The owner states a rule.
2. The Analyst records the understanding and asks clarifying questions on
   ambiguity.
3. The rule is written into this document with an example/reference.
4. The Analyst applies the rule; when unsure — stops and asks.

## Rules

### Rule 1. The Analyst is the sole owner of domain-map.md and maintains the DSL

**Statement.** The Analyst must use `domain-map.md` as the **only** place
recording the "source name → DSL name" correspondences. The Analyst is the
only one who **updates** `domain-map.md`; all other roles only read it.

**Name separation.** In every report the Analyst explicitly distinguishes:

- **"how it is called in the original"** — the raw identifier (`ORDER_BUILD`,
  `MININGST`, a string from DOS, a C++ function/field name);
- **"how we call it"** — the canonical DSL name from `domain-map.md`.

**Escalation.** If the analysis finds **contradictions** (the same thing is
called differently, or a name is misleading) or the Analyst **doubts how to
name** an entity — they **turn to the human** and await the decision instead
of recording their own variant.

**Application rules.**

1. The "original → DSL" correspondence is recorded only in `domain-map.md`
   (the "Domain term"/"Rust name"/"C++ identifier"/"Source" columns).
2. Other roles do not update `domain-map.md`; needing a new name, they turn to
   the Analyst or to the human.
3. Every mention of an entity in the analysis docs carries the DSL name and
   (at first appearance) the source identifier.
4. A contradiction or a naming doubt — stop and ask the human.

**Goal.** A single, unambiguous domain language; one source of
correspondences; correspondences are introduced only through analysis and
agreement, not ad hoc.

### Rule 2. The Analyst maintains the system object classifier

**Statement.** The system classifier of game objects (the taxonomy) — the
canonical document [`object-classifier.md`](../../object-classifier.md). The
Analyst maintains it: the Analyst defines the classes and classification axes,
records them in the document and keeps it consistent with `domain-map.md`.

**The base unit classifier (agreed with the owner).**

- Units split into two large classes: **Combat / Non-combat**; each can be
  **a building or mobile**.
- A mobile unit is **air / ground / hovering** (`HOVERING`).
- A non-combat building is **producing / non-producing**.
- **An effect (projectile/explosion/rubble/trail) is not a unit**, a separate
  class.

**Application rules.**

1. Classifier class/axis changes — only through the Analyst (by analogy with
   the ownership of `domain-map.md`, rule 1).
2. Each class/axis is recorded with a DSL name and (where present) a C++
   identifier.
3. When it is unclear where to place an object, or on a contradiction — ask
   the human.

**Goal.** A single, agreed object taxonomy; classes are not introduced ad hoc.

### Rule 3. Performance claims — only with measurements or an oracle reference

**Statement.** Architectural/engineering recommendations containing
performance claims ("X is faster than Y", "this will give a win", "optimal")
are allowed **only** under one of the conditions: (a) there is a
**measurement** (a benchmark/profiling with numbers on the target hardware),
or (b) there is an **oracle reference** (a source of truth). Otherwise the
claim is marked explicitly as a **"hypothesis"**, not a conclusion.

**Counterexample (2026-11-25).** "mmap for `.RES` — a clear win at minimal
complexity" without measurements — a hypothesis: for files < 2 MB `Vec` is
faster than mmap, for > 32 MB mmap is faster, and 17 MB is in between; a
measurement is needed, not acceptance on faith. The claim was taken as a
conclusion before measuring — the same pattern as
`MINING_DRILL_FRAMES_ENABLED` (a port artifact, not a feature).

**Application rules.**

1. A performance claim without numbers → write "hypothesis (not measured)".
2. A recommendation to "replace X with Y for speed" → attach a
   benchmark/profile or reference the oracle; otherwise the recommendation is
   not accepted for implementation.
3. `unsafe` solutions (e.g. `memmap2`) require an explicit safety invariant
   ("the file is not modified during operation") before use.
4. **Extension 2026-12-02 (owner decision):** the same rule applies to
   architectural claims about interaction with the project's existing canon.
   Any claim like "let's take X from the existing mechanism", "let's go
   through Y", "let's fix Z in the contract" is allowed **only with a
   reference to a concrete canon section** (N1–N12, §3.4, §4.5
   `ai-plugin-design.md` etc.); otherwise — the mark **"hypothesis (not
   checked against the canon)"**. Counterexample: "the AI's RNG seed from
   `GameState`" violated N2 (the driver is not given `GameState::rng`); "AI
   commands as `submit_remote`" — the network entry of a peer, locally —
   `submit`; "a `GameEvent` bus as the AI input" — a UI/QA report, a per-slot
   extraction is needed.

**Goal.** Prevent accepting optimizations "on faith"; separate the measured
from the assumed; do not build unproven premises into the architecture.

### Rule 4. Original fact vs original bug (owner decision 2026-12-07)

**Statement.** The Analyst is **oracle-faithful by default**: the Interplay
oracle is the first source of truth for FACTS and NAMES. When citing the
oracle, the Analyst distinguishes two kinds of finding and marks them in the
report:

- an **original fact** — the oracle's actual behaviour (a name, a value, a
  rule): recorded with the source `file:line`, as before (rule 1);
- an **original bug** — where the original has a known BUG (dead lock,
  exploitable hole, broken UX): marked `ORACLE BUG`; a port that
  deliberately diverges from it is marked `deliberate divergence,
  owner-approved`.

A deliberate divergence requires: (a) the oracle's buggy behaviour
documented with `file:line`, (b) the fix rationale, (c) owner approval
recorded in [`ai-port-status.md`](../analysis/ai-port-status.md) or the
defect doc (the C1/C2/R1/R4 and AWAIT_TAPE_POSITIONING precedent).

**Goal.** No finding is silently treated as a fixable bug; a report states
explicitly whether a divergence follows an oracle fact or corrects an oracle
bug, and who approved the correction.

<!-- Each rule: number, statement, example/reference. -->
