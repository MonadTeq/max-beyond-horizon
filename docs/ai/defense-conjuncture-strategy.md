# Defense by conjuncture — threat types, proactive recon, per-type defense and the alarm trigger

> Status: **Implemented — phases 1–6 done** (2026-12-18; design: Architect,
> DeepSeek v4 Pro; implementation: Developer).
> Owner decision (the task): the driver defends **by conjuncture (the moment)** —
> it does not wait for a threat to be visible. Four threat **types** — Naval,
> Air, Ground, Infiltration — each get a **proactive reconnaissance** task
> (search for the type even when nothing is visible) and a **per-type defense**
> task (a countermeasure weighted by the threat). Reconnaissance feeds a fold
> of events → per-type threat weights → `select_task` (defend against type X) →
> and a **sharp jump** switches the posture attack → defense through a dedicated
> **alarm trigger** that is separate from the strategy hysteresis and bypasses
> its cooldown.
>
> Canon: [`ai-goal-weight-architecture.md`](ai-goal-weight-architecture.md)
> (§4 the event fold, §5 the task arbiter and `select_task`, §7 the layers);
> [`ai-memory-architecture.md`](ai-memory-architecture.md) (§1.1 the
> `ThreatMemory` anchors, §2 the event→memory table);
> [`strategic-layer-design.md`](strategic-layer-design.md) (§3 the strategy
> contract, §4 the triggers); [`strategy-triggers.md`](strategy-triggers.md) (§2
> the hysteresis X=+2/Y=3/cooldown 10 and the R3 override);
> [`strategies-oracle.md`](strategies-oracle.md) §3.7 (the defense-reserve pools);
> [`../analysis/ai-scouting-oracle.md`](../analysis/ai-scouting-oracle.md) §2.6
> (recon type per target surface), [`../analysis/infiltrator-oracle.md`](../analysis/infiltrator-oracle.md);
> [`../development/scripted-ai-training.md`](../development/scripted-ai-training.md) §1.3
> (scan/stealth layers),
> [`../development/simulation-invariants.md`](../development/simulation-invariants.md)
> C3 (the submarine stealth invariant); the unit rosters
> [`../unit-name-review.md`](../unit-name-review.md) (TrainingHall/Infiltrator/
> Infantry: "only infantry and other infiltrators can detect infiltrators").
> Code: `max_drivers/src/goal/{types,fold,arbiter}.rs`,
> `.../bt/blackboard/{blackboard,goal,state}.rs`, `.../strategy/{rules,triggers,types}.rs`,
> `.../bt/utility.rs`; `max_core/src/classification/classify.rs`
> (`is_air`/`is_sea`/`is_ground`/`is_amphibious`/`is_building`).

## 0. Decision summary

| № | Decision | Choice |
|---|---|---|
| D1 | Where it lives | A new sibling module `max_drivers/src/conjuncture/` (next to `goal/` and `strategy/`), with its owned state as an `AiBlackboard` child module `bt/blackboard/conjuncture.rs` (the `mod census; mod goal;` pattern) |
| D2 | Threat model | `ThreatType { Naval, Air, Ground, Infiltration }` (declaration order = tie-break order); a pure `classify(UnitType) -> Option<ThreatType>` (§3) |
| D3 | State | `ThreatConjuncture { threat: [i32; 4], suspicion: [i32; 4], turn_delta: [i32; 4], serial, last_decay_turn, alarm }` — an event fold (slow) + a per-tick `per_type_pressure` projection (fast), the same `weight + urgency` split as the goal layer |
| D4 | Recon task | One proactive probe per type: the **searcher** unit + the **search domain**; the target is chosen from **anchor → suspicion → unknown-domain** candidates by an integer `UtilitySelector` (§4) |
| D5 | Defense task | One countermeasure per type, weighted by the threat: `defense_weight(T) = threat(T) + pressure(T)` (+ a counter-absence term); the `Defense` need's urgency is `Σ` over types (§5) |
| D6 | Feedback | recon → event fold → `ThreatConjuncture.threat` → `select_task` returns `Defense` with the dominant `ThreatType` in the reason → a sharp jump arms the alarm (§6) |
| D7 | Alarm | A **separate** trigger (not the hysteresis): `AlarmSignal { level, types, total, turn_delta }` with two levels — evaluate-now (cooldown bypass + `Defensive` bias) and force-defense (hard `Defensive` override) (§7) |
| D8 | Determinism | Integer weights, saturating adds, a `Phase` decay, declaration-order ties; `fold == rebuild` equivalence gate; no CRC participation, `DriverRng` never consumed (§9) |

## 1. Where this sits — the conjuncture layer

The driver already has three horizontal slices above the trees; this design adds a
fourth, the **conjuncture** (the momentary threat posture), which decomposes the goal
layer's single `Defense` need into four typed sub-threats and arms the strategic
layer's alarm:

```text
Strategy (posture)                    strategy/: score → posture → Directive
    ▲  alarm (cooldown bypass + Defensive bias)          ← NEW (§7)
    │
Conjuncture (the moment)              conjuncture/: ThreatType × 4, per-type    ← NEW
    │                                  recon + defense, the alarm trigger
    │  per-type threat weights / dominant type
    │
Goal (victory intent)                 goal/: GoalProfile → WeightState → select_task
    │                                  └─ Defense urgency = Σ defense_weight(T)
    │  threat anchors (per-type aggregate)
    │
Memory (event-driven)                 ThreatMemory (anchors by unit_type), ValueField
```

