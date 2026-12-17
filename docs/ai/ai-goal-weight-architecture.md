# Goal-driven weight architecture — Goal → profile → weights → events → tasks

> Status: **Implemented — phases 1–6 done** (2026-12-18; design: Architect,
> DeepSeek v4 Pro; implementation: Developer).
> Owner decision (the task): the driver AI is organized around a **goal** (the
> match victory type). The goal selects a **strategy profile = base weights** —
> the starting point only. **Events mutate those weights** (event-driven, on
> `AiBlackboard` / in the driver memory), so the weights are never static.
> **Needs and threats are tasks, each with a weight**, and the AI picks the
> task with the highest weight — a weighted choice, **not** an if-then tree.
> Three base-strategy behaviors are required regardless of goal: **material
> utilization** (an unspent resource is stagnation), **geography-aware
> scouting** (do not search for the enemy base in the sea / impassable ground),
> and **complex integrity** (a per-turn audit — repair, connect by pipeline,
> accelerate, clear rubble).
>
> Canon: [`architecture/ai-plugin-design.md`](../architecture/ai-plugin-design.md)
> N2/N5/N9/N10/N12 (§160–170), §4.6.2 (events), §4.6.4 (resync + aggregates),
> §4.6.6 (driver RNG), §4.6.8 (the BT recommendation);
> [`strategic-layer-design.md`](strategic-layer-design.md) §3–§6 (the posture
> evaluator + hysteresis), [`strategy-triggers.md`](strategy-triggers.md) §2;
> [`ai-memory-architecture.md`](ai-memory-architecture.md) D1–D8 (the three
> event-driven memories), [`map-aware-strategy.md`](map-aware-strategy.md) §3
> (the value-function precedent),
> [`../architecture/client/playact-adoption.md`](../architecture/client/playact-adoption.md)
> §1.2/§1.3/§5 (UtilitySelector, typed slots, value weighting);
> [`ai-four-strategy-groups.md`](ai-four-strategy-groups.md) §1 (economy /
> scouting / defense / attack). The port:
> `game-client/crates/max_drivers/src/strategy/{rules,triggers,types}.rs`,
> `.../bt/{blackboard,utility}.rs`, `.../bt/blackboard/{state,value,strategy_state}.rs`,
> `.../bt/profile.rs`; `max_core/src/observer.rs` (`ViewEconomy`,
> `team_points`), `max_core/src/victory/end_game.rs` (the two victory types),
> `max_types/src/enums/teams.rs` (`VictoryType`).

## 0. Decision summary

| № | Decision | Choice |
|---|---|---|
| D1 | Where the goal layer lives | A new sibling module `max_drivers/src/goal/`, next to `strategy/` and `bt/`; state lives as an `AiBlackboard` child module (the `mod census; mod value;` pattern) |
| D2 | Goal model | `Goal { victory: VictoryType, limit: i32 }` — the driver's reading of `max_core::enums::VictoryType` (`Duration` = 0, `Score` = 1) plus the limit (turns for `Duration`, points for `Score`). `Duration` = destroy the enemy **or** hold more points at the turn limit; `Score` = first to reach N colonists/ecospheres |
| D3 | Profile = base weights | `GoalProfile { goal, base: NeedWeights, strategy_bias: [i32; Strategy::COUNT] }` — the **starting point** only; the `strategy_bias` feeds the existing posture scorer, the `base` feeds the task arbiter |
| D4 | Weights are mutable | `WeightState { base, current, serial, last_audit_turn }` on `AiBlackboard`; `current` = `base` + a saturating, capped, time-decayed **fold over events** (§4). Events mutate, never a static table |
| D5 | Needs/threats = tasks | `NeedKind` (7 values) + `Task { kind, weight, score, reason }`; a threat is a task of kind `Attack`/`Defense` with a threat `reason`. The arbiter picks `argmax(weight + score)`, tie by declaration order (§5) |
| D6 | Selection | Deterministic `argmax` (the reference, like `select_strategy`) + an optional weighted roll over `DriverRng` (off by default, like `roll_strategy`). No if-then cascade: the top-level branch order is **data** |
| D7 | Determinism | All weights are integers; `WeightState` is a pure fold over `(goal, seed, event sequence, turn)`; ties by declaration order; only the driver RNG; outside the snapshot and the CRC (N2) |
| D8 | Coexistence | The strategic layer (`evaluate_strategy` + hysteresis) and the memory layer stay; the goal layer sits **above** them — it biases the posture scorer and drives a new task arbiter the trees read (§7) |

