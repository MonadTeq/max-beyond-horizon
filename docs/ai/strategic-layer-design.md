# Strategic layer of the driver AI — `evaluate_strategy` / `Directive` / blackboard

> Status: **DRAFT design** (role: Architect, DeepSeek v4 Pro; 2026-12-06).
> Owner decisions (2026-12-06, confirmed): **one layer** — variant A
> (`evaluate_strategy(&AiBlackboard) -> Strategy` in Rust +
> `blackboard.current_strategy` for the trees); **Lua — later** (C0); a **new
> file**; **both triggers** — a regular re-evaluation (the cadence `N` comes
> from the Analyst/oracle) and an event-driven one (only through
> `AiVisibleEvent` — the 12 variants of §4.6.2 plus the 2 aggregates of
> §4.6.4 item 3).
>
> Canon: [`architecture/ai-plugin-design.md`](../architecture/ai-plugin-design.md)
> N1–N12, §3.4, §4.5, §4.6; the Klei Oracle
> `origins/max-cpp-port/src/aiplayer.cpp` (`SelectStrategy`,
> `RollGreenhouseRatio`, `RollMinefieldDensity`), `origins/max-cpp-port/src/ai.cpp`;
> the port `game-client/crates/max_drivers/src/bt/{blackboard,driver,profile}.rs`,
> `game-client/crates/max_types/src/enums/teams.rs` (`AiStrategy`); the
> Analyst's [`development/scripted-ai-training.md`](../development/scripted-ai-training.md)
> and [`analysis/ai-port-status.md`](../analysis/ai-port-status.md) (phases A.1–A.6).

## 0. Decision summary