The layer sits **between** the goal layer and the strategic layer, and reads the
memory layer: it projects the per-type threat from `ThreatMemory` (the event-maintained
anchors), feeds a decomposed `Defense` urgency into the goal arbiter, and raises the
alarm the strategic layer consumes. It owns **no** new command vocabulary and **no**
simulation access — it only re-weights existing tasks and biases the existing posture
scorer (`strategic-layer-design.md` §5, N12).

## 2. Structures

All pure logic lives in `max_drivers/src/conjuncture/`; the owned state lives in an
`AiBlackboard` child module `bt/blackboard/conjuncture.rs`, typed as a playact slot
(`Key<ThreatConjuncture>`, the `AiBlackboardState` derive). Everything is owned,
`Clone + Debug + PartialEq + Eq`, no `serde` — the blackboard is never serialized
(`ai-memory-architecture.md` §1.4). Nothing enters `max_core` (N9) and the built-in
`AiPlayer` is untouched (N1).

### 2.1 `ThreatType`

```rust
// max_drivers/src/conjuncture/types.rs (design sketch; implementation — Developer)

/// The four threat types the conjuncture defends against. Declaration order is the
/// tie-break order (the `NeedKind::ALL` precedent, `goal/types.rs:75`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ThreatType {
    /// Enemy ships and the sea they own (Escort/Corvette/Gunboat/Submarine/…).
    Naval,
    /// Enemy aircraft (Fighter/Bomber/AirTransport/AWAC/…).
    Air,
    /// Enemy land army and turrets (Tank/AssaultGun/MissileCrawler/… + turrets).
    Ground,
    /// The stealth perimeter threat — Infiltrator/Infantry. Radar does **not** see it.
    Infiltration,
}

impl ThreatType {
    pub const COUNT: usize = 4;
    pub const ALL: [ThreatType; 4] = [
        ThreatType::Naval,
        ThreatType::Air,
        ThreatType::Ground,
        ThreatType::Infiltration,
    ];
    pub const fn index(self) -> usize;
    pub const fn name(self) -> &'static str; // "Naval" / "Air" / "Ground" / "Infiltration"
}
```

### 2.2 `ThreatConjuncture` — the owned state

```rust
/// The momentary threat posture, folded over the event journal (slow) and read per
/// tick through [`per_type_pressure`] (fast). `threat` is the *current* danger of a
/// type; `suspicion` is the *latent* "the enemy fields this type" knowledge that
/// survives fog and drives proactive recon and pre-emptive defense.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ThreatConjuncture {
    /// Per-type threat weight — the event fold (§4 of the goal architecture analog).
    pub threat: [i32; ThreatType::COUNT],
    /// Per-type suspicion (cumulative census, capped) — "the enemy fields type T".
    pub suspicion: [i32; ThreatType::COUNT],
    /// The threat delta accumulated inside the current turn window (the alarm's
    /// "sharp jump" input). Reset at every `Phase`.
    pub turn_delta: [i32; ThreatType::COUNT],
    /// Events folded (the determinism anchor, like `WeightState.serial`).
    pub serial: u64,
    /// The turn of the last `Phase` decay.
    pub last_decay_turn: i32,
    /// The last alarm raised (the log/report anchor), `None` when quiet.
    pub alarm: Option<AlarmSignal>,
}
```

### 2.3 `ReconProbe` / `DefenseCountermeasure`

```rust
/// The proactive reconnaissance of one type: what to look with and where.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReconProbe {
    pub threat_type: ThreatType,
    /// The own searcher type (`FASTBOAT`, `AWAC`, `Scanner`, `Scout`, `Infiltrator`…).
    pub searcher: UnitType,
    /// The search domain (the "even if nothing is visible" target), §4.
    pub domain: ReconDomain,
    /// The probe weight (`recon_weight(T)`), §4.
    pub weight: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReconDomain {
    /// Re-confirm a known anchor cell (highest priority).
    Anchor { cell: Point },
    /// A suspicion cell from the census (`EnemyCompositionAggregate.last_seen_seq`).
    Suspicion { cell: Point },
    /// The unknown-domain sweep: nearest unscouted cell of the type's domain.
    Frontier,
}

/// The defense countermeasure of one type — what to build/keep against it, §5.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DefenseCountermeasure {
    pub threat_type: ThreatType,
    /// The reserve pool(s) and the turret/structure this type is defended with.
    pub units: &'static [UnitType],
    /// `defense_weight(T)`, §5.
    pub weight: i32,
}
```

### 2.4 `AlarmSignal` / `AlarmTrigger` / `ConjunctureSettings`

```rust
/// Why the alarm fired (§7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlarmTrigger {
    /// Several types accumulated at once in the same turn window (fleet + air +
    /// saboteurs): `≥ ALARM_MIN_TYPES` types each `≥ ALARM_TYPE_WEIGHT`.
    MultiType,
    /// The per-turn accumulated threat delta crossed `ALARM_TURN_DELTA`.
    TurnDelta { delta: i32 },
    /// The accumulated threat total crossed `ALARM_TOTAL` (level 2 — force defense).
    Accumulated { total: i32 },
}

/// The alarm the conjuncture raised for the strategic layer (§7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlarmSignal {
    pub level: AlarmLevel,
    pub trigger: AlarmTrigger,
    /// The types that triggered it (declaration order).
    pub types: [Option<ThreatType>; ThreatType::COUNT],
    /// The number of types in `types`.
    pub types_len: usize,
    /// The turn the alarm fired (the log anchor).
    pub turn: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlarmLevel {
    /// Evaluate now (cooldown bypass + `Defensive` bias); the scorer still decides.
    Evaluate,
    /// Hard override: force `Defensive` regardless of the score comparison.
    Force,
}
```

