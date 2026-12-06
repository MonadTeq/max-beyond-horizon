# Strategy triggers and hysteresis for the strategic layer (A3)

Author: Analyst (DeepSeek v4 Pro). Purpose: for every strategy of the
oracle — the regular (N-turn) trigger, the event trigger (`AiVisibleEvent`),
and the hysteresis (the +X bonus of the current strategy, the Y superiority
needed to switch), each grounded in the oracle or in a justified proposal. The
document is the input contract for the strategic evaluator the layer adds on
top of the training tree; it changes nothing in the builtin (N1).

## Canon

- [ai-plugin-design.md](../architecture/ai-plugin-design.md) — N1–N12 (163–176);
  §4.5 fallback (468); §4.6 the event stream (488); §4.6.2 the event list
  (512–532); §4.6.8 «strategies as the ReactiveSelector configuration +
  subtrees» (614–641, the owner verdict at 1605).
- [strategies-oracle.md](strategies-oracle.md) — the per-strategy identity
  (clan, weights, orders, plants) the triggers must recognize.
- [strategic-layer-gaps.md](strategic-layer-gaps.md) — CG-1…CG-9, which inputs
  the evaluator may and may not use.
- [scripted-ai-training.md](../development/scripted-ai-training.md) §1.1 the
  build-out chain (32–77), §4.3 the metrics M1–M5 (665–691).
- Terminology: [glossary.md](glossary.md) (`Strategy`, `Directive`,
  `strategy_age_ticks`, `enemy_pressure`, the hysteresis).

## 1. The oracle's answer first (facts)

The oracle has **no mid-match strategy re-evaluation**. The only strategy
transitions it knows:

1. the one-shot pre-match selection `SelectStrategy` with the continent
   scores (`strategies-oracle.md` §2, `aiplayer.cpp:3719-4089`);
2. the one-shot `RANDOM` → clan resolution at the first `BeginTurn`
   (`aiplayer.cpp:2249-2275`);
3. a forced setting with a zero score falling back to the roll
   (`aiplayer.cpp:3893-3907`).

What the oracle *does* run periodically is **operational**, not strategic:
every `BeginTurn` re-runs `ChooseStrategicBuildOrders(false)` and
`ChooseGenericBuildOrders` (`aiplayer.cpp:2497-2521`) inside the fixed
strategy. Therefore every regular N in §3 is a **proposal** (this document's
only oracle-sourced cadence is the per-turn operational one, cited as context).

## 2. The model

One evaluator pass computes a fit score per strategy from the visible facts
(the CG table says which): the static geography (CG-5), the own composition and
economy (own units, `Production`, M1/M2 proxies), the visible enemy census
(`EnemySpotted`/`EnemyLost` + the CG-2 aggregate), the combat pressure
(`UnitAttacked`, `AttackAggregate`, `own_units_lost`), and the elapsed turns.
Scores are normalized to 0…10. The evaluator runs only at the slot's own
`TurnStart` (`ViewPhaseKind`, `observer/events.rs:103-116`) and only between
turn 10 and turn 40 of a 50-turn match (a switch earlier has no history, a
switch later cannot pay off — the last ten turns belong to the finish-off
branch, `bt/driver.rs:180-193`). **Event queueing rule.** An event never runs
the evaluator itself: a trigger event only **queues one evaluation pass at the
slot's nearest `TurnStart`** (the pass consumes the journal at that
`TurnStart`); outside `TurnStart` the evaluator does not run at all, so a
trigger event that lands in the same window as the regular N pass shares that
pass.

**Hysteresis (shared rule).** The current strategy gets a flat bonus **X = +2**
on the 0…10 scale; a switch happens only when a challenger beats the current
score **by Y = 3 points net** (i.e. challenger ≥ current + 2 + 1), and no
second switch is allowed inside the **cooldown of 10 turns** (one evaluation
window). Justification: the fogged census inputs of the evaluator fluctuate by
±1…2 points between turns (an `EnemyLost` drops a unit from the census, a
spotted-but-unscanned unit adds a type without hits/orders — `observer.rs:346-368`);
X = +2 is exactly the one-turn noise amplitude, so the incumbent keeps a
challenger that leads by noise alone; Y = 3 requires a lead that survives a
one-turn swing, which is the same 2×-style safety the owner fixed for the
finish-off branch (`finish_off_ratio = 2`, `profile.rs:88-91`). The cooldown
equals the regular cadence, so every switch must be confirmed by one full
window of behavior — the same "measured, not remembered" discipline as the
cycle reports (`profile/strategy.rs:405-424`). **Owner decision 2026-12-06:**
X = +2 / Y = 3 / cooldown 10 are confirmed as the defaults; if the training
harness (R1–R8, M1–M5) measures the hysteresis as too «sticky» (a strategy
does not switch when it should), X and Y are the first values to reduce.