## 1. Where this sits — the three layers

The driver already has two layers above the trees; this design adds a third,
the outermost:

```text
Goal (victory type + limit)                    ← NEW  (goal/)
  └─ GoalProfile: base NeedWeights + strategy_bias
       ├─ strategy_bias  ──► strategic layer    (strategy/: score → posture → Directive)
       │                        └─ hysteresis (X=+2, cooldown 10)
       └─ base NeedWeights ──► WeightState ──► task arbiter  (goal/: select_task)
                                ▲                    └─ current_task ──► the trees
                                │ event fold (AiVisibleEvent journal)
                                └─ memories (ThreatMemory / BasePlan / ValueField)
```

The goal is the **root of intent**: it fixes *what the slot is trying to
achieve* (destroy/outscore vs be first to N points). The strategic layer keeps
owning *how to fight* (which of the ten postures), unchanged. The new **task
arbiter** owns *what to do this turn* (which need the trees serve). Today the
trees' top-level `ReactiveSelector` hard-codes that order; the arbiter turns the
order into data — the branch that fires is the one the highest-weight task
selects, not a hand-written if-then cascade.

## 2. Structures

All types live in `max_drivers/src/goal/`; the state lives in an
`AiBlackboard` child module `bt/blackboard/goal.rs` (owned data, no `serde`,
`Clone + Debug + PartialEq + Eq` — the blackboard is never serialized,
`ai-memory-architecture.md` §1.4). Nothing enters `max_core` (N9), and the
built-in `AiPlayer` is untouched (N1).

### 2.1 `Goal` and `GoalProfile`

```rust
// max_drivers/src/goal/mod.rs (design sketch; implementation — Developer)

/// The driver's reading of the match victory type (`max_core::enums::VictoryType`).
///
/// `Duration` (0) — the match ends at `limit` turns; the winner is the last
/// survivor or the higher score at the limit (`victory/end_game.rs:117-118`).
/// `Score` (1) — the first team whose `team_points ≥ limit` wins; points are
/// the colonists/ecospheres the team grows (`end_game.rs:119-121`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Goal {
    pub victory: VictoryType,
    /// Turns (`Duration`) or points (`Score`).
    pub limit: i32,
}

impl Goal {
    pub const fn from_parts(victory: VictoryType, limit: i32) -> Self;
    /// The goal the current observation declares (`view.phase.victory_type`).
    pub fn of_view(view: &PlayerView) -> Self;
}

/// The base weights the goal selects — the starting point, not the end state.
///
/// `base` seeds the task arbiter (§5); `strategy_bias` is added to the posture
/// scorer before `select_strategy` (§7.1). Both are **data tables** (the same
/// discipline as `StrategyProfile::for_strategy`), filled by `for_goal`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoalProfile {
    pub goal: Goal,
    /// The base weight of every need (§2.2).
    pub base: NeedWeights,
    /// Added to `score_strategies` per posture (index = `Strategy::index()`).
    pub strategy_bias: [i32; Strategy::COUNT],
}
```

### 2.2 `NeedKind` and `NeedWeights`

The need taxonomy merges the four strategy groups of
`ai-four-strategy-groups.md` §1 with the three base-strategy behaviors and the
Score goal's population need. The declaration order **is** the tie-break order
(the `Strategy::ALL` precedent).