The alarm thresholds are tunable data, not canon (§7), parsed from the same opaque
driver settings as the rest (`StrategySettings::from_settings`, `types.rs:393`):

```rust
pub const ALARM_MIN_TYPES: usize = 2;   // MultiType: at least 2 types at once
pub const ALARM_TYPE_WEIGHT: i32 = 8;   // MultiType: one type must reach this
pub const ALARM_TURN_DELTA: i32 = 12;   // TurnDelta: Σ turn_delta ≥ this
pub const ALARM_TOTAL: i32 = 24;        // Accumulated: Σ threat ≥ this
pub const ALARM_FORCE: i32 = 40;        // Force: Σ threat ≥ this (level 2)
pub const ALARM_COOLDOWN_TURNS: i32 = 5;// rate-limit: one alarm per N turns
pub const CONJUNCTURE_DEFENSE_BIAS: i32 = 2; // the Defensive bonus during an alarm pass
```

## 3. Threat type classification

`ThreatType::classify` is a **total** mapping over the mobile units and the turrets;
economy buildings, effects, decorations and projectiles return `None` (they are attack
or recon *targets*, never a defense *threat*). The unit's domain decides, not what it
shoots: an enemy AntiAir is ground-placed, so it is a Ground threat even though it
counters my air (§3 note).

```rust
pub fn classify(unit_type: UnitType) -> Option<ThreatType> {
    use max_core::UnitTypeClassify;
    use UnitType as U;

    match unit_type {
        // The stealth land pair is special-cased before Ground: radar does not see it.
        U::Infiltrator | U::Infantry => Some(ThreatType::Infiltration),
        _ if unit_type.is_air() => Some(ThreatType::Air),
        _ if unit_type.is_sea() => Some(ThreatType::Naval),
        _ if unit_type.is_ground() || unit_type.is_amphibious() => Some(ThreatType::Ground),
        // Stationary shooters (turrets) are ground threats; every other building is an
        // attack target, not a defense threat.
        U::GunTurret | U::Artillery | U::AntiAir | U::MissileLauncher => Some(ThreatType::Ground),
        _ => None,
    }
}
```

| ThreatType | Unit types (a non-exhaustive roster) | Note |
|---|---|---|
| **Naval** | `Escort` (FASTBOAT), `Corvette`, `Gunboat`, `Submarine`, `SeaTransport`, `MissileCruiser`, `SeaMineLayer`, `CargoShip`; `SeaMine` (via `MinefieldSpotted`) | the **Submarine** is stealth-sea: an ordinary scan does not reveal it, only a `Corvette` raises the sea-stealth layer (`../development/simulation-invariants.md` C3, `../development/scripted-ai-training.md` §1.3) |
| **Air** | `Fighter`, `Bomber`, `AirTransport`, `Awac`, `AlienPlane` | air crosses every domain — the AWAC is the air spotter (`../analysis/ai-scouting-oracle.md` §2.6) |
| **Ground** | `Scout`, `Tank`, `AssaultGun`, `RocketLauncher`, `MissileCrawler`, `MobileAntiAir`, `MineLayer`, `Surveyor`, `Scanner`, `SupplyTruck`, `Engineer`, `Bulldozer`, `RepairUnit`, `FuelTruck`, `ArmouredPersonnelCarrier`, `Juggernaut`, `AlienTank`, `AlienAssaultGun`; turrets `GunTurret`/`Artillery`/`AntiAir`/`MissileLauncher`; `LandMine` | `Scout` and `ArmouredPersonnelCarrier` are amphibious (`is_amphibious()`) and land here |
| **Infiltration** | `Infiltrator` (COMMANDO), `Infantry` | **radar does not see infiltrators** — only own infantry/infiltrators raise the `heatmap_stealth_land` layer (`threat.rs:177-366`; `unit-name-review.md` TrainingHall/Infiltrator/Infantry) |

Two classification consequences are folded into the event table, not the enum:

- **`Sabotage` → Infiltration always.** A sabotage (capture/disable) is, by the game's
  rules, an infiltrator action; the event's `unit_type` is the *own* victim, so the
  attacker type is `Infiltration` unconditionally (`event_model.rs:89-105`).
- **`ArmouredPersonnelCarrier` is a commando carrier.** A spotted APC classifies as
  Ground but raises `suspicion(Infiltration)` — it may be ferrying infiltrators
  (`unit-name-review.md` APC).

## 4. Proactive reconnaissance per type

> Search for the threat type **even when nothing is visible**: the sea — FASTBOAT/AWAC,
> the sky — AWAC/Scanner, the land — Scout/Scanner, infiltration — infantry/infiltrators
> along the perimeter.

The recon task's **searcher** and **domain** mirror the oracle's recon-unit-per-surface
table (`../analysis/ai-scouting-oracle.md` §2.6: sea → FASTBOAT/AWAC, land → SCOUT/SCANNER/AWAC,
air → AWAC; `aiplayer.cpp:1703-1717` the strategic `SCANNER`/`AWAC`/`FASTBOAT` wiring):