**The R3 override (owner decision 2026-12-06).** An S1 divergence — the
incumbent strategy's signature production never appeared (its
`profile.weights`/`plants` types, A1 §3.3–3.6) — is a strong «the strategy
failed» signal, so it forces an evaluation **inside** the cooldown. The rule
is explicit and narrow:

- fires **only** on S1 divergence and **only** when the incumbent is not
  `Defensive` (the «turtle» profile — it does not promise fast production by
  design; `profile.rs:103-109`);
- the override **resets** the cooldown (otherwise the next regular pass would
  hit the old cooldown again);
- it is logged as `Strategy override: S1 divergence, forcing re-evaluation`.

**Switch semantics.** A switch is a **profile rebuild**, not a new driver:
`StrategyProfile::for_strategy` → `training_tree_for` (the existing
`configure` path — `bt/driver.rs:517-535`), with the blackboard's owned memory
preserved (`issued` is per-turn and safe to keep; `seen`, `construction_sites`
and the census are strategy-independent). The driver's RNG seed is unchanged
(§4.6.6), so the switch is deterministic per match seed (N2).

**Alignment with the layer design.** The evaluator's call cadence follows
[strategic-layer-design.md](strategic-layer-design.md) §4: `MatchStart` always,
`TurnStart` every N (this document's N = 10), and the event *triggers* of its
§4.3 significance table (a subset of the events; `UnitAttacked` and
`Industry` do not trigger an evaluation there). The events listed in §3
therefore have two roles: the significance-table subset *triggers* an
evaluation pass (queued at the slot's next `TurnStart`, per the queueing rule
above), and **all** of them (including `UnitAttacked`) feed the **pressure**
inputs read at each pass from the journal — both roles are consumed through
`AiBlackboard` only.

## 3. Per-strategy triggers

The regular trigger is the shared **N = 10 turns** pass for all strategies
(owner decision 2026-12-06: N = 10 and the turn-10…40 window are confirmed;
until the training harness measures them, the shipped baseline stays
MatchStart-only — the oracle-faithful start, [strategic-layer-design.md](strategic-layer-design.md) §4.2);
the per-strategy row justifies the window against that strategy's build-out
cycle (§1.1 of the training doc) and lists the event triggers that feed the
**switch pressure** of the row. "Pressure" is a signed bias added to the
challenger scores before the hysteresis: +2 per confirmatory event class per
window, capped at ±4.

| Strategy | Regular trigger (proposal) | Event triggers (pressure) | Hysteresis note |
|---|---|---|---|
| Defensive | N = 10 — the turret/minefield identity (A1 §3.2: 0…144 mines, §3.5 GunTurret/AntiAir orders) pays off only after the enemy commits an assault; one window (10 turns) is enough to see whether the enemy marches (CG-2 census) | `UnitAttacked` and `own_units_lost` (pressure −): repeated hits mean the turtle is being shelled out — biases FastAttack/Missiles; `AttackAggregate` on visible enemy air (pressure +): the static defense is holding — keeps the bonus; `MinefieldSpotted` (pressure +, own density is working) | X = +2; switch out requires Y = 3; the defensive row is the most inertia-prone by design (its identity is "wait for the enemy", `profile.rs:103-109`), so the +2 bonus applies double to *staying* Defensive only when no own unit was lost in the window |
| Missiles | N = 10 — a MissileCrawler costs several turns of the plant cycle (§1.1); 10 turns cover one full missile army block (A1 §3.3: Tank + MissileCrawler pairs) | `Research` on own missile-range topics (pressure +, the A1 §3.5 RANGE-first orders are landing); `EnemySpotted` of enemy air types (pressure −: air outranges the crawler screen — biases Air/CombinedArms); `UnitAttacked` on own MissileCrawlers (pressure −) | X = +2, Y = 3; the missile identity shares the range play with CombinedArms — a switch between the two needs only Y = 3, never an event, because the trees differ by one plant and the weights |
| Air | N = 10 — the air force needs the AIRPLT chain (A1 §3.6) plus the AWAC orders; 10 turns measure one fighter/bomber cohort | `AttackAggregate` where the attacked enemy is air (pressure −: the enemy shoots my air down — biases Defensive/FastAttack); `EnemySpotted` of AntiAir/SP_FLAK types (pressure −); `Production` of own Fighter/Bomber (pressure +, the cohort exists) | X = +2, Y = 3; Air is the most geography-pinned strategy (close-proximity continents, A1 §2 item 8) — the static geography half of its fit score is immutable, so event pressure can only move the other half |
| Sea | N = 10 — the SHIPYARD chain and the Gunboat/Corvette cohort (A1 §3.3, §3.6) form inside one window | `EnemySpotted` of land-only armies on a water map (pressure +, isolation pays); `EnemySpotted` of enemy submarines/Corvettes (pressure −: the enemy contests the water — biases Missiles/Espionage); `Production` of own hull types (pressure +) | X = +2, Y = 3; Sea's fit score is dominated by the static isolation count (A1 §2 item 5: `2 × isolated`), so a Sea switch almost never fires from events alone — the geography must be wrong to begin with |
| ScoutHorde | N = 10 — the horde forms in ~6 turns (A1 §3.3: Scouts while gold lasts; the cycle-2 fix set `army_target` = 6, `profile/strategy.rs:168-175`) | `UnitAttacked`/`UnitDestroyed` on own Scouts in bulk (pressure −: the horde is being ground down — biases TankHorde/CombinedArms); `EnemySpotted` of anti-infantry armor (pressure −); `Production` of own Scouts (pressure +, the flood is alive) | X = +2, Y = 3; the horde is the highest-variance row (cheap units, fast losses) — the cooldown of 10 turns matters most here, and a horde that survived two windows without a switch gets +1 extra (a measured "flood is working" premium) |
| TankHorde | N = 10 — the Tank cohort (A1 §3.3: three Tanks up front, then Tanks while gold lasts) plus the ×10 weight needs two plant cycles to show | `UnitDestroyed` of own Tanks (pressure −: the armor is being countered — biases Missiles/FastAttack); `EnemySpotted` of enemy missile/heavy types (pressure −); `Production` of own Tanks (pressure +) | X = +2, Y = 3; TankHorde in the oracle exists only as the one-landmass force (A1 §2 item 3) — in the strategic layer it is also the natural fallback when the enemy shows nothing but armor counters |
| FastAttack | N = 10 — the AssaultGun/Scout groups (A1 §3.3) need one window to prove the tempo; the strategy is the "tempo or nothing" row | `AttackAggregate` on any visible enemy (pressure +, the tempo works — keep pressing); `UnitAttacked` on own AssaultGuns (pressure −: the tempo is being out-ranged — biases Missiles/CombinedArms); `EnemySpotted` of slow heavy types (pressure +) | X = +2, Y = 3; tempo strategies are the least inertia-prone: the evaluator may drop the X bonus to +1 for FastAttack when two consecutive windows show negative pressure (a fast strategy that stopped being fast must be allowed to fall) |
| CombinedArms | N = 10 — the Tank + MissileCrawler mix (A1 §3.4: ×5/×5) is the default and the most balanced row; one window is enough to see which half the enemy counters | `EnemySpotted` of enemy air (pressure +: the mix covers air with the crawler screen — keep); `UnitAttacked` by out-of-range fire (pressure −: biases Missiles for range); `Research` on own Tank/MissileCrawler topics (pressure +) | X = +2, Y = 3; as the owner-decided default (`profile/strategy.rs:7-12`) CombinedArms gets the X bonus at **install time too** — a slot that never names a strategy starts here and must be argued out of it |
| Espionage | N = 10 — the Infiltrator + Submarine play (A1 §3.4: ×4/×4) is the slowest row to read; 10 turns cover one sabotage cycle | CG-7 own sabotage outcome (pressure +, the infiltrators are working); `UnitDestroyed` of own Infiltrators (pressure −: the espionage is being swept — biases Missiles/CombinedArms); `EnemySpotted` of enemy Scanner/AWAC (pressure −: the enemy sees the stealth) | X = +2, Y = 3; espionage pressure is the sparsest input (one event per cycle), so its window is counted from the *last* CG-7 event, not from the wall of turns — a silent window neither confirms nor denies |
| Random | never re-evaluated as a strategy — it is the unresolved state and is resolved once from the clan (A1 §4 item 2, `aiplayer.cpp:2249-2275`); the layer treats the resolved strategy as the incumbent | — | — |

## 4. Determinism and N12 constraints

- Every trigger input is a pure function of `PlayerView(FogOfWar)` at a `seq`
  and of the events derivable from it (N12); CG-3/CG-6 inputs are forbidden and
  appear in no trigger.
- The evaluator runs on the driver's own seeded RNG (`DriverRng`,
  §4.6.6) for any tie-breaking only; the trigger *decision* is deterministic
  (thresholds, no dice).
- A switch never mutates the simulation directly: it rebuilds the tree value
  (N3, strategies as data) and goes through the command channel like every
  other driver action (§3.4).
- The trigger state (incumbent, window counters, pressures) is driver memory —
  outside the snapshot (N2); after a resync the evaluator re-derives its
  counters from `ViewHistory` (the CG-2 aggregate makes this exact).
