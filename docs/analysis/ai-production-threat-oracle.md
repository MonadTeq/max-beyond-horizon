# AI production-by-strategy and threat/retaliation oracle

Author: Analyst (DeepSeek v4 Pro). Purpose: two owner defects — *the AI
cannot run unit production by its strategy* and *it attacks head-on and loses
units without evaluating the retaliation*. This document records, with
line-precise Klei-oracle (`origins/max-cpp-port`) citations, (1) how the
original picks **what** to produce from the chosen `AiStrategy`, and (2) how it
**evaluates the threat of return fire** before and during an attack; then maps
each oracle rule onto the Rust port (`max_core/src/ai`) and states exactly what
is missing or wired differently.

## Canon

- Oracle (read-only): `origins/max-cpp-port/src/aiplayer.cpp`,
  `weighttable.cpp`, `taskcreateunit.cpp`, `taskcreatebuilding.cpp`,
  `taskobtainunits.cpp`, `taskmanagebuildings.cpp`, `taskattackreserve.cpp`,
  `taskkillunit.cpp`, `taskdefensereserve.cpp`, `defense_manager.cpp`,
  `aiattack.cpp`, `taskfrontalattack.cpp`, `task.cpp`, `units_manager.cpp`,
  `ai.cpp`.
- Port: `game-client/crates/max_core/src/ai/` — `weight_tables.rs`,
  `weight.rs`, `build_orders.rs` (+ `build_orders/{strategic,weights}.rs`),
  `research.rs`, `supplies.rs`, `tasks/create/{production.rs,…}`,
  `tasks/build/{plan,demand}.rs`, `tasks/combat/`,
  `attack/`, `strategy/strategy_{threat,attack}.rs`, `task/combat.rs`,
  `units.rs`, `unit_order/orders_move.rs`.
- Related: [build-strategy-oracle.md](../ai/build-strategy-oracle.md) (the
  driver side), [ai-port-status.md](ai-port-status.md) (phases A.1–A.6),
  [strategies-oracle.md](../ai/strategies-oracle.md).

---

## 1. Production by strategy

### 1.1 Oracle — the six production channels

The original never has a single "produce the strategy's army" call. Production
is the composition of six channels, all keyed on `AiPlayer::strategy`:

| # | Channel | Oracle | What it decides |
|---|---|---|---|
| P1 | Weight tables (18) + strategy multipliers | fill `aiplayer.cpp:2951-3305`, `UpdateWeightTables` `:99-158`, `RebuildWeightTables` `:78-97` | the per-category menu of counter-types with selection probabilities |
| P2 | Weighted roll | `WeightTable::RollUnitType` `weighttable.cpp:84-104` | the concrete `unit_type` picked by weighted RNG |
| P3 | Counter-unit consumers | `TaskAttackReserve::AddUnit` `taskattackreserve.cpp:136-164`, `TaskKillUnit::FindVaildTypes`/`GetNewUnits` `taskkillunit.cpp:91-178,263-290`, `TaskDefenseReserve` `taskdefensereserve.cpp:184-264` + `DefenseManager::PlanDefenses` `defense_manager.cpp:151-209` | which unit to **build** (via `TaskObtainUnits` → `TaskCreateUnit`) |
| P4 | Strategic build orders → upgrades | `ChooseStrategicBuildOrders` `aiplayer.cpp:1700-1933`, `ChooseGenericBuildOrders` `:1969-2054`, `ChooseUpgrade` `:4194-4245` | which unit+attribute to research/upgrade |
| P5 | Starting loadout | `RollTeamMissionSupplies` `aiplayer.cpp:1305-1645` | the opening army and initial gold spend |
| P6 | Expansion plants | `PlanNextBuildJob` `taskmanagebuildings.cpp:1011-1143` (strategy arm `:1073-1142`) | which factory to raise/mass |

The chain that actually produces a unit in the field is **P1 → P2 → P3 →
`TaskObtainUnits::RequestUnits` → `TaskCreateUnit`**: `RequestUnits`
(`taskobtainunits.cpp:295-343`) reserves a builder (`Builder_GetBuilderType`,
`builder_count * 2 + 1` census) and spawns `TaskCreateUnit`, whose
`WaitForMaterials` (`taskcreateunit.cpp:212-340`) funds the build from the
factory's own complex (`materials.raw >= 10`) and issues `ORDER_BUILD`.

