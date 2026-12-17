# AI crate structure — crates, dependency directions, memory and learning placement

> Status: **DRAFT architecture** (role: Architect, DeepSeek v4 Pro; 2026-12-17).
> Task: fix the crate layout for the AI, given the new event-driven memory
> (`docs/ai/ai-memory-architecture.md`). This document ratifies the current
> crate split (it is already the target) and pins where the three memories and
> the offline weight learning live, so no crate is added, split or merged
> without an owner decision.
>
> Canon: [`../ai-plugin-design.md`](../ai-plugin-design.md) (§3.2 layers, §4
> the contract, §5 the LLM path, §7 the roadmap, §9.5 fork 5),
> [`../../ai/ai-memory-architecture.md`](../../ai/ai-memory-architecture.md)
> (D1–D8), [`../../ai/strategic-layer-design.md`](../../ai/strategic-layer-design.md)
> (variant A), [`../../development/scripted-ai-training.md`](../../development/scripted-ai-training.md)
> (§4 the harness), the manifests
> `game-client/Cargo.toml`, `game-client/crates/{max_types,max_core,max_drivers,max_ai_llm}/Cargo.toml`.

## 0. Summary

The AI is **two AIs, deliberately** — the built-in port and the swappable
drivers — and the crate boundary is exactly that split:

| Concern | Crate | Layer | In snapshot/CRC |
|---|---|---|---|
| Built-in AI (the 1:1 port of `ai.cpp`) | `max_core` | Application / engine | **yes** (N1) |
| Driver contract, host, BT, strategic layer, memory | `max_drivers` | Application / injection | **no** (N2) |
| LLM adapter (a first-party driver) | `max_ai_llm` | Application / adapter | no |
| AI enums (`AiStrategy`, `Opponent`, …) | `max_types` | Infrastructure | part of it (data) |
| The host, the menu, the driver registry | `max_app` | Presentation / UI | no |

There are **no new crates** and no moves in the target: the memory lives on
`AiBlackboard` in `max_drivers` (as its own child modules), and the offline
weight learning is a **harness**, not a shipped crate — it emits `ValueWeights`
vectors that the profile tables absorb as static data.

## 1. Current state (verified against the code)

1. **`max_types`** (`game-client/crates/max_types/`) — Infrastructure, a leaf:
   `serde` only. It owns the domain enums the AI consumes — `AiStrategy`
   (0…9), `Opponent`/`OpponentType` (0…5), `CautionLevel`
   (`src/enums/teams.rs:92/227/246`) — plus `UnitType`, `TeamId`, `Point`, the
   protocol `Command` DTOs and `Victory`. Nothing in `max_types` knows an AI or
   a driver.

2. **`max_core`** (`game-client/crates/max_core/`) — the deterministic
   simulation; depends on `max_types` only. The AI here is the built-in port in
   `src/ai/` (`AiPlayer`, `TaskManager`, 49 `Task*` classes, `weight_tables`,
   `strategy`, `attack`, `build_orders`, `threat` heat/threat maps, `research`,
   `supplies`, `reminders`), whose `AiState` enters the game digest. Next to it
   are the three seams the drivers consume: `src/observer.rs` (+
   `observer/events.rs`) — `PlayerView` and `AiVisibleEvent`; `src/input.rs` +
   `order_build` — `Command` and the shared constructors; and the engine seam
   `SlotDriver { Builtin | External }` + `TurnEvent::Driver(team)`
   (`src/game.rs:398/427`). **The seam lives here, not in `max_drivers`**: it is
   an enum with no driver payload, the only thing `max_core` knows about
   external drivers.

3. **`max_drivers`** (`game-client/crates/max_drivers/`) — the injection layer;
   depends on `max_core` + `max_types`. It holds everything a driver is: the
   `PlayerDriver` trait and `DRIVER_API_VERSION` (`src/driver.rs:25/300`),
   `DriverHost`, `DriverManifest`, `filter_orders`, `DriverRng`/`driver_seed`,
   the event channel (`src/event/`), the `ScriptedDriver`, the reference BT
   (`src/bt/` — `AiBlackboard` at `blackboard.rs:221`, the tree, the
   heuristics, the strategy profiles) and the strategic layer
   (`src/strategy/` — `evaluate_strategy`, `score_strategies`, the hysteresis).
   All of it is slot-local driver state, outside the snapshot.

4. **`max_ai_llm`** (`game-client/crates/max_ai_llm/`) — the LLM adapter;
   depends on `max_core` + `max_types` + `max_drivers`. The prompt compactor,
   the OpenAI-compatible client, tool-call → `Command` validation, `LlmDriver`,
   the hybrid, the `CommandLog` replay. No async runtime, no TLS in the default
   build; HTTPS is the opt-in `tls` feature.

