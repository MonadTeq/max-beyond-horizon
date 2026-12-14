# Strategic layer: canon gaps (A2) and the directive map (A4)

Author: Analyst (DeepSeek v4 Pro). Purpose: two deliverables in one file — the
catalog of what a strategy evaluator needs but the current
`AiVisibleEvent` / `PlayerView(FogOfWar)` / `AiBlackboard` surface does not
carry (A2, the `CG-*` list with a placement proposal per item), and the
verified map Strategy → tree directive → reading module → the real blackboard
fields (A4). The reader modules are the **actual** files of
`game-client/crates/max_drivers/src/bt/`: the task's `tree_build`/`tree_combat`/
`tree_eco`/`tree_scout` names do not exist — the real layout is
`tree/actions.rs`, `tree/combat.rs`, `tree/conditions.rs`,
`tree/construction.rs`, `tree/economy.rs`, `tree/endgame.rs` plus
`heuristics/{geometry,scoring}.rs` and the branch assembly in
`bt/driver.rs:100-121`.

## Canon

- [ai-plugin-design.md](../architecture/ai-plugin-design.md) — N1–N12 (163–176);
  §3.4 the command contract (264); §4.5 fallback (468); §4.6 the event stream
  (488); §4.6.2 the event list (512–532); §4.6.4 the resync and the aggregates
  (552–579); §4.6.8 the BT recommendation (614–641); §9.6 verdicts (1605,
  1654–1672).
- [strategies-oracle.md](strategies-oracle.md) — the per-strategy inputs an
  evaluator must reproduce from the observation.
- Facts of the current implementation: `AiVisibleEvent` — 14 variants
  (`max_core/src/observer/events/event_model.rs:13-210`); `PlayerView` —
  `max_core/src/observer.rs:408-433`; `ViewMap`/the resource gate —
  `observer.rs:152-166,497-529`; `ViewHistory` — `observer/events.rs:200-215`;
  `AiBlackboard` — `max_drivers/src/bt/blackboard.rs:210-268`.
- Terminology: [glossary.md](glossary.md) (`CG-*`, `enemy_pressure`, the
  census aggregate).

## 1. What the evaluator needs (derived from A1)

The oracle's strategy choice consumes: the continent geography (sizes,
isolation, proximity), the difficulty class, the map-center distances, the
other teams' starting positions, and — for the mid-match re-evaluation the
strategic layer adds (A3) — the visible enemy composition, the own economy
state, the observed combat pressure and the elapsed turns. Of these inputs the
driver may use only what is player-visible (N5/N12); everything else is a gap
or a forbidden input.

## 2. A2 — the gap catalog (`CG-*`)

Placement key: **EV** — a new/extended `AiVisibleEvent` variant (§4.6.2;
additive fields do not bump the version, N10); **PV** — an additive
`PlayerView` field (N10, the `PLAYER_VIEW_VERSION` precedent —
`ai-plugin-design.md:1115-1117`); **BB** — a projection the blackboard itself
computes from the view (no core change); **CFG** — a `DriverConfig`/settings
fact (N11); **NO** — forbidden by N12, must not exist.