**P1 — the weight tables.** `AiPlayer` owns 18 `WeightTable` fields
(`aiplayer.hpp:93-110`): `ground_defense`, `scout`, `tanks`, `assault_guns`,
`missile_launcher`, `air_defense`, `aircrafts`, `bomber`, `9`, `fastboat`,
`corvette`, `submarine`, `battleships`, `missileboat`, `support_ships`,
`commando`, `infantry`, `generic`. Each entry is `{unit_type, weight}`; `Add`
(`weighttable.cpp:55-62`) silently drops a type the team cannot build
(`Builder_IsBuildable`). `UpdateWeightTables` (`aiplayer.cpp:99-158`) multiplies
the strategy's signature types across **all** tables: Defensive
`GUNTURRT/ANTIMSSL/ANTIAIR` ×3, Missiles `MISSLLCH/MSSLBOAT` ×5, Air
`FIGHTER/BOMBER` ×5, Sea `FASTBOAT/CORVETTE/SUBMARNE/BATTLSHP/MSSLBOAT` ×2,
ScoutHorde `SCOUT` ×10 (+injection into 4 tables `:125-131`), TankHorde `TANK`
×10, FastAttack `ARTILLRY` ×3 / `BOMBER/SP_FLAK/CORVETTE/FASTBOAT` ×2,
CombinedArms `TANK/MISSLLCH` ×5, Espionage `SUBMARNE/COMMANDO` ×4 /
`MISSLLCH/MSSLBOAT` ×2. `GetWeightTable(unit_type)` (`aiplayer.cpp:945-1054`)
maps a unit to its category table; `GetWeightTable(INVALID_ID)` composes the
reactive table — air-defense + bomber + submarine (+ commando at Expert) + the
tables of **every spotted enemy type**. `GetFilteredWeightTable`
(`:3387-3409`) zeroes `STATIONARY` (`0x01`) / `REGENERATING_UNIT` (`0x02`);
`GetExtendedWeightTable` (`:3459-3517`) adapts to a concrete target (alien →
commando/`ADUMP`, water-only target → corvette/submarine, unreachable LAND/WATER
types zeroed via `IsSurfaceTypePresent`).

**P3 — the consumers (where strategy becomes an army).**

- `TaskAttackReserve::AddUnit` factory branch (`taskattackreserve.cpp:136-164`):
  `GetFilteredWeightTable(INVALID_ID, 0x03)` → `RollUnitType` → `TaskObtainUnits`.
  This is the *attack-reserve pool* production; the port runs it from
  `TaskManageBuildings::plan_unit_production` (`ai/tasks/build/demand.rs`).
- `TaskKillUnit::FindVaildTypes` (`taskkillunit.cpp:91-178`):
  `GetExtendedWeightTable(target, 0x01)` — counter types for one specific target;
  `GetNewUnits` (`:263-290`) rolls until the projected damage covers `hits`.
- `TaskDefenseReserve` ctor (`taskdefensereserve.cpp:184-264`): a per-strategy
  `AddRule` table of defense managers; `DefenseManager::PlanDefenses`
  (`defense_manager.cpp:151-209`) rolls `RollUnitType` (`:179`) for the home
  defense.

**P4 — build orders.** `ChooseStrategicBuildOrders(mode)`
(`aiplayer.cpp:1700-1933`) returns `(unit_type, attribute)` pairs per strategy
(missiles → `MISSLLCH/RANGE`…, air → `FIGHTER/ATTACK`…, sea → `BATTLSHP/ATTACK`…,
scout horde → `SCOUT/ATTACK+ARMOR+HITS+SPEED`, tank horde → `TANK/ATTACK+…`,
fast attack → `ARTILLRY/…`, combined arms → `MISSLLCH/RANGE` + `TANK/…`,
espionage → `COMMANDO/SCAN` + `MISSLLCH/RANGE`…), preceded by the reconnaissance
needs (`CheckReconnaissanceNeeds` `:1656-1684`); `ProcessBuildOrders`
(`:1935-1967`) keeps only orders for types under construction.
`ChooseUpgrade` (`:4194-4245`) picks the cheapest upgrade from that list, and
the purchase loop (`:2062-2072`) spends the mission gold. This is the *upgrade*
channel; it does **not** build units, it raises their attributes.

**P5 — starting loadout.** `RollTeamMissionSupplies` (`aiplayer.cpp:1305-1645`)
buys the per-strategy opening army from `TeamMissionSupplies::team_gold`
(`AddUnitToTeamMissionSupplies` `:1257-1284`, strategy switch `:1332-1644`) and
calls `ChooseInitialUpgrades` (`:2056-2073`).