```rust
/// The seven tasks the arbiter ranks. Declaration order = tie-break order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NeedKind {
    /// Build/produce/mine/power — the economy group.
    Economy,
    /// Engage/kill — the attack group.
    Attack,
    /// Reserve/turrets/home protection — the defense group.
    Defense,
    /// Reconnaissance, fog search, survey — geography-aware (§6.2).
    Scouting,
    /// Spend stored material (anti-stagnation) — §6.1.
    Utilization,
    /// Repair, connect, accelerate, clear rubble (the audit) — §6.3.
    Integrity,
    /// Grow colonists/ecospheres toward the `Score` limit (§2.1).
    Score,
}

impl NeedKind {
    pub const COUNT: usize = 7;
    pub const ALL: [NeedKind; 7] = [...];
    pub const fn index(self) -> usize;
    pub const fn name(self) -> &'static str;
}

/// The mutable integer weight of every need. Signs live in the urgency term
/// (§5); the weights themselves are non-negative coefficients. `i32` throughout
/// — the same no-floats rule as `ValueWeights` (`value.rs:79`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NeedWeights {
    pub economy: i32,
    pub attack: i32,
    pub defense: i32,
    pub scouting: i32,
    pub utilization: i32,
    pub integrity: i32,
    pub score: i32,
}

impl NeedWeights {
    pub const fn weight(&self, kind: NeedKind) -> i32;
    pub const fn set(&mut self, kind: NeedKind, weight: i32);
}
```

### 2.3 `WeightState` — the mutable weight block

```rust
/// The event-mutated weights on the blackboard (§4). `current` is a fold over
/// `(base, event sequence, turn)`; `base` is the immutable anchor a resync
/// recomputes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeightState {
    /// The goal-selected base weights (the resync recompute anchor).
    pub base: NeedWeights,
    /// The current (mutated) weights the arbiter reads.
    pub current: NeedWeights,
    /// Events folded into `current` (the determinism anchor, like `journal_serial`).
    pub serial: u64,
    /// The turn of the last integrity/material audit (§6.1/§6.3; the integrity
    /// audit runs every turn at both boundaries — observability only).
    pub last_audit_turn: i32,
}

impl AiBlackboard {
    pub fn weight_state(&self) -> &WeightState;
    pub fn need_weight(&self, kind: NeedKind) -> i32;   // WeightState.current[kind]

    // — mutation: goal selection and events only —
    fn set_goal(&mut self, goal: Goal);                  // writes base + resets current
    fn apply_weight_event(&mut self, event: &AiVisibleEvent);  // §4 fold
    fn rebuild_weights(&mut self);                       // resync repair
}
```

### 2.4 `NeedTask` / `ThreatTask`, `NeedScores`, `TaskDecision`

```rust
/// Why a task is being considered — the explainability anchor (the log/HUD).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskReason {
    /// The goal's base weight alone (no event raised it).
    Goal,
    /// An event raised or re-weighted the task.
    Event { kind: AiVisibleEventKind },
    /// The periodic integrity/material audit raised it (§6).
    Audit,
    /// A threat anchor (a spotted enemy / a mine) raised Attack/Defense.
    Threat { cell: Point },
}

/// A need — the slow intents the goal and the events weight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NeedTask {
    pub kind: NeedKind,
    /// The event-mutated weight (`NeedWeights` slot).
    pub weight: i32,
    /// The per-turn urgency from the value-function features (§5).
    pub score: i32,
    pub reason: TaskReason,
}

/// A threat — a spotted/mine/attacked signal. It is a task of kind `Attack` or
/// `Defense` whose `score` is the threat pressure and whose `weight` is the
/// threat's own ring weight (`ThreatMemory`'s `w(e)`, §5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThreatTask {
    pub kind: ThreatKind,
    pub weight: i32,
    pub score: i32,
    pub cell: Point,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreatKind {
    EnemySpotted,
    EnemyLost,
    UnitAttacked,
    UnitDestroyed,
    MinefieldSpotted,
    AttackAggregate,
}

/// The ranked task candidates of one tick (the arbiter's input).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NeedScores {
    /// `scores[i]` = `weight(kind) + urgency(kind)` for the i-th `NeedKind`.
    pub scores: [i32; NeedKind::COUNT],
}

/// What the arbiter chose — the determinism anchor and the HUD/report record,
/// the `StrategyDecision` analog (`types.rs:239`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskDecision {
    pub scores: NeedScores,
    pub task: NeedKind,
    pub reason: TaskReason,
    pub turn: i32,
    pub seq: u64,
    pub journal_seq: u64,
}
```

## 3. Goal → profile (VictoryType → base weights)

`GoalProfile::for_goal` is a pure table lookup, the `StrategyProfile::for_strategy`
analog. The base weights are the owner's "starting point": a `Duration` goal
biases the destructive/posture needs, a `Score` goal the growth needs — then
events move them (§4). The tables are initial values to be measured by the
training harness (the `map-aware-strategy.md` §4 discipline); the sign and scale
are driver data, not canon.

