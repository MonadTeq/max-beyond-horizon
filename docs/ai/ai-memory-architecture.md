# AI memory architecture — event-driven threat, base plan and value in the driver

> Status: **DRAFT design** (role: Architect, DeepSeek v4 Pro; 2026-12-17).
> Owner decision (the task): the driver keeps three **event-driven** memories —
> threats per cell/enemy/team, a persistent base build plan, and a value
> function — all slot-local on `AiBlackboard`, outside the simulation and the
> CRC. Recalculation happens **only on events**, never per turn; a resync
> repairs the memory from the aggregated observation. The built-in `AiPlayer`
> stays untouched (N1), and the `evaluate_strategy` / hysteresis contract is
> not replaced — the memory feeds it.
>
> Canon: [`architecture/ai-plugin-design.md`](../architecture/ai-plugin-design.md)
> N2/N5/N9/N10/N12 (§160–170), §4.6.2 (the event list), §4.6.4 (resync +
> aggregates), §4.6.6 (the driver RNG), §4.6.8 (the BT recommendation);
> the strategic layer
> [`strategic-layer-design.md`](strategic-layer-design.md) §3–§6,
> [`strategy-triggers.md`](strategy-triggers.md) §2 (the hysteresis),
> [`map-aware-strategy.md`](map-aware-strategy.md) §3 (the value-function
> precedent), [`strategic-layer-gaps.md`](strategic-layer-gaps.md) §2
> (`CG-*`); the port `game-client/crates/max_drivers/src/bt/blackboard.rs`
> (`AiBlackboard`, `ThreatMap`, `SeenEnemy`), `.../bt/blackboard/{census,
> strategy_state}.rs`, `.../bt/heuristics/scoring.rs` (`E_mine`, `E_build`,
> `P(t)`), `.../strategy/{rules,triggers,types}.rs`, `.../rng.rs`.

## 0. Decision summary

| № | Decision | Choice |
|---|---|---|
| D1 | Memory lives where | On `AiBlackboard`, as three child modules next to `census`/`strategy_state` (the HR-2.2 split) — `threat_memory`, `base_plan`, `value`. Owned driver data, no `GameState` name exists (N2, §2) |
| D2 | Update model | **Event-driven + incremental**: each `AiVisibleEvent` updates only the affected region/anchor/plan item; a `resync` rebuilds from the view + aggregates. No per-turn recompute (§3) |
| D3 | Threat | `ThreatMemory { field, anchors, teams }` — the persistent successor of the per-view `ThreatMap::from_view`; `ThreatMap` stays as the pure reference + resync repair (§2.1) |
| D4 | Base plan | `BasePlan` — a DAG of `PlanItem { what, site, priority, reason, state }` with a topological build order; the tree's build branches become consumers, not re-derivers (§2.2) |
| D5 | Value | `V(c) = Σ wᵢ·Fᵢ(c)` over integer features (threat / resource / proximity / front / connectivity); `ValueWeights` is profile data + a slot override, learnable offline (§4) |
| D6 | BT reads | Conditions/actions read `threat_memory()` / `base_plan()` / `value_at()` instead of recomputing; `evaluate_strategy` + hysteresis are **unchanged** (§5) |
| D7 | Determinism | Memory is a pure fold over (seed, view sequence, event sequence); integer arithmetic, cell/id tie-breaks, driver RNG only. Outside the snapshot, outside the CRC (§6) |
| D8 | Scope | Additive (N10): no `PLAYER_VIEW_VERSION` bump, no `DRIVER_API_VERSION` bump, no new crate, the demo `reference_tree` untouched (§7) |

## 1. Structures on `AiBlackboard`

All three memories are fields of `AiBlackboard` (`bt/blackboard.rs:221`), split
into child modules exactly like the existing `census`/`strategy_state` (the
`mod census; mod strategy_state;` pattern at `:36–37`). Everything is owned,
`#[derive(Debug, Clone, PartialEq, Eq)]`, and has no `serde` derives — the
blackboard is **not** serialized anywhere (§2.4).

### 1.1 `threat_weights` — the threat memory