| Id | Gap | Consequence for the evaluator | Placement |
|---|---|---|---|
| CG-1 | The **explored-cell mask** is missing. `ViewMap` carries the full terrain plus the explored resources, but not *which cells the team has ever seen* | A fog-cover metric ("how much of the map have I uncovered") is not computable; the scout pressure and the fog-search coverage of A3 need it | **PV** (additive, N10): a `Vec<u8>` explored mask (or a `seen` bit per cell), derived from the team's heat map — the player-visible fog dimming is the proof it is fair; the event side stays untouched |
| CG-2 | **Enemy composition history per type** is not aggregated. `ViewHistory` has attacks/resources/losses only (`observer/events.rs:200-215`); the per-type "what the enemy fields" census must be accumulated by the driver itself (the BT keeps only `SeenEnemy` per id — `blackboard.rs:183-201,266`) | The "enemy went air" / "enemy fields tanks" event triggers of A3 need a time-decayed per-type census; today each driver re-derives it and its window dies with the driver state | **EV** (additive): an aggregate `EnemyCompositionAggregate { type, seen, last_seen_seq }` in the resync history, derivable from the visible history (N12); **BB**: the blackboard keeps the census as owned data meanwhile (Fair Play by construction, like `seen`) |
| CG-3 | **Enemy economy and score are absent by design.** `ViewEconomy` projects the observer's own team only (`observer.rs:370-404`: own gold, complexes, research, `team_points`, counters) | The oracle's `GetVictoryConditionsFactor`/points comparisons and any "enemy economy" trigger are impossible; the evaluator must use proxies (own loss counters, visible units) | **NO** — foreign economy/research is hidden from the human and therefore from the driver (N5/N12, §4.2 "What never enters PlayerView"). The A3 triggers use only own-team facts and visible units |
| CG-4 | **Closed (2026-12-14).** The difficulty class (`opponent`) travels in the slot settings JSON (`{"strategy":"auto","opponent":N}`), so the driver reads it as data without a `DriverConfig` change | The oracle's scores are difficulty-scaled (TankHorde 1/6/12/24, `strategies-oracle.md` §2 item 3) and the layer now reproduces them (`strategy/types.rs`, `strategy/rules.rs`) | **Done**: `StrategySettings::opponent` + `StrategySettings::slot_settings`; the host passes `LocalSetup::opponent` at install. The starting strategy is this difficulty-gated analysis, not a settings token or the clan |
| CG-5 | **Continent geography is not precomputed.** The view carries raw surface bytes (`observer.rs:152-166`); every driver that wants continent sizes/isolation/proximity must re-run the flood fill | The oracle's map-driven biases (Air ↔ close proximity, Sea ↔ isolation) cannot be re-evaluated cheaply; a per-turn recomputation burns the operation budget (§4.6.7) | **BB**: a one-time driver-side `Continents` projection from `ViewMap.surface` (Fair Play — terrain is public), cached on the blackboard and invalidated never (the map does not change); **not** a core export — the core must not precompute for AI (N9) |
| CG-6 | **Enemy research events** do not exist (own `Research` only — `event_model.rs:119-127`) | "The enemy's missiles outrange mine" triggers cannot see the enemy's levels directly | **NO** as an event (foreign research is hidden); **EV**-neutral: the evaluator infers range from *visible* enemy hits/orders and the static type table, exactly like `CheckReconnaissanceNeeds` does with spotted units (`aiplayer.cpp:1656-1684`) |
| CG-7 | **Own sabotage actions** are not surfaced. `Sabotage` describes an action **against** the slot (`event_model.rs:89-105`: the victim is an own unit); a successful own capture/disable of an enemy has no dedicated event | The espionage pressure metric ("my infiltrators are working") of the A3 Espionage trigger cannot be measured | **EV** (additive): an `own Sabotage` outcome variant or a field on `AttackAggregate`; the fact is derivable from the view at `seq` (the captured unit changes side, the disabled one shows `disabled_turns_remaining`) — N12 holds |
| CG-8 | **Per-turn cadence is fine, the mid-turn clock is not.** `turn_counter` exists (`ViewPhase`, `observer.rs:122-137`); there is no tick-in-turn indicator for RT | The A3 periodic trigger only needs the turn counter; an RT "every N seconds" cadence would need a clock — forbidden in the core (N9) | **BB**: the blackboard's `turn_counter` (`blackboard.rs:229-235`) is enough; RT cadence, if ever wanted, counts polls in the host, not the core |
| CG-9 | **Minefield events cover detection only** (`MinefieldSpotted`, `event_model.rs:141-149`) | Mine density as an A3 signal (the Defensive mine-heavy identity) can only be estimated from own `mine_map`-like counters, which the view does not carry | **BB**: count own `MineLayer`/`SeaMineLayer` units and their `laying_state` from `own_units` (the fields exist — `observer.rs:260-263`); the enemy's mine density stays visible-only (fair) |