```rust
impl GoalProfile {
    pub fn for_goal(goal: Goal, opponent: Opponent) -> Self {
        match goal.victory {
            VictoryType::Duration => Self::duration_default(goal, opponent),
            VictoryType::Score => Self::score_default(goal, opponent),
        }
    }
}
```

| Need / bias | `Duration` (destroy or outscore by N) | `Score` (first to N colonists/ecospheres) |
|---|---|---|
| `economy` | medium (the war economy) | **high** (grow the population) |
| `attack` | **high** (destroy the enemy) | low (attack only to defend growth) |
| `defense` | medium-high | medium |
| `scouting` | medium (find the enemy) | medium (find safe expansion land) |
| `utilization` | high (convert stock into an army) | high (convert stock into ecospheres) |
| `integrity` | medium (keep the complex producing) | medium |
| `score` | low (points are a tie-breaker at the limit) | **highest** (the winning resource) |
| `strategy_bias` | +N to `TankHorde`/`FastAttack`/`Missiles`/`Air` (the combat postures) | +N to `CombinedArms`/`Espionage` (the growth postures); −N to `ScoutHorde` |

The `strategy_bias` is a signed, capped additive term (the `PRESSURE_CAP` rule
of `rules.rs:81`); a bias must not exceed the ±4 pressure cap so one goal cannot
silence the geography.

## 4. Events mutate the weights (the fold)

The event source is the existing per-slot journal (`AiVisibleEvent`,
`event_model.rs:13–231`), delivered through `AiBlackboard::push_event`
(`blackboard.rs:544`). `apply_weight_event` folds each event into
`WeightState.current` — the same incremental discipline as
`ThreatMemory::apply_threat_event` / `BasePlan::apply_plan_event`
(`ai-memory-architecture.md` §2). The current weights are:

```text
current(kind) = clamp( base(kind) + Σ event_delta(kind) · decay(age(e)) , 0, WEIGHT_CAP )
```

| `AiVisibleEvent` variant | Need deltas | Rationale |
|---|---|---|
| `EnemySpotted` | `attack +2`, `defense +2`, `scouting −1` | the enemy is known — fight and guard, stop blind searching |
| `EnemyLost` | `scouting +2`, `attack −1` | the enemy vanished — search again |
| `UnitDestroyed` (own) | `attack +2`, `defense +1` | replace the loss, guard the base |
| `UnitAttacked` | `defense +2`, `attack +1` | a live threat on own units |
| `AttackAggregate` | `attack +2`, `defense +1` | pressure on a spotted enemy |
| `Production` (combat type) | `attack +1`, `economy −1` | the army grew; economy need falls |
| `Production` (ecosphere type) | `score +2`, `economy −1` | population grew toward the limit |
| `Research` | `economy +1` | tech opens spending |
| `Sabotage` | `integrity +2`, `defense +1` | repair what was sabotaged |
| `Industry` (power) | `integrity +2`, `economy +1` | a power problem is an integrity problem |
| `MinefieldSpotted` | `defense +2`, `scouting +1` | a hazard to clear/avoid |
| `ResourceOpenAggregate` | `economy +2`, `expansion` (economy) | a deposit to mine |
| `EnemyCompositionAggregate` | `attack +1`, `defense +1` | the enemy composition is known — counter it |
| `Phase` | **decay step** — every weight decays `+1` toward `base` | a quiet turn cools the event bias |
| `Chat` / `OrderRejected` | none | host facts, not inputs |

Rules (the `strategic-layer-design.md` §4.3 discipline):

- **Capped and saturating.** Every weight is clamped to `[0, WEIGHT_CAP]`
  (`WEIGHT_CAP = 32` initial); deltas are `saturating_add`. No weight can
  overflow or go negative.
- **Decay.** At each `Phase` the current weight moves one step toward `base`
  (integer, `+1`/−1). This is the "events are a window, not a lifetime" rule —
  the same freshness idea as `CENSUS_FRESH_TURNS` (`rules.rs:78`). The decay
  keeps the fold a pure function of the bounded window.