5. **`max_app`** — the host: `DriverHost` glue, `driver_by_id`, the menu, the
   `LocalPhase::DriverTurn` frame. Depends on every crate above (and on
   `max_net`/`max_assets`/`max_render`, which are out of AI scope).

The task brief groups `SlotDriver::External` under `max_drivers`; per the code
that is a `max_core` item (§1.2 above). Everything else in the brief is
confirmed in place.

## 2. Target structure — crates and dependency directions

The target **is** the current split, expressed as one acyclic graph. Arrows
read «depends on»; every edge points down toward Infrastructure:

```text
                    ┌──────────────────────────────────────────────────────┐
  PRESENTATION       │  max_app — the host: DriverHost glue, driver_by_id, │
  (UI / host)        │  LocalPhase::DriverTurn, the menu, reports, fallback│
                    └───────────────┬──────────────────────────────────────┘
                                    │  instantiates / configures / polls
                    ┌───────────────▼──────────────────────────────────────┐
  APPLICATION       │  max_ai_llm — the LLM adapter (optional, C0):        │
  (adapter)         │  LlmDriver, prompt, client, reply, hybrid, replay    │
                    └───────────────┬──────────────────────────────────────┘
                                    │  implements PlayerDriver (max_drivers)
                    ┌───────────────▼──────────────────────────────────────┐
  APPLICATION       │  max_drivers — the injection layer (outside the      │
  (injection)       │  simulation): PlayerDriver trait, DriverHost,        │
                    │  manifest, ownership, rng, event channel, BT +       │
                    │  AiBlackboard (+ memory), strategic layer, scripted  │
                    └───────────────┬──────────────────────────────────────┘
                                    │  PlayerView / AiVisibleEvent / Command
                    ┌───────────────▼──────────────────────────────────────┐
  APPLICATION       │  max_core — the deterministic simulation: built-in   │
  (engine)          │  AiPlayer (in-CRC), observer (PlayerView, events),   │
                    │  input (Command), the SlotDriver/TurnEvent seam      │
                    └───────────────┬──────────────────────────────────────┘
                                    │  domain enums + protocol DTOs
                    ┌───────────────▼──────────────────────────────────────┐
  INFRASTRUCTURE    │  max_types — AiStrategy / Opponent / CautionLevel,   │
  (leaf)            │  UnitType, TeamId, Point, the Command DTOs           │
                    └──────────────────────────────────────────────────────┘
```

### 2.1 Contents per crate (AI-relevant)

| Crate | What belongs | What must never appear |
|---|---|---|
| `max_types` | `AiStrategy`, `Opponent`, `CautionLevel`, the shared DTOs (`Command`, `Point`, `TeamId`, `UnitType`) | any AI decision logic, any driver type |
| `max_core` | `src/ai/*` (the built-in port, in-CRC); `observer` (`PlayerView`, `AiVisibleEvent`); `input`/`order_build` (`Command`); the `SlotDriver`/`TurnEvent::Driver` seam | the `PlayerDriver` trait, threads, I/O, HTTP, the driver's memory (`N9`) |
| `max_drivers` | `driver.rs` (trait + `DRIVER_API_VERSION`), `host.rs`, `manifest.rs`, `ownership.rs`, `rng.rs`, `event/`, `scripted.rs`, `bt/` (blackboard, tree, heuristics, profile), `strategy/` | `GameState` mutation, the built-in `AiPlayer`'s `AiState`, HTTP/TLS, the UI |
| `max_ai_llm` | `LlmDriver` + the prompt/client/reply/hybrid/replay pipeline | any simulation access, any dependency pulled into `max_drivers` |
| `max_app` | the host glue, the registry (`driver_by_id`), the menu, the fallback UI | any decision logic (it hosts, it does not decide) |

### 2.2 Where builtin, driver, memory and learning live

| Item | Crate | Module |
|---|---|---|
| Built-in `AiPlayer`, tasks, weight tables, threat maps | `max_core` | `src/ai/` |
| Driver contract, host, ownership, RNG, event channel | `max_drivers` | `src/{driver,host,manifest,ownership,rng,event}.rs` |
| Reference BT + `AiBlackboard` (`W`) | `max_drivers` | `src/bt/` |
| **`ThreatMemory` / `BasePlan` / `ValueWeights` + `ValueField`** | `max_drivers` | `src/bt/blackboard/{threat_memory,base_plan,value}.rs` (new child modules, `ai-memory-architecture.md` D1) |
| Default `ValueWeights` per strategy + the slot override | `max_drivers` | `src/bt/profile/` + `src/strategy/types.rs` (`StrategySettings`) |
| Strategic layer (`evaluate_strategy`, hysteresis) | `max_drivers` | `src/strategy/` |
| LLM adapter | `max_ai_llm` | `src/` |
| **Offline weight learning** | the training harness (not a shipped crate) | `max_drivers` dev-deps + `tests/` + `max_core/tests/support/phase5.rs`; reports in `qa/` |