Not gaps (already covered, listed to prevent re-invention): own production
(`Production`), own research (`Research`), own economy/complexes
(`ViewEconomy`), visible enemy units with hits/orders when spotted
(`ViewEnemyUnit`), own unit state including `build_list` and mining allocation
(`ViewUnit`), the driver's own threat map and RNG (`AiBlackboard`), the clan
(`ViewEconomy.team_clan` — needed by the `Random` resolution, A1 §4 item 2), and
the team's own base/current unit values (`ViewEconomy.base_values`/
`current_values`, `observer.rs:376-385`) — a cross-check note: the design
draft's first "A2 instance" (the packet 10 table,
[strategic-layer-design.md](strategic-layer-design.md) §5) is **already
closed** by the cycle-5 additive extension, so it is not repeated here.

This catalog **is** the A2 gap register the design draft names
([strategic-layer-design.md](strategic-layer-design.md) §5, «the Analyst owns
the register»): each `CG-*` id is an owner-facing entry; when the owner
confirms a placement, the entry moves to an implementation task with the same
id.

## 3. A4 — Strategy → directive → reader (the real blackboard fields)

The training tree is one `Selector` of branches (`bt/driver.rs:100-121`); the
strategy profile (`StrategyProfile`) configures the branch **data**
(`bt/driver.rs:136-393`): combat numbers from `profile.aggression`, the plant
list from `profile.plants`, the defense list from `profile.defense`, the
production preference from `profile.weights`/`profile.upgrades`
(`tree/economy.rs:267,340`), the scout screen from `profile.scout_screen`.
The demo `reference_tree` (`bt/driver.rs:56-84`) is not strategy-parameterized
at all.