- **Resync repair.** A resync clears the journal and the aggregates in
  `ViewHistory` repair the missed events (`blackboard.rs:497-501`); the weight
  fold recomputes `current = base + fold(aggregates + retained tail)`, exactly
  like the census/strategy repair. A rebuilt `WeightState` must equal the one a
  run without the overflow produced (§8 gate).
- **Fold == recompute.** `rebuild_weights()` must equal `fold(events)`, pinned
  by the equivalence gate on randomized event sequences (the F2c pattern of
  `ai-memory-architecture.md` §5 item 5).

## 5. Task weighting and selection (the arbiter)

The arbiter runs **once per tick, before the tree tick** (the `strategy::tick`
call site, `bt/driver.rs:554-562`). It is pure on `&AiBlackboard` + `&GoalProfile`
and consumes the driver RNG only in the optional roll.

```rust
// max_drivers/src/goal/arbiter.rs (design sketch)

/// Pure: blackboard + weights → per-need scores. No RNG, no mutation, no I/O.
pub fn score_tasks(blackboard: &AiBlackboard) -> NeedScores;

/// Pure: the deterministic maximum, ties by `NeedKind` declaration order.
pub fn select_task(scores: &NeedScores) -> NeedKind;

/// The optional weighted roll over the driver RNG (`roll_strategy` analog, off
/// by default). Non-positive scores never win.
pub fn roll_task(rng: &mut DriverRng, scores: &NeedScores) -> NeedKind;

/// The layer's only mutation: writes `current_task` + the `TaskDecision`.
pub fn apply_task(blackboard: &mut AiBlackboard, task: NeedKind);
```

**The score.** For each `NeedKind` the arbiter computes:

```text
scores(kind) = WeightState.current[kind]            (the slow event-mutated weight)
             + urgency(kind, view)                  (the fast per-turn score)
```

`urgency` is a value-function fold over the already-computed features — the
`ValueWeights`/`ValueField` machinery, not new scans:

| Need | `urgency` (positive = do it now) |
|---|---|
| `Economy` | `+w·F_resource` at the best uncovered mine site, `+` power shortage, `+` idle factories |
| `Attack` | `+P(t)` of the best visible/remembered target (`action_value`, `value.rs:458`) |
| `Defense` | `−w·F_threat` at the hub (more threat → more defense), `+` damaged own units |
| `Scouting` | `+` count of unscouted **land** frontier cells (`Geography` + `scouted`, §6.2) |
| `Utilization` | `+material_pressure` (stock above the reserve, §6.1) |
| `Integrity` | `+` audit findings (repair/connect/rubble, §6.3) |
| `Score` | `+team_points` growth shortfall toward `limit` (`ViewEconomy.team_points`) |

**Threats.** A threat does not create a new `NeedKind`; it **raises** the
`Attack`/`Defense` score through the `urgency` term (the `ThreatTask.score` is
the threat pressure `T(c)` near the hub, already maintained by `ThreatMemory`).
The `TaskReason` records which threat/anchor raised the winning task, so the
log line names the cause (`Task chosen: Defense (reason Threat @ 12,34, weight
8 + score 5)`).

**playact integration.** The selection itself is a
`playact::UtilitySelector` over the seven needs — the exact `utility.rs`
construction: each `UtilityChild` carries the need's `score = weight + urgency`
and reads the active `WeightState` from the selector's world; the integer score
is mapped to `[0, 1]` by the min-max shift, and the identity `UtilityCurve::Linear`
keeps the ranking bit-identical to the integer `argmax` (`utility.rs:111-181`).
This is the owner's "weighted choice, not an if-then tree" made literal: the
top-level branch order is the utility ranking, not a hard-coded `ReactiveSelector`
priority.

**Anti-flap.** A task may change every tick (the arbiter is per-turn); the
`current_task` switch does **not** re-lock the tree the way a strategy switch
does. The atomic-command idempotence that matters is already guarded by the
`issued`/`construction_sites`/`upgrade_issued` intents (`blackboard.rs:613-672`),
and a weight change is hysteresis-guarded at the source (weights change only
through the §4 fold, which is decayed and capped). The strategic layer's
hysteresis (X=+2, cooldown 10) stays **exactly** where it is — it guards posture
switches, not task switches (§7.2).

## 6. The three base-strategy needs