Today `AiBlackboard::threat_map()` (`blackboard.rs:614–619`) rebuilds a
`ThreatMap` from the current `PlayerView` **on every call**, and every
condition/action that needs a threat does so per tick. The memory turns that
into a persistent, event-maintained field with three granularities the owner
named — **per cell**, **per unit (enemy)** and **per team**:

```rust
// max_drivers/src/bt/blackboard/threat_memory.rs (design sketch; impl — Developer)

/// One enemy anchor of the threat memory — the event-maintained successor of
/// `ThreatEntry`. `weight` and `reach` come from the static type table and the
/// visible/spotted distinction, exactly as `ThreatMap::from_view` computes them
/// today (`blackboard.rs:88–122`); nothing is read from the simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThreatAnchor {
    pub cell: Point,        // last known cell
    pub unit_type: UnitType,
    pub team: TeamId,
    pub weight: u32,        // w(e) = base_weight · attack(e) · shots(e)
    pub reach: i16,         // R(e) = range(e) + attack_radius(e)
    pub turn: i32,          // turn of the last refresh
    pub last_seq: u64,      // seq of the last event that refreshed it
}

/// One enemy team's aggregate threat (the "per команда" view).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TeamThreat {
    pub anchors: u16,       // how many enemy units of this team anchor the field
    pub total_weight: u64,  // Σ w(e) over the team's anchors
    pub strongest: Option<Point>,
}

/// The accumulated threat field `T(c)` per cell, plus its anchors.
///
/// `field[i]` is the ring sum `T(c) = Σ w(e)·(R(e) − d∞(e,c))/R(e)` of the
/// analyst's §3.3 — the same integral sum `ThreatMap::damage_at` computes, but
/// **maintained incrementally**: an `EnemySpotted` paints the anchor's ring
/// around its cell, an `EnemyLost`/`UnitDestroyed` unpaints it. Integer
/// arithmetic, saturating (a full rebuild must equal the fold, §6).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThreatMemory {
    pub field: Vec<i32>,                     // MAP_TILES
    pub anchors: BTreeMap<u16, ThreatAnchor>,// id → anchor (ascending id)
    pub teams: BTreeMap<TeamId, TeamThreat>, // the per-team aggregates
    pub serial: u64,                         // events folded since the last rebuild
}

impl AiBlackboard {
    /// The event-maintained threat field (the tick path reads this, not `threat_map`).
    pub fn threat_memory(&self) -> &ThreatMemory;
    /// `T(c)` — the accumulated threat at `cell`.
    pub fn threat_at(&self, cell: Point) -> i32;
    /// `T(c) ≥ hits(u)` — the oracle's `Ai_IsDangerousLocation`.
    pub fn is_lethal_for(&self, unit: &ViewUnit) -> bool;
    /// The anchor of one enemy id.
    pub fn threat_anchor(&self, id: u16) -> Option<&ThreatAnchor>;
    /// The aggregate threat of one enemy team.
    pub fn team_threat(&self, team: TeamId) -> Option<&TeamThreat>;
    /// The nearest enemy anchor to `cell` (ties: cell order, then id).
    pub fn nearest_anchor(&self, cell: Point) -> Option<ThreatAnchor>;

    // — mutation: events only —
    fn apply_threat_event(&mut self, event: &AiVisibleEvent);  // §3 table
    fn rebuild_threat(&mut self);                               // resync repair
}
```

`threat_map()` stays as a public, pure function of the view. It becomes the
**reference** used by tests, by the resync rebuild, and by the two-run gate
that pins `incremental == from_view` on random event sequences (§6). The
memory does not replace `ThreatMap`; it caches its result and keeps it fresh
without rescanning the view.

### 1.2 `base_plan` — the persistent build graph/queue

Today the "build order" is implicit: the `Selector` priority of
`training_tree_for` (`bt/driver.rs:136–401`) plus one condition/action per
branch, each re-deriving *what to build next* every tick from the view. The
`base_plan` makes that order **persistent and explainable** — a DAG of items
with a reason each, so the tree consumes a plan instead of re-deciding it:

```rust
// max_drivers/src/bt/blackboard/base_plan.rs (design sketch)

/// Why a plan item was created — the event/view fact that justified it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanReason {
    ResourceOpen { grid: Point, kind: ResourceKind },   // ResourceOpenAggregate
    PowerShortage { complex: i16 },                     // Industry
    ArmyBelow { target: u32 },                          // UnitDestroyed / Production
    FactoryEmpty { complex: i16 },                      // Production / view
    PlantExpansion { plant: UnitType, factories: usize },
    Defense { structure: UnitType, threat: i32 },       // UnitAttacked / MinefieldSpotted
    Profile { strategy: AiStrategy },                   // the strategy directive
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanState { Planned, InProgress, Done, Dropped }

/// One node of the build graph: what, where, in what order, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanItem {
    pub id: u32,            // monotonic, the deterministic order key
    pub what: UnitType,     // the building/unit to produce
    pub site: Point,        // where (a building corner; the anchor for a producer)
    pub priority: u32,      // queue order (lower = sooner)
    pub reason: PlanReason,
    pub state: PlanState,
    pub planned_seq: u64,
    pub planned_turn: i32,
}

/// The persistent build plan: a DAG over `items` with a topological order.
///
/// An edge `(a, b)` means `b` requires `a` done first (a plant must exist
/// before the units it produces). `order` is the topologically sorted id list
/// — the build queue the tree walks. Bounded (§6): `MAX_PLAN_ITEMS`, the
/// oldest dropped items kept in `dropped` with their `PlanReason` for the log.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BasePlan {
    pub items: BTreeMap<u32, PlanItem>,
    pub edges: Vec<(u32, u32)>,   // dependency: the second requires the first
    pub order: Vec<u32>,          // topological id order (the queue)
    pub dropped: Vec<(u32, PlanReason)>, // bounded, drop-oldest
    pub serial: u64,
}

pub const MAX_PLAN_ITEMS: usize = 64;

impl AiBlackboard {
    pub fn base_plan(&self) -> &BasePlan;
    /// The queue head whose dependencies are `Done`/absent and whose `what`
    /// the slot can afford — the build branch's single read.
    pub fn next_ready_plan(&self) -> Option<&PlanItem>;
    pub fn plan_state(&self, id: u32) -> PlanState;

    // — mutation: events only —
    fn apply_plan_event(&mut self, event: &AiVisibleEvent);  // §3 table
}
```

The plan is a **memory**, not a new executor: the existing branches
(`BuildBuilding`, `ProduceUnit`, `AllocateMining`, the factory bootstrap) keep
issuing the `Command`s; they only take *which* item from `next_ready_plan()`
instead of re-deriving the target from the view every tick. `site` is the
existing `construction_sites`/`best_*_site` commitment, promoted to a plan
field so the reason travels with it.

### 1.3 `value` — the cell/action value estimate

The value memory caches the weighted feature sum the site/target scorers
already compute (`heuristics/scoring.rs`: `E_mine` at `:30`, `E_build` at
`:150`, `P(t)` at `:359`), and generalizes it behind one tunable weight block.
§4 defines the form; the structure is the cached field plus the weights:

```rust
// max_drivers/src/bt/blackboard/value.rs (design sketch)

/// The weights of the value function — profile data, learnable offline (§4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValueWeights {
    pub threat: i32,        // w for F_threat(c) = T(c)
    pub resource: i32,      // w for F_resource(c) = Ore(c)
    pub proximity: i32,     // w for F_proximity(c) = d∞(c, hub)
    pub front: i32,         // w for F_front(c) = d∞(c, nearest anchor)
    pub connectivity: i32,  // w for F_conn(c) = Connectivity(c)
    // target terms (the existing P(t) weights)
    pub target_priority: i32,
    pub target_worth: i32,
    pub target_distance: i32,
    pub target_damage: i32,
}

/// The cached `V(c)` field + the weights that produced it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValueField {
    pub cells: Vec<i32>,      // MAP_TILES
    pub weights: ValueWeights,
    pub serial: u64,
}

impl AiBlackboard {
    /// `V(c)` — the cached cell value (rebuilt lazily, §4.3).
    pub fn value_at(&self, cell: Point) -> i32;
    /// The active weight block (profile + slot override).
    pub fn value_weights(&self) -> ValueWeights;
    /// `P(t)` — the action value for one attacker against one target.
    pub fn action_value(&self, attacker: &ViewUnit, target: &ViewEnemyUnit) -> TargetScore;

    // — mutation: a weight change, a resync, or an event that dirties a region —
    fn rebuild_value(&mut self);
}
```