| Strategy data (A1) | Directive (tree branch, `driver.rs`) | Reader module | Real blackboard fields the branch reads |
|---|---|---|---|
| weight multipliers (A1 §3.4) | production: `FactoryNeedsUnit` → `ProduceUnit(role, profile)` (`driver.rs:302-318`) | `tree/economy.rs` (`own_type_count` :113, `production_weight` via profile) | `view()` (`blackboard.rs:300`), `own_units()` (:534), `own_producers()` (:550), `push_command`/`mark_issued` (:444-456) |
| strategic upgrade orders (A1 §3.5) | purchases: `UpgradeAvailable` → `BuyUpgrade` (`driver.rs:229-234`); production preference bonus `UPGRADE_TARGET_BONUS` | `tree/economy.rs:334-452` (`pick_upgrade`), `profile.rs:192` | `view()` + `view.economy.{gold, base_values, current_values, stats_gold_spent_on_upgrades}` (`observer.rs:372-404`), `slot()` (:295), `upgrade_issued`/`mark_upgrade_issued` (:479-486) |
| expansion plants (A1 §3.6) | `BuildingCountBelow(plant, 1)` → `BuildBuilding(plant)` per `profile.plants` (`driver.rs:332-340`) | `tree/construction.rs` (exit/site search), `tree/conditions.rs` (`BuildingCountBelow` :242) | `view()`, `own_unit()` (:529), `own_units()`, `threat_map()` (:499), `hub()` (:575), `construction_sites`/`remember_construction_site` (:464-476), `push_command`/`mark_issued` |
| mines depth (A1 §3.2, §3.3) | `MinesBelow(profile.mines)` → `BuildBuilding(MiningStation)` (`driver.rs:256-263`) | `tree/construction.rs:141-278`, `heuristics/scoring.rs:30-120` (`E_mine`) | `own_mines()` (:558), `threat_map()`, `view.map.resources` (the Fair Play gate of C1), `hub()` |
| aggression numbers (A1 §3.3, §3.8; training §3.3/§3.5) | retreat `ThreatenedOwnUnit` → `RetreatByRings` (`driver.rs:142-148`); engage `CanEngage` → `EngagePriorityTarget` (:151-162); finish-off (:182-193); advance `CanAdvance` → `AdvanceOnEnemy` (:202-222) | `tree/actions.rs:206-263,309-357,458-511`, `tree/combat.rs:393-458 (the site search), 494-575 (engage_priority_target), 576-649 (advance_on_enemy)`, `tree/endgame.rs:24-131,194-269`, `tree/conditions.rs:171-238` | `own_mobile_units()` (:507), `visible_enemies()` (:521), `threat_map()`, `is_lethal_for` (:169), `seen_enemies()` (:594), `remembered_buildings()` (:599), `nearest_sighting()` (:612), `hub()`, `issued()`/`mark_issued` (:449-456), `rng_mut()` (:335) |
| defensive structures (A1 §3.5 Defensive) | `BuildingCountBelow(structure, 1)` → `BuildBuilding(structure)` per `profile.defense` (`driver.rs:358-368`); the Engineer-first gate `defense_builder` (:288-301) | `tree/construction.rs`, `tree/conditions.rs` | `own_units()`, `own_builders()` (:542), `push_command`/`mark_issued` |
| scout screen (A1 §3.3 ScoutHorde; `scout_screen`) | `ScoutsIdle` → `ScoutResources` (`driver.rs:382-387`) | `tree/economy.rs:555-668` (the scout walk) | `own_units()` (idle scouts), `view.map.resources`, `threat_map()`, `rng_mut()` (:335), `rng()` (:340) |
| survey behavior (`fog_survey`) | `SurveyorIdle` → `SurveyResource` (`driver.rs:371-378`); `MineNeedsAllocation` → `AllocateMining` (:246-253) | `tree/economy.rs:426-489,488-598`, `heuristics/scoring.rs` | `own_surveyors()` (:567), `own_mines()`, `view.economy.complexes`, `complex_of()` (:583), `push_command`/`mark_issued` |
| release rules (`release_stale_targets`, `surface_exit`) | `StaleAttackOrder` → `ReleaseStaleAttacks` (`driver.rs:170-178`); `FinishedWorkReady` → `ReleaseFinishedWork` (:239-244) | `tree/actions.rs:170-204`, `tree/construction.rs:13-124` | `view()`, `own_unit()`, `issued()`, `enemy_unit`/`orders` of `ViewUnit` (`observer.rs:214-226`), `push_command`/`mark_issued` |
| clan resolution (A1 §4 item 2 `Random`) | not a branch — profile resolution at install/configure (`StrategyProfile::for_clan`, `from_settings`; `bt/driver.rs:517-535`) | `bt/profile/strategy.rs:30-45,516-538` | no blackboard read — configuration only |

The A3 strategic layer adds one more consumer: the **evaluator** reads
`view()` (`phase.turn_counter`, `economy`, `visible_units`, `map.resources`),
`journal()`/`has_event()` (`blackboard.rs:305,418`), `history()`, `seen`
memory, `threat_map()` and the own `DriverRng` — all listed fields exist
today; the CG-* table is what it additionally needs. The pass is also
budget-bound: `budget_exhausted()` (`blackboard.rs:355`) reports the
tick-level flag that `mark_budget_exhausted()` (`:494-496`) sets from the
tree runner (`bt/tree.rs:112`).

## 4. Sizing and rules

- Everything proposed in §2 is **additive** (N10): no `PLAYER_VIEW_VERSION`
  bump, no event version bump, no tree contract change.
- CG-3/CG-6 are closed by policy (N5/N12), not by code; the evaluator's
  triggers must be written against proxies (A3).
- **Implementation order (owner decision 2026-12-06):** CG-2 first (the enemy
  census aggregate — the evaluator's hard dependency for `enemy_pressure`,
  [glossary.md](glossary.md)); then CG-1/CG-4/CG-7 as refinements. CG-4 is
  closed (the difficulty in the slot settings); each remaining entry moves to
  an implementation task under the same `CG-*` id.
- The tree reader table in §3 was verified against the current files
  (`bt/tree/*`, `bt/heuristics/*`, `bt/blackboard.rs`) on 2026-12-06; any
  future split under HR-2.2 must keep this table in sync.