### 6.1 Material utilization (anti-stagnation)

> An unspent resource is stagnation: reserve ≈ 30% of capacity; above that the
> AI must force spending (development / units). The metric lives in Needs.

- `MATERIAL_RESERVE_PERCENT: i32 = 30` — the reserve share of capacity (the
  owner's number; distinct from `RESERVE_GOAL_PERCENT = 50`, the defense-reserve
  share of `profile/reserve.rs:29`).
- `material_pressure = stock − reserve·capacity/100`, saturating at `0`; when
  positive it raises `NeedKind::Utilization` (weight via `Industry`-like audit,
  and `urgency`). Above the reserve the `Utilization` task wins and the trees
  force spending — produce units, buy upgrades, expand — instead of banking.
- **Read (Fair Play, N12).** The raw-material stock is the sum of
  `view.economy.complexes` raw cargo plus own-unit `storage`
  (`observer.rs:210-211`); the capacity is the complexes' storage. If the
  capacity is not directly exposed by `ViewEconomy`, it is a **CG-class gap**:
  record it in `strategic-layer-gaps.md` §2 and degrade the need to `0` until an
  additive `PlayerView` extension lands (missing data degrades a score, never
  correctness — `strategic-layer-design.md` §5).

### 6.2 Geography-aware scouting

> Do not search for the enemy base in the sea / impassable ground; account for
> the map terrain.

- The `Geography` projection (`strategy/geography.rs`) already classifies every
  cell from the public surface (`land`/`water`/`coast`/impassable), and the
  `scouted`/`surveyed` memories (`blackboard.rs:341-342`) record what the slot
  has actually seen. The scouting need scores **only land frontier cells** —
  the nearest unscouted cells on the same land mass reachable by own units.
- The existing `safe_recon_cells` / `explore_destination`
  (`bt/tree/economy/scouting.rs:185/227`) already filter water/impassable cells;
  the goal layer formalizes this as the `NeedKind::Scouting` `urgency` and feeds
  the same filtered frontier to the search branch. Sea/impassable cells are
  **excluded from the candidate set**, not merely down-weighted — the enemy base
  cannot stand there.

### 6.3 Complex integrity (the per-turn audit)

> Per-turn audit: what to repair, what to connect by pipeline, what to
> accelerate, where to clear rubble.

- An audit runs **every turn, at the start and at the end of the turn**
  (`INTEGRITY_AUDIT_CADENCE = 1`, `audit_phase: Begin | End`). This is a hard
  requirement: a destroyed pipeline must not leave the complex disconnected for
  a whole cadence window. It reads the `BasePlan` (ai-memory-architecture.md
  §1.2) plus the existing conditions — `damaged_own_unit` (`conditions.rs:42`),
  `station_detached` (`:286`), `connector_needed` (`:300`),
  `factory_exit_blocked` (`:279`) — and the `Complex` list of `ViewEconomy`.
- Findings raise `NeedKind::Integrity`:
  - **repair** — a damaged building/unit (highest urgency);
  - **connect** — a detached station needs a connector/pipeline;
  - **accelerate** — a power shortage throttles production (`power_shortage`);
  - **clear rubble** — rubble cells block a factory exit / a build site.
- Rubble is a non-unit object (`object-classifier.md`); if the rubble cells are
  not exposed by `ViewMap`, it is a CG-class gap and the "clear" sub-finding
  degrades to `0` until an additive extension lands. The audit runs at both
  turn boundaries and is cheap (conditions + `ViewEconomy`, no full map scan);
  `WeightState.last_audit_turn` records the last run for observability only.

## 7. Integration with playact, `AiBlackboard` and `evaluate_strategy`

### 7.1 The strategic layer — goal bias, unchanged contract

The goal-less `score_strategies` (`rules.rs:225`) stays; the driver tick scores
through the goal-aware `score_strategies_for_goal`, and its `MatchStart` baseline
and challenger use the same goal-aware selection
(`starting_strategy_for_goal`, `evaluate_strategy_for_goal`). The goal adds one
additive, capped term before `select_strategy`:

```rust
// the goal bias is added to the raw table before the census/event pressure:
raw[kind] = geography_table[kind] + goal_profile.strategy_bias[kind];  // then + pressure
```