| ThreatType | Searcher (own) | Search domain (proactive sweep) | Oracle |
|---|---|---|---|
| Naval | `Escort` (FASTBOAT), `Awac`; `Corvette` for submarines | the nearest unscouted sea/coast cell; the enemy fleet | `taskattack.cpp:1181-1185`; `aiplayer.cpp:1703-1717` |
| Air | `Awac`, `Scanner` | the sky — any unscouted cell (air crosses terrain); enemy `AIRPLT` bases | `taskattack.cpp:1194-1197` |
| Ground | `Scout`, `Scanner` | the nearest unscouted **land** frontier cell (the `land_frontier_count` discipline, `goal/arbiter.rs:243`); the enemy army | `taskattack.cpp:1187-1192` |
| Infiltration | own `Infiltrator`, `Infantry` | the own **perimeter ring** (the hub's ring 1…`PERIMETER_RADIUS`) | `unit-name-review.md`; `threat.rs:177-366` |

**The hard rule.** The Infiltration searcher is never a RADAR/Scanner/AWAC: a stealthed
infiltrator is invisible to ordinary scan, so the probe must be own infantry or an own
infiltrator walking the perimeter. Any recon plan that substitutes radar coverage for
the infiltration probe is a design error, not a tuning issue.

**What to search — unknown / suspicion.** The probe target is chosen by an integer
`UtilitySelector` over three candidate classes, ranked in priority order (higher score
wins, ties by the candidate's scan order — the `pick_with_ties` discipline,
`bt/utility.rs:89`):

1. **Anchor (known, highest)** — the last-seen cell of a `ThreatMemory` anchor of type
   T. Score = `anchor.weight × RECON_ANCHOR_GAIN`. Re-confirm what I already see.
2. **Suspicion** — the `last_seen_seq` cell of the per-type census
   (`EnemyCompositionAggregate` / the `seen` memory). Score =
   `suspicion(T) × RECON_SUSPICION_GAIN`. "The enemy fields T — it was last seen here."
3. **Frontier (unknown, lowest)** — the nearest unscouted cell in the type's domain
   (§4 table). Score = `RECON_DOMAIN_GAIN` (a constant, so it fires whenever neither an
   anchor nor a suspicion cell exists). This is the "search even if nothing is visible"
   guarantee.

The probe's **weight** (whether and how hard the scout branch searches) is:

```text
recon_weight(T) = RECON_BASE + suspicion(T) × RECON_SUSPICION_GAIN
                + threat(T) × RECON_THREAT_GAIN
```

`RECON_BASE = 1` guarantees the probe runs at zero knowledge; `suspicion` boosts it
when the census says the enemy fields T; `threat` boosts it when T is actively
dangerous. All terms are integers, saturating, capped at `RECON_CAP`.

## 5. Per-type defense countermeasure

> Naval → coastal turrets / fleet; Air → AA / air reserve; Ground → turrets / reserve;
> Infiltration → **own** infiltrators (or cheap infantry) — radar does not see infiltrators.

| ThreatType | Countermeasure (own) | Oracle |
|---|---|---|
| Naval | coastal turrets (`GunTurret`/`AntiAir`/`MissileLauncher` near water) + the sea reserve (`Escort`/`Corvette`/`Gunboat`/`Submarine`/`MissileCruiser`) | `taskdefensereserve.cpp:34-45` (8 pools: basic/advanced/anti-air/stealth × land/sea); `IsAdjacentToWater` `:128-157` |
| Air | `AntiAir` / `MobileAntiAir` + the air reserve (`Fighter`) | the anti-air pool; Defensive `AntiAir/ROUNDS+RANGE+ATTACK` (`aiplayer.cpp:1742-1760`) |
| Ground | turrets (`GunTurret`/`Artillery`/`MissileLauncher`) + the ground reserve (`Tank`/`AssaultGun`/`RocketLauncher`) | the basic/advanced land pools |
| Infiltration | own `Infiltrator`s, or cheap `Infantry`, as perimeter guards | Espionage reserve `Infiltrator ×4` (`taskdefensereserve.cpp:197-199`); `unit-name-review.md` ("only infantry and other infiltrators can detect infiltrators") |

The countermeasure's weight derives from the threat (the owner's "weight from threat"):

```text
defense_weight(T) = threat(T)                    (the slow fold)
                  + pressure(T)                  (the fast per-tick ring pressure)
                  + (suspicion(T) > 0 && countermeasure_absent(T) ? COUNTER_ABSENT_GAIN : 0)
```

- `threat(T)` + `pressure(T)` is the visible/accumulated danger of T.
- `countermeasure_absent(T)` — the slot owns **none** of the countermeasure units for T
  (e.g. no `AntiAir`/`MobileAntiAir`/`Fighter` for Air). When the enemy *fields* a type
  (suspicion) and I have no counter for it, the weight rises **before** the threat is at
  the door — the "defense by conjuncture" pre-emption. `COUNTER_ABSENT_GAIN = 2`.

The four weights feed the goal arbiter's `Defense` urgency (§8.1). The weights are
integer, saturating, capped at `DEFENSE_CAP` (`= 32`, the `WEIGHT_CAP` precedent).

## 6. The feedback loop