## 3. Dependency rules — how cycles are impossible

1. **`max_core` never names a driver type.** The reverse edge the engine needs —
   «this slot is driven from outside» — is a **data enum** (`SlotDriver`) plus a
   `TurnEvent` variant, both without a driver payload. The `PlayerDriver` trait
   lives in `max_drivers` and references `max_core` types (`PlayerView`,
   `Command`, `TeamId`, `WinLossStatus`), so the compile-time edge is
   `max_drivers → max_core`, never the reverse. A cyclic
   `max_core ⇄ max_drivers` is therefore structurally impossible: there is no
   `use max_drivers` in `max_core`.
2. **The built-in AI is not a `PlayerDriver`.** `BUILTIN_DRIVER_ID` is a name
   (`max_drivers/src/driver.rs:30`), not a trait implementation; `AiPlayer`
   stays in `max_core` and is applied in-process (`ai-plugin-design.md` §9.5
   option (a)). This is what lets the engine own the built-in AI without
   depending on the driver crate.
3. **Adapters are leaves above the injection layer.** `max_ai_llm` (and any
   future plugin) depends on `max_drivers`; `max_drivers` never depends on a
   concrete adapter. Adapters do not know each other.
4. **The host is the only fan-in.** `max_app` depends on all AI crates and is
   depended on by none of them; it applies the ownership filter, the turn
   budget and the fallback ladder, so no driver reaches the engine or the UI
   itself.
5. **Infrastructure is the sink.** Every crate ends up depending on
   `max_types`; `max_types` depends on `serde` only. The invariant is checked by
   `cargo tree -p max_types` (already enforced for the existing graph).

## 4. Decisions