The bias is the difficulty-gated table of §3 (a posture the difficulty does not
offer receives zero) and is clamped to ±`PRESSURE_CAP`, exactly like one pressure
class. The `fn(&AiBlackboard) -> Strategy` contract (`rules.rs:172`), the purity
(shared borrow, no `rng_mut()`), the triggers and the hysteresis (`triggers.rs`)
are **untouched**. The goal bias changes *what the evaluator scores*, never
*when it runs* — the same boundary the memory layer already respects
(`ai-memory-architecture.md` §4.3).

### 7.2 The task arbiter — a new service above the trees

The arbiter runs in the driver tick **before** the tree tick, exactly where
`strategy::tick` runs today (`bt/driver.rs:554-562`), and a playact `Service`
hosts it (the `playact-adoption.md` §2.6 construction). It writes
`blackboard.current_task: Option<TaskDecision>` (the `current_strategy` analog,
`strategy_state.rs:51`), which the trees' top-level `ReactiveSelector` reads to
pick the branch. The branches (combat/build/scout/eco/… subtrees) stay as
executors; only the *selection among them* becomes data.

### 7.3 `AiBlackboard` / playact typed slots

| State | Slot |
|---|---|
| `WeightState` | `Key<WeightState>` (typed playact slot, `state.rs` derive) |
| `current_task` / `last_task` | `Key<GoalState>` (the `StrategyState` analog in `goal.rs`) |
| `GoalProfile` (active) | a node-config param baked into the tree (`StrategyProfile` precedent, `playact-adoption.md` §1.3), **not** a slot |

The memories the arbiter reads (`ThreatMemory`, `BasePlan`, `ValueField`,
`ValueWeights`) are already typed slots per `playact-adoption.md` D3 — the goal
layer reuses them, it does not duplicate them.

## 8. Determinism

1. **No CRC participation.** `WeightState`, `current_task` and the goal are
   slot-local `AiBlackboard` data, outside the snapshot by construction (N2).
   They never touch the `GameEvent` bus, `seq` assignment, `snapshot_bytes` or
   the CRC — the invariant `strategic-layer-design.md` §6 pins.
2. **Pure fold.** `current = clamp(base + Σ event_delta · decay(age), 0, cap)`
   over integer weights, saturating adds, declaration-order ties. Two runs of
   one `match_seed` with the same events give the same weights, the same task,
   the same commands, the same snapshot bytes (F2/G2).
3. **Randomness: `match_seed` only.** The optional `roll_task` consumes
   `DriverRng` (seeded `hash(match_seed, driver_id, slot, DRIVER_API_VERSION)`,
   `rng.rs:44`); `score_tasks`/`select_task`/`apply_task` are RNG-free.
   `thread_rng`/`SystemTime`/`Instant` are forbidden (HR-3.4).
4. **Equivalence gate.** `rebuild_weights() == fold(events)` on randomized event
   sequences and on every resync — a drift is a determinism bug, not a tuning
   issue (the `ai-memory-architecture.md` §5 item 5 rule).
5. **G1.** `phase5_ai_determinism` and `p7` are not re-pinned: the goal layer
   never runs for `Builtin` slots, and phase 6 leaves all 16 pins green.

## 9. Implementation plan

All phases are additive (N10), land in `max_drivers/src/goal/` +
`bt/blackboard/goal.rs` + one touch of `strategy/rules.rs` and
`strategy/triggers.rs` (phase 6); nothing in `max_core` (N9), the built-in
`AiPlayer` (N1), the `PlayerView`/event vocabulary (no version bump) or the
`Command`/`DriverSignal` contract moves.

