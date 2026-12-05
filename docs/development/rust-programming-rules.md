# Rust programming rules

Canonical rules of the game's Rust implementation. Filled in as they are
explained and refined; additions and corrections — only through the rules'
owner (the human).

**Mandatory:** the programmer agent follows these rules strictly. If a rule
does not cover a situation or contains ambiguity — the agent **stops and asks
a clarifying question** instead of guessing.

## How rules are handled

1. The owner states a rule.
2. The agent records the understanding and asks clarifying questions on
   ambiguity.
3. The rule is written into this document with an example/code reference.
4. The programmer applies the rule; when unsure — stops and asks.

## Rules

### Rule 1. Clean Rust architecture: enum for classification, behavioral traits for behavior

**Statement.** The architecture and code follow the Rust community standards.
"Is-a" inheritance (as in C#/Java) is **not used**; instead — data composition
("has-a") and behavioral traits ("can-do"). Classification — via **`enum`**;
behavior — via **behavioral `trait`s with methods** (`CanMove`, `CanAttack`,
`CanBuild`).

**Marker traits without implementations are NOT used** (owner decision,
variant C): for a closed `enum` set (the 93 `UnitType` variants) the
classification is carried by the `enum` (the single source of truth), not by
marker traits — `impl Combat for UnitType` would mean "combat" for all 93 and
would be dead code. A category check — via `match`/`matches!` over the enum
value (`CombatRole::classify`).

**Coordination with bit-for-bit parity (refined by the owner).** Bit flags
compatible with C++ (`MOBILE_AIR_UNIT`, `MOBILE_LAND_UNIT`, `STATIONARY`,
`GROUND_COVER`, `CONNECTOR_UNIT`, `HOVERING` etc.) stay **only** in the
serializable state (snapshot/CRC) for the bit-for-bit parity with the oracle.
Above them a **type-safe layer** is built: the classifying `enum`s
(`CombatRole`, `Mobility`, `Environment`, `CargoKind`) as a "view" on these
flags. Logic and behavior are written via enum methods and behavioral traits,
and **not** via direct bit checks.

**Application rules.**

1. An entity is classified by `enum` (e.g. `UnitType`, `Order`, `OrderState`),
   not by string flags and not by a class hierarchy.
2. Behavior — behavioral `trait`s with methods (`CanMove`, `CanAttack`,
   `CanBuild`); generic code constraints use these traits
   (`fn f<T: CanMove>(…)`), not category markers.
3. Category membership is checked via `match`/`matches!` over the enum value,
   not via a trait bound.
4. State affecting determinism (the C++ flags) is stored as data and
   serialized bit-for-bit; the type-safe view is a separate layer above it.
5. Behavior checks in logic — via traits/methods, not via
   `if flags & MOBILE_AIR_UNIT != 0`.

**Goal.** Light, readable, maintainable and, most importantly, testable code:
`enum` closes the classification, behavioral traits close the generalizations;
no dead code and no unnecessary wrappers.

### Rule 2. A clean solution instead of copying the oracle's unclean code

**Statement.** If the direct (head-on) solution of a task forces porting
unclean or buggy code from the oracles (the Klei Oracle or the Interplay
Oracle), the task is solved anew — **in clean code and our architecture**.
Copying unclean code together with its bugs is not allowed. Code quality
compromises are not accepted; haste is not allowed.

**The boundary (refined by the owner).**

- A clean solution **preserves the observable behavior 1:1** with the
  Interplay Oracle (the original game): game mechanics, visuals and
  determinism (snapshot/CRC) are compatible with the original. The Klei
  Oracle's "own inventions" (deviations from the original) are **not ported**.
- Only the **internal structure** changes: how the task is implemented in
  code, not what it does.
- Known **Interplay behavior bugs** are fixed **separately**, within goal 3.1
  ("Fixing the original's known bugs"), with an explicit mark of the
  divergence and updated CRC/sim-vector references. A clean refactor must not
  change behavior.

**Application.**

1. First study how the task is solved in the Klei Oracle
   (structure/names/logic), then cross-check the actual behavior with the
   Interplay Oracle.
2. If the head-on port reproduces an unclean structure or bugs — design a
   clean solution in our architecture (enum + traits, composition, no bit
   branching in logic — rule 1).
3. Cross-check the observable behavior and determinism with the oracle; a
   behavior divergence without an owner decision is not allowed.
4. Do not fix an original behavior bug "in passing"; file it as a separate
   task under goal 3.1.

**Goal.** Do not port someone else's unclean code and its defects into the
project; at the same time, parity with the original is preserved as an
external, observable property.

### Rule 3. Oracle priority and the mismatch resolution order

**Statement.** The truth about the game's behavior — the **Interplay Oracle**
(the original M.A.X. + the disassembler: `origins/max-original/` +
`origins/max-original-dasm/`). The **Klei Oracle** (the M.A.X. Port C++ port:
`origins/max-cpp-port/`) is a secondary reference for structure, names and logic, but
often contains "own inventions" — deviations from the original. A mismatch
between them is resolved in favor of the Interplay Oracle.

**Priority order.** Interplay Oracle → Klei Oracle → human.

**The procedure on mismatch.**

1. Record the mismatch "Klei Oracle ↔ Interplay Oracle".
2. Verify the actual behavior against the Interplay Oracle (the original +
   disassembler, RE).
3. Interplay is unambiguous → truth = Interplay; the Klei deviation is marked
   "a Klei own invention" and is **not ported** (even if it is "more
   convenient").
4. Interplay is ambiguous or the data is scarce → **ask the human**, await the
   decision; choosing an interpretation single-handedly is not allowed.

**Application.** Do not guess ambiguous behavior; stop and follow the
procedure. The human's decision is recorded in the documentation (a rule or a
task note) so it is not asked again.

### Rule 4. Separation of the presentation and application layers

**Statement.** The presentation layer and the application-logic layer are
separated strictly. **The application layer never depends on the presentation
layer.** This is the strictest rule; violating it is not allowed under any
conditions.

**The crate mapping.**

- The application layer (does not depend on presentation): `max_core` (the
  deterministic simulation, pure functions without I/O), `max_net`
  (protocols), `max_assets` (resource formats).
- The presentation layer (depends on the application layer, never the
  reverse): `max_render` (drawing), `max_app` (UI/loop/orchestration).

**Application rules.**

1. Dependencies point one way: presentation → application layer; the reverse
   dependency is forbidden.
2. The application layer contains no references to `max_render`/`max_app`,
   imports no presentation types/code.
3. The data the presentation needs is provided by the application layer
   through pure data/events, not through upward calls.
4. Any change introducing an application-layer dependency on presentation is a
   bug and is fixed immediately.

**Goal.** The application logic stays independent, deterministic and testable
without GUI/drawing; the presentation can be replaced without touching the
logic.

### Rule 5. Strict layering: UI → Application → Infrastructure

**Statement.** Development follows a strict three-layer structure with
dependencies **only downward**:

```
UI  →  Application  →  Infrastructure
```

A higher layer depends on the lower layers; the reverse dependency is
forbidden.

**The crate mapping.**

- **UI (presentation):** `max_app` (loop/UI/orchestration), `max_render`
  (drawing).
- **Application (application logic):** `max_core` (the deterministic
  simulation).
- **Infrastructure (foundation):** `max_net` (network transport/protocol),
  `max_assets` (resource formats).

**Application rules.**

1. `max_app`/`max_render` depend on `max_core`, `max_net`, `max_assets`; never
   the reverse.
2. `max_core` depends on Infrastructure (`max_assets`/`max_net`) if required,
   and **never** on UI (rule 4).
3. `max_net`/`max_assets` do not depend on the higher layers (UI/Application)
   and on each other without necessity.
4. New code goes into the layer it belongs to; a dependency across a boundary
   upward is a bug and is fixed immediately.

**Goal.** One directed dependency graph: each layer is tested and replaced
independently; the UI can change without touching Application and
Infrastructure.

### Rule 6. The domain language (DSL) and tracing to the oracle

**Statement.** The names of code objects form a single domain language (DSL)
used by analysts, designers, programmers and architects. Public names are
idiomatic and domain-pure. Tracing to the oracles is done **systematically,
but not through the name**:

1. **A technical comment in code** — a doc comment on each entity ported from
   C++: `/// C++: <our entity> ↔ <C++ identifier>, <file>:<line>.` (e.g.
   `Order::Build ↔ ORDER_BUILD, units_manager.cpp:2875`).
2. **The canonical `domain-map.md` table** — the "domain term → Rust name →
   C++ identifier → source → note" correspondence.

**Tracing priority — medium (owner decision):** the name stays clean (rules
1–2); tracing is mandatory and verifiable, but it lives in the comment and the
table, not in the name.

**Application rules.**

1. The public DSL uses idiomatic domain names (not C++ abbreviations and not
   `UnitInfo`/`ORDER_BUILD` names as Rust names).
2. Each entity corresponding to C++ carries a doc comment with the C++
   reference; a missing reference is a flaw.
3. `domain-map.md` is extended whenever a new entity is introduced; the table
   is the source for cross-checks and for all roles.
4. Tags/strings from the game resources (`MININGST`, `POWGEN`, …) are data
   (file compatibility), not type names; in code they are enum values
   (`UnitType::MiningStation` with `fn tag()` → `"MININGST"`).

**Goal.** One domain language for all roles; code cleanliness (rules 1–2); the
trace to the oracle is not lost.

### Rule 7. Names — per the Rust standards to the maximum

**Statement.** Code object names follow the official Rust conventions (RFC
0430, rustfmt, clippy) to the maximum, without custom styles.

**Conventions.**

- Types, enums, traits, enum variants — `UpperCamelCase` (`Unit`,
  `UnitType::MiningStation`, `Order::Build`, `AirUnit`).
- Functions, methods, variables, fields, modules — `snake_case`
  (`build_time`, `grid_x`, `process_order_build`).
- Constants and statics — `SCREAMING_SNAKE_CASE` (`MAX_PORT_RANGE`,
  `AI_SAFE_ENEMY_DISTANCE`).
- Marker traits — a noun/adjective without `Is`/`Has` prefixes (`AirUnit`,
  `Stationary`, `Hovering`), modeled on `Copy`/`Send`/`Sync`; behavioral
  traits — modeled on std (`Display`, `Iterator`, `IntoIterator`) or a verbal
  ability without a systematic prefix.

**Tooling.** The code must pass:

- `cargo fmt --check` — no formatting changes;
- `cargo clippy` — no warnings (the default lint set).

**Application.** The names in the public DSL and in `domain-map.md` are the
same as in code (one form for all roles); C++ names are fixed only in the
"C++" column and in doc comments (rule 6).

**Comments (a rule for all agents).** Comments in code and scripts are
**strictly in English**: `//`, `///`, `/* */`, doc comments, and also comments
in `.sh`/`.ps1`/`.bat`/`.py` and configuration files. Project documentation
(`*.md`) — English, strictly UTF-8 without BOM (owner decision 2026-12-05).
See `AGENTS.md` (general rule 6).

### Rule 8. The developer consults the Analyst and the Architect

**Statement.** When writing code, on **serious doubts** the developer consults
the matching roles:

- **the Analyst** — on the domain language, names and the "original → DSL"
  correspondences (the Analyst owns `domain-map.md`, analyst rule 1);
- **the Architect** — on layers, boundaries and contexts (architect rule 1).

If the doubt remains after the consultation — escalation to the human (rule 3
for oracle disputes; architect rule 2 — by analogy for code).

**Application rules.**

1. A doubt about a **name/domain** → the Analyst; a doubt about a
   **layer/boundary** → the Architect.
2. Uncertainty is not "silenced" and not resolved by a silent choice.
3. The consultation result is recorded (in code as a doc comment, in
   `domain-map.md` or in the documentation) so it is not asked again.

**Goal.** Code questions are resolved in the right context: the domain — with
the Analyst, the architecture — with the Architect; no single-handed unsure
decisions.

<!-- Each rule: number, statement, example/reference. -->