The owner's closed loop is realized as data, not as an if-then cascade:

```text
recon probe  ──►  view / events (EnemySpotted, Sabotage, AttackAggregate, …)
        │
        ▼
ThreatMemory  ──►  per-type anchors (event-maintained, unit_type, weight, reach)
        │
        ▼
conjuncture fold (apply_event) ──► ThreatConjuncture.threat / .suspicion / .turn_delta
        │
        ▼
select_task  ──►  Defense urgency = Σ defense_weight(T)  →  task = Defense,
        │         reason = Threat { cell, threat_type: dominant(T) }
        ▼
sharp jump?  ──►  alarm_signal(...) = Some(AlarmSignal)  ──►  strategic layer:
                    cooldown bypass + Defensive bias  (attack → defense)
```

The loop is **two-speed**, exactly like the goal layer's `weight + urgency`:

- **Slow (folded)** — `ThreatConjuncture.threat`/`.suspicion` fold the journal, decayed
  per `Phase`, bounded. This is the persistent "the enemy went naval/air/stealth" signal.
- **Fast (per-tick)** — `per_type_pressure(T)` projects the current per-type ring
  pressure at the hub from `ThreatMemory` (target) or `view.visible_units` (fallback).
  This is the "right now" danger, recomputed each tick, never persisted.

The fold table (`apply_event`, the `goal/fold.rs::event_delta` analog):

| `AiVisibleEvent` variant | `threat` delta | `suspicion` delta | Rationale |
|---|---|---|---|
| `EnemySpotted { unit_type }` | `+VISIBLE_WEIGHT` to `classify(t)` | `+1` to `classify(t)`; `+1` Infiltration if `t == APC` | a visible enemy of type T; an APC may carry commandos |
| `EnemyLost { unit_type }` | `−VISIBLE_WEIGHT` to `classify(t)` (saturating) | none (knowledge persists) | the anchor left visibility |
| `UnitAttacked { unit_type: victim }` | `+ATTACKED_WEIGHT` to the **inferred** attacker type (the nearest visible combat anchor); if none — `+BLIND_HIT_WEIGHT` to Infiltration and a blind-hit flag | none | the attacker is not in the event; a hit with no visible attacker is a stealth suspect |
| `UnitDestroyed { unit_type }` | `+DESTROYED_WEIGHT` to the inferred attacker type (same blind-hit rule) | none | an own loss |
| `Sabotage { captured }` | `+SABOTAGE_WEIGHT` to Infiltration | `+1` Infiltration | sabotage = an infiltrator action |
| `AttackAggregate { unit_type }` | `+1` to `classify(t)` (contact) | none | the engaged type is active |
| `EnemyCompositionAggregate { unit_type, seen }` | none | `suspicion(classify(t)) = seen` (saturating) | the CG-2 census |
| `MinefieldSpotted { mine_type }` | `+MINE_WEIGHT` to `LandMine→Ground` / `SeaMine→Naval` | `+1` | a hazard |
| `Phase` | decay every `threat` one step toward `0`; reset `turn_delta` to `0` | decay `suspicion` toward `0` (slow) | a quiet turn cools the bias |

Constants (initial, tunable): `VISIBLE_WEIGHT = 2` (the `THREAT_WEIGHT_SPOTTED`
precedent), `ATTACKED_WEIGHT = 2`, `DESTROYED_WEIGHT = 3`, `SABOTAGE_WEIGHT = 4`,
`MINE_WEIGHT = 1`, `BLIND_HIT_WEIGHT = 1`; `THREAT_CAP = 32`, `SUSPICION_CAP = 16`,
`THREAT_DECAY_STEP = 1`, `SUSPICION_DECAY_STEP = 1` (one `Phase` each).

The attacker inference reuses the goal layer's `nearest_enemy` discipline
(`goal/arbiter.rs:474`): the victim's attacker type is the type of the nearest visible
combat anchor within the victim's reach; a blind hit (no such anchor) is the strong
stealth signal — it both raises `threat(Infiltration)` and arms the alarm (§7).

## 7. The alarm trigger

> A **separate** trigger (not the hysteresis): on a **sharp jump** — a simultaneous
> fleet+air+saboteur accumulation, or a per-turn accumulated-threat threshold — an
> **immediate** re-evaluation toward defense (cooldown bypass / accelerated).

The alarm is a pure predicate over the conjuncture fold, evaluated once per tick:

```rust
/// The alarm of the current tick, if the conjuncture crossed a threshold (§7).
pub fn alarm_signal(state: &ThreatConjuncture, turn: i32) -> Option<AlarmSignal>;
```

| Level | Trigger | Condition | Action |
|---|---|---|---|
| **Evaluate** (level 1) | `MultiType` | `≥ ALARM_MIN_TYPES` types each with `threat(T) ≥ ALARM_TYPE_WEIGHT` in the same window (fleet + air + saboteurs) | one forced evaluation at the next `TurnStart`, **inside the cooldown**, with `Defensive` biased `+CONJUNCTURE_DEFENSE_BIAS` |
| **Evaluate** (level 1) | `TurnDelta` | `Σ_T turn_delta(T) ≥ ALARM_TURN_DELTA` | the same forced, biased evaluation |
| **Evaluate** (level 1) | `Accumulated` | `Σ_T threat(T) ≥ ALARM_TOTAL` | the same forced, biased evaluation |
| **Force** (level 2) | `Accumulated` | `Σ_T threat(T) ≥ ALARM_FORCE` (a sustained siege) | **hard override**: `apply_directive(Defensive)` directly, logged as `Alarm: forced Defensive (total <n>)` |