| № | Decision | Choice |
|---|---|---|
| D1 | Layer model | **Variant A** — one pure Rust layer: `evaluate_strategy(&AiBlackboard) -> Strategy` + `apply_directive(&mut AiBlackboard, Strategy)`; the trees read `blackboard.current_strategy` (§2) |
| D2 | Types | `Strategy` (enum, the ten oracle strategies, layer-owned), `Directive { strategy, profile }`, `StrategyScores { [u16; COUNT] }` — the oracle's `strategy_scores[AI_STRATEGY_MAX]` (`aiplayer.cpp:3725`) (§3.1) |
| D3 | Contract | `score_strategies`/`select_strategy`/`evaluate_strategy`/`starting_strategy` pure, no side effects; the weighted roll (`roll_strategy`) is separate and consumes only the driver RNG; `apply_directive` is the layer's only mutation (§3.2) |
| D4 | Triggers | **Both**: a regular re-evaluation (MatchStart always; TurnStart every `N`, `N` — from the Analyst/oracle; the oracle-faithful baseline is once per match) and an event-driven one (a subset of the 14 `AiVisibleEvent` variants — 12 base (§4.6.2) + 2 aggregates (§4.6.4 item 3), coalesced to one evaluation per tick) (§4) |
| D5 | Fair Play | The layer reads **only** `AiBlackboard` (`PlayerView(FogOfWar)` + the event journal + the driver's own maps); missing data is canon gap **A2** — recorded and closed by an additive `PlayerView` extension (N10), never by granting `GameState` (§5) |
| D6 | Determinism/CRC | The layer does not participate in the CRC (`EventBus`/`outgoing`/`seq` are untouched); it affects only `Command`s, which are already deterministic; randomness — only the driver RNG seeded from `match_seed` (§4.6.6); the two-run gate (§6) |
| D7 | Placement | Inside the `PlayerDriver` adapter (`max_drivers/src/strategy/`), like playact (N3); runs only for `SlotDriver::External`; the `Builtin` slot keeps the untouched `AiPlayer` (N1); with an LLM strategist the layer = the prompt, and the Rust evaluator is the deterministic fallback (§7) |
| D8 | Lua (later) | The `StrategyEngine` trait (`get_strategy(&AiBlackboard) -> Strategy`) is the future boundary; strategy rules, utility thresholds and the trigger table are data that can move out; no Lua runtime, no FFI, no dependencies now (§8) |

## 1. Why a strategic layer: the facts

1. **The driver-side tree has no runtime strategy choice today.** The reference BT
   driver (`max_drivers/src/bt/driver.rs`, `plugin.bt-tree`) builds its
   `StrategyProfile` once, and the starting choice is the difficulty-gated map
   analysis (`starting_strategy`); the slot clan and `settings.jsonc` no longer
   select it. The profile —
   weights, plants, upgrades, aggression, defense — is the *whole* match's
   configuration (canon §4.6.8: the strategies are the configuration of the
   main ReactiveSelector + the combat/build/scout/eco/espionage subtrees). A
   match that turns out sea-dominated, or an enemy that turns out air-heavy,
   cannot flip the posture.
2. **The built-in `AiPlayer` already selects.** The port keeps the oracle's
   one-shot choice in `max_core/src/ai/strategy/strategy_choice.rs`
   (`select_strategy`, `strategy_choice.rs:54`); the clan resolution of a
   `RANDOM` strategy is `strategy_turn.rs:163-171` (`init_tasks`). The seam
   of §3.3 lets an `External` slot bypass it. The built-in path stays
   bit-for-bit (N1, G1).
3. **The oracle scores all ten strategies and picks one** — once per match:
   `AiPlayer_Teams[team].SelectStrategy()` (`ai.cpp:119`) →
   `AiPlayer::SelectStrategy` (`aiplayer.cpp:3719`). It fills
   `uint16_t strategy_scores[AI_STRATEGY_MAX]` (`aiplayer.cpp:3725`) from map
   features — continent viability/count/size (`:3746-3772`), the opponent
   class (`:3759`, `:3787-3803`), isolation and proximity
   (`:3807-3880`) — honors a forced strategy only at a non-zero score
   (`:3890-3907`), and otherwise makes a **weighted roll** over the positive
   scores (`:3909-3955`, `Randomizer_Generate(total_score) + 1`). Per-turn
   rolls exist only for the greenhouse ratio and the minefield density
   (`RollGreenhouseRatio` `:1191`, `RollMinefieldDensity` `:1217`; called in
   `BeginTurn` at `:2278-2282`, `:4077-4078`) — **never** for the strategy
   itself.
4. **The LLM path can already choose, but only via the LLM.** The hybrid of
   §5.4 lets the model hand `StrategyPlan` goals to the micro per turn; a
   non-LLM slot (C0: the LLM is an option) has no such channel.
5. **The gap.** The driver side lacks the oracle's *middle stage* — «score the
   strategies against the world, pick one, hand parameters to the executors».
   The built-in has it (inside `AiState`, part of the snapshot); the driver
   needs its own, over the observation only (§5), without touching the
   built-in (N1).

## 2. Variants A / B / C and the recommendation (Ar1)

| | Variant | Essence | Strengths | Costs / risks |
|---|---|---|---|---|
| **A** | **One Rust layer** | `evaluate_strategy`/`apply_directive` in `max_drivers`; the trees read `blackboard.current_strategy` | one seam; purity enforced by the type system; zero new runtimes/deps (C0 holds); reuses `StrategyProfile`; testable with the existing harness (G2/F2c patterns); mirrors the oracle's structure (score → pick → execute) | one more «place where strategy lives» (data profile + evaluator) — mitigated: `Directive` is the only consumer-facing type; the layer is **opt-in** |
| **B** | **The same contract in Lua** | the evaluator logic is a hosted script behind the same trait | moddability, hot-reload, third-party rules | a scripting runtime now — contradicts C0 («Lua later»); an FFI boundary; the determinism burden moves onto the Lua host; sandboxing is F4-tier work |
| **C** | **No layer (today's form)** | strategies as a static `StrategyProfile` — the §4.6.8 configuration only | zero new machinery; already shipped and pinned (`bt_training.rs`) | no mid-match adaptation; every strategic rule is tree surgery; selection knowledge scatters across subtree conditions; the oracle's scoring stage (`aiplayer.cpp:3725-3955`) has no driver-side counterpart |

**Recommendation: A.** C0 excludes B for now; A is a strict extension of C —
with the layer disabled (the shipped default) the driver is exactly today's
fixed-profile tree, so no existing gate moves. A restores, on the driver side,
the oracle's three stages (score all → pick one → execute) that the built-in
already owns inside the engine; the built-in's copy stays untouched (N1).

**Transition criteria:**

- **A → B.** When the owner re-opens scripting (C0) or third-party modding
  arrives (F4, the WASM tier): B replaces only the *evaluator* behind the
  `StrategyEngine` trait (§8); the Rust evaluator remains the reference and
  the fallback; the Lua host must pass the same Fair Play and two-run gates
  (§5, §6) before it is accepted.
- **A → C (degradation, always available).** Disabling the layer in the
  driver settings returns the slot to the fixed profile — C is the «layer
  off» state, not a migration target.
- **Why not stay in C.** A static profile cannot react to the match the slot
  actually observes; the hybrid (§5.4) proves the value of a per-turn
  strategy, but only for LLM slots. A gives every external slot that
  capability deterministically and free of API calls (C0, N8).

## 3. The contract: types and signatures (Ar2)

All types live in the driver crate (`max_drivers/src/strategy/`) — adapter
internals, like the tree engine (N3). Nothing here enters `max_core` (N9) and
nothing changes in the built-in `AiPlayer` (N1).

### 3.1 Types

```rust
// max_drivers/src/strategy/ (design sketch; implementation — Developer)

/// The strategic posture the layer selects.
///
/// The layer speaks the ORACLE's vocabulary — the ten strategies
/// (`max_types::enums::teams::AiStrategy`, C++ `AiStrategyType`,
/// `aiplayer.cpp:3886-3888`) — but the enum is LAYER-OWNED: additive driver
/// postures (a future `Recover`, say) must not force an engine edit (N3),
/// and the built-in's `AiStrategy` stays untouched (N1). The conversion is
/// lossless today: `From<AiStrategy> for Strategy` and back.
pub enum Strategy {
    Random,
    Defensive,
    Missiles,
    Air,
    Sea,
    ScoutHorde,
    TankHorde,
    FastAttack,
    CombinedArms,
    Espionage,
}

impl Strategy {
    pub const COUNT: usize = 10;        // = AiStrategy::COUNT (AI_STRATEGY_MAX)
    pub const ALL: [Strategy; 10] = [...];   // the fixed declaration order
}

/// Per-strategy utility scores — the oracle's
/// `uint16_t strategy_scores[AI_STRATEGY_MAX]` (`aiplayer.cpp:3725`),
/// `u16` like the oracle's own unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StrategyScores {
    /// `scores[i]` — the score of the i-th `Strategy` (declaration order).
    pub scores: [u16; Strategy::COUNT],
}

impl StrategyScores {
    pub const ZERO: Self = Self { scores: [0; Strategy::COUNT] };
    pub const fn score(&self, strategy: Strategy) -> u16 { ... }
    pub fn total(&self) -> u32 { ... }       // the oracle's total_score (:3936)
    pub fn positive(&self) -> impl Iterator<Item = Strategy> + '_ { ... }
}

/// The compiled decision the trees consume — what the owner calls
/// `blackboard.current_strategy`. The enum tag alone would force every
/// subtree to re-derive its parameters; `apply_directive` precomputes them
/// once per evaluation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Directive {
    pub strategy: Strategy,
    /// The static data the trees already know (weights/plants/upgrades/
    /// aggression/defense — `bt::profile::StrategyProfile`).
    pub profile: StrategyProfile,
}

/// Diagnostics + the determinism anchor: what the last evaluation saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StrategyDecision {
    pub scores: StrategyScores,
    pub strategy: Strategy,
    pub trigger: StrategyTrigger,
    pub turn: i32,
    pub seq: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrategyTrigger {
    MatchStart,
    TurnStart { n: u32 },
    Event { kind: AiVisibleEventKind },
}
```

`Directive::for_strategy(strategy, blackboard)` is a pure mapping:
`profile = StrategyProfile::for_strategy(strategy.into())`. At `MatchStart`
the layer writes the **difficulty-gated analysis** ([`starting_strategy`]): the
match difficulty (`StrategySettings::opponent`) gates the oracle's score table,
and the deterministic maximum picks the first posture. It has priority until
the first re-evaluation. Dynamic refinements (focus, thresholds) are additive
fields of `Directive` for later cycles — the same additive discipline the driver
data already follows (N10).

### 3.2 Signatures and purity

```rust
/// Pure: blackboard → per-strategy scores. No RNG, no mutation, no I/O.
pub fn score_strategies(blackboard: &AiBlackboard) -> StrategyScores;

/// Pure: deterministic selection — the maximum score; ties by the fixed
/// declaration order. `StrategyScores::ZERO` → `Strategy::Random` (the
/// oracle leaves `strategy = AI_STRATEGY_RANDOM` at `aiplayer.cpp:3882`,
/// and the driver resolves `Random` to the configured profile, as today).
pub fn select_strategy(scores: &StrategyScores) -> Strategy;

/// Pure: scoring + selection in one call — the owner's contract.
pub fn evaluate_strategy(blackboard: &AiBlackboard) -> Strategy;

/// The oracle's weighted roll (`Randomizer_Generate(total_score) + 1`,
/// `aiplayer.cpp:3943-3953`), deliberately OUTSIDE the pure function: it
/// consumes the driver RNG (§4.6.6). Optional, per settings (`allow_roll`).
pub fn roll_strategy(rng: &mut DriverRng, scores: &StrategyScores) -> Strategy;

/// The slot's **starting** strategy — the difficulty-gated map analysis
/// (`StrategySettings::opponent`, the oracle's `opponent_class`,
/// `aiplayer.cpp:3765-3880`). Pure; the §4.2 MatchStart baseline. It is not
/// a settings token or the team clan: the difficulty owns the start.
pub fn starting_strategy(blackboard: &AiBlackboard, settings: &StrategySettings) -> Strategy;

/// The layer's ONLY mutation: computes the `Directive` and writes the
/// decision into the blackboard. Called after every evaluation.
pub fn apply_directive(blackboard: &mut AiBlackboard, strategy: Strategy);
```

Purity is enforced by the type system, not by discipline alone:
`evaluate_strategy` takes `&AiBlackboard`, and the blackboard's `DriverRng` is
reachable only through `rng_mut()` (`bt/blackboard.rs:335`) — the sole
mutating accessor; a shared borrow can reach just the read-only `rng()`
(`bt/blackboard.rs:340`, for tests/diagnostics), so consuming the generator
from a pure function is a compile error. This is the same construction that
makes the blackboard unable to name a `GameState` (`bt/blackboard.rs:13-14`,
§5).

**The driver's call flow** (the explicit call site, §4):

```rust
// in the driver's tick loop, BEFORE the tree tick:
if strategy::due(blackboard, &settings) {
    // The first evaluation (MatchStart, last_evaluation == None) writes the
    // difficulty-gated starting strategy of §4.2. Scoring turns on only from
    // the first re-evaluation.
    let choice = if blackboard.last_evaluation.is_none() {
        strategy::starting_strategy(blackboard, &settings)
    } else {
        let scores = strategy::score_strategies(blackboard);
        if settings.allow_roll {
            strategy::roll_strategy(blackboard.rng_mut(), &scores)   // §4.6.6 RNG
        } else {
            strategy::select_strategy(&scores)
        }
    };
    strategy::apply_directive(blackboard, choice);   // writes current_strategy
}
// the tree then reads blackboard.current_strategy()
```

### 3.3 Blackboard additions

`AiBlackboard` (`bt/blackboard.rs`) gains two fields plus accessors, all owned
data (nothing enters the snapshot, N2):

- `current_strategy: Option<Directive>` — what the trees read; `None` before
  the first evaluation or with the layer disabled, and the trees keep their
  existing fallback (`StrategyProfile::default()` — CombinedArms, the
  owner-decided default) — today's behavior is preserved bit-for-bit.
- `last_evaluation: Option<StrategyDecision>` — the scores, the trigger, the
  turn and the `seq` of the last choice: the determinism anchor of §6 and the
  report/diagnostics material.

`apply_directive` sets both in one place; nothing else in the driver may
write `current_strategy`.

### 3.4 The initial scoring rules — the oracle's sources, projected onto the view

The oracle scores from full-map facts (`aiplayer.cpp:3765-3880`); the layer
must score from the observation only (N5, N12, §5). The initial rule set is
the **Analyst's translation** of the oracle's score sources onto
`PlayerView(FogOfWar)` data; the mapping and its verification against the
oracle are the Analyst's task (the same split as §4.6.8 for the profile
numbers). The mechanism, and the four rules derivable already:

| Oracle score source (`aiplayer.cpp`) | Visible analog the layer reads |
|---|---|
| `strategy_scores` zeroed, then filled (`:3725`, `:3761-3763`) | `StrategyScores::ZERO`, one rule per strategy |
| continent viability/count/size (`Continent::IsViableContinent`, `:3746-3772`) | land flood fills over `PlayerView.map.surface` — the surface byte of every cell is in the view (§4.2, terrain is player-visible), so continent math is fully fair |
| `IsCloseProximity` (`:3840`; a continent **size** test, not enemy proximity — the bbox fits within `proximity_range × 2` on both axes, `continent.cpp:113-119`) | the same bbox test over the continents the layer flood-fills from the view's surface bytes |
| `TestIsolated` (`:3810`) | land/water separation over the view's surface bytes |
| the opponent class (`:3759`, `:3787-3803`, `:3847-3873`) | the slot's difficulty — match/driver configuration (a config input, not `GameState`) |

The rules that follow directly from the oracle, expressed on visible data:

- `Missiles` — the number of viable continents the view's surface shows
  (`:3845`: `strategy_scores[AI_STRATEGY_MISSILES] = continents.GetCount()`).
- `Air` — `2 ×` the count of **small** continents (`:3870`:
  `continents_in_close_proximity * 2`): `IsCloseProximity` is a continent
  **size** test — the bbox fits within `proximity_range × 2` on both axes
  (`continent.cpp:113-119`) — so `close` counts small continents, not
  enemy proximity.
- `FastAttack` / `CombinedArms` — the **large** continents:
  `count − close` (`:3878`) and `(count − close) × 2` (`:3880`), where
  `close` is again the small-continent count.

From the first re-evaluation the rules guarantee at least one positive
score on any playable map (land exists → `Missiles` is positive), so
`select_strategy` never degenerates to `Random` accidentally; at
`MatchStart` the difficulty-gated starting strategy of §4.2 is written instead.
Every rule is a pure function of
blackboard-derived features; the feature set (continents, continent sizes,
composition deltas from `ViewHistory`) is computed in the layer module, not
read from `max_core::ai` (`AiState` never enters the observation, §4.2).

## 4. Triggers and call sites (Ar2, Ar3)

### 4.1 The call site — explicitly

The layer is called from the driver's tick loop **only** (the BT driver's
tick, or the hybrid's `poll`), **before** the tree tick, and **only** when
`strategy::due(blackboard, &settings)` is true — a pure predicate over the
blackboard and the driver settings. All trigger information therefore flows
through the blackboard (the snapshot + the `AiVisibleEvent` journal, §4.6.2)
and through no other channel; there is no timer thread, no wakeup, no
wall-clock (N9 discipline on the driver side).

### 4.2 Regular triggers — the cadence `N`

- `MatchStart` — always evaluates, and it writes the **difficulty-gated
  starting strategy, not a settings token**: the match difficulty
  (`StrategySettings::opponent`, the oracle's `opponent_class`) gates the score
  table and `starting_strategy` picks the maximum. Neither `settings.jsonc` nor
  the slot clan selects the start. That starting choice has **priority until
  the first re-evaluation**; the score/selection branch of the ticks applies to
  re-evaluations, so enabling the layer still does not change the initial pick
  beyond the difficulty.
- `TurnStart` — re-evaluates every `N` turns (`turn_counter % N == 0`, the
  turn counter of the view's phase block, canon §4.2).

**`N` comes from the Analyst/oracle, not from this document.** The oracle's
fact: the strategy is selected once per match (`ai.cpp:119`) — so the
oracle-faithful baseline is `N` = «once per match», i.e. MatchStart only.
Any finite `N` (a mid-match re-evaluation) is a **deliberate deviation from
the oracle**, to be taken from the Analyst's study and measured in the
training harness (the `bt_training` grids) before it is enabled; the
mechanism accepts any `N`. Until the Analyst answers, the shipped default is
MatchStart only.

### 4.3 Event-driven triggers — only through `AiVisibleEvent`

A re-evaluation is also due when the journal holds a strategically
significant event since the last evaluation. The initial significance table
(the 14 variants — the 12 of §4.6.2 plus the 2 aggregates of §4.6.4 item 3,
`max_core/src/observer/events/event_model.rs:13-210`; the set is data, §8):

| `AiVisibleEvent` variant | Strategic signal | Default |
|---|---|---|
| `Phase` | turn boundary — counts only at the `N`-turn expiry of §4.2 | no (cadence only) |
| `EnemySpotted` | enemy composition/position changed | trigger |
| `EnemyLost` | enemy left visibility / died | trigger |
| `UnitDestroyed` | own army/economy loss | trigger |
| `Production` | own composition changed | trigger |
| `Research` | own tech changed | trigger |
| `Sabotage` | economy disrupted | trigger |
| `MinefieldSpotted` | map hazard discovered | trigger |
| `UnitAttacked` | tactical — the trees react | no |
| `Industry` | power micro — the trees react | no |
| `Chat` | not an input | no |
| `OrderRejected` | diagnostics only | no |
| `AttackAggregate` (§4.6.4 item 3) | tactical pressure on a spotted enemy — the trees react | no |
| `ResourceOpenAggregate` (§4.6.4 item 3) | map resource knowledge grew (the expansion picture) | trigger |

Rules:

- **`Phase` is not an event trigger:** the variant marks the turn boundary
  and feeds the cadence counter of §4.2; it makes `due()` true only at the
  `N`-turn expiry (`turn_counter % N == 0`), never on every turn.
- **Coalescing:** at most one evaluation per tick; several trigger events
  between two ticks collapse into one evaluation whose `StrategyDecision`
  records the latest trigger (kind + `seq`).
- **Hysteresis (anti-flap, driver data):** a switch requires the challenger
  to beat the current strategy by `min_score_margin` and the current strategy
  to have held for `min_stable_turns` (the initial pick is exempt). These
  are tunable data — the same «tree data, not canon» discipline as the
  training weights (`scripted-ai-training.md:22-26`); the oracle itself
  needs no hysteresis because it selects once.
- **Overflow/resync:** the journal is bounded (256, drop-oldest) and a resync
  replaces it with the aggregated `ViewHistory` (§4.6.4 item 3). A
  `resynced` blackboard must not «lose» an evaluation: the layer re-evaluates
  from the snapshot + aggregates, which are pure functions of the
  observation — deterministic repair, and the evaluation result is identical
  to a run without the overflow (the §6 gate covers it).

## 5. Fair Play (Ar3)

**The invariant.** Everything the strategic layer knows at a given `seq` is
derivable from `PlayerView(FogOfWar)` at that `seq` plus the `AiVisibleEvent`
journal — the N12 property lifted from events to scores:

> `scores(seq) ⊆ PlayerView(FogOfWar)(seq) ∪ journal(seq)` — the layer gains
> no knowledge beyond the observation; the delta only speeds up delivery.

**The boundary is the type, not a convention.** `AiBlackboard` is owned data
only and «does not have a way to name a `GameState`»
(`bt/blackboard.rs:13-14`): the layer module's imports are limited to
`max_core::observer`, `max_core::enums`, `max_core::geo`, `max_core::team`,
`max_core::unit` and the driver's own types. `max_core::game`,
`max_core::universe`, `max_core::ai` are unreachable from the module — a
compile-time boundary, checked by the gate below.

**Canon gap A2 — missing data is a gap, not a reason for `GameState`.**
The gap register (owner identifiers; the Analyst owns the register) records
what the layer wants but `PlayerView(FogOfWar)` does not carry. The register
lives in the Analyst's [strategic-layer-gaps.md](strategic-layer-gaps.md)
§2 (the `CG-*` entries; implementation order per the owner decision
2026-12-06: CG-2 first, then CG-1/CG-4/CG-7). The rule:

1. record the gap in the register (entry **A2** — strategic-layer inputs
   absent from the observation);
2. close it by an **additive** `PlayerView` extension (N10 — additive fields
   do not bump `PLAYER_VIEW_VERSION`; the precedent: `history` and
   `ViewUnit::disabled_turns_remaining`, §7.2 deviation 2);
3. gate the extension with the same inclusion test as every observation
   field (the projection rules, `max_core/tests/observer*`);
4. **never** pass `GameState`/`StateRef` into the layer.

> Cross-check note (Analyst, owner decision 2026-12-06): the team's 13-value
> upgrade table (the packet 10 payload — `ai-plugin-design.md` §7.3
> deviation 3, lines 1246-1251) is **not a gap**: cycle-5 closed it —
> `ViewEconomy.base_values`/`current_values` carry it
> (`max_core/src/observer.rs:382-385`) — so it is not repeated in the
> register. The remaining adjacent item is the pre-deploy/supply gap
> (§4.1 IMPORTANT note) — the MatchStart evaluation may want the starting
> loadout; the same rule applies. Until an extension lands, the affected
> score rule simply returns `0` — missing data degrades a score, never
> correctness.

**Gates.**

1. **The layer does not read the simulation** — a grep gate over the new
   module files, the F2 token list (`ai-plugin-design.md:1146`:
   `GameState`/`StateRef`/`GameUniverse`/`StateDelta`/`snapshot_bytes`/
   `apply_now`/`submit_remote`) extended with `thread_rng`/`SystemTime`/
   `Instant::now`; the test
   `max_drivers/tests/strategy_layer.rs::the_strategic_layer_does_not_read_the_simulation`.
2. **Scores ⊆ observation** — a «leak through the fog» scenario (the F2
   pattern): a hidden change that produces no visible event and no snapshot
   delta produces no score change; an artificial leak through the fog is
   dropped by the event filter before the layer sees it.
3. **Output discipline** — the layer emits no `Command` itself: the trees
   produce the commands, which already pass the ownership filter and the
   rate limits (§4.4); the layer only changes which subtree parameters the
   trees use.

## 6. Determinism and CRC (Ar4)

1. **No CRC participation.** The layer does not write into the `GameEvent`
   bus, does not call `drain_outgoing`/`submit_remote` and never assigns
   `seq` — `seq` is data it reads from events/snapshots; the host assigns it
   (§7.2 deviation 6). Driver state — including `current_strategy` and
   `last_evaluation` — is outside the snapshot by construction (N2).
2. **Influence on the world: commands only.** The layer changes *which*
   commands the trees issue; commands enter the common channel (§3.4) and
   are already deterministic inputs — two runs of one seed with the same
   commands give the same bytes (G2, F2c).
3. **Randomness: `match_seed` only.** The layer's only RNG consumer is
   `roll_strategy` over `DriverRng`, seeded
   `hash(match_seed, driver_id, slot, DRIVER_API_VERSION)` (§4.6.6, N10);
   `score_strategies`/`select_strategy`/`evaluate_strategy`/`starting_strategy`/`apply_directive`
   are RNG-free (the shared-borrow signature of §3.2 makes the consumption a
   compile error). `thread_rng`, `SystemTime`, `Instant` are forbidden and
   are covered by gate 1 of §5.
4. **The gate — the owner's formula.** Two runs with the same `match_seed`
   and the same event sequence → the same `Strategy` sequence (the same
   `StrategyDecision` records) → the same commands → the same
   `snapshot_bytes`/`state_checksum`/`replay_digest_crc`, pinned in
   `max_drivers/tests/strategy_layer.rs` (the G2/F2c pattern); the run
   continued from `clone` matches the continuous one (the phase-5 D
   pattern). The scenario includes one overflow+resync so the §4.3 repair
   rule is pinned too.
5. **A replay without the layer.** A match with the layer replays from its
   recorded commands + turn boundaries + the slot map without any driver —
   the §7.3 replay pattern; the strategy state is not needed for
   reproducibility (N2).
6. **G1.** `phase5_ai_determinism` and `p7` pins are not re-pinned: the
   layer never runs for `Builtin` slots, and with the layer disabled the
   driver behavior is today's (§2).

## 7. Placement and integration (Ar5)

### 7.1 Where the layer lives

- **In the `PlayerDriver` adapter, like playact** — a new module
  `max_drivers/src/strategy/` (not inside `bt/`: both the BT driver and the
  LLM hybrid consume it). The tree engine is adapter internals (N3) and so
  is the strategy engine; the `PlayerDriver` contract does not change (the
  contract remains «a decision tree / any logic», §4.6.8) — `DRIVER_API_VERSION`
  is not bumped for the layer alone.
- **Not in `max_core`** (N9: the engine stays free of driver logic; the
  built-in keeps its own `SelectStrategy` — N1), **not a separate crate**
  (D6 tier 1: a rebuild is the accepted price; zero new dependencies).
- **Per-slot configuration**: the layer is enabled by the driver settings
  (`DriverConfig::settings`, the opaque JSON the driver parses — the
  `StrategyProfile::from_settings` pattern): `{"strategy":"auto"}` plus a
  `strategic` block (`n`, `min_score_margin`, `min_stable_turns`,
  `allow_roll`, the trigger table). Default: **off** — the current fixed
  profile, so the shipped behavior does not move.

### 7.2 SlotDriver and the fallback ladder

- The layer runs only for `SlotDriver::External` slots (§3.3). For
  `SlotDriver::Builtin` it does not exist: `ai_begin_turn` + the built-in's
  own selection run bit-for-bit (N1, G1).
- `BuiltinForTurn` (§4.5): the driver is suspended for one turn and is not
  polled → no evaluation, no commands; the built-in drives the turn with its
  own state (the driver's blackboard is never read). On the next `TurnStart`
  the host delivers a fresh `PlayerView`; `AiBlackboard::observe` resyncs
  the journal/history (§4.6.4 item 3) and the layer re-evaluates from the
  fresh snapshot — no special handling.
- `BuiltinForMatch` (§4.5): the slot switches to `Builtin`; the adapter (and
  the layer with it) is retired.
- `Pass` (§4.5): the turn closes without orders; the blackboard state (and
  `current_strategy`) carries over unchanged — the next evaluation sees the
  same directives it wrote, which is deterministic and harmless.

### 7.3 The LLM strategist (N11, §5.2, §5.4)

When the LLM is the strategist, **the layer = the prompt**:

- The strategy tool's schema carries the *same vocabulary* the Rust layer
  uses: a `Strategy` value plus the threshold overrides of the `Directive`
  (`{"tool":"strategy","strategy":"sea","thresholds":{...}}`). The reply is
  validated by the existing semantics of §5.2 (`resolve_reply` — the same
  predicates; a malformed directive is dropped with a reason), and the
  adapter composes the **same `Directive`** type the trees consume. The
  trees cannot tell whether the directive was computed or prompted.
- The Rust evaluator is the deterministic fallback: on `Pass`/timeout/
  `Failed` the §4.5 ladder fires, and on a per-turn `Pass` the driver runs
  `evaluate_strategy` locally — a non-LLM slot and an LLM slot degrade the
  same way (N7). C0 holds: the LLM path is optional and the layer works
  without it (N4, N6, N8 are untouched — the layer adds no API calls, no
  latency, no cost).
- The strategy *source* (Rust rules vs the LLM) is per-slot driver settings,
  consistent with the per-slot provider/model configuration (N11).
- The first cut of this design ships the Rust evaluator only; the LLM
  strategy tool is a later step of the LLM path (whose UI selection is the
  owner's decision — [`gap-report-2026-12-05.md`](../analysis/gap-report-2026-12-05.md) §5.2).

## 8. Extension points for Lua (Ar6, C0 — later)

The seam exists **now**, in Rust only; no Lua runtime, no FFI, no
dependencies are introduced (C0).

```rust
/// The future scripting boundary (variant B). Defined now, implemented in
/// Rust only: `ScoringEngine` is the single shipped implementation.
pub trait StrategyEngine: Send {
    /// The owner's contract: blackboard → strategy. Pure on the caller's
    /// side (the blackboard is shared-borrowed, §3.2).
    fn get_strategy(&self, blackboard: &AiBlackboard) -> Strategy;
}
```

What can move behind it later:

| Part | Today | Later (Lua) |
|---|---|---|
| strategy rules (the score functions of §3.4) | Rust functions in `strategy/` | scripted rules over the same feature set |
| utility thresholds and the trigger table (§4) | data — `StrategySettings` | data — edited/overridden by the script |
| the directive tables | data — `StrategyProfile` | data, unchanged |
| blackboard, journal, tree engine, command assembly, RNG | Rust | **stays Rust** (the host) |

Transition triggers — see §2 (A → B). When scripting arrives, the Lua
engine must pass the same gates as the Rust one (Fair Play, two-run
determinism, the watchdog, §5/§6) — the trait boundary does not weaken any
of them.

## 9. Risks

| Risk | Probability / impact | Mitigation |
|---|---|---|
| Strategy oscillation (the layer flaps between postures) | medium / medium | hysteresis (margin + min-stable turns, §4.3) — data, measured in the training harness |
| The layer's scores diverge from the built-in's judgment | medium / low | the driver rules never read `AiState` (§4.2); the built-in is pinned by G1 (N1); the rules are the Analyst's translation of the oracle's score sources (§3.4) |
| Hidden wall-clock / RNG drift | low / critical | the grep gate (§5 gate 1), the shared-borrow signature, `DriverRng` only (§6) |
| Enabling the layer moves the pinned BT-tree behavior | low / high | the layer is always on for a `bt-tree` slot; the MatchStart baseline writes the difficulty-gated analysis (§4.2), and the `bt_training` profile grids keep constructing the fixed-profile drivers directly |
| Missing observation data tempts `GameState` access | medium / high | the A2 register + additive extension (N10) + the compile-time boundary (§5) |
| Trigger floods (event storms) | low / low | coalescing to one evaluation per tick + the bounded journal/resync (§4.3) |

## 10. Open questions

1. **The cadence `N`** — **answered by the Analyst (owner-confirmed
   2026-12-06):** N = 10, evaluation window turns 10…40 of a 50-turn match,
   baseline MatchStart-only until the training harness measures it
   ([strategy-triggers.md](strategy-triggers.md) §2–3; the hysteresis
   defaults X = +2 / Y = 3 / cooldown 10 and the S1-divergence override are
   recorded there).
2. **The gap register (A2)** — the register exists:
   [strategic-layer-gaps.md](strategic-layer-gaps.md) §2 (`CG-*`); the
   implementation order is CG-2 first, then CG-1/CG-4/CG-7 (owner decision);
   the strategic layer still needs the Analyst's score-rule translation
   (§3.4) before the Developer implements.
3. **Enable-by-default policy** — the design recommends opt-in (default =
   the fixed profile, zero behavior change); the owner decides when a tuned
   rule set may become the default.
4. **The LLM strategy tool** (§7.3) — a later step of the LLM path, together
   with the LLM UI selection (the owner's pending decision,
   [`gap-report-2026-12-05.md`](../analysis/gap-report-2026-12-05.md) §5.2).