| № | Decision | Choice | Rationale |
|---|---|---|---|
| D1 | **Memory — separate crate or in `max_drivers`?** | In `max_drivers`, as `AiBlackboard` child modules | The three memories are slot-local driver state, `W` of the BT (`ai-memory-architecture.md` D1/D8: «no new crate»). Extracting them into their own crate would either pull `AiBlackboard` out of the driver (breaking the injection boundary) or make the new crate depend on `max_drivers` and re-entangle the blackboard — a cyclic/shared-state trap for no gain. The memory's only consumers (BT conditions/actions, the strategic layer) are already in `max_drivers`. |
| D2 | **Learning — separate crate or not?** | Not a crate: the harness + profile **data** | Offline learning is a process that emits `ValueWeights` vectors; the shipped driver reads the numbers as static table data (`ai-memory-architecture.md` §3.2, `scripted-ai-training.md` §4.3). The harness stays where it already is — `max_drivers` dev-dependencies (`dev-unfair-observer`), integration tests in `tests/`, the phase-5 scenario framework `max_core/tests/support/phase5.rs`, reports in `qa/`. The learned vectors land in `max_drivers/src/bt/profile/` and `StrategySettings`, the same place the `×N` multipliers already live. If the harness ever outgrows `tests/`, it becomes a `qa/tools/` binary (like `r0-measure`), not a workspace library crate — out of scope now. |
| D3 | **`max_ai_llm` vs the driver crate** | Keep separate: an adapter **over** `max_drivers` | The LLM path is optional (C0) and carries HTTP/TLS/JSON, which must stay out of the default driver and engine graphs (N9, `max_net`'s no-TLS policy). It is a first-party plugin — one `PlayerDriver` implementation among several, never merged into the injection layer and never a dependency of it. |
| D4 | **Built-in AI placement** | Stays in `max_core`, in-CRC, not migrated | N1: the port's value is bit-for-bit correspondence to the oracle. Migration to the command channel is fork 5 (`ai-plugin-design.md` §9.5) and remains **option (a)** — keep in-process; only the shared `Command` constructors (`order_build`) are reused, without changing the order of effects. |
| D5 | **Cycle prevention** | Data-only engine seam + trait in `max_drivers` | `SlotDriver`/`TurnEvent::Driver` carry no driver type, so `max_core` has no `use max_drivers` (§3.1); `PlayerDriver` references `max_core` types. Acyclic by construction. |
| D6 | **Deterministic (`max_core`) vs outside-simulation (`max_drivers`)** | Built-in + observation + seam in `max_core`; everything a driver *is* in `max_drivers` | The rule is «what enters the snapshot/CRC stays in `max_core`; what must not, lives in `max_drivers`». `AiState` (built-in) is in the digest; driver memory, `DriverRng`, the strategic directive and the new memories are slot-local and never serialized (`ai-memory-architecture.md` §1.4). |

## 5. Migration — from current to target

The crates already exist and are already wired as §2 shows, so the migration is
a **placement discipline**, not a re-shuffle. It proceeds in the four additive
phases of `ai-memory-architecture.md` §6, all inside `max_drivers`, with zero
crate moves and zero `max_core` edits:

| Phase | Work | Lands in | What it must not break |
|---|---|---|---|
| **M0 — baseline (done)** | The F1/F2 seams are in place: `SlotDriver`/`TurnEvent::Driver`, `PlayerView` + `AiVisibleEvent`, the `PlayerDriver` contract + host + ownership + RNG, the BT driver, the strategic layer | `max_core` (seam, observer), `max_drivers` (contract, BT, strategy), `max_ai_llm` (adapter) | — (ratified, not moved) |
| **M1 — structures** | Add `threat_memory.rs`, `base_plan.rs`, `value.rs` as `AiBlackboard` child modules; the `ThreatMemory`/`BasePlan`/`ValueField`/`ValueWeights` types + accessors; default `ValueWeights` derived from the `heuristics/scoring.rs` constants | `max_drivers/src/bt/blackboard/` | `ThreatMap`, `SeenEnemy`, the `threat_map()` accessor, the `fn(&AiBlackboard) → Strategy` contract, `DRIVER_API_VERSION` |
| **M2 — events** | The `apply_*_event` fold into `push_event`; the `serial` anchor; `rebuild_threat`/`rebuild_value` on resync | `max_drivers/src/bt/blackboard/` | the journal ring (`JOURNAL_CAPACITY`), `journal_serial`, the census/strategy fold order |
| **M3 — value** | `value_at`/`action_value`; refactor `best_mine_site`/`best_build_site`/`target_score` to read `ValueWeights`; `StrategyProfile`/`StrategySettings` fields; default weights reproduce today's constants bit-for-bit | `max_drivers/src/bt/{heuristics,profile}/`, `src/strategy/types.rs` | the score formulas `E_mine`/`E_build`/`P(t)` |
| **M4 — BT consumption** | Swap `threat_map()` reads for `threat_memory()`; build branches read `next_ready_plan()`; `score_strategies` reads the folded census/threat | `max_drivers/src/bt/tree/`, `src/strategy/rules.rs` | `evaluate_strategy`, `choose` (hysteresis), the demo `reference_tree`, the training grids, G1 (no CRC re-pin) |
| **M5 — offline learning (later)** | The harness (R1–R8 / M1–M5 grids) emits `ValueWeights` candidates; the profile tables absorb them as static data | `max_drivers/src/bt/profile/tables.rs` + `StrategySettings`; the harness in `tests/`/`qa/` | determinism (the numbers are static table data, never a live optimizer), Fair Play (N5), N9 (no live learner in the shipped driver) |

M1–M4 are independently mergeable; M4 is the only one that touches the tick
path and therefore carries the F2/G2 two-run determinism pin.

## 6. Boundaries — what this structure does not touch

These are fixed by canon and by the owner's decisions; the crate structure is
designed **around** them, not over them:

1. **The `SlotDriver`/`TurnEvent::Driver` seam** (`max_core/src/game.rs`) — a
   data enum, not part of the snapshot/CRC; stays as is (N2, `ai-plugin-design.md`
   §3.3).
2. **`DRIVER_API_VERSION = 1`** and the `PlayerDriver` trait surface — the
   memory and the value weights are **additive** (N10): no version bump, the
   contract stays a synchronous poll with a `Send` trait object.
3. **The built-in `AiPlayer`** (`max_core/src/ai/`) — untouched, bit-for-bit,
   in the CRC (N1); fork 5 remains «keep in-process» (§9.5 option (a)).
4. **The `PlayerView` / `AiVisibleEvent` vocabulary** — no `PLAYER_VIEW_VERSION`
   or event-schema bump; the memories read the existing observation only
   (N10, N12).
5. **`ThreatMap`** (`max_drivers/src/bt/blackboard.rs`) — kept as the pure
   reference used by tests, the resync repair and the two-run equivalence gate;
   the `ThreatMemory` caches its result, it does not replace it.
6. **The `Command`/`DriverSignal` contract, the ownership filter and the rate
   limits** — the driver still affects the game only through `Command`
   (`ai-plugin-design.md` §3.4/§4.4).
7. **`DriverRng`/`driver_seed`** — the driver's only randomness, seeded by the
   host from `match_seed`; the memory never consumes it (§4.6.6).

## 7. Invariants to keep green

- `cargo tree -p max_types` — `serde` only (Infrastructure stays a leaf).
- `cargo tree -p max_core` — no `max_drivers`/`max_ai_llm` (the engine knows no
  driver type).
- `cargo tree -p max_drivers` — no `max_ai_llm`, no `max_app` (adapters are
  leaves, the app is the host).
- The phase-5 CRC pins and `p7` are not re-pinned by any AI-crate change (G1);
  the two-run determinism pin (G2/F2) holds for the driver path.