**Precedence and type list.** The predicate checks `Force` first, then `MultiType`,
`TurnDelta` and the level-1 `Accumulated`; a non-positive threshold disables its trigger
(the settings parser keeps the §2.4 default for a negative value and accepts zero). The
`AlarmSignal.types` list is packed in declaration order: the types at or above
`ALARM_TYPE_WEIGHT` for `MultiType`, the positive deltas for `TurnDelta`, and the positive
threats for `Accumulated`.

**Bypass mechanics (the `R3`-override precedent).** The alarm reuses the exact
`overridden` path of `strategy/triggers.rs` (`evaluation_request` → `tick_with_gate` →
`choose_with_gate`):

1. In `evaluation_request`, **before** the cadence/significant check, add: if
   `alarm_signal(...)` is `Some` and the alarm was not already consumed this turn (the
   `ALARM_COOLDOWN_TURNS` rate-limit), return
   `EvaluationRequest { trigger: StrategyTrigger::Alarm { .. }, overridden: true }`.
   The `overridden` flag bypasses the cooldown and restarts it at the switch
   (`choose_with_gate`, `triggers.rs:288-292`) — exactly the R3 mechanism.
2. In the alarm pass, drop the incumbent hysteresis bonus `X` to `0` (the "accelerated"
   part) and add `CONJUNCTURE_DEFENSE_BIAS` to `Defensive` before the argmax. The score
   comparison still runs — the alarm accelerates and biases, it does **not** discard the
   deterministic selection. A real switch still needs `Y = X + 1` net (`strategy-triggers.md` §2),
   but the incumbent no longer rides the +2 stickiness.
3. Level 2 skips the comparison: it writes `Defensive` directly and is logged as a hard
   override (the `OVERRIDE_LINE` pattern, `triggers.rs:364`).

**Separate rate limit.** The alarm is consumed by the pass that returns the `Alarm`
trigger: `ThreatConjuncture.alarm` records the `AlarmSignal` (including its `turn`), and
that record is the `ALARM_COOLDOWN_TURNS` rate limit. The pass carries
`overridden: true` to share the cooldown-bypass path, but it never writes the R3 override
anchor and never logs the R3 line; the two rate limits never share a counter.

**Separation from the hysteresis.** The hysteresis (X/Y/cooldown) guards *posture*
switches and stays untouched (`strategy-triggers.md` §2). The alarm is a *conjuncture*
fact: it fires on the threat fold alone, is rate-limited by its own
`ALARM_COOLDOWN_TURNS`, and its bias is a per-pass term, never a persistent posture
bonus. The two never share a counter.

**Rate-limit and determinism.** One alarm per `ALARM_COOLDOWN_TURNS` (coalescing, the
"at most one pass per tick" rule of `strategic-layer-design.md` §4.3); the decision is
pure thresholds — no dice, no wall-clock. The `AlarmSignal` is recorded in
`ThreatConjuncture.alarm` for the log/report (the `StrategyDecision` analog).

## 8. Integration

### 8.1 `WeightState` / `select_task`

The conjuncture decomposes the goal layer's single `Defense` urgency without changing
the 7-`NeedKind` arbiter or its fold. In `goal/arbiter.rs::view_features`
(`arbiter.rs:457`), the line `urgencies[Defense] = defense_pressure + damaged_unit_count`
becomes:

```rust
let weights = crate::conjuncture::defense_weights(&blackboard.threat_conjuncture(),
                                                  &blackboard.per_type_pressure());
let defense = weights.iter().sum::<i32>().saturating_add(damaged_unit_count(blackboard));
urgencies[NeedKind::Defense.index()] = defense;
```

and the `Defense` reason records the dominant type:

```rust
// TaskReason::Threat gains an additive `threat_type` field (N10, additive to the
// goal layer's type): TaskReason::Threat { cell: Point, threat_type: ThreatType }.
if defense_pressure > 0 {
    let cell = blackboard.threat_map().nearest_enemy(blackboard.hub());
    reasons[NeedKind::Defense.index()] = TaskReason::Threat {
        cell: cell.unwrap_or_else(|| blackboard.hub()),
        threat_type: crate::conjuncture::dominant(&conjuncture, &pressure),
    };
}
```

`select_task` itself is untouched: it still returns `NeedKind::Defense`, and the trees
read `blackboard.current_task().reason` to learn **which type** to defend against. The
`Scouting` urgency gains the proactive recon term: `scouting_urgency + recon_weight(dominant)`
(§4), so the scout branch actually probes for the dominant type.

### 8.2 `ThreatMemory`

`per_type_pressure` projects the per-type ring pressure from `ThreatMemory.anchors`
(`ai-memory-architecture.md` §1.1 — each `ThreatAnchor` carries `unit_type`, `weight`,
`reach`, `cell`), **not** from a view re-scan:

```rust
/// The current per-type ring pressure at the hub (the fast term), §8.2.
pub fn per_type_pressure(view: &PlayerView, hub: Point) -> [i32; ThreatType::COUNT] {
    // target form: read `ThreatMemory.anchors`; fallback (until ThreatMemory lands):
    // classify each `view.visible_units[i]` and sum ring_pressure(unit, hub).
}
```