**P6 — expansion plants.** `PlanNextBuildJob` (`taskmanagebuildings.cpp:1011-1143`)
boots `LIGHTPLT` then `LANDPLT` (`:1015-1021`) and then the strategy arm
(`:1073-1142`): Defensive/ScoutHorde → `LIGHTPLT`, TankHorde/CombinedArms →
`LANDPLT`, Air → `AIRPLT`, Sea → `SHIPYARD`, Espionage → `TRAINHAL`, Missiles →
none; every arm closes with the repair shops (`DEPOT/HANGAR/DOCK/BARRACKS`,
`:1145-1162`).

### 1.2 Port status — production

**Implemented and wired (phases A.1/A.3/A.5 closed):**

| Oracle | Port |
|---|---|
| 18 tables fill | `weight_tables.rs::init_weight_tables` (`:54`) — called from `setup.rs:49`, `construct.rs:445`, `strategy.rs:320` |
| `UpdateWeightTables`/`RebuildWeightTables` | `weight_tables.rs::update_weight_tables` (`:673`), `rebuild_weight_tables` (`:728`) — called from `strategy_turn.rs:185` |
| `WeightTable::RollUnitType` | `weight.rs::roll_unit_type` (`:141`) |
| `GetWeightTable`/`GetFilteredWeightTable`/`GetExtendedWeightTable` | `build_orders/weights.rs` (`:11,79,136`) |
| `ChooseStrategicBuildOrders`/`ChooseGenericBuildOrders`/`ProcessBuildOrders`/`AddBuildOrder`/`CheckReconnaissanceNeeds` | `build_orders/{strategic,weights}.rs`, `build_orders.rs` — called from `strategy_turn.rs:108-109` |
| `ChooseUpgrade`/`ChooseInitialUpgrades`/`UpgradeUnitType`/`DetermineResearchProjects` | `research.rs` |
| `RollTeamMissionSupplies` | `supplies.rs:158-661` |
| `PlanNextBuildJob` + strategy plants + `CheckNeeds` | `tasks/build/plan.rs`, `tasks/build/demand.rs` |
| attack-reserve factory production (P3) | `tasks/build/demand.rs::plan_unit_production` (`:238-317`) — `GetFilteredWeightTable(None, 0x03)` → `roll_unit_type` → `TaskObtainUnits` |
| kill-unit counter types (P3) | `tasks/combat/common.rs::kill_unit_find_valid_types` (`:312`), `kill_unit.rs::kill_unit_get_new_units` (`:65`) |
| defense reserve (P3) | `tasks/combat/defense_reserve.rs`, `defense_manager.rs` |
| `TaskCreateUnit`/`TaskObtainUnits`/`WaitForMaterials`/`CheckMaterials` | `tasks/create/*.rs`, `tasks/create/production.rs` |

The P1 → P2 → P3 chain **is connected** in `max_core`: the strategy reaches the
factory roll through the multiplied tables, and the phase-5 scenarios pin it
(`phase5_ai_production.rs` — a spotted tank → the `tanks` table → `TANK`; a bare
base builds `MININGST`).

**What is *not* in `max_core` (or not strategy-connected):**