### 1.4 Serialization and lifetime — slot-local, outside the snapshot

These memories are **never serialized**. They are the driver's `W`
(`ai-plugin-design.md` §4.6.8), and driver state is outside the snapshot by
construction (N2, `ai-plugin-design.md:160`):

- They live in the driver's own memory for the match, cloned into the driver
  thread with the rest of the blackboard (the `AiBlackboard::new` /
  `EventDriverHost` path, `event/host.rs:490–509`); nothing is written to the
  replay, the snapshot bytes or the CRC.
- On a `resync` (a lost event window, `blackboard.rs:485–489`) the memories
  are **rebuilt from the observation** — the aggregated `ViewHistory` plus the
  fresh `PlayerView` — exactly like the journal/census repair
  (`strategic-layer-design.md` §4.3). A rebuilt memory must equal the one a
  run without the overflow would have produced (§6 gate).
- `clone`/`Debug`/`PartialEq` are for the driver's own diagnostics and the
  tests, not for persistence. No `Serialize`/`Deserialize` derive is needed or
  wanted: the type has no name for a `GameState` and no on-disk form.

## 2. Events — what recalculates what

The event source is the existing per-slot journal (`AiVisibleEvent`,
`event_model.rs:13–231`), delivered through `AiBlackboard::push_event`
(`blackboard.rs:522`). The memory folds the journal **incrementally**: each
event updates only its own region/anchor/plan item, keyed by the `serial`
already counted by `journal_serial` (`blackboard.rs:281`). A new
`AiVisibleEvent` does **not** trigger a full rescan; only the table below runs.