Until `ThreatMemory` lands (it is DRAFT — `ai-memory-architecture.md`), the fallback
classifies `view.visible_units` directly (one pass, Fair Play, N12); the equivalence gate
`fold == from_view` pins the two forms (`ai-memory-architecture.md` §5 item 5). The
conjuncture does **not** add a `unit_type` field to `ThreatEntry` — it reads the memory
anchors that already carry it, and the view fallback reads `view.visible_units`.

### 8.3 playact `UtilitySelector`

Two selections are utility-ranked, the exact `bt/utility.rs` construction (integer score
→ min-max shift → `UtilityCurve::Linear`, ties by scan order):

1. **The defense branch dispatch.** The tree's `Defense` branch is a `UtilitySelector`
   over four children — `DefendNaval` / `DefendAir` / `DefendGround` /
   `DefendInfiltration` — each scored by `defense_weight(T)`. The ranking is
   bit-identical to the integer argmax; the winner runs its countermeasure subtree
   (§5). This is the owner's "weighted choice, not an if-then tree" made literal for the
   per-type defense.
2. **The recon probe target.** The scout branch's `UtilitySelector` over the three
   candidate classes (anchor → suspicion → frontier, §4) picks *where* the searcher
   goes. The searcher type is fixed by `ReconProbe.searcher` (data, §4 table).

The integer scores never enter the value function; the float `[0, 1]` domain is only the
selector's ranking carrier (`utility.rs:11-18`).

### 8.4 The strategic layer

- `StrategyTrigger` gains an additive `Alarm { level: AlarmLevel }` variant
  (`strategy/types.rs:221`).
- `evaluation_request` consults `alarm_signal` (§7) and returns the `overridden` pass.
- `score_strategies_for_goal` adds `CONJUNCTURE_DEFENSE_BIAS` to `Defensive` when an
  alarm is pending; `choose_with_gate` treats the alarm pass as `overridden` (cooldown
  bypass + X dropped to 0), and level 2 writes `Defensive` directly. An alarm pass
  selects deterministically even when `allow_roll` is set, because the bias is defined
  on the argmax.
- The goal-less `score_strategies` / `select_strategy` / `roll_strategy` stay untouched;
  the alarm only enters the goal-aware tick path (`triggers.rs:179`).
- `BtDriver::tick` folds the conjuncture journal through
  `AiBlackboard::fold_conjuncture_events` before the strategic pass, so the alarm reads
  the current posture (the goal fold runs later, unchanged).
- The slot's settings text tunes the thresholds by the `ConjunctureSettings` field names
  (`alarm_min_types`, `alarm_type_weight`, `alarm_turn_delta`, `alarm_total`,
  `alarm_force`, `alarm_cooldown_turns`, `defense_bias`), parsed by
  `StrategySettings::from_settings`; absent keys keep the §2.4 defaults.

## 9. Determinism

1. **No CRC participation.** `ThreatConjuncture` is slot-local `AiBlackboard` data,
   outside the snapshot by construction (N2). It never touches `GameEvent`, `seq`
   assignment, `snapshot_bytes` or the CRC (`strategic-layer-design.md` §6).
2. **Pure fold.** `threat`/`suspicion`/`turn_delta` are a fold over
   `(base, event sequence, turn)` with integer weights, saturating adds, `[0, CAP]`
   clamps, and declaration-order ties. Two runs of one `match_seed` with the same events
   give the same weights, the same dominant type, the same task, the same posture
   sequence, the same commands, the same snapshot bytes (F2/G2).
3. **Randomness: `match_seed` only.** `classify`/`apply_event`/`defense_weights`/
   `recon_weights`/`dominant`/`alarm_signal` are RNG-free; the alarm decision is pure
   thresholds. The optional `roll_task`/`roll_strategy` paths stay the only RNG
   consumers (`rng.rs:44`). `thread_rng`/`SystemTime`/`Instant` are forbidden (HR-3.4).
4. **Equivalence gate.** `rebuild_conjuncture(base, events) == fold_events(base, events)`
   on randomized event sequences and on every resync — a drift is a determinism bug, not
   a tuning issue (`ai-memory-architecture.md` §5 item 5). The resync repair folds the
   aggregated `ViewHistory` (the `EnemyCompositionAggregate` and `AttackAggregate`
   records) plus the retained journal tail, in `(seq, kind)` order — the
   `rebuild_from_history` pattern of `goal/fold.rs:275`.
5. **G1.** `phase5_ai_determinism` and `p7` are not re-pinned: the conjuncture never
   runs for `Builtin` slots, and it changes only the driver's own command stream. At
   phase 6 both pins stay 16/16, and the QA `production.qa` golden frames decode
   pixel-identical to the pre-phase-6 run (the frames' pre-existing Windows-vs-Linux
   drift is unchanged, so no golden re-pin).

## 10. Implementation plan

All phases are additive (N10), land in `max_drivers/src/conjuncture/` +
`bt/blackboard/conjuncture.rs` + one touch of `strategy/triggers.rs` and
`strategy/rules.rs` (phase 6); nothing in `max_core` (N9), the built-in `AiPlayer` (N1),
the `PlayerView`/event vocabulary (no version bump), or the `Command`/`DriverSignal`
contract moves.