1. **No proactive army plan.** Ongoing production is *reactive only* — it needs a
   spotted enemy (P3 composite table), a defense shortfall, or a kill target.
   `plan_unit_production` produces nothing when `GetWeightTable(INVALID_ID)`
   has no candidates, i.e. with no spotted unit the factory stays idle (same as
   the oracle — the oracle's proactive part is P5+P6, not an idle-factory plan).
2. **The live executor is the driver, not `max_core`.** The strategic layer the
   owner plays against is `max_drivers/src/bt`, which models P1/P2/P4/P6 as
   *data* and is where the production-by-strategy gaps actually are — the
   missing `LIGHTPLT`+`LANDPLT` bootstrap, `count == 1` plant expansion, absent
   starting loadout/initial gold, and a flattened defense reserve. Those are
   recorded in [build-strategy-oracle.md](../ai/build-strategy-oracle.md)
   §4 (G1–G5) and §6; they are **not** re-litigated here.
3. **Buildability model.** `builder_is_buildable` (weight_tables.rs:27) uses
   `crate::production::BUILDABLE` under the default rules; per-mission
   `max_is_buildable` overrides are not modeled (documented in
   `weight_tables.rs:11-15`).

**Net for part 1:** the `max_core` port already runs production-by-strategy
(P1–P6 present and wired); the owner-visible "AI cannot produce by strategy" is
the **driver** layer's data-model gap, covered by
[build-strategy-oracle.md](../ai/build-strategy-oracle.md).

---

## 2. Threat / return-fire evaluation

### 2.1 Oracle — how the AI decides *whether* to attack

The original evaluates the exchange at three levels; every one gates the
`ORDER_MOVE_TO_ATTACK` with a profitability test and can retreat instead.

**(a) Threat maps — the return fire.** `AiPlayer::GetThreatMap`
(`aiplayer.cpp:761-939`) builds a per-`(risk_level, caution_level)` damage map:
`DetermineDefenses` (`:626-642`) adds the own units that can fire, and
`DetermineThreats` (`:644-715`) adds, for every spotted enemy able to attack,
`attack × shots` over the cells reachable under the caution level (reaction fire
→ next turn's fire → all damage). `GetDamagePotential(unit, site, caution)`
(`:3345-3365`) reads that map (`damage + shots × (map.armor − armor)`);
`GetDamagePotentialMap` (`:3312-3343`) returns the whole map for site search.
This is the "what will hit me here" estimate.

**(b) Projected damage and profitability.** `AiPlayer_CalculateProjectedDamage`
(`aiplayer.cpp:4271-4329`) computes the shots a unit can actually land on a
target: the range is capped by scan when the target is not visible, reachability
is tested against the terrain distance field, `MOVE_AND_FIRE` / speed-per-round
decide how many of its `shots` it can fire before/after moving, and the caution
level extends the reach. `AiPlayer_GetProjectedDamage` (`:4331-4355`) gates that
on `shots > 0`, readiness and the task priority. `AiAttack_EstimateAttackValue`
(`aiattack.cpp:506-512`) turns a damage figure into a "value" weighed by
`(HITS + damage − current_hits) × TURNS / HITS`. `AiAttack_IsAttackProfitable`
(`aiattack.cpp:514-544`) compares the attacker's own predicted loss
(`EstimateAttackValue(friendly, damage_to_friendly)`, reduced by the enemy's
`projected_damage × damage_to_friendly / TURNS`) against the enemy's predicted
loss — the exchange is worth it only if `damage_to_friendly < damage_to_enemy`,
with `AiAttack_DecideDesperationAttack` (`:68-103`) overriding when the attacker
is doomed anyway.

**(c) The assault gate.** `AiAttack_EvaluateAssault` (`aiattack.cpp:852-1060`)
is the "do not attack head-on" decision, used by `TaskAttackReserve::Execute`:
it selects a target within `range + speed`; if out of range it chooses a
**firing site of minimal return fire** via `AiAttack_ChooseSiteForAttacker`
(`:176-262`) / `AiAttack_ChooseSiteToSabotage` (`:105-174`); then compares
`projected_damage` (threat at that site) against `attack_potential` (own damage)
and `unit->hits`. When `projected_damage > attack_potential ||
projected_damage >= unit->hits` (`:989`):

- below `OPPONENT_TYPE_APPRENTICE` — cooldown the target and
  `Task_RetreatIfNecessary` (`:990-997`);
- otherwise, if the exchange is not profitable at either caution level and not
  a desperation attack — cooldown + retreat (`:999-1025`);
- if the attacker cannot survive but a coordinated assault can
  (`attack_potential < target->hits`) — spawn **`TaskFrontalAttack`**
  (`:1036-1042`), which concentrates the group;
- only when it *is* profitable does it move to the site (`:1053-1058`).

`TaskFrontalAttack::IssueOrders` (`taskfrontalattack.cpp:67-290`) then runs the
group assault: it picks the best attacker by
`unit_value = ((ARMOR × 4 + hits) × 12) / TURNS` (`:132`), chooses the minimal
return-fire site (`AiAttack_ChooseSiteForAttacker`/`ChooseSiteToSabotage`,
`:169-184`), sums `total_predicted_damage_to_enemy`
(`AiPlayer_CalculateProjectedDamage` over `units1`, `:189-192`) and
`damage_potential_on_friendly_unit` (`GetDamagePotential`, `:194-195`), and
gates with `AiAttack_IsAttackProfitable` (`:197-198`); an unprofitable attacker
moves to `units2` (`:243-246`) and, when no one can attack, the group
`Task_RetreatIfNecessary` (`:259-278`).

Finally `AiAttack_EvaluateAttack` (`aiattack.cpp:701-850`) is the per-unit,
already-committed evaluation: when a would-be attacker stands where
`damage_potential >= hits` it waits for support (`AiAttack_FindAttackSupport`,
`:473-504`) or retreats if `!IsAttackProfitable && !DecideDesperationAttack`
(`:776-809`); otherwise it orders the attack through `AiAttack_ProcessAttack`
(`:330-453`) → `ORDER_MOVE_TO_ATTACK`. The low-level pursuit
`UnitsManager_PursueEnemy` (`units_manager.cpp:3516-3603`) keeps the unit on the
enemy only while the target is valid (visible/stationary, in range for a
computer unit, not eliminated); `Task_RetreatIfNecessary` (`task.cpp:468-518`)
moves a unit out when `GetDamagePotential(current cell) >= hits` (and the unit is
not doomed, `Task_IsUnitDoomedToDestruction`).

### 2.2 Port status — threat evaluation

**Implemented and wired:**

| Oracle | Port |
|---|---|
| `GetThreatMap`/`DetermineThreats`/`DetermineDefenses`/`Normalize`/`SumUp` | `strategy/strategy_threat.rs::build_threat_map` (`:14`) |
| `GetDamagePotential`/`GetDamagePotentialMap` | `strategy/strategy_attack.rs::get_damage_potential` (`:300`), `get_damage_potential_map` (`:328`) |
| `AiAttack_EstimateAttackValue`/`IsAttackProfitable` | `attack/target_value.rs::estimate_attack_value` (`:97`), `is_attack_profitable` (`:113,152`) |
| `AiAttack_EvaluateAttack` | `attack/attack_evaluation.rs::evaluate_attack` (`:71`) |
| `AiAttack_DecideDesperationAttack` | `attack/attack_evaluation.rs::decide_desperation_attack` (`:7`) |
| `AiAttack_ProcessAttack`/`FindAttackSupport`/`ChooseSiteForAttacker`/`ChooseSiteToSabotage` | `attack/attack_order.rs` (`:33,203,273,348`) |
| `Task_RetreatIfNecessary`/`Task_RetreatFromDanger` | `task/combat.rs::task_retreat_if_necessary` (`:224`) |
| `Ai_DetermineCautionLevel` | `units.rs::ai_determine_caution_level` (`:82`) |
| `UnitsManager_PursueEnemy` | `unit_order/orders_move.rs::pursue_enemy` (`:269`) |

### 2.3 Port status — what is wrong (the head-on attack)

Three concrete defects make the AI commit to a frontal attack without the
oracle's profitability gate:

**D1 — `AiAttack_EvaluateAssault` is not ported.** There is no
`evaluate_assault` anywhere; `TaskAttackReserve::Execute` substitutes
`AiAttack_EvaluateAttack` (`attack_reserve.rs:188-207`), and
`ai-port-status.md` records the deviation ("no full `AiAttack_EvaluateAssault`").
Consequence: the reserve never runs the assault gate of §2.1(c) — it never
compares `projected_damage` against `attack_potential`/`hits` at the chosen
site, never retreats on a bad exchange, and never spawns a coordinated
`TaskFrontalAttack`. A reserve unit with `damage_potential < hits` at its
current cell goes straight to `process_attack` → `ORDER_MOVE_TO_ATTACK`
(head-on). **What to change:** port `AiAttack_EvaluateAssault`
(`aiattack.cpp:852-1060`) — target pick within `range + speed`, site choice via
`ChooseSiteForAttacker`/`ChooseSiteToSabotage`, the
`projected_damage > attack_potential || projected_damage >= hits` branch with
retreat/`TaskFrontalAttack` spawn — and call it from `attack_reserve_execute`.

**D2 — `TaskFrontalAttack::IssueOrders` is a stub.** `frontal_attack_begin_turn`
(`tasks/combat/minor_tasks.rs:10-50`) only issues `TaskMove` to the fixed
`site` for every `Await` unit in `units1`. It drops the whole oracle
`IssueOrders` (`taskfrontalattack.cpp:67-290`): no best-attacker selection by
`unit_value = ((ARMOR×4 + hits)×12)/TURNS`, no `AiAttack_ChooseSiteForAttacker`
site, no `total_predicted_damage_to_enemy`/`damage_potential_on_friendly_unit`,
no `AiAttack_IsAttackProfitable` gate, no `units2` skip, no
`Task_RetreatIfNecessary`. **What to change:** port `TaskFrontalAttack::IssueOrders`
and wire it into `frontal_attack_begin_turn` (and the `MoveFinishedCallback`
re-entry).

**D3 — `AiPlayer_CalculateProjectedDamage`/`GetProjectedDamage` are
simplified to `rounds × damage`.** `calculate_projected_damage`
(`strategy_attack.rs:234-256`) and `get_projected_damage` (`:258-276`) return
`ATTRIB_ROUNDS × get_attack_damage(...)` guarded only by
`is_valid_attack_target`. The oracle's distance/reach/`MOVE_AND_FIRE`/speed-per-
round/caution-level logic (`aiplayer.cpp:4271-4329`) and the
`shots > 0` + readiness + task-priority gates (`:4331-4355`) are absent. These
are the inputs to `get_predicted_attack` → `is_attack_profitable`
(`attack/target_value.rs:122,160`), so the profitability comparison in D1/D2's
gate would be wrong even after porting — it over-states every unit's ability to
land full rounds regardless of distance. **What to change:** port
`AiPlayer_CalculateProjectedDamage`/`GetProjectedDamage` faithfully
(scan-capped range, terrain-reachability, move-and-fire shot accounting, the
caution-level reach extension), and make `is_attack_profitable` consume them.
The current `calculate_projected_damage` and the `AiPlayer::get_predicted_attack`
method are marked `#[allow(dead_code)] // no gameplay caller yet`
(`strategy_attack.rs:207,236`); the free `get_predicted_attack` (`:279`) *is*
called by `is_attack_profitable`, so the profitability path is live but fed by
the simplified numbers.

**Secondary, deliberate (already recorded in `ai-port-status.md` A.4):**
no `TransporterMap`/march (reachability via `Access_IsAccessible`), no attack
merging/`TaskSupportAttack`, `attack_zone_reached` = "leader within firing
range", and `GetTotalProjectedDamage` in `IsAttackUnderControl` uses the damage
fixed at unit entry.

---

## 3. What to change (summary)

| # | Gap | Oracle to port | Where |
|---|---|---|---|
| 1 | assault gate missing | `AiAttack_EvaluateAssault` `aiattack.cpp:852-1060` | `attack/` + `attack_reserve_execute` |
| 2 | frontal-attack loop stubbed | `TaskFrontalAttack::IssueOrders` `taskfrontalattack.cpp:67-290` | `tasks/combat/minor_tasks.rs` |
| 3 | projected damage over-simplified | `AiPlayer_CalculateProjectedDamage`/`GetProjectedDamage` `aiplayer.cpp:4271-4355` | `strategy/strategy_attack.rs` |
| 4 | production-by-strategy in the live executor | P1/P2/P4/P6 data model | `max_drivers` — see [build-strategy-oracle.md](../ai/build-strategy-oracle.md) §6 |

Items 1–3 are one Developer task each against `max_core`, with the CRC/replay
re-pin and the phase-5 `combat` scenario assertion update. Item 4 is the driver
layer and is already specified in the companion document.

## 4. Implementation status (2026-12-16)

- **Item 1 (assault gate) — closed.** `AiAttack_EvaluateAssault` is ported in
  `max_core/src/ai/attack/attack_assault.rs` and wired into
  `TaskAttackReserve::Execute` and its move-finished callback.
- **Item 2 (frontal attack) — closed.** `TaskFrontalAttack::IssueOrders` and the
  surrounding `Init`/`EndTurn`/`Execute`/move-finished loop are ported in
  `max_core/src/ai/tasks/combat/frontal_attack.rs`.
- **Item 3 (projected damage) — closed.** `CalculateProjectedDamage` /
  `GetProjectedDamage` now use the scan-capped range, the reach/shot accounting
  and the caution-level extension; `IsAttackProfitable` sums the friendly team's
  predicted damage.
- **Item 4 (driver production) — G1/G2 closed.** The live tree raises the shared
  `LIGHTPLT` → `LANDPLT` bootstrap and derives the expansion demand from the
  factory count (`bt/tree.rs::factory_branches`, `Condition::PlantExpansionBelow`).
  G3 (starting loadout/initial gold) stays deferred; G4 was already closed; G5 is
  a documentation note. See [build-strategy-oracle.md](../ai/build-strategy-oracle.md)
  §4/§6 and [ai-port-status.md](ai-port-status.md) §Phase A.4.
- **CRC.** The six phase-5 AI pins are unchanged. The `SAVE1.CAM` five-tick demo
  moved only its AI-state digests (`0xB148/0xA4E5` → `0xF576/0x317D`) because the
  reserve's first turn now runs the assault gate; the triage is in
  `max_app/tests/app.rs` and `ai-port-status.md`.