| Phase | Status | Work | Gates | Must not break |
|---|---|---|---|---|
| **1. Structures** | Done | `goal/` module + `bt/blackboard/goal.rs` child module: `Goal`, `GoalProfile`, `NeedWeights`, `NeedKind`, `WeightState`, `NeedTask`/`ThreatTask`, `NeedScores`, `TaskDecision`; `AiBlackboard` accessors (`weight_state`, `need_weight`, `current_task`) | unit tests per module (`#[cfg(test)]`); `AiBlackboard` still `Clone`/`Debug`/`PartialEq` | the strategic layer, `evaluate_strategy`, `DRIVER_API_VERSION`, `ValueWeights` defaults |
| **2. Goal → profile** | Done | `GoalProfile::for_goal(goal, opponent)`; the base-weight and `strategy_bias` tables | table tests (`Duration` vs `Score` bias); `Goal::of_view` test | `StrategyProfile::for_strategy`, the profile tables |
| **3. Event fold** | Done | `apply_weight_event` (the §4 delta table), the `Phase` decay, `rebuild_weights` on resync | equivalence gate `fold == rebuild`; resync repair test | the journal ring (`JOURNAL_CAPACITY`), `journal_serial`, the census fold order |
| **4. Arbiter** | Done | `score_tasks`/`select_task`/`roll_task`/`apply_task`; the urgency table over `ValueField`/`ThreatMemory`/`BasePlan`; the playact `UtilitySelector` selection | arbiter tests (tie order, non-positive never wins, roll); two-run determinism | `strategy::tick` cadence + hysteresis, the demo `reference_tree` |
| **5. BT consumption** | Done | the top-level `ReactiveSelector` reads `current_task`; wire the three base needs (`Utilization`/`Scouting`/`Integrity`) into the corresponding branches | `bt_driver`/`bt_scouting`/`bt_training`/`strategy_layer` suites stay green | the branches' `Command` assembly, `issued`/`construction_sites` idempotence |
| **6. Strategic integration** | Done | wire the goal bias into the tick path: `score_strategies_for_goal` for the cadence scores, `starting_strategy_for_goal` for `MatchStart` and `evaluate_strategy_for_goal` for the challenger (one additive, capped term); the full determinism gate | the two-run pin; G1 (no CRC re-pin); `cargo fmt`/`clippy` green | `evaluate_strategy`, `choose` (hysteresis), `select_strategy`/`roll_strategy`, the goal-less `score_strategies`/`starting_strategy` |

**What is explicitly not broken:** the built-in `AiPlayer` (N1), the
`PlayerView`/`AiVisibleEvent` vocabulary (N10), the `Command`/`DriverSignal`
contract and the ownership/rate filters, the `DriverRng`/`driver_seed` scheme,
the strategic layer's cadence and hysteresis, and the `ThreatMap`/`ThreatMemory`/
`BasePlan`/`ValueField` public surfaces. Phases 1–5 are independently mergeable;
phase 5 wires the goal fold and task arbiter into the tick path and phase 6 wires
the goal bias into its strategic scoring, so both carry the two-run pin.

## 10. Risks and open questions

| Risk | Probability / impact | Mitigation |
|---|---|---|
| Task oscillation (the arbiter flaps between needs) | medium / medium | decay + caps on the weights (§4); per-turn task switch is cheap and idempotence-guarded by the intents (§5) |
| The goal bias overrides the geography (a Score goal on a sea map) | medium / low | the bias is capped at the `PRESSURE_CAP` scale; the geography table still sets the baseline (§3/§7.1) |
| The material/score reads are not exposed by the view | medium / medium | CG-class gap register + degrade-to-0 (§6.1/§6.3); additive `PlayerView` extension (N10) |
| Fold drift from a recompute | low / high | the equivalence gate; integer saturating math; the pure `base` anchor |
| A goal switch mid-match (a re-configured victory type) | low / low | goals are match-fixed; a change is a fresh `set_goal` that resets `current = base` deterministically |

**Open questions (for the Analyst/owner):**

1. **Base-weight calibration** — the §3 table numbers are initial; the training
   harness (R1–R8 / M1–M5) must measure them before the layer ships as the
   default. Until then the strategy bias rides the existing **opt-in** strategic
   layer (`"strategy":"auto"`), and the task decision stays a read-only indicator
   for the trees.
2. **The material-capacity and rubble reads** — whether `ViewEconomy`/`ViewMap`
   already expose them, or they become new `CG-*` entries (the Analyst owns the
   register; implementation order per the owner).
3. **`WEIGHT_CAP` and `INTEGRITY_AUDIT_CADENCE`** — the initial values (`32`,
   `10`) are tunable data; the harness decides.
4. **Enable-by-default policy** — like `strategic-layer-design.md` §10 item 3:
   opt-in until a tuned rule set is measured; the owner decides when it may
   become the default.