| Phase | Status | Work | Gates | Must not break |
|---|---|---|---|---|
| **1. Structures** | Done | `conjuncture/` module + `bt/blackboard/conjuncture.rs` child module: `ThreatType`, `ThreatConjuncture`, `ReconProbe`/`ReconDomain`, `DefenseCountermeasure`, `AlarmSignal`/`AlarmTrigger`/`AlarmLevel`, `ConjunctureSettings`; the `AiBlackboard` accessors (`threat_conjuncture`, `per_type_pressure`) | unit tests per module (`#[cfg(test)]`); `AiBlackboard` still `Clone`/`Debug`/`PartialEq` | the goal layer, `evaluate_strategy`, `DRIVER_API_VERSION`, `AiBlackboardState` |
| **2. Classification + fold** | Done | `classify`; `apply_event` (the §6 delta table), `Phase` decay, `turn_delta` reset; `rebuild_conjuncture` on resync | classification roster tests; `fold == rebuild` equivalence; resync-repair test | the journal ring (`JOURNAL_CAPACITY`), `journal_serial`, the census fold order |
| **3. Per-type projection** | Done | `per_type_pressure` over `view.visible_units` (the ThreatMemory target + fallback); `defense_weights`/`recon_weights`/`dominant` | projection tests; the `fold == from_view` equivalence pin | `ThreatMap`/`SeenEnemy`, the `threat_map()` accessor |
| **4. Goal integration** | Done | `Defense` urgency = `Σ defense_weight(T)`; `TaskReason::Threat { cell, threat_type }`; `Scouting` urgency += `recon_weight(dominant)` | arbiter tests (the decomposed defense, the dominant-type reason); two-run determinism | `select_task`/`select_kind`, the 7-`NeedKind` fold, `strategy::tick` cadence + hysteresis |
| **5. BT/UtilitySelector** | Done | the defense branch dispatches on `dominant` (a `UtilitySelector` over the four countermeasures); the scout branch runs the recon probe (searcher + the three candidate classes) | `bt_driver`/`bt_scouting`/`bt_training`/`strategy_layer` suites stay green | the branches' `Command` assembly, `issued`/`construction_sites` idempotence |
| **6. Alarm** | Done | `alarm_signal`, the `Alarm` trigger variant, the `evaluation_request` bypass + the `Defensive` bias + the level-2 force; wire `ConjunctureSettings` into the settings text and the fold writer into `BtDriver::tick`; the two-run pin | alarm threshold tests; the two-run pin; G1 (no CRC re-pin); `cargo fmt`/`clippy` green | `evaluate_strategy`, `choose` (hysteresis), `select_strategy`/`roll_strategy`, the R3 override |

**What is explicitly not broken:** the built-in `AiPlayer` (N1), the `PlayerView`/
`AiVisibleEvent` vocabulary (N10), the `Command`/`DriverSignal` contract and the
ownership/rate filters, the `DriverRng`/`driver_seed` scheme, the strategic layer's
cadence and hysteresis, and the `ThreatMap`/`ThreatMemory`/`BasePlan`/`ValueField`
public surfaces. Phases 1–5 are independently mergeable; phase 6 is the only one that
changes the strategic tick path and therefore carries the strongest two-run pin.

All six phases are implemented (2026-12-18). Phase 6 wires the event-fold writer and the
alarm into the tick path; the built-in `AiPlayer` is untouched, and the
`phase5_ai_determinism` + `p7` CRC pins stay 16/16 (no re-pin).

## 11. Risks and open questions

| Risk | Probability / impact | Mitigation |
|---|---|---|
| The decomposed `Defense` flaps between types every tick | medium / medium | the slow fold is decayed and capped; the `UtilitySelector` tie order is fixed; per-turn re-rank is cheap and idempotence-guarded by the intents |
| The Infiltration channel is observationally sparse (radar-blind by design) | high / medium | `Sabotage` and the blind-hit rule are the direct signals; the perimeter sweep (own infantry/infiltrators) is the only legal probe; suspicion persists across fog |
| The alarm over-fires and thrashes attack → defense | medium / medium | `ALARM_COOLDOWN_TURNS` rate-limit; level 2 is a narrow `ALARM_FORCE` override; the score comparison still runs at level 1 |
| `ThreatMemory` is not yet implemented (the fast term falls back to the view scan) | medium / low | the view fallback is Fair Play (N12) and the `fold == from_view` gate pins the upgrade; missing data degrades, never correctness |
| The alarm bias overrides geography (a `Defensive` push on a sea map) | low / low | the bias is capped at the `PRESSURE_CAP` scale; the geography table still sets the baseline (`strategic-layer-design.md` §3.4) |

**Open questions (for the Analyst/owner):**

1. **Threshold calibration** — the §6/§7 constants are initial values; the training
   harness (R1–R8 / M1–M5) must measure them before the layer ships as the default.
   Until then the conjuncture stays opt-in, like the strategic layer.
2. **The blind-hit attribution** — whether a hit with no visible attacker should always
   be Infiltration, or fall back to the dominant visible type; the Analyst owns the
   attacker-inference rule against the oracle (`UnitAttacked` carries no attacker,
   `event_model.rs:59`).
3. **The domain-matched alarm bias** — a refinement where the alarm biases the posture
   by the dominant type (Naval→Sea, Air→Air, Infiltration→Espionage) instead of always
   `Defensive`; the harness decides, the shipped default is the flat `Defensive` bias.
