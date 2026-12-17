# playact adoption — evaluation and migration plan for the driver BT

> Status: **Implemented — phases 0–6 done** (2026-12-17; design: Architect,
> DeepSeek v4 Pro; implementation: Developer). Owner decision: adopt **playact 0.5**
> (type-safe behavior-tree engine) instead of the hand-rolled BT in
> `max_drivers/src/bt/`. This document evaluates what is
> replaced and what stays, maps our nodes/blackboard/events onto the playact API,
> fixes the migration phases and the acceptance gates, and records the
> recommendation (phased) and the license/dependency facts. The built-in
> `AiPlayer` in `max_core` is **not** part of this change (N1).
>
> Canon: [`../ai-plugin-design.md`](../ai-plugin-design.md) §4.6.8 (the BT
> recommendation, N3 «the contract does not fix the engine»), §4.6.4/§4.6.6
> (resync, driver RNG), §9.6 (the playact amendments);
> [`./ai-crate-structure.md`](./ai-crate-structure.md) (crate boundaries, §6
> what must not move);
> [`../../ai/ai-memory-architecture.md`](../../ai/ai-memory-architecture.md)
> (D1–D8, the three event-driven memories);
> [`../../ai/strategic-layer-design.md`](../../ai/strategic-layer-design.md)
> (variant A, `evaluate_strategy` + hysteresis).
> Code: `game-client/crates/max_drivers/src/{bt,driver,event,rng,manifest}.rs`,
> `bt/{blackboard,tree,profile,heuristics}/*.rs`, `strategy/*.rs`.
> playact 0.5.0 facts verified against
> [crates.io](https://crates.io/crates/playact/0.5.0),
> [docs.rs/playact](https://docs.rs/playact/0.5.0/playact/) and
> [github.com/hushink/playact](https://github.com/hushink/playact).

## 0. Decision summary

| № | Decision | Choice |
|---|---|---|
| D1 | Adopt or keep the hand-rolled engine | **Adopt playact 0.5**, phased (strangler), not big-bang (§6) |
| D2 | What `W` is | `W = AiBlackboard` — the owned observation/journal/RNG/intents stays the **world**; playact `W` is `&mut W` per tick, no `Send`/`Sync` on `W` (§1.3) |
| D3 | What the typed blackboard holds | The **derived memories** (`ThreatMemory`, `BasePlan`, `ValueField`, `Directive`, census) + `Key<CommandBuffer<Command>>` (the outbox), via `#[derive(BlackboardState)]` (§1.3) |
| D4 | Business logic vs engine | Only the **engine** (`Node`/`BtStatus`/`OperationBudget`/composite dispatch, the `Action`/`Condition` *enums*) is replaced; the **action/condition functions**, `heuristics`, `profile`, `strategy`, `rng` stay (§1.1) |
| D5 | Composite mapping | Our `Selector`/`Sequence` are **reactive** (re-ticked from the first child each tick) → playact `ReactiveSelector`/`ReactiveSequence`, never the memory-based `Selector`/`Sequence` (§1.2) |
| D6 | Determinism | Our `driver_seed`/`DriverRng` stay the **only domain dice**; playact's own RNG and virtual `Time` are self-contained and reproducible; `snapshot()`/`trace-record` are new QA tooling, not a contract change (§2.2) |
| D7 | Versioning | `DRIVER_API_VERSION` stays `1` (additive N10); `BT_DRIVER_ID` stays `plugin.bt-tree`; `BT_DRIVER_VERSION` bumps `0.1.0 → 0.2.0` (§2.4) |
| D8 | Blocker | **MSRV 1.95**: playact 0.5 requires Rust 1.95 (edition 2024), the workspace pins `1.94.0` — a toolchain bump is a prerequisite (phase 0) |

## 1. Evaluation

### 1.1 Ours (business logic, stays) vs the generic BT engine (replaced)

The current `bt/` mixes a ~200-line generic engine with a large amount of
domain logic. The split is clean and the migration surface is small:

**Generic BT engine — replaced by playact** (`bt/tree.rs:36–158`):

- `BtStatus { Success, Failure, Running }` → playact `Status`.
- `Node` enum and its `tick()` dispatch (`Selector`, `Sequence`, `Invert`,
  `AlwaysSucceed`) → playact composites/decorators.
- `OperationBudget` (the per-tick node-visit cap) → `BehaviorTree::with_step_budget`.
- The `Action`/`Condition` **enums** and their `execute`/`evaluate` dispatch
  (`tree/actions.rs:9–163`, `tree/conditions.rs:9–350`) → named playact leaves.
- `AiBlackboard::outbox`/`push_command` (the command staging) → `Key<CommandBuffer<Command>>`
  (playact's native decision/execution separation).

**Business logic — stays** (rehosted as playact leaves/services, byte-identical
behaviour):

- Every action **function**: `retreat`, `retreat_by_rings`, `attack`,
  `engage_priority_target`, `advance_on_enemy`, `finish_off`,
  `release_stale_attacks`, `release_finished_work`, `produce_unit`,
  `allocate_mining`, `build_building`, `buy_upgrade`, `survey_resource`,
  `scout_resources`, `scout` (`tree/actions.rs`, `tree/combat.rs`,
  `tree/construction.rs`, `tree/economy.rs`, `tree/endgame.rs`).
- Every condition **function** and the helper predicates (`tree/conditions.rs`,
  `tree.rs:161–315` — `is_moving`, `can_be_ordered`, `attack_order_is_stale`,
  `already_issued`, `armed_units`, `factories_needing_units`, `unmined_resources`,
  `factory_branches`).
- `heuristics/` (`geometry.rs`, `scoring.rs` — `E_mine`, `E_build`, `P(t)`,
  `TargetScore`, `damage`, `reach`) — pure domain functions, unchanged.
- `profile/` (`StrategyProfile`, `tables.rs`, `reserve.rs`) — strategy **data**.
- `strategy/` (`evaluate_strategy`, `score_strategies`, `roll_strategy`,
  `apply_directive`, `triggers.rs` — the hysteresis) — the strategic layer (§2.6).
- `rng.rs` (`driver_seed`, `DriverRng`) — the driver's own generator (§2.2).
- `AiBlackboard` contents (`ThreatMap`, `SeenEnemy`, census, `scouted`/`surveyed`,
  `issued`/`construction_sites`/`upgrade_issued`, the strategic state) — the world (§1.3).

**Outside this change entirely:** `PlayerDriver`/`DriverEngine`, `EventDriverHost`,
`DriverHost`, `manifest`, `ownership`, `scripted.rs`, and the `max_core` seam (§2.1).

### 1.2 Node mapping

Our nodes → playact 0.5. The single most important fact: our `Selector` and
`Sequence` re-tick **from the first child every tick** (`tree.rs:118–137`); the
plain playact `Selector`/`Sequence` are memory-based. The correct targets are
the `Reactive*` variants.

| Our node | playact 0.5 | Note |
|---|---|---|
| `Node::Selector(Vec<Node>)` | `ReactiveSelector` | Re-evaluates from the first child each tick; our exact semantics |
| `Node::Sequence(Vec<Node>)` | `ReactiveSequence` | Same reason; a branch `[Condition, Action]` is `ReactiveSequence` of a condition leaf + an action leaf |
| `Node::Invert(Box<Node>)` | `Inverter` decorator | Used once (the defense-reserve `ArmedUnitsBelow` negation, `driver.rs:324`) |
| `Node::AlwaysSucceed(Box<Node>)` | `AlwaysSucceed` decorator | — |
| `Node::Condition(Condition::X)` | `Condition` leaf (named) or `Guard` | `Guard(cond, child)` is playact's «reactive condition → child» form; ideal for our ubiquitous `Sequence[Condition, Action]` pairs |
| `Node::Action(Action::X)` | `Action` leaf / `EmitCommand` / `SetValue` | A leaf that writes one `Command` → `EmitCommandWith`; a leaf that writes blackboard state → `SetValue` |
| `Condition::Feature { enabled }` | a build-time branch prune (not a node) | The profile-conditional branches are folded at **tree-construction time** (`training_tree_for`), exactly as today |
| `Condition::PhaseIs(phase)` | `Condition` closure over `W`/blackboard | `blackboard.phase()` is a world read |
| `Condition::EventInJournal(kind)` | `OnEvent`/`WaitForEvent` + a `HasEvent` predicate | See §1.4 |
| `Action::EndTurn` | `Action` leaf that sets `W.signal` | `request_end_turn()` stays a world mutation |
| `Action::HoldPosition` | `Succeed` leaf | A constant-status leaf |

The **tactical weighted selection** is the one place the mapping is semantic,
not syntactic:

| Our selection | playact 0.5 |
|---|---|
| `pick_engagement` / `finish_target` (`P(t)` rank, `scoring.rs:359`) | `UtilitySelector` (scores children each tick, picks the highest, optional hysteresis) with `TargetScore` as the score closure |
| `best_mine_site` / `best_build_site` (`E_mine`/`E_build`) | `UtilitySelector` over candidate corners, or a leaf reading `ValueField` (§1.3) |
| `retreat_cell` diagonal tie / `scout` nearest-ring tie (`DriverRng`) | keep in the leaf; do **not** use playact `RandomSelector`/`Probability` for domain dice (§2.2) |
| (task note «WeightedChild») | playact names this `WeightedRandomSelector` (weighted sampling without replacement) — verify at implementation; for *value* weighting use `UtilitySelector`, not a random-weighted node |

The ten strategies (`training_tree_for`) stay **data**: one
`ReactiveSelector` tree per `StrategyProfile`, exactly as today. playact's
`SubtreeSlot` (switch a subtree from a typed key) or a full rebuild is the
strategic-layer switch mechanism (§2.6).

### 1.3 `AiBlackboard` → playact `Blackboard` (`Key<T>`)

playact separates **two** stores, and our blackboard maps onto both:

- **`W` (world)** — `&mut W` per tick, no `Send`/`Sync` requirement. Our
  `AiBlackboard` is literally this: the last `PlayerView`, the event journal,
  the `ViewHistory`, `DriverRng`, the per-turn intents (`issued`,
  `construction_sites`, `upgrade_issued`), `seen`, `scouted`/`surveyed`, the
  phase/turn/`seq` anchors. It stays a `#[derive(Debug, Clone)]` struct.
- **`Blackboard` (`Key<T>`)** — a typed key-value store (`Key<T>`, `key!("…")`),
  values `Send + Sync + 'static`, no `Any`, no string lookup. This is where the
  **derived memories** and the **command buffer** live:

| Our state | playact typed slot |
|---|---|
| `outbox: Vec<Command>` (`push_command`) | `Key<CommandBuffer<Command>>` — actions push, the driver drains after `tick` |
| `ThreatMemory` (future, `ai-memory-architecture.md` D3) | `Key<ThreatMemory>` |
| `BasePlan` (future, D4) | `Key<BasePlan>` |
| `ValueField` / `ValueWeights` (future, D5) | `Key<ValueField>` / `Key<ValueWeights>` |
| `enemy_census` (CG-2, `census.rs`) | `Key<EnemyCensus>` (or keep as a `W` field — see note) |
| `StrategyState` (`current`, `last`, log; `strategy_state.rs`) | `Key<StrategyState>` (or keep as a `W` field) |
| `StrategyProfile` (static per tree) | **node config param `P`**, not a blackboard slot — the profile is baked into the tree |

playact's `#[derive(BlackboardState)]` generates `Key<T>` constants and
`write_to`/`read_from` for a named-field struct — it replaces the hand-written
accessor boilerplate (`threat_memory()`, `base_plan()`, `value_at()`) that
`ai-memory-architecture.md` §1.1–1.3 sketches. The memory types stay
`Clone + PartialEq + Eq`, no `serde` (the blackboard is never serialized, D7).

**Recommendation:** `W = AiBlackboard` keeps the observation, journal, RNG and
per-turn intents **as-is** (lowest risk, the design's own «W = AiBlackboard»);
only the **derived memories + the outbox** move to `Key<T>`. The census and the
strategic state may stay on `W` for phase 1–2 and move to `Key<T>` only if a
node needs the typed-boundary guarantee (`ai-memory-architecture.md` D6 already
gives them a `&AiBlackboard` read contract, which is simpler and cheaper than
pushing them through the keyed store).

### 1.4 `AiVisibleEvent` → playact `EventQueue`/`OnEvent`/`Reactive`

Our events are the per-slot `AiVisibleEvent` journal
(`blackboard.rs:521–548`, `has_event`/`event_of`/`count_events`). playact's
typed event system is a direct upgrade:

| Our mechanism | playact 0.5 |
|---|---|
| `AiVisibleEvent` journal (`VecDeque`) | `EventQueue` behind `EventKey<AiVisibleEvent>` (`event_key!("…")`), fed by the host's `push_event` |
| `AiVisibleEventKind` discrimination | `EventKey<AiVisibleEventKind>` for the strategic layer, or `match` on the event payload in a leaf |
| `Condition::EventInJournal(kind)` | `OnEvent(key, child)` decorator + `WaitForEvent`/`WaitForAnyEvent` leaves |
| The `ReactiveSelector` top (the design's «ReactiveSelector + subtrees») | playact `ReactiveSelector` over branches guarded by `OnEvent`/`Guard` |
| Resync repair (journal clear + aggregate replay) | `blackboard.observe(resync)` keeps rebuilding the `W`; the event queue is drained/re-seeded on resync, as today |

The host contract is unchanged: `EventDriverHost::poll` still derives
`AiVisibleEvent`s from `filter_for_ai`, stages them, and hands them to the
engine (`event/host.rs:202–228`, `run_engine`). Only the engine-side consumer
changes from «journal scan» to «typed queue + reactive decorators».

## 2. Impact

### 2.1 The seam — unchanged

`SlotDriver { Builtin | External }` and `TurnEvent::Driver(team)` live in
`max_core` (`src/game.rs:398/427`) and carry **no driver payload**. The
`PlayerDriver` trait, `EventDriverHost`, `DriverHost`, `manifest`,
`ownership::filter_orders` and the seed derivation are all in `max_drivers` and
do not change. playact enters **inside** `BtDriver`/`DriverEngine::tick`
(`bt/driver.rs:532–577`), which is adapter internals (N3). No `max_core` edit,
no seam change — `ai-crate-structure.md` §6.1 confirms the seam is fixed.

### 2.2 Determinism — `derive_seed`/`replay`/`snapshot` vs our `DriverRng`/`driver_seed`

- **Ours, unchanged:** `driver_seed = FNV-1a(match_seed, driver_id, slot,
  DRIVER_API_VERSION)` + SplitMix64 finalizer (`rng.rs:44–60`), the `xoshiro256**`
  `DriverRng` (`rng.rs:87`). This is the **only domain dice** (retreat-diagonal
  tie, scout-ring tie). playact does not derive a seed for us, and must not.
- **playact's own randomness** (`RandomSelector`, `WeightedRandomSelector`,
  `Probability`): internally seeded, reproducible for the same seed + tick
  sequence, `reset()` restores the initial state. These are **not used for
  domain dice** — keep our `DriverRng` for tie-breaks; use playact's
  random/weighted nodes only where their internal determinism is pinned by a
  test, and never let the two streams interleave in an order that depends on
  the tree shape.
- **playact virtual time** (`Time { now, dt }` supplied by the driver):
  `Cooldown`/`Timeout`/`Wait`/`Throttle` use it exclusively → fully
  deterministic in tests. Our driver supplies `Time` derived from the host's
  `seq`/phase (not wall clock, HR-3.4).
- **`snapshot()`** (`BehaviorTree::snapshot`, `save_state`/`load_state`,
  versioned `SNAPSHOT_VERSION`): captures **built-in node state** (Running
  memory, decorator cooldowns, selection state). It is a new *capability* for
  the training/QA harness (resume a soak), **not** a determinism contract — the
  driver state stays outside the simulation snapshot (N2) by design.
- **`replay`** (`trace-record`/`trace-serde`): records the tick trace and diffs
  two runs — a *QA tool* that can complement, not replace, our stronger gate
  (bit-identical `snapshot_bytes`/`state_checksum`/`replay_digest_crc`, G2/F2).

Verdict: adopting playact does not change the determinism contract; our seed
scheme, the two-run gate and G1 all stay.

### 2.3 CRC / golden — unchanged

The built-in `AiPlayer` in `max_core` is untouched (N1) and remains in the
digest. The driver — and therefore playact — is outside the simulation (N2): it
emits only `Command`s, and driver state never enters `snapshot_bytes`,
`state_checksum` or the CRC (`ai-crate-structure.md` §2/§6). **The phase-5 CRC
pins are not re-pinned (G1)**; only the driver-path two-run pin (G2/F2) is
re-proven against the new engine.

### 2.4 `DRIVER_API_VERSION`

`DRIVER_API_VERSION` stays `1`: playact is adapter internals, not a contract
change (N3/N10, `ai-plugin-design.md` §4.6.7/§9.6 item 3). The manifest keeps
`BT_DRIVER_ID = "plugin.bt-tree"` (the slot selector keys on it). Bump
`BT_DRIVER_VERSION` `0.1.0 → 0.2.0` to mark the engine swap. Note: the seed
hash (`rng.rs:44`) includes `driver_id` and `api_version`, **not**
`BT_DRIVER_VERSION`, so the bump does not re-seed — and replay determinism still
holds *within a build* (same seed → same commands). Behavior *differs* across
the swap, which is the whole point and is gated by G2/F2, not by a re-pin.

### 2.5 Dependencies, license, vendoring

| Fact | Value |
|---|---|
| Version | `0.5.0` (latest at write is `0.6.0`, published 2026-12-16; 0.5.0 → 2026-12-15) |
| License | **Apache-2.0** only — *not* MIT/Apache dual. Compatible with the workspace's GPL-3.0-or-later (the combined work stays GPL-3.0-or-later); record in the attribution note |
| MSRV | **Rust 1.95, edition 2024** — the workspace pins `rust-toolchain.toml = 1.94.0` → **blocker, phase 0 toolchain bump** (0.2.0 was 1.92 but lacks most of the node/decorator set) |
| `no_std` | Core builds on `no_std + alloc` with `default-features = false`; the default `std` feature is pure std with **zero third-party deps**. We take default features (+ `macros` for `bt!`/derives, `test-util` as dev) — no_std is not required by our WASM/threaded tiers |
| Dependency footprint | `playact` only, plus `playact-macros` if the `macros` feature is on; `config`/`hot-reload`/`remote-config`/`tokio`/`tracing`/`inspector` are opt-in and **not** taken |
| Vendoring | playact is a normal **crates.io** dependency — no fork, no `[patch.crates-io]` (the `vendor/` dir is for non-crates.io infra like the SDL forks). For reproducible/offline builds use `cargo vendor`, not the git-submodule mechanism. Pin `=0.5.0` (exact), not `0.5` |
| Maturity | 0.x, fast-moving (7 versions in ~3 weeks, ~68 downloads, a documented `SharedBlackboard` breaking change) — pin exact, re-evaluate before any upgrade |

### 2.6 The strategic layer — stays ours, over playact

`evaluate_strategy`/`score_strategies`/`roll_strategy`/`apply_directive` and the
hysteresis (`choose`, `min_score_margin = +2`, `min_stable_turns = 10`, the R3
override — `strategy/{rules,triggers,types}.rs`) stay in `max_drivers`, pure
`&AiBlackboard → Strategy` functions. They run **before** the tree tick as a
playact `Service` (a node that runs before the root every tick and shares
`W`/blackboard — exactly the current `strategy::tick` step in `bt/driver.rs:554–562`)
and a switch rebuilds the tree through `SubtreeSlot` (switch subtrees from a
typed key) or a full `BehaviorTree` rebuild, as today's `adopt_directive`
(`bt/driver.rs:583–594`). The memory layer (`ai-memory-architecture.md`) sits
**below** it and only makes its reads cheaper/event-fresh; it does not replace
the cadence or the hysteresis.

## 3. Migration plan

All phases are additive inside `max_drivers`; nothing in `max_core`, the seam,
the event vocabulary, the built-in `AiPlayer`, or the `Command`/`DriverSignal`
contract moves. Phases 1–6 are independently mergeable except where noted.

| Phase | Status | Work | Replaces | Stays | Gate |
|---|---|---|---|---|---|
| **0. Prerequisites** | Done | Bump `rust-toolchain.toml` 1.94.0 → 1.95.x (Release Engineer sign-off); add `playact = "=0.5.0"` (+ `macros` for derives, `test-util` dev) | — | the whole build | `cargo build`/`clippy`/`fmt` green on 1.95; CI MSRV updated |
| **1. BT core** | Done | Replace `Node`/`BtStatus`/`OperationBudget` dispatch with `BehaviorTree<AiBlackboard>`; `reference_tree`/`training_tree_for` become a playact builder; `with_step_budget = BT_MAX_OPERATIONS`; the `Action`/`Condition` **functions** rehosted as thin leaves | `tree::Node`, `BtStatus`, `OperationBudget`, `Node::tick` | every action/condition function, `heuristics`, `profile` | `tests/bt_driver.rs`, `bt_training.rs`, `bt_scouting.rs`, `bt_attack_timing.rs` green; two-run determinism |
| **2. Blackboard** | Done | Split into `W = AiBlackboard` (observation/journal/RNG/intents) + typed slots; `Key<CommandBuffer<Command>>` for the outbox; `#[derive(BlackboardState)]` for `ThreatMemory`/`BasePlan`/`ValueField`/`Directive` (co-land with `ai-memory-architecture.md` M1–M3) | `AiBlackboard::outbox`/`push_command`, the accessor boilerplate | `ThreatMap`, `SeenEnemy`, `threat_map()`, the `fn(&AiBlackboard)` strategy contract, `DRIVER_API_VERSION` | `blackboard_tests.rs`, `strategy_*` suites; `Send + Sync + 'static` bound holds |
| **3. Business-logic nodes** | Done | Convert the `Action`/`Condition` **enums** into named playact leaves (`Action::new`, condition closures, `Guard`, `EmitCommandWith`, `SetValue`); delete the enum dispatch; keep the functions | the `Action`/`Condition` enums + `execute`/`evaluate` dispatch | the ~30 action/condition functions, `combat.rs`/`construction.rs`/`economy.rs`/`endgame.rs` bodies | the full `bt_*` + `ai_vs_ai` + `strategy_difficulty` suites; no behaviour drift |
| **4. Events** | Done | Feed the typed `EventKey<AiVisibleEvent>` queue from `push_event`; swap `EventInJournal`/`has_event` for `OnEvent`/`WaitForEvent` + `ReactiveSelector` | the journal-scan conditions | the host `EventDriverHost` staging/resync, `filter_for_ai`, `JOURNAL_CAPACITY` | `event_stream.rs`, `event_adapter_gates.rs`; resync-repair pin |
| **5. Utility/value** | Done | `UtilitySelector` for `pick_engagement`/`finish_target`/`best_*_site` ranking over `ValueField`/`ValueWeights`; keep `score_strategies` in Rust (already pure + hysteresis-guarded) | the hand-rolled `pick_*`/`best_*` ranking loops | `heuristics/scoring.rs` (`E_mine`/`E_build`/`P(t)`), `ValueWeights` defaults bit-for-bit | `scoring` tests unchanged; `bt_training`/`strategy_difficulty` green |
| **6. Perf/determinism** | Done | Measure tick cost (before/after, `HR-5.3`); prove the two-run gate, golden/CRC G1, `cargo nextest`; optionally add `trace-record` trace comparison as QA tooling | — | G1/G2/F2 pins | perf measurement committed; `phase5_ai_determinism`/`p7` not re-pinned |

**Phase 4 is the only one that changes the tick/event path** and therefore
carries the strongest two-run + resync pin; phases 1–3 can land first because
the leaves call the same functions against the same `W`.

## 4. Risks

| Risk | Probability / impact | Mitigation |
|---|---|---|
| **MSRV 1.95 blocker** — playact 0.5 needs Rust 1.95, workspace pins 1.94 | certain / high | Phase 0 first, own commit, Release Engineer sign-off; never mix the toolchain bump with engine code |
| **Reactive vs memory composites** — our `Selector`/`Sequence` are reactive; the plain playact `Selector`/`Sequence` are memory-based and would silently change behaviour | medium / high | Map to `ReactiveSelector`/`ReactiveSequence` explicitly (§1.2); a semantics-equivalence test asserts re-tick-from-first-child |
| **RNG stream conflation** — playact's internal RNG (Random/Weighted/Probability) vs our `DriverRng` | medium / high | Keep domain dice in `DriverRng` only; no playact RNG node in the tick path; pin any playact-random node with a dedicated determinism test |
| **`Send + Sync + 'static` bound** — `Key<T>` values must satisfy it; a non-`Sync` field would break the typed blackboard | medium / medium | Verify at phase 2; the memories are `Clone + PartialEq + Eq` DTOs over `PlayerView`/`UnitType`/`Point`; keep `W` free of the bound |
| **API churn / immaturity** — 0.x, fast releases, a documented `SharedBlackboard` breaking change | medium / medium | Pin `=0.5.0`; re-evaluate before any upgrade; isolate playact behind the `DriverEngine::tick` boundary so a reversion is a single-module change |
| **Behavioural drift across the swap** — subtle ordering/idempotence changes (`already_issued`, `move_issued_this_turn`) | medium / medium | The `issued`/`construction_sites`/`upgrade_issued` intents stay on `W`, untouched; golden/grid runs (`bt_training`, `ai_vs_ai`, `scripted_ai_training` harness) as the drift detector |
| **Tree-construction size** — ~20 branches under HR-2.2 (800 lines) | low / medium | Keep the builder in the existing `bt/driver.rs` (or a `tree_builder` child module), split under HR-2.2 |
| **License** — Apache-2.0 (not MIT/Apache dual) | low / low | Record in the attribution note; compatible with GPL-3.0-or-later |

## 5. Acceptance criteria (per phase, and final)

- **Two-run determinism** (F2/G2): one `match_seed` → bit-identical
  `snapshot_bytes`, `state_checksum`, `replay_digest_crc` across two runs of the
  driver path.
- **CRC/golden G1**: the phase-5 CRC pins and `p7` are **not** re-pinned; the
  built-in `AiPlayer` digest is byte-identical.
- **`cargo nextest run -p max_drivers`** and the `tests/` integrator crate green;
  `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`
  green (HR-4.1/HR-4.2).
- **Fair Play**: the driver still reads only `PlayerView` + `AiVisibleEvent`
  (zero `GameState` access); the N12 filter is untouched.
- **Budget + watchdog**: `with_step_budget = BT_MAX_OPERATIONS` (512) and the
  host watchdog (§4.6.7) hold; a tick exceeding the budget aborts, never spins.
- **Dependency invariants** (`ai-crate-structure.md` §7): `cargo tree -p
  max_drivers` shows `playact` (no `max_ai_llm`, no `max_app`); `cargo tree -p
  max_core` shows no `max_drivers`/`playact`.
- **Perf**: a committed before/after tick-cost measurement (HR-5.3).

## 6. Recommendation

**Phased, not big-bang.** The engine (`Node`/`BtStatus`/composites) is the only
genuinely generic ~200 lines; the rest is business logic that must be rehosted
leaf-by-leaf and re-proven against the golden/grid suites. Reasons:

1. **MSRV 1.95** is a project-wide prerequisite that must land and be signed off
   *before* any engine code — it is a natural phase 0, not a tail risk.
2. **Reactive semantics** are easy to get wrong (plain `Selector`/`Sequence` are
   memory-based); landing the mapping in its own phase with an equivalence test
   isolates the highest-risk mistake.
3. **The two-run/golden gate** must be re-proven after every behavioural phase;
   a single big-bang makes a regression unbisectable.
4. **HR-2.2** (one responsibility, ≤800 lines) and the strangler pattern favour
   small, independently mergeable phases.

**Memory (`ai-memory-architecture.md`) → playact `Blackboard`:** yes, it lands
on the typed blackboard — `ThreatMemory`/`BasePlan`/`ValueField`/`ValueWeights`
become `Key<T>` slots generated by `#[derive(BlackboardState)]` (D3), while
`AiBlackboard` itself remains the `W` (D2). The memories stay event-driven,
pure folds over `(seed, view sequence, event sequence)`, outside the snapshot
(D7), and below the unchanged strategic layer (§2.6).

## 7. Boundaries — what this change must not touch

1. The `SlotDriver`/`TurnEvent::Driver` seam (`max_core/src/game.rs`).
2. `DRIVER_API_VERSION = 1` and the `PlayerDriver` trait surface.
3. The built-in `AiPlayer` (`max_core/src/ai/`) — bit-for-bit, in-CRC (N1).
4. The `PlayerView`/`AiVisibleEvent` vocabulary — no `PLAYER_VIEW_VERSION` bump.
5. `ThreatMap` — kept as the pure reference (tests, resync repair, equivalence).
6. The `Command`/`DriverSignal` contract, the ownership filter, the rate limits.
7. `DriverRng`/`driver_seed` — the only domain randomness, seeded by the host.
8. `evaluate_strategy` + the hysteresis — the strategic layer stays ours, over playact.

## 8. Final status (phase 6, 2026-12-17)

Phases 0–6 are **done**. The engine stays behind the same `BtDriver`/`DriverEngine`
boundary (`bt/driver.rs`): `BT_DRIVER_ID` is still `plugin.bt-tree`,
`BT_DRIVER_VERSION` is `0.2.0` and `DRIVER_API_VERSION` is `1`. `max_core` and the
built-in `AiPlayer` are untouched.

### 8.1 Perf (HR-5.3)

`game-client/crates/max_drivers/examples/bt_tick_bench.rs` measures one
`BtDriver::tick` over a fixed mid-game training world (23 RED units, 8 spotted
enemies, visible resources, the honest `FogOfWar` projection), rebuilds the
blackboard outside the timed region and links the same harness against three
revisions. Three runs of 50 000 ticks each, release build, Intel Core i9-9900K,
Windows 10 x64:

| Tick | Hand-rolled `698924b8` | Playact engine swap `4417e343` | Playact final `029087c8` | Final vs hand-rolled |
|---|---:|---:|---:|---:|
| reference tree, median | 2.3 µs | 2.5 µs | 2.6 µs | +0.3 µs (+13 %) |
| training tree (`CombinedArms`), median | 3.9 µs | 4.1 µs | 4.4 µs | +0.5 µs (+13 %) |

The engine swap alone costs +0.2 µs on the reference tree and +0.2 µs on the
training tree; the complete migration (typed blackboard, typed event queues,
utility/value ranking) adds +0.3 µs and +0.5 µs. A tick stays below 5 µs, well
inside the frame and turn budgets, so the playact overhead is accepted. The full
min/median/mean/p95 table and the reproduction command are in
[`../../development/profiling.md`](../../development/profiling.md).

### 8.2 Determinism and CRC (G1/G2/F2)

The final two-run verification ran each driver scenario suite twice, each pass
green; the byte comparisons are the in-test determinism gates (commands,
decisions, per-turn `checksums`, `snapshot_bytes`, `state_checksum`,
`replay_digest_crc`):

| Suite | Gate | Two passes |
|---|---|---|
| `max_drivers` (unit + `bt_driver`, `bt_training`, `bt_scouting`, `bt_attack_timing`, `ai_vs_ai`, `strategy_difficulty`, `event_*`, `scripted_driver`, `driver_host`, `ownership_filter`) | `the_baseline_is_deterministic_for_one_seed`, `the_strategy_profiles_are_deterministic_for_one_seed`, `the_cycle3_scenarios_are_deterministic_for_one_seed`, `gate1_two_runs_with_one_seed_are_byte_identical`, `the_event_fold_is_deterministic_for_one_seed`, `the_same_match_seed_produces_the_same_commands`, `the_threaded_and_the_inline_modes_produce_the_same_commands`, `two_runs_of_the_scripted_driver_are_bit_identical` | 177 passed, 6 skipped, both times |
| `max_tests` `binary(ai)` (the `strategy_*` integrator scenarios) | `pr_a_014_the_same_seed_and_events_give_the_same_decisions`, `pr_a_015_the_layer_is_crc_neutral`, `the_same_seed_and_map_give_the_same_choice` | 21 passed, both times |
| `max_core` `phase5_ai_determinism` + `p7` (G1) | the six pinned scenarios and the `p7` vectors, the pins unchanged | 16 passed, both times |

`cargo nextest run --profile ci` (the full workspace lane, with
`RUST_MIN_STACK=16777216` on Windows for the HD fallback test): 3938 passed,
28 skipped. The repository locks (`cicd/ci.sh` stage 0) are green; the CRC/golden
pins in `max_core` were not re-pinned.