| `AiVisibleEvent` variant | Memory updated | Recalculation scope |
|---|---|---|
| `EnemySpotted { unit, unit_type, grid, team, .. }` | threat (`ThreatAnchor` add + paint ring `R(e)` around `grid`; the `TeamThreat` row) | the Chebyshev ring of `R(e)` around `grid` + one anchor + one team row |
| `EnemyLost { unit, grid, .. }` | threat (unpaint ring, drop the anchor); `seen` | one ring + one anchor + one team row |
| `UnitAttacked { unit, grid, .. }` | value (the front term near the victim), `base_plan` (`Defense` item when the pressure crosses the profile threshold) | the victim's ring + at most one plan item |
| `UnitDestroyed { unit_type, grid, .. }` | threat (an own loss raises the local threat), `base_plan` (`ArmyBelow` → `ProduceUnit` item) | one ring + one plan item |
| `Production { unit_type, builder, .. }` | `base_plan` (mark the item `Done`, re-link the factory item); value (own army strength) | one plan item |
| `Research { topic, level }` | value (the reach/range of the affected own types shifts the front/threat terms) | the affected type row, lazily |
| `Sabotage { unit, captured, .. }` | `base_plan` (drop the unit's pending items), threat | the affected ids |
| `Industry { complex, .. }` | `base_plan` (`PowerShortage` → `PowerGenerator`/`PowerStation` item) | one complex, one plan item |
| `MinefieldSpotted { grid, mine_type }` | threat (a mine = a hazard anchor with `reach` from the type) | the mine's ring |
| `ResourceOpenAggregate { grid, kind, .. }` | value (the resource term of `grid`), `base_plan` (`ResourceOpen` → mine item with the reason) | one cell + one plan item |
| `AttackAggregate { enemy, .. }` | value (the front term of that enemy) | one enemy |
| `EnemyCompositionAggregate { unit_type, team, .. }` | threat (the team row), `base_plan` (counter-production) | one team row |
| `Phase { .. }` | none (the cadence anchor only, `strategy-triggers.md` §2) | none |
| `Chat` / `OrderRejected` | none (host facts, `event_model.rs:316`) | none |

**The owner's informal names map onto this journal** as: *spotted* →
`EnemySpotted`/`EnemyLost`; *attack* → `UnitAttacked`/`AttackAggregate`;
*destroyed* → `UnitDestroyed`; *built* → `Production` (a **unit** spawn —
building *completion* has no dedicated event today, it is read from the view's
`own_units`/`FinishedWorkReady`); *mine-depleted* → **no dedicated event
today** — a resource cell falling to `amount == 0` is read from
`view.map.resources` on the mine-allocation pass. The two are event-vocabulary
gaps of the same class as the `CG-*` register (`strategic-layer-gaps.md` §2);
until an additive `Built`/`ResourceDepleted` event lands, the memory handles
them view-derived, which is still Fair Play (N12) and still incremental (only
the affected cell/building).

**The incremental policy (§3 of the design goal).** Never recompute the whole
field per turn. The update unit is:

- a **region** — the Chebyshev disc of an anchor's `R(e)` (threat paint/unpaint);
- an **enemy** — one anchor / one team row / one plan counter;
- a **weight** — one `ValueWeights` coefficient, dirtying only the feature it
  multiplies.

A full `rebuild_threat()` / `rebuild_value()` runs only on: (1) a resync, (2) a
strategy switch that replaces `ValueWeights`, and (3) the two-run determinism
gate that verifies the fold. Coalescing holds as today: several events between
two `TurnStart`s are folded into the same serial window, one update each.

## 3. The value function

### 3.1 Form

One weighted sum over integer, canonical features (no floats — the same rule
`map-aware-strategy.md` §3.1 fixes for `StrategyScores`):

```text
V(c) = w_threat · F_threat(c)
     + w_resource · F_resource(c)
     + w_proximity · F_proximity(c)
     + w_front · F_front(c)
     + w_conn · F_conn(c)
```

| Feature | Definition | Source today |
|---|---|---|
| `F_threat(c)` | `T(c)` — the accumulated threat field (§2.1) | `ThreatMap::damage_at` (`blackboard.rs:156`) |
| `F_resource(c)` | `Ore(c)` — the 4×4 window ore sum | `ore_window` (`heuristics/geometry.rs`) |
| `F_proximity(c)` | `d∞(c, hub)` — Chebyshev distance to the team hub | `hub` (`heuristics/geometry.rs`) |
| `F_front(c)` | `d∞(c, nearest_anchor(c))` — distance to the nearest enemy anchor | `nearest_anchor` (§2.1) |
| `F_conn(c)` | `Connectivity(c)` — ring-1 share of own buildings × 10 | `connectivity` (`scoring.rs:123`) |

Each feature is a **raw** quantity; the sign lives in the weight, so the same
vector serves every purpose — `E_mine` (`scoring.rs:36`) is the mine weighting,
`E_build` (`scoring.rs:150`) the build weighting, a defensive `V(c)` the hold
weighting. The existing constants (`MINE_WEIGHT_ORE`, `SITE_WEIGHT_HUB`,
`SITE_WEIGHT_THREAT`, `MINE_WEIGHT_FLAT`, `BUILD_WEIGHT_CONNECTIVITY`,
`scoring.rs:17–27`) become the **default** `ValueWeights` instances; the
`P(t)` target terms (`TARGET_WEIGHT_*`, `scoring.rs:284–290`) become the
`target_*` fields of the same block.

### 3.2 Weights — configurable, then learnable

- **Configurable now.** `ValueWeights` is an additive field of
  `StrategyProfile` (`profile.rs:117`) with one default per strategy, and a
  per-slot override in `StrategySettings` (`strategy/types.rs:249`) parsed like
  the existing map tuners (`from_settings`, `types.rs:371`). A mission tunes
  the weights without a rebuild — the same discipline as
  `map-aware-strategy.md` §3.2.
- **Learnable later.** The weights are **data**, so the offline training
  harness (`scripted-ai-training.md` §4.3, the R1–R8 / M1–M5 grids) can emit
  candidate vectors that the profile tables absorb. Learning is **offline**:
  the shipped driver reads the resulting numbers, never a live optimizer, so
  determinism and Fair Play are untouched (the numbers are static table data
  like the `×N` multipliers of `profile/tables.rs`). A live/online learner is
  explicitly out of scope here (N9 forbids time/threads in the core; a driver
  optimizer would need its own seeded stream and a bounded update policy, a
  later cycle).

### 3.3 How BT nodes read it

The scorers become thin readers of the cached field:

- `best_mine_site` / `best_build_site` (`scoring.rs:63/165`) iterate their
  candidate rings and rank by `blackboard.value_at(corner)` with the profile's
  `ValueWeights` — the field is already computed, so the scan is a table read,
  not a re-derivation.
- `target_score` (`scoring.rs:359`) reads the `target_*` weights and returns
  `TargetScore`; `EngagePriorityTarget` / `FinishOff` rank by it as today.
- `value_at(cell)` is **lazy**: the field is rebuilt when (a) an event dirtied
  a region (§2), (b) the `ValueWeights` changed (a strategy switch), or (c) a
  resync forced it. A quiet turn reads the field with zero recomputation.

## 4. BT integration — memory instead of per-turn recompute

### 4.1 Threat in the tick path

`Condition::ThreatNearOwnUnit` / `ThreatenedOwnUnit`
(`tree/conditions.rs:220/242`) and the retreat/engagement actions call
`blackboard.threat_map()` today — a full `ThreatMap::from_view` each time.
They switch to `blackboard.threat_memory()` / `threat_at` / `is_lethal_for`,
which are `O(1)` table reads. `ThreatMap::from_view` remains only as the pure
reference (tests, resync repair, the equivalence gate).

### 4.2 The base plan in the build path

The build branches of `training_tree_for` (`bt/driver.rs:236–376`) keep their
shape and their `Command` assembly. Their *selection* reads
`blackboard.next_ready_plan()`:

- `BuildBuilding` / `ProduceUnit` / `AllocateMining` take the `PlanItem.what`
  and `PlanItem.site` from the plan head instead of re-picking the corner and
  re-testing the `BuildingCountBelow`/`MinesBelow` thresholds every tick.
- The plan is **written** by `apply_plan_event` (§2) and by the profile
  directive at a switch; the tree only advances item state (`Planned` →
  `InProgress` → `Done`/`Dropped`) as its commands are observed. The plan is
  never the source of a new `Command` kind — the command contract (§4.4,
  §4.6.5) is unchanged.

### 4.3 Coexistence with `evaluate_strategy` and the hysteresis

The memory layer sits **below** the strategic layer and does not replace it:

- `score_strategies` (`rules.rs:230`) still computes `Geography::from_view` +
  `census_pressure` + `event_pressure` at each evaluation; the memory makes
  those cheaper and event-fresh — `census_pressure`/`event_pressure`
  (`rules.rs:521/559`) read the event-maintained census and the folded threat
  rather than re-walking the raw journal, and the geography (`geography.rs`)
  is the existing one-shot `BB` projection (CG-5), invalidated never.
- The evaluation **cadence and hysteresis are untouched**: `evaluation_request`
  (`triggers.rs:68`), `tick` (`:139`), `choose` (`:185`) — the `X = +2` /
  `Y = 3` / cooldown 10 rule and the R3 override — stay exactly as
  `strategy-triggers.md` §2 pins them. The memory changes *what the evaluator
  reads*, never *when it runs*.
- The `fn(&AiBlackboard) -> Strategy` contract (`rules.rs:172`) is preserved;
  `evaluate_strategy` remains pure, and the memory is reachable only through
  `&AiBlackboard` (the shared-borrow construction of
  `strategic-layer-design.md` §3.2 still forbids RNG consumption there).

## 5. Determinism and risks

1. **No CRC participation.** The memories are slot-local `AiBlackboard` data,
   outside the snapshot by construction (N2). They never touch the `GameEvent`
   bus, `seq` assignment, `snapshot_bytes` or the CRC — the same invariant
   `strategic-layer-design.md` §6 pins for the strategic layer.
2. **The driver is still deterministic.** The memory is a **pure fold** over
   `(match_seed, view sequence, event sequence)`: every update is integer
   arithmetic with saturating adds, every tie is broken by cell/id order
   (never the RNG), and the only randomness is the driver's own `DriverRng`
   (`rng.rs:87`), already seeded by `driver_seed = hash(match_seed,
   driver_id, slot, DRIVER_API_VERSION)` (`rng.rs:44`). Two runs of one seed
   with the same events produce the same memory, the same commands, the same
   snapshot bytes — the F2/G2 gate extends unchanged.
3. **Replay without the driver** needs none of this memory (N2); a driver
   re-run reconstructs it deterministically from the replay's command log and
   the slot map.
4. **Memory volume is bounded.** `ThreatMemory.field` / `ValueField.cells` are
   two `Vec<i32>` of `MAP_TILES` each; `anchors` is bounded by the unit-id
   space (u16) and is pruned by `EnemyLost`/`UnitDestroyed`; `BasePlan` is
   capped at `MAX_PLAN_ITEMS` with a bounded `dropped` ring. No unbounded
   growth — the same budget discipline as `JOURNAL_CAPACITY` / the log ring.
5. **Incrementality must equal the full rebuild.** The risk that a painted
   ring drifts from `ThreatMap::from_view` is closed by the equivalence gate:
   `rebuild_threat() == fold(events)` on randomized sequences and on every
   resync (the F2c pattern). A drift is a determinism bug, not a tuning issue.

| Risk | Probability / impact | Mitigation |
|---|---|---|
| Ring paint/unpaint drift from the full `ThreatMap` | medium / high | the equivalence gate (`incremental == from_view`), integer saturating math, the pure reference kept in place |
| A stale plan item blocks the build queue | medium / medium | item `state` advances from the observed view/events; a `Dropped` ring keeps the reason; `next_ready_plan` re-checks affordability every tick |
| Unbounded memory growth (anchors, plan history) | low / medium | `MAX_PLAN_ITEMS`, the bounded `dropped` ring, anchor pruning on `EnemyLost`/`UnitDestroyed` |
| A weight change flips the field and flaps the tree | medium / low | weights change only on a strategy switch (already hysteresis-guarded) or a settings load; the field is rebuilt once per change |
| Event storms re-trigger the whole fold | low / low | coalescing to one update per event; each update is one region/item, not a rescan |

## 6. Implementation plan

All phases are **additive** (N10) and land in
`max_drivers/src/bt/blackboard/` + `.../bt/heuristics/`; nothing in `max_core`
(N9), the built-in `AiPlayer` (N1) or the event model moves.

| Phase | Work | Gates | What must not break |
|---|---|---|---|
| **1. Structures** | Add `threat_memory.rs`, `base_plan.rs`, `value.rs` as `AiBlackboard` child modules; the `ThreatMemory`/`BasePlan`/`ValueField`/`ValueWeights` types + accessors; default `ValueWeights` from the `scoring.rs` constants | unit tests in each child module (`#[cfg(test)]`); `AiBlackboard` still `Clone`/`Debug`/`PartialEq` | `ThreatMap`, `SeenEnemy`, the `threat_map()` accessor, the `fn(&AiBlackboard)` strategy contract, `DRIVER_API_VERSION` |
| **2. Events** | The `apply_*_event` fold into `push_event` (or a parallel `apply_event` invoked by the host next to it); the `serial` anchor; `rebuild_threat`/`rebuild_value` on resync | the equivalence gate `incremental == from_view`; a resync test pins the repair | the journal ring (`JOURNAL_CAPACITY`), `journal_serial`, the census/strategy fold order |
| **3. Value** | `value_at`/`action_value`; refactor `best_mine_site`/`best_build_site`/`target_score` to read `ValueWeights`; the `StrategyProfile`/`StrategySettings` fields | the existing scoring tests stay green (same numbers from the same default weights); a settings-override test | the score formulas `E_mine`/`E_build`/`P(t)` — default weights reproduce today's constants bit-for-bit |
| **4. BT consumption** | Swap `threat_map()` reads in `conditions.rs`/`actions.rs`/`combat.rs` for `threat_memory()`; the build branches read `next_ready_plan()`; `score_strategies` reads the folded census/threat | `bt_driver`/`bt_scouting`/`bt_training`/`strategy_layer` suites stay green; the two-run determinism pin | `evaluate_strategy`, `choose` (hysteresis), the demo `reference_tree`, the training grids, G1 (no CRC re-pin) |

**What is explicitly not broken:** the built-in `AiPlayer` (N1), the
`PlayerView`/event vocabulary (no version bump, N10), the
`Command`/`DriverSignal` contract and the ownership/rate filters (§4.4), the
`DriverRng`/`driver_seed` scheme (§4.6.6), the strategic layer's cadence and
hysteresis (§4.3 of the design), and the `ThreatMap` public surface (kept as
the reference). Phase 1–4 are independently mergeable; phase 4 is the only one
that changes the tick path and therefore carries the F2/G2 two-run pin.
