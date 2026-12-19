# AI port status and phase A plan

The result of audit 1.2.1 (cross-checking `max_core::ai` against the C++ oracle).
This document is the working base for phase **A** (the full 1:1 AI port) and the
list of already closed bug fixes (phase **B**).

## Audit result

The AI skeleton is ported carefully, but **the behavioral part is mostly
simplifications**, not 1:1 with C++. The current AI is a simplified heuristic.

## What matches 1:1

- the enumeration of the 10 strategies (`AiStrategy`), the clan→strategy mapping,
  `RollGreenhouseRatio`/`RollMinefieldDensity`;
- the task priority constants, the task type registry (49 names / 44 classes);
- the RNG algorithm, the task lifecycle dispatch.

## Critical divergences (they affect the behavior)

| # | Area | Status | What diverges |
|---|---|---|---|
| 1 | Unit weights / army composition | partially (A.3) | the tables are filled and used (`GetWeightTable`/`GetFilteredWeightTable`/`GetExtendedWeightTable`, `RollUnitType`); `ChooseUpgrade` ported in A.5 |
| 2 | Strategy/landing choice | closed (A.2) | — |
| 3 | Production | closed (A.3), except the reserve | the heuristic was replaced by `PlanNextBuildJob`/`UpdateMiningNeeds`/`CheckPower`/`CheckWorkers`/`EndTurn` warehouses; unit production by weights; no `RollTeamMissionSupplies` (the starting loadout) and `TaskAttackReserve` (A.4) |
| 4 | Combat | partially (A.4) | the assault, the reserve, the target census, `EvaluateAttackReadiness`, `AiAttack_GetTargetFlags`, attack merging and `TaskSupportAttack` ported; no `TransporterMap`/march; see below |
| 5 | Reconnaissance | closed (A.6) | `TaskExplore` purposefully explores the map (`TaskSearchDestination`), requests scouts by types |
| 6 | Fleet | closed (A.6), logistics added | `AttemptTransport`/`TaskTransport`: ferrying ground units by the cheapest delivery mode (drive + bridge, air transport, sea transport); the proactive `TaskAssistMove` pool; sea reconnaissance (`FASTBOAT`/`SUBMARNE`) and `SEATRANS` requested |
| 7 | Research/upgrades | closed (A.5) | `DetermineResearchProjects`, `ChooseUpgrade`, `UpgradeUnitType`, `ChooseInitialUpgrades` ported |
| 8 | Determinism | not bit-for-bit | a different decision order → different moves at the same seed |

## Phase B — closed bug fixes (commit `b9eb781`)

1. Attack/KillUnit `EndTurn` called `BeginTurn` → fixed (`kill_unit_end_turn`/`attack_end_turn`).
2. `create_building_activate` lost `building_id` → fixed (used, the `Activate`/`Finish`/`AddUnit` port).
3. `attack_priority` was hardcoded `ATTACK_DEFAULT` → replaced with `priority_of`; the `TaskAttack::GetPriority` formula implemented.
4. `TaskMineAssistant` received `CHECK_ASSAULTS` → `FRONTIER` (`taskmineassistant.cpp:27`).
5. Sea mines were removed by the ground `MineLayer` → `SeaMineLayer` by `Access_GetModifiedSurfaceType` (`taskremovemines.cpp:101-112`).
6. `TaskAttack::GetPriority`/`TaskGetMaterials::GetPriority` were missing → added (`taskattack.cpp:101-112`, `taskgetmaterials.cpp:39-50`).
7. `TaskUpdateTerrain` received `CHECK_ASSAULTS` → `EMERGENCY` (`taskupdateterrain.cpp:35`).

CRC/replay unchanged; 385 tests green.

## Phase A — the full AI port (by decreasing gameplay impact)

1. **Weight tables + army composition** (`WeightTable` ×18, `UpdateWeightTables`,
   `RebuildWeightTables`) — the base of all AI decisions.
2. **Strategy/landing choice** (`SelectStrategy`, continents, `SelectLandingSite`,
   a deterministic RNG).
3. **Production** (`ChooseStrategic/GenericBuildOrders`, `PlanNextBuildJob`,
   plants/army, `RollTeamMissionSupplies`). — **closed in A.3** (except
   `RollTeamMissionSupplies`; see below).
4. **Combat** (`EvaluateAssault`, `GetRequiredDamage`/`GetProjectedDamage`,
   the target census, `IsReconUnitAvailable`, `IsAttackUnderControl`). —
   **closed in A.4** (2026-12-16; deliberate deviations remain, see below).
5. **Research/upgrades** (`DetermineResearchProjects`, `ChooseUpgrade`). —
   **closed in A.5** (see below).
6. **Reconnaissance and the fleet** (`TaskExplore`, `AttemptTransport`, sea tasks). —
   **closed in A.6** (see below).

Every item is a separate task for the Developer (v4 Flash) with the cross-check
against `aiplayer.cpp`/`task*.cpp` and the CRC/replay recording.

## Phase A.3 — production and building (closed)

Ported (the new modules `ai/build_orders.rs`, `ai/tasks/build.rs`):

- **Weight consumers**: `GetWeightTable` (18 tables; `INVALID_ID` — the air
  defense + bomber + submarine composition + the tables of all spotted types +
  `COMMANDO` at `OPPONENT_TYPE_EXPERT`), `GetFilteredWeightTable` (`0x01` —
  `STATIONARY`, `0x02` — `REGENERATING_UNIT`), `GetExtendedWeightTable` (alien +
  expert → only `COMMANDO`; other alien → the `ADUMP` table; water at a stationary
  target → `CORVETTE`, at `AVERAGE`+ also `SUBMARNE`; the unreachable LAND/WATER
  types are zeroed through `IsSurfaceTypePresent`/`ZoneWalker`).
- **Build orders**: `AddBuildOrder`, `CheckReconnaissanceNeeds`, `GetMaxSpottedScan`,
  `ChooseStrategicBuildOrders`, `ProcessBuildOrders`, `ChooseGenericBuildOrders`.
  `AiPlayer::BeginTurn` builds `strategic_build_orders` and `generic_build_orders`
  (`aiplayer.cpp:2503-2504`); the consumer — `ChooseUpgrade` (A.5).
- **`PlanNextBuildJob`**: `GetUnitCount` (units + plans by priority),
  `CreateBuildings`, `CreateBuilding` (buildability, mission time, the builder
  census `builder_count * 2 + 1`, one plan per type — the replacement of
  `ClearPlannedBuildings`, the site search), the strategy plants
  (`DEFENSIVE`/`SCOUT_HORDE` → LIGHTPLT, `TANK_HORDE`/`COMBINED_ARMS` → LANDPLT,
  `AIR` → AIRPLT, `SEA` → SHIPYARD, `ESPIONAGE` → TRAINHAL), greenhouses/research,
  repair shops (`DEPOT`/`HANGAR`/`DOCK`/`BARRACKS`) and their capacity.
- **`CheckNeeds`** = `PlanNextBuildJob` → `UpdateMiningNeeds` (the raw/fuel/gold
  need by the `cargo.cpp` rates, the mine capacity, `COMMTWR`) → `MININGST`. The
  manager's `EndTurn` — the `ADUMP`/`FDUMP`/`GOLDSM` warehouses by the fill level.
- **Assistants**: `CheckPower` (the energy balance, `POWERSTN`/`POWGEN`) and
  `CheckWorkers` (`HABITAT`); `TaskRadarAssistant` — the mission time threshold and
  the full `EvaluateNeedForRadar`/`FindSiteForRadar` site marking
  (`taskmanagebuildings.cpp:1664-1725,2627-2668`), ported 2026-12-16 (see the
  scouting oracle §4).
- **Units by weights**: the factory branch of `TaskAttackReserve::AddUnit`
  (`taskattackreserve.cpp:136-164`) is executed by the manager
  (`plan_unit_production`: `GetFilteredWeightTable(INVALID_ID, 3)` →
  `RollUnitType` → `TaskObtainUnits`); the reserve itself (`TaskAttackReserve`) — A.4.
  `TaskKillUnit::FindVaildTypes` uses `GetExtendedWeightTable(target, 0x01)`.
- **Starting buildings**: `AiPlayer::BeginTurn` registers in the manager the
  platforms/bridges, all non-idle stationary buildings and the building builders
  (`aiplayer.cpp:2335-2355`); without this `PlanNextBuildJob` did not see the base.

The deliberate deviations (the same as before): the ordinary sites are found by
`find_build_site` (the `AccessMap` P5/P7 marking), `FindDefenseSite`/connectors are
not ported; the unit production is placed in the manager until A.4. The radar site
is the exception: its `EvaluateNeedForRadar` marking is ported as a local grid
(`ai/tasks/build/radar.rs`).

The CRCs/digests changed (expected — the AI builds differently). Control scenarios
(20 turns, a 28×28 map):

| Scenario | `state_checksum` before → after | `replay_digest_crc` before → after |
|---|---|---|
| mine + constructor | `0x83cf` → `0x5853` | `0x3bf0` → `0x032f` |
| army + a spotted enemy | `0x3a33` → `0xde48` | `0x4816` → `0xd955` |
| plant (average) | `0xa88f` → `0xb557` | `0x9324` → `0xfc1e` |
| plant (expert) | `0xa88f` → `0xb557` | `0xaeef` → `0x59f0` |

The reason: a different task composition (assistants, `CreateBuilding` of plants
and mines), different build decisions (`PlanNextBuildJob`/`UpdateMiningNeeds`
instead of the per-turn heuristic) and new RNG calls in `RollUnitType`; at the same
seed the decision path diverges, as expected at this stage. The `p7`/replay vectors
(without the AI) did not change. Tests: 274 unit + 136 integration, all green.


## Phase A.4 — combat: the reserve and the assault (closed)

Ported (the modules `ai/attack.rs`, `ai/tasks/combat.rs`, `ai/strategy.rs`,
`ai/tasks/mod.rs`):

- **`TaskAttackReserve`**: the `units` pool, `IsUnitUsable`, `AddUnit` (the
  accumulation and the handover to the nearest suitable task — `Attack`/`KillUnit`),
  `Execute` (`AiAttack_EvaluateAssault` → the retreat/frontal/approach gate +
  `ChaseAttacker`),
  `EndTurn` (reload/repair/upgrade), `RemoveSelf`/`RemoveUnit`; the task is
  created in `AiPlayer::init_tasks` together with the manager and the defense
  reserve (`aiplayer.cpp:2183-2187`); the reserve accepts only armed mobile
  units. The factory/build branch of `AddUnit` (`taskattackreserve.cpp:136-228`)
  stays in `TaskManageBuildings` (`plan_unit_production`, A.3) so as not to
  duplicate the production.
- **`TaskDefenseReserve`** (2026-12-08, closed — `ai/tasks/combat/defense_reserve.rs`):
  the eight `DefenseManager`s with their per-strategy `AddRule` table
  (`taskdefensereserve.cpp:184-264`), `IsUnitUsable`/`AddUnit`/`RemoveUnit` with the
  asset budget (`defense_manager.cpp:51-106`), `MaintainDefences` (`:113-137`),
  `EvaluateNeeds` (`:139-149`), `PlanDefenses` (`:151-209`) and `EndTurn`
  (`taskdefensereserve.cpp:301-418`) with `GetBaseDistances` (`:49-106`),
  `GetBaseThreat` (`:111-126`), `IsAdjacentToWater` (`:128-157`) and `ClearUnitsList`
  (`:438-446`). `BeginTurn` schedules the turn-end pass (`:295-299`), so the sizing
  runs every AI turn. The composition per strategy and the threat quota are pinned by
  `defense_reserve_tests.rs` and `phase5_ai_combat.rs`.
- **`TaskAttack`**: `AssessEnemyUnits` (target relevance, adding defenders
  through `IsDefenderDangerous`), `ChooseFirstTarget` (with rotation at the
  attack zone), `CopyTargets`/`RemoveTask` cleanup, `Init`/`GetCautionLevel`.
  Since 2026-12-16 `BeginTurn` also runs the land/sea domain switch
  (`EvaluateLandAttack` and the `AIR | LAND` / `AIR | SEA` narrowing,
  `taskattack.cpp:281-289,811-937`; see the combat-domains section below).
- **`EvaluateAttackReadiness`** and the parts: the secondary target census
  (`GetRequiredDamage`/`GetProjectedDamage`), `IsReconUnitAvailable`,
  `IsAnyTargetInRange`, `IsAttackUnderControl`, `IsTargetGroupInSight`,
  `GetSafeDistances`, `UpdateReconUnit`/`FindReconUnit`/`RequestReconUnit`,
  `DetermineLeader`/`MoveUnits`, the transitions
  WAIT → GATHER_FORCES → ADVANCE → NORMAL_SEARCH → ATTACK and back.
- **`TaskKillUnit`**: `UpdateDemand` (`required_damage`, `hits` with the 5/4
  margin, the defenders' fire through `GetDefendersFire`),
  `GetProjectedDamage(attacker, target)` = `AiAttack_GetAttackPotential *
  ATTRIB_ROUNDS` + the bonus for a stationary/unreturnable target,
  `unit_damages` is fixed at the unit entry, `GetNewUnits` (the nearest suitable
  units + the `TaskObtainUnits` requests by weights), `GetPriority` = the base +
  `AiAttack_GetTargetFlags(nullptr, target, team)`.
- **`AiAttack_GetTargetFlags`** received `Option<&UnitInfo>` (the C++ `nullptr`
  for the priority) and is connected into `TaskKillUnit::GetPriority`.
- **Aiming/assault**: the approach to the target goes through
  `AiAttack_ChooseSiteForAttacker` (TaskAttack::MoveCombatUnit), not a step to
  the target's cell — otherwise the pathfinder found no path and the squad
  stood.
- Two obstacles without which the assault never started were fixed:
  `AiPlayer::DetermineAttack` read the spotted units from `world.ai.players`,
  although for the `BeginTurn` time the player is removed from there (now from
  `self`); `TaskWaitToAttack` received the duplicate check and the
  `CheckReactions` conditions (`taskwaittoattack.cpp:41-82`) — without this the
  assault spawned thousands of wait tasks.

The deliberate deviations: no `TransporterMap` (march/transport); attack merging
(`CopyTargets`) and `TaskSupportAttack` were closed 2026-12-16 (see below);
`AiPlayer_TerrainDistanceField` is replaced by the
squared grid distance; `attack_zone_reached` is defined as "the leader within
the firing range", not arriving at the attack cell; `GetTotalProjectedDamage` in
`IsAttackUnderControl` uses the damage fixed at the unit entry.

### 2026-12-16 — assault gate, frontal attack, projected damage (closed)

- **`AiAttack_EvaluateAssault`** (`aiattack.cpp:852`) is ported as
  `ai/attack/attack_assault.rs::evaluate_assault`: `SelectTargetToAttack` at
  `range + speed`, the sabotage/attacker site choice, the reaction-fire
  projection, the `projected_damage > attack_potential || projected_damage >=
  hits` branch, target cooldown, `Task_RetreatIfNecessary`,
  `FindAttackSupport` and the coordinated `TaskFrontalAttack` handover.
  `TaskAttackReserve::Execute` now calls it in place of the direct
  `evaluate_attack`; the reserve's `TaskMove` callback re-enters the same gate.
- **`TaskFrontalAttack::IssueOrders`** (`taskfrontalattack.cpp:67`) is ported in
  `ai/tasks/combat/frontal_attack.rs`: best-attacker selection by
  `((ARMOR × 4 + hits) × 12) / TURNS`, the minimal-return-fire site, the summed
  `CalculateProjectedDamage`, the total-to-enemy profitability test, `units2`
  skipping, retreat and `Finish`. `Init` recruits via `GetProjectedDamage`,
  `EndTurn`/`Execute` issue orders, and the move-finished callback re-enters the
  loop. `FrontalAttack` no longer shares the old fixed-site stub.
- **`AiPlayer_CalculateProjectedDamage`/`GetProjectedDamage`**
  (`aiplayer.cpp:4271,4331`) replace the `rounds × damage` shortcut: the range
  is scan-capped, the distance gate and the `MOVE_AND_FIRE` / speed-per-round
  shot accounting are applied, and the caution-level reach adds the next-turn
  shots. The readiness, valid-target, `shots > 0`, caution/move-and-fire and
  `TASK_PRIORITY_FRONTAL_ATTACK` gates are in place. `AiAttack_IsAttackProfitable`
  now sums the **friendly** team's predicted damage (`AiPlayer::get_predicted_attack`)
  as the oracle does.
- **CRC.** The six `phase5_ai_*` digests did **not** change. The `SAVE1.CAM`
  five-tick demo moved only the AI task/order state (`state_digest` `0xB148` →
  `0xF576`, `replay_digest_crc` `0xA4E5` → `0x317D`; packet-45 checksum
  `0x408A` and snapshot length 789965 unchanged). Triage: the demo's first
  computer turn runs the reserve through the newly ported assault gate, so its
  task composition changes; the unit state does not. Tests:
  `max_core::ai::tasks::combat::tests::projected_damage_accounts_for_reach_and_the_scan_cap`,
  `…::an_unprofitable_assault_retreats_instead_of_charging`,
  `…::frontal_attack_issue_orders_engages_a_target_in_range`.
- **Gates (2026-12-16).** `cargo nextest run --profile ci` — 3858 passed,
  28 skipped; `cargo fmt --check`, the workspace `cargo clippy` gate and the
  repository lock scripts green; `qa_golden_check` on the regenerated `ai-turn`,
  `production`, `sp-tb`, `combat-tb` and `missile-line` frames — no
  out-of-tolerance frame.

Control scenario (20 turns, a 24×24 map, a red base + 3 tanks + a scout, the
green building has 500 hits; `ai_init` + `ai_setup_strategy`):

| Indicator | Before A.4 | After A.4 |
|---|---|---|
| `state_checksum` (packet 45) | `0x0C63` | `0x0C63` |
| `replay_digest_crc` | `0x4592` | `0x47FC` |
| Snapshot CRC (`crc16`) | `0x9971` | `0x63CC` |
| AI tasks at the end | 24 | 129 |
| Created `TaskAttack` | 0 | 1 |

The reason: before A.4 `TaskAttack` was not created in this scenario at all (the
removed player slot in `DetermineAttack`), now it is created, runs the target
census and requests units by weights — the task composition and the RNG path
change (the `RollUnitType` rolls in the requests). `state_checksum` did not
change: packet 45 carries the unit state, not the AI tasks; `replay_digest`/
snapshot include the AI state. `p7` (`mini_replay_matches_cpp_digest_bit_for_bit`)
did not change. Tests: 279 unit + integration, all green.

### 2026-12-16 — attack merging and TaskSupportAttack (closed)

- **Attack merging.** `TaskAttack::AssessEnemyUnits` (`taskattack.cpp:2105-2201`)
  now merges an attack group whose spotted covering enemy is already claimed by
  another `TaskAttack` with the same `access_flags` and the same priority high
  byte: `CopyTargets` (`:1230-1240`) appends the primary/secondary kill tasks,
  re-parents the merged kill tasks and points the spotted units at the surviving
  attack; `Finish` (`:939-969`) releases the support task, spotter and secondary
  targets without removing the handed-over kill tasks. `AssessEnemyUnits` also
  re-derives `m_base_priority` from `TASK_PRIORITY_ATTACK_DEFAULT` every turn, as
  in the oracle.
- **TaskSupportAttack.** `tasks/combat/support_attack.rs` ports
  `tasksupportattack.cpp:34-273`: the `>5` secondary-target spawn
  (`taskattack.cpp:300-304`), `ObtainUnits` with the parent `access_flags`, the
  `GetHighestScan` cap and `TaskObtainUnits` requests (CARGOSHP for sea, SPLYTRCK
  + REPAIR for land), `AddUnit`/`RemoveUnit`, `Execute`/`IssueOrders`/
  `MoveFinishedCallback`, `AddReminders`, the `GetMaterials(5)` request below 5
  storage, `IsUnitUsable = false` and `IsNeeded = parent != nullptr`. The
  support task's `MoveCombatUnit` follow-up is ported as
  `attack_move_combat_unit`: leader selection, retreat, the firing-site/assault
  branches and the leader-destination move; the destination site is found with
  the port's `Access_IsAccessible` ring search instead of the oracle's
  `TransporterMap`/`AccessMap` (see the accepted deviations).
- **Accepted deviations.** No `TransporterMap`/march: reachability is
  `Access_IsAccessible`; `TaskSupportAttack`'s group-move site search and the
  leader's path position therefore use the port primitives. `attack_zone_reached`
  remains "the leader within firing range": the oracle sets it in the unported
  `TaskAttack::MoveUnit`/`MoveReconUnit` march
  (`taskattack.cpp:1288-1437,1526-1593`). `GetTotalProjectedDamage` in
  `IsAttackUnderControl` still uses the unit-entry damage.
- **Tests.** `ai::tasks::combat::tests::attack_assessment_merges_attacks_on_the_same_group`,
  `…::attack_spawns_support_attack_with_more_than_five_targets`,
  `…::support_attack_orders_its_truck_to_follow_the_group`.
- **CRC.** The six pinned `phase5_ai_determinism` rows did **not** change
  (`COMBAT_CRCS` stays `0xAFAE/0xA790/0x91D6`); no golden frame changed.
- **Gates (2026-12-16).** `max_core` `cargo nextest run --profile ci` — 1225
  passed (the `save4` local repro is a no-op when its git-ignored owner fixture
  is absent); the full workspace nextest with the same Windows test-thread stack
  setting as the previous gate — 3896 passed; `cargo fmt --check`, the workspace
  `cargo clippy` gate and the repository lock scripts green; `qa_run` +
  `qa_golden_check` for `ai-turn`, `production`, `sp-tb`, `combat-tb` and
  `missile-line` — no out-of-tolerance frame.

## Phase A.5 — research and unit upgrades (closed)

Ported (the new module `ai/research.rs`, the wiring in `ai/strategy.rs`):

- **`DetermineResearchProjects`**: the topic is chosen by the team's minimum
  `turns_to_complete` with the C++ corrections — `RANGE` divided by 2, `SHOTS`
  multiplied by `5 - (research_level % 5)`, `SPEED` — by 2; the initial topic —
  `ATTACK` (without corrections), `COST` is not considered. Every powered
  research center (`RESEARCH`, `ORDER_POWER_ON`, the state not
  `ORDER_STATE_INIT`) is moved to the chosen topic through
  `ResearchMenu_UpdateResearchProgress(-1/+1)`: `allocation` and
  `turns_to_complete` are updated. The rates are the `RESEARCH_TOPIC_FACTORS`
  constants (as in the rest of `max_core`).
- **`ChooseUpgrade`**: by the A.3 strategic orders the cheapest upgrade is
  chosen (`TeamUnits_GetUpgradeCost`); a generic order replaces the choice only
  if it is twice as cheap, and after the first replacement — strictly cheaper
  than the current one. The `HITS`/`SPEED` upgrades are skipped at the current
  value of `UINT8_MAX` (the narrow C++ check); `upgrade_cost` — `INT16_MAX` if
  nothing is chosen.
- **`UpgradeUnitType`**: the step — `TeamUnits_UpgradeOffsetFactor` by the
  attribute's **base** value (1/2/5/10); `HITS`/`SPEED` are clipped to
  `UINT16_MAX`; a copy of the current `UnitValues` receives `UpdateVersion`,
  `MarkAsNotInUse` and `AddAttribute`, then replaces the team's
  `current_values`.
- **`ChooseInitialUpgrades`**: the starting purchase
  (`ChooseStrategicBuildOrders(true)` + an empty generic list, the gold from
  `TeamMissionSupplies::team_gold`) — for the future `RollTeamMissionSupplies`.
- **The lifecycle**: `AiPlayer::BeginTurn` builds `strategic_build_orders` and
  `generic_build_orders`, calls `ChooseUpgrade` and the purchase loop
  (`upgrade_cost <= team_gold`: the gold write-off, `stats_gold_spent_on_upgrades`,
  `UpgradeUnitType`, a re-choice), then `RegisterIdleUnits` and
  `DetermineResearchProjects` — the `aiplayer.cpp:2503-2525` order. The network
  packets 09/10 stay with the transport layer (as in the rest of the port).

Control scenarios (20 turns; "research-only" — one `BeginTurn` without the
economy, so that the center stays powered):

| Scenario | `state_checksum` before → after | `replay_digest_crc` before → after | Snapshot CRC before → after |
|---|---|---|---|
| research-only (the `SPEED` → `SHOTS` center) | `0x2670` → `0x2670` | `0x50BA` → `0x081F` | `0x4C7F` → `0x8F34` |
| research + upgrades (a center + a tank under construction, 500 gold) | `0xDDD4` → `0xDDD4` | `0x139B` → `0x74D9` | `0xF63F` → `0xE837` |
| mine + constructor (control) | `0x8F32` → `0x8F32` | `0x68D2` → `0x68D2` | `0x6D79` → `0x6D79` |
| army + a spotted enemy (control) | `0xD2F1` → `0xD2F1` | `0x002C` → `0x002C` | `0x94D2` → `0x94D2` |

The reason: `state_checksum` (packet 45) carries only the unit fields and does
not change — the upgrades live in the team's current values, the research — in
the team's topics; `replay_digest`/snapshot include the team gold,
`stats_gold_spent_on_upgrades`, the research topics and the units'
`research_topic`. In the "research + upgrades" scenario 474 gold was spent over
20 turns, 26 left; the center's topic does not change there (the scenario checks
the upgrades' CRC contribution), the topic reassignment is covered by the
"research-only" scenario and the integration test
`begin_turn_moves_powered_research_centres_to_the_fastest_topic`. `p7`
(`mini_replay_matches_cpp_digest_bit_for_bit`) did not change: the replay has no
AI turns. Tests: 289 unit + integration, all green (10 unit and 3 integration —
new).

## Phase A.6 — reconnaissance and the fleet: `TaskExplore`/`TaskTransport` (closed)

Ported (the modules `ai/tasks/search.rs`, `ai/tasks/move_tasks.rs`,
`ai/tasks/mod.rs`, the wiring in `ai/strategy.rs`; the last phase of the full AI
port).

### `TaskExplore` and `TaskSearchDestination`

- **`TaskAbstractSearch::EndTurn`** (`taskabstractsearch.cpp:79`) — the shared
  lifecycle: ready units get `RemindMoveFinished`, damaged ones
  (`hits <= base_hits / 2`, the opponent `APPRENTICE`+) go to `TaskRepair`
  (`RemoveTasks` + `TaskRepair`), and with an empty unit list and zero
  `requestors` a `TaskObtainUnits` is created (`requestors++`). `BeginTurn` is
  `EndTurn()`; `ChildComplete` decrements `requestors`.
- **`TaskExplore`**: the request flags — `SCOUT`; `AWAC`, `FASTBOAT` (the Rust
  `Escort`), `SUBMARNE` at build availability; `SUBMARNE` — with
  `OPPONENT_TYPE_AVERAGE`, `COMMANDO` (the Rust `Infiltrator`) — with
  `OPPONENT_TYPE_EXPERT` (`taskexplore.cpp:36-46`). `IsUnitUsable` takes only the
  requested types, `SCOUT`/`FASTBOAT` — up to three, the rest one each.
  `ObtainUnit` sets the requests in the C++ order (`SCOUT`, `AWAC`, `FASTBOAT`,
  `SUBMARNE`, `COMMANDO`).
- **The target search** (`TaskSearchDestination`) runs synchronously in
  `Execute`: Chebyshev rings around the unit, the first suitable site, then a
  continuation along the direction from the task's `point` for `radius` steps
  (`ATTRIB_SCAN` for reconnaissance, `1` for `TaskSurvey`/`TaskFindMines`). The
  site is filtered by the subclass's `IsVisited`, the accessibility
  (`AccessModifier_EnemySameClassBlocks`) and the damage map
  (`damage_potential_map < 1`). The found site is handed to `TaskMove`.
- **`TaskExplore::IsVisited`** (`taskexplore.cpp:108`): water/land by
  `SurfaceType` (for `FASTBOAT`/`SUBMARNE` — water only, for the rest — land
  only) and `INFO_MAP_EXPLORED` in `AiPlayer::info_map`; a unit with nowhere to
  go is released (`OnUnitReleased`: the type flag reset +
  `ClearUnitTasksAndRemindAvailable`).
- **`TaskSurvey`/`TaskFindMines`**: the same `FindDestination` mechanics, their
  own `IsVisited` — the team bit in `CargoMap` and `AiPlayer::mine_map`
  (`tasksurvey.cpp:131`, `taskfindmines.cpp:92`); `TaskFindMines::BeginTurn`
  estimates the number of "valuable" mined cells (the damage map) and asks for
  extra sappers.

### `AttemptTransport` and `TaskTransport`

- **`AttemptTransport`** (`taskmove.cpp:370`): a ground unit for which
  `find_ground_path` gives no route splits the path by the water. The
  `transport_route` goes straight from the unit to the target, finds the last
  passable cell before the water (`transport_waypoint` — the boarding) and the
  first passable one after it (`passenger_destination` — the disembark). The
  delivery mode is chosen by an explicit cost model
  (`docs/analysis/logistics-transports.md` §3): drive + bridge, air transport
  or sea transport, scored as raw material cost plus travel turns with factory
  ownership amortized to zero. The transport fallback keeps the C++ choice:
  `APC` (`CLNTRANS`) for infantry/commandos if the team has it or a light plant
  and the boarding cell is not under enemy observation; otherwise an owned
  `AIRTRANS` (or a standing air plant); otherwise `SEATRANS`. The proactive
  pool (`TaskAssistMove::BeginTurn`) orders `AIRTRANS` while
  `count < (land_units + 10) / 20` and `APC` while
  `count < (infantry + commandos + 8) / 10`.
- **`TaskMove`**: after the boarding the unit walks to the boarding point and
  waits; the "in the hold" marker — `ORDER_IDLE` + the transport's `parent_unit`
  (there is no `EventUnitLoaded/Unloaded` event in the port). After the
  disembark `TaskMove` continues the route to the original target.
- **`TaskTransport`** (`tasktransport.cpp`): `Init` creates a `TaskObtainUnits`
  for the transport type (this is the `SEATRANS`/`APC`/`AIRTRANS` order itself), `AddUnit`
  accepts the transport, `ChooseNewTask` picks the nearest client, `Execute`
  leads the transport to the water at the boarding, loads the passenger
  (`ORDER_MOVE_TO_UNIT` + a one-step path, as `LoadUnit`) and to the water at
  the disembark, unloads (`ORDER_ACTIVATE` + `move_to`, as
  `TaskTransport_FinishTransport`), then releases the transport and removes the
  task. `IsNeeded` — "no transport, but there are clients".
- **The fleet**: `TaskExplore` requests `FASTBOAT`/`SUBMARNE` (sea
  reconnaissance), `TaskTransport` — `SEATRANS`; the building goes through
  `TaskCreateBuilding` (`SHIPYARD` — from `PlanNextBuildJob` for `SEA`), the
  combat ship hiring — through the weight tables (`GetFilteredWeightTable`,
  `TaskAttackReserve`, `TaskKillUnit`), the attack sea reconnaissance —
  `FASTBOAT` (`UpdateReconUnit`).

The deliberate deviations:

- a ring walk instead of the `TaskSearchDestination` spiral cursors (the
  candidate set and the radius order are the same);
- no `TransporterMap`: the transport's stop point is the nearest cell passable
  for it at the boarding/disembark, not the cell found by `TransporterMap`;
- at an occupied disembark cell a neighboring free one is picked (in C++ —
  `AiPlayer::ClearZone`);
- `FASTBOAT` was added to the `TaskExplore` requests: in C++ the constructor
  reads it in `ObtainUnit` but never sets it (`taskexplore.cpp:35-45`) — here
  the intent is implemented, otherwise the sea reconnaissance is never
  requested.

### Verification

| Scenario (20 turns) | `state_checksum` before → after | `replay_digest_crc` before → after | Snapshot CRC before → after |
|---|---|---|---|
| "sea": a channel, a tank + `SEATRANS`, the target across the water | `0x9D30` → `0x0101` | `0x4E4E` → `0x5D84` | `0x925F` → `0xCDE8` |
| "land": a constructor + a scout, 24×24 | `0x2684` → `0x45C9` | `0x6D92` → `0x0815` | `0x0798` → `0xA9D1` |

The reason: `TaskExplore` no longer removes itself on an empty unit list, but
requests scouts (`SCOUT`/`AWAC`/`FASTBOAT`/`SUBMARNE`), so the task composition
changes (62 → 85 and 36 → 40 in the scenarios), the building (plants for the
scouts) and the AI decision path; in the "land" scenario the scout leaves (11,9)
for (3,2). `p7` (`mini_replay_matches_cpp_digest_bit_for_bit`) did not change:
the replay has no AI turns. Tests: 294 unit (5 new — `transport_route` and the
transport choice) + integration, all green (2 new in `ai_a6.rs`: reconnaissance
and the ferry). Two `ai_p6.rs` assertions were extended for the port behavior:
a builder can stand on the site (without `TaskMove`) and `AwaitTapePositioning`
counts as a build phase.

## Phase 5 — AI integration scenarios (AI CRC)

Locking the A port with end-to-end scenarios
(`qa/plans/engine-coverage-plan.md` §3, phase 5):
`max_core/tests/phase5_ai_*.rs` and the shared harness
`max_core/tests/support/phase5.rs`. Every scenario: an AI base (RED,
`TEAM_TYPE_COMPUTER`) + a passive enemy base (GREEN, `TEAM_TYPE_PLAYER`) → N
turns through the core's turn machine (`begin_round` → `next_team` →
`end_round`; `next_team` itself runs `GameManager_ManageEconomy` and
`Ai_BeginTurn`, so `ai_begin_turn` is not called again) → the expected
tasks/units/CRCs. The tasks living inside a turn (`TaskAttack`, `TaskKillUnit`,
`TaskMove`, the reserves) are sampled on every tick (`AiObservation`); the
stable state (units, gold, research topics, digests) is read at the turn edge.

### Scenarios by AI area

| File | Area | What it proves |
|---|---|---|
| `phase5_ai_strategy.rs` | A.2, A.1 | the clan→strategy mapping in `init_tasks` (all 8 clans); the forced strategy (`menu_team_strategy_setting`) applies only at a non-zero score, otherwise — a weighted roll; `SelectStrategy` consumes the RNG (the same seed → the same strategy and the same RNG tail); all 18 weight tables are filled, `UpdateWeightTables` multiplies exactly its own types' weights in all tables (`RebuildWeightTables`, the 10/5/3/2 factors); `GetFilteredWeightTable(0x01)` removes `STATIONARY`; the strategy and the tables are part of the snapshot |
| `phase5_ai_production.rs` | A.3 | TankHorde with LIGHTPLT plans `TaskCreateBuilding(HeavyVehiclePlant)` and does not rush AIRPLT/SHIPYARD/TRAINHAL; a bare base over 14 turns gives `ORDER_BUILD` to the builder and completes MININGST; `plan_unit_production` orders TANK with LANDPLT by the weights (`GetWeightTable(INVALID_ID)` + the spotted tank's table) and is silent at an empty complex warehouse |
| `phase5_ai_combat.rs` | A.4 | a spotted key object → `TaskAttack` + `TaskKillUnit` + `TaskAttackReserve`, `TaskDefenseReserve` accumulates the army (3 tanks), the object takes damage; without the spotting there are no attacks and no damage; `TaskAttack::target_team` — the enemy team; since 2026-12-08 the reserve's composition and quota too: a `Missiles` base keeps its `MissileCrawler` in the advanced-land pool, one spotted tank sizes the land pools to 3 and three tanks to 9, and an unarmed sighting leaves the budget at 0 (the pool keeps the unit it accepted) |
| `phase5_ai_research.rs` | A.5 | `ChooseUpgrade` + the purchase loop spend the team gold (`gold` falls, `stats_gold_spent_on_upgrades` grows, the tank's ATTACK in `current_values` grows); without gold nothing is bought; `DetermineResearchProjects` moves a powered center to the fastest topic (RANGE) and drives `allocation`; a powered-off center does not change its topic |
| `phase5_ai_recon.rs` | A.6 | `TaskExplore` is created, requests SCOUT/AWAC/FASTBOAT/SUBMARNE, hands over a `TaskMove`, the scout leaves its place and grows `info_map`; an available scout is accepted by the task |
| `phase5_ai_determinism.rs` | D | every scenario runs twice: `snapshot_bytes`, `state_checksum`, `replay_digest_crc`, `state_digest` match and equal the pinned values; the run continues from `clone` bit-for-bit; the six scenarios give different digests |

### Determinism (D)

For one seed the run is **bit-for-bit**: two scenario runs give the same
`snapshot_bytes` (including the tasks, reminders and AI maps), `state_checksum`
(packet 45), `replay_digest_crc` and `state_digest`. A run continued from `clone`
matches the continuous one. The owner's question about "the same strategy, a
different seed path" stays open: the tests pin only the equality for one seed.

### The scenarios' AI CRCs

| Scenario | Turns | `state_checksum` | `replay_digest_crc` | `state_digest` (snapshot) |
|---|---|---|---|---|
| `strategy` (A.2: the AyersHand clan → MISSILES) | 6 | `0xA52F` | `0x6DF9` | `0x39FC` |
| `production` (A.3: a bare base, building) | 12 | `0x1093` | `0x6102` | `0xDC56` |
| `factory` (A.1/A.3: a spotted tank → LANDPLT orders TANK) | 4 | `0x0A68` | `0x1919` | `0x339C` |
| `combat` (A.4: a spotted TRAINHAL, assault) | 6 | `0x5E28` | `0x607F` | `0x0DA6` |
| `research` (A.5: upgrades + a powered center) | 4 | `0x3936` | `0xCC98` | `0x4A09` |
| `recon` (A.6: a scout) | 8 | `0x1BE3` | `0x6CC1` | `0x8061` |

When the AI changes, update the table here; the values are pinned by the
`*_CRCS` constants in `phase5_ai_determinism.rs`.

**2026-12-19, the defense/builder/connector re-pin (`docs/analysis/
defense-order-pipeline.md`):** the builder assignment changes — one-shot
`TaskObtainUnits` search, a `TaskCreateBuilding` with a set `builder` slot is not
transferable, `RequestUnits` for a factory — and the defense-site search moves
turret sites to the building ring. Triage: `state_checksum` (packet 45) is
unchanged in all six scenarios (the unit subset at the pin round is the same);
`replay_digest_crc` changed only in `strategy` and `production`, where the
corrected builder assignment moves a construction order in the simulation; the AI
`state_digest` changed in all six because the task list and obtain requests
differ. The connector-under-building gate (`site_is_free`/`site_is_free_except`
exempt an own connector, removed at spawn) does not change any of the six pins
(isolated: the six digests are identical with that change reverted). The values
were re-pinned accordingly; no oracle was modified and no golden frame changed.

**2026-11-27, the pixel movement re-pin (the "jerky movement" defect):** the
simulation now runs in **pixels** at the budget tempo: the `UnitInfo::Move` port
(`unit_order::unit_move`) moves `x/y` by 4-5 whole pixels per pass
(`fast_movement` — 8-9), updates `grid = x >> 6` at a cell border crossing and
finishes the cell at its center (`SetPosition`); the air path spreads the
`AirPath` step (16 px) over several ticks through `game::AirCredit`
(`unit_order::air_path_execute`). The budget (`DRAIN_UNITS_PER_TICK`,
`MOVEMENT_CELLS_PER_SECOND`) stays 4 cells/s and stays outside the snapshot, but
is now consumed by the actual pixels. The intermediate `x/y` are snapshot
fields; besides them, a moving unit at a fixed round moment differs in `moved`,
`in_transit`, and at a border crossing — `grid`. So `recon` re-shot all three
digests (the scout is en route at the round edges). The other scenarios did not
change: `production` after the same fix matched the previous pin (the builders
stand), in `factory`/`combat`/`research`/`strategy` the routes at the round
edges do not reach a cell change. The snapshot layout did not change — the
budget and the substep phase are outside it (see
`the_movement_budget_is_not_part_of_the_snapshot`).

**2026-11-27, the movement tempo re-pin (the engine/render desync):** the
simulation itself now runs at the visual tempo — a constant per-unit movement
budget (`max_core::MOVEMENT_CELLS_PER_SECOND`, `DRAIN_UNITS_PER_TICK`, the
grant/write-off in `GameState::tick` around `process_orders`) gives a cell once
per 15 ticks at 60 Hz and in the **active** turn, not only at the turn close.
Earlier the AI scenarios passed a cell per tick, so after a fixed number of
rounds the units stand on other cells: `grid`/`speed`/`path`/order states, which
are part of the snapshot, shift. `strategy`, `factory`, `recon` re-shot all
three digests; `production` — only `state_digest` (the builder positions;
packet 45 and the replay do not depend on the positions), `research` —
`replay_digest_crc`/`state_digest` (`state_checksum` `0xCC41` stays: the unit
list has enough of the same set). `combat` did not change: the attacker does not
manage to reach the target within the fixed rounds. The snapshot layout did not
change — the budget is outside it (see
`the_movement_budget_is_not_part_of_the_snapshot`).

**2026-11-29, the losses accounting re-pin (the `Casualties` report):**
`UnitsManager_DestroyUnit` (`units_manager.cpp:2233-2272`) now counts the
destroyed units and their cargo into `CTInfo::casualties` — the table of the
report's `Casualties` tab (`ReportMenu::DrawCasualties`,
`reportmenu.cpp:732-785`), which was always empty before (`destroy_unit` — the
`TODO(P3): … loss statistics`). The counters are part of the snapshot
(`TeamInfo`), so in the `combat` scenario, where a unit dies, `replay_digest_crc`
and `state_digest` change, while `state_checksum`
(`GameManager_GetUnitListChecksum`) does not cover them and does not change.
Units: `access::count_destroyed_casualties`, tests —
`max_core::access::tests::build_clearing_counts_the_casualties_of_a_destroyed_unit`,
`…::a_destroyed_transport_counts_its_held_units` and
`max_app/tests/reports.rs::a_destroyed_unit_fills_the_casualties_report`.

**2026-11-26, the explosion animation tempo re-pin (manual run defect 1):**
`progress_explosion` (unit_order.rs) now flips the frame once per **five**
simulation steps instead of two (EXPLOSION_FRAME_STEPS), as in the oracle
`UnitsManager_ProgressExplosion` (units_manager.cpp:4030-4036) at a 42 ms tick
(game_manager.cpp:5103, imer.h:27) and the port's 60 Hz step. Consequences: the
effects (HITEXPLD/LNDEXPLD/…, the `RKTSMOKE`/`TRPBUBLE` particles) live longer in
steps, so `ORDER_STATE_ATTACK_PENDING` waits longer for the hit animation end —
in `factory` and `combat` all three digests shift (`state_checksum` too:
`moved`/`image_index` are part of the snapshot). Validity per
`max_core/tests/phase2_frames.rs` (13 `LNDEXPD` frames = 65 steps).

**2026-11-25, the visibility re-pin (the sentry reaction defect):**
`update_map_status_unit` (`ai/threat.rs`) now runs the missed part of
`Access_UpdateMapStatus` (`access.cpp:762`) — the unit's own visibility pass:
`Access_DrawUnit` (`access.cpp:691`) with `UnitInfo::Draw` (`unitinfo.cpp:2842`)
for a cell outside the scan. A unit that ended up in an already scanned cell
(movement, disembark) is spotted immediately in C++; without this pass
`visible_to_team` stayed `false`, and `UnitsManager_ShouldAttack`
(`units_manager.cpp:4623`) rejected the target — the sentry did not react.
Consequences: `factory` and `combat` re-shoot `state_digest` (the enemy reaches
`Ai_UnitSpotted` at the deploy step, not at the explicit
`Access_UpdateVisibilityStatus`), `state_checksum` and `replay_digest_crc` did
not change. Regression test: `max_core/tests/sentry_reaction.rs`.

**2026-11-24, the economy re-pin (manual run defect 3):** the team economy was
moved to **the start of its turn** in the oracle order
`GameManager_ManageEconomy` → `GameManager_ProgressBuildState`
(`game_manager.cpp:2058`, `:8183`): first the mining is accrued / the complex
stock is distributed and the mobile builders' raw is consumed, then the plant
pays from the **already accrued** stock and advances/finishes the construction.
Earlier `progress_build_state` for all teams ran in `finish_turn` (the round
close) — **before** the next turn's `manage_economy`, so the shortage was
determined by the old stock. Additionally `GameManager_RefreshOrders` (mining
accrual + the shortage check) now runs at packet-06 application — at the turn
end moment. Plus the port of the engineer's **Path build** (`GameManager_PathBuild`
→ `UnitsManager_BuildNext`): the build chain goes by the route cells, which
changes the unit count in the AI scenarios. Hence the `state_checksum`/digest
re-pin; `research` did not change (in its scenario the economy does not reach
the threshold).

**2026-11-24, the `research` re-pin:** the `UnitsManager_SetInitialMining` port
moved into `GameState::spawn_unit` (`units_manager.cpp:2452-2454`): now **any**
deployed mine — including one built during the match — receives the starting
allocation and `POWER_ON`, not staying at `0/0/0` (manual run 1.2 defect 2). In
the `research` scenario the research complex's mine first starts yielding fuel
from turn one, so `replay_digest_crc` and `state_digest` changed
(`0x0CA2 → 0x6407`, `0xADC0 → 0x38C5`). `state_checksum` (packet 45) does not
depend on the mining counters and stayed `0xCC41`. The `add_research_lab`
fixture now writes `raw/fuel/gold/total_mining` consistently (10 fuel, sum 10).

**2026-11-24, the `production` re-pin — fixing the AI building (the manual run
BLOCKER):** see the "Fixing the AI building" section below. `state_checksum`
(packet 45) and `replay_digest_crc` did not change — the scenario's unit set is
the same; `state_digest` changed (`0x2804 → 0x4901`), because the snapshot
carries the AI task list: the base now registers its buildings in
`TaskManageBuildings::units` and plans LIGHTPLT through `PlanNextBuildJob`.

## Fixing the AI building (2026-11-24)

A manual run: "the AI builds nothing (all strategies are broken)" and "it built
a radar on top of the light vehicle plant". Diagnostics — a 20–30-turn scenario
(an AI base + a passive enemy base, `support/phase5.rs`) printing
`TaskManageBuildings` and the `TaskCreateBuilding` plans at every turn edge.

### What exactly was broken

1. **The building never reached the base manager.** `TaskManageBuildings::units`
   is the only entry of the `PlanNextBuildJob` strategic branch
   (`taskmanagebuildings.cpp:1011`: on an empty list the function returns
   `false` right away). The list is filled only by `AiPlayer::AddBuilding` in
   `need_init` (`aiplayer.cpp:2343-2348`) and by the handover from
   `TaskCreateBuilding::Finish` — `AddUnit(*building)` (`taskcreatebuilding.cpp:326-334`).
   The port had no second call: `create_building_finish` cleaned the task and
   removed itself. Result: the AI completed the first mine and **planned
   nothing else** — neither LIGHTPLT, nor LANDPLT, nor AIRPLT/SHIPYARD/TRAINHAL,
   nor HABITAT/GREENHSE/RESEARCH; "all strategies broken" = the common branch
   after this guard is unreachable.
2. **`CheckMaterials` counted the wrong thing.** The oracle requires that **the
   builder's own cargo** covers the whole construction:
   `BuildMenu_GetTurnsToBuild(unit_type) *
   Cargo_GetRawConsumptionRate(builder, 1)`, plus the reserve branch
   `TaskManager_NeedToReserveRawMaterials` (`taskcreatebuilding.cpp:1033-1086`).
   The port compared **the sum of the complexes' raw** with a fixed 10. While
   the complex is empty (no warehouse, an unpowered mine) — the builder stuck
   forever in `CREATE_BUILDING_STATE_GETTING_MATERIALS`, staying bound to the
   task: other buildings could not get a builder, and the base stopped. The
   oracle in this state sends the builder for the raw (`TaskGetMaterials`,
   `:1070-1078`) — the port had no such call. A related error:
   `need_to_reserve_raw_materials` used its own "consumption" table (a mine
   "consumes" 2), not `Cargo_GetRawConsumptionRate(type, 1)` (`ai.cpp:434`).
3. **The build site did not check occupancy.** `find_build_site` in
   `ai/tasks/create.rs` checked only the passability (`is_valid_building_site`),
   not the cell hash: a cell with a unit was returned as free. The second error
   — two plans of one turn could pick the same cells. The oracle builds a
   construction map for this: `ClearBuildingAreas` (stationary buildings) +
   `ClearPlannedBuildings` (the footprints of other `TaskCreateBuilding`s,
   `taskmanagebuildings.cpp:261-374`). The manual run result: the radar was
   planned onto the future LIGHTPLT cell and stood on top after its build; the
   start-of-build check order also did not cut the occupied cell.

### When it broke

There is **no** regression from `3ab9aec` (resource timing) and `bef1592` (the
energy reserve): on the parent of `3ab9aec` (`02939f1`) the scenario behaves the
same — the AI builds the first mine and stops (checked by running the same
scenario on both revisions). Both causes live in the AI port since the initial
port: the `check_materials` simplification and the missing building handover
appeared before the `max-rust → max-brh` rename (`bb3c0cd`). The economy fixes
only shifted the timing: on `02939f1` the mine
is completed on turn 7, on `6aee166` — on turn 8 (the plant pays from the
already accrued stock), so the AI CRCs were re-pinned — this is a legitimate
change, not a strategy break. The difficulty level does not affect the blocker:
on `Apprentice`/`Average`/`Expert` the picture is the same (after the fix all 9
strategies build LIGHTPLT, some — LANDPLT/HABITAT).

### The fixes (file:line)

| What | Oracle | Port |
|---|---|---|
| handing the finished building to the manager | `taskcreatebuilding.cpp:326-334` (`Finish` → `AddUnit`) | `ai/tasks/create.rs::create_building_finish` |
| `CheckMaterials` by the builder's cargo + the reserve branch | `taskcreatebuilding.cpp:1033-1086` | `ai/tasks/create.rs::check_materials` |
| the raw consumption rate | `cargo.cpp:140` (`Cargo_GetRawConsumptionRate`) | `ai/tasks/create.rs::need_to_reserve_raw_materials` |
| the raw request for the builder | `taskcreatebuilding.cpp:1070-1078` (`TaskGetMaterials`) | `ai/tasks/create.rs::create_building_request_materials` |
| the raw delivery from a warehouse/truck | `taskgetresource.cpp:24-135`, `taskgetmaterials.cpp:99-211` | `ai/tasks/misc.rs::get_materials_end_turn` / `do_transfer` / `find_source_building` / `find_truck` |
| the site: occupied cells + the base plans | `taskmanagebuildings.cpp:261-374` (`ClearBuildingAreas`/`ClearPlannedBuildings`) | `production.rs::find_build_site_excluding` / `site_is_free_except` / `construction_utilities_at`, `ai/tasks/create.rs::find_build_site_for_task` / `planned_build_footprints` |
| the site check at the build start | `taskcreatebuilding.cpp:822-845` (the site re-search) | `ai/tasks/create.rs::create_building_begin` |

Tests: `max_core/tests/ai_build_chain.rs` (4 scenarios: the building registration
and LIGHTPLT; the raw delivery from the warehouse; no plan/build intersections;
building with an empty complex). All four fail on the pre-fix revision and pass
after.

### Debugging: `--no-fow`

Watching the AI "at rest" — the no-fog-of-war mode: the `--no-fow` flag (UI) or
the `no_fow=1` line in `preferences.ini`. This is **presentation only**: all
units are drawn (`render`, `overlays`), the minimap without darkening the
unexplored cells (`panels::draw_minimap`), the unit dots on the minimap — all.
The simulation state and the CRCs do not change (unlike `AiState::all_visible`,
which is part of the digest).

### Observations locked by the scenarios (not port fixes)

1. `Access_UpdateMapStatus` does not scan `ORDER_IDLE` (`access.cpp:762`), so the
   scenarios put the observer into `ORDER_SENTRY` and recompute the view with
   `Access_UpdateVisibilityStatus` — as after a disembark. A unit spawned without
   an order gives no spotting; this is C++ behavior, not a port defect.
2. `plan_unit_production` rolls the type from the composite table
   `GetFilteredWeightTable(INVALID_ID, 3)` (air defense + bomber + submarine +
   the spotted types' tables): without a spotted enemy a heavy plant has no
   build candidates, and the unit production does not start. The `factory`
   scenario pins this as a precondition (a spotted tank → the `tanks` table →
   TANK ×10 for TankHorde).
3. `ProductionManager_OptimizePowerProduction` powers on POWERSTN by the formula
   `(demand + 6 - 3) / 6`, i.e. at a demand below three the station is not
   powered on; one research center needs generators (three in the scenario),
   otherwise the economy powers off the center and `DetermineResearchProjects`
   skips it (the negative control in `phase5_ai_research.rs`).
4. `GameManager_ManageEconomy` recomputes the complex's stock from its
   composition (`Access_UpdateResourcesTotal`), so a manual `Complex::raw/fuel`
   write before the turn is useless: the scenarios put real warehouses into the
   complex (ADUMP/FDUMP) or ore/fuel under the mine.

## Open owner questions

- The bit-for-bit AI determinism requirement (item 8) — is it the goal, or is
  "the same strategy, but a different seed path" acceptable until the full port?
- The A phase order: the recommended one is per the list above (weight tables →
  strategy → production → combat → research → reconnaissance/fleet).

## 2026-12-01 — the diagonal unit step: an AI-observed shift

A movement defect was found and fixed (unit_order::unit_move): on a **diagonal**
step the raster pixel at the border crossing lands exactly on the shared corner
of four cells, and the entry-cell occupancy re-check by `x >> 6`/`y >> 6` took
the **side** cell instead of the step's target. If a unit stood in the side cell
(an engineer and an infiltrator at the base start — almost always), a
`BlockedOnPathRequest` came: the route was reset, the pixel rolled back to the
cell center — "the unit jerks and stays in place". Now the entry cell is the
step's target (`grid + DIRECTION_OFFSETS[angle]`), i.e. exactly what
`GroundPath::Execute` (`groundpath.cpp:264-319`) checked before the transition.

**The AI impact (expected, behavioral):** the AI builders and combat units no
longer stick on the diagonals, so their positions and the build completion
moments shift. Observable in `scripts/save-load.qa`: after the AI turn (round 4)
there are no new buildings — `units=20` instead of `units=21` (the 1×1
`MaterialStorage` completes a turn later; no units are lost, save/load returns
the same 20). The assertion was re-pinned, the breakdown —
`qa/plans/golden-triage.md` (the 2026-12-01 section). `snapshot`/CRCs of
the AI scenarios: `recon` was not re-pinned — its trace does not depend on the
diagonal step (the routes are straight), the full run
`nextest -p max_core -p max_app --no-default-features` — 1002 + 1301 tests
green.

The regression is locked by `max_core/tests/diagonal_movement.rs`: an engineer
and an infiltrator walk a diagonal route with an occupied corner cell.

## 2026-12-01 — the turn end: a unit with an assigned route walks it at the end of the turn

**Symptom (a manual run).** A unit with a plotted route does not walk it at the
end of the turn if the player did not move it; meanwhile after the team change
(the enemy turn) the unit "comes alive" and starts moving.

**Oracle.** `GameManager_ProcessTick` (`game_manager.cpp:5181`) runs
`UnitsManager_ProcessOrders` only at `GameState != GAME_STATE_11_TURN_ACTIVE`,
and the turn close is the loop

```c
while (Access_AreTaskEventsPending()) {
    GameManager_ProgressTurn();     // one ProcessTick(false)
}
```

in `GameManager_TeamTurnTurnBased` (`game_manager.cpp:488-490`) and
`GameManager_TeamTurnConcurrent` (`:549-558`, "Waiting for units to finish
moving"). The predicate `Access_AreTaskEventsPending` (`access.cpp:2270-2306`)
enumerates **every movement order whose state is not
`ORDER_STATE_EXECUTING_ORDER`**:

```c
((*it).GetOrder() == ORDER_MOVE && (*it).GetOrderState() != ORDER_STATE_EXECUTING_ORDER) ||
((*it).GetOrder() == ORDER_MOVE_TO_UNIT && ...) ||
((*it).GetOrder() == ORDER_MOVE_TO_ATTACK && ...)
```

i.e. not only an already walking route (`path` + `IN_PROGRESS`), but also a just
issued order (`ORDER_STATE_INIT`, no path yet — `GameManager_SetUnitOrder`,
`game_manager.cpp:4152-4194`), and the path wait (`NEW_ORDER`/`MOVE_GETTING_PATH`/
`ISSUING_PATH`). Every loop pass — `ProcessTick` → `UnitsManager_ProcessOrders`
→ `UnitsManager_ProcessOrderMove` (`units_manager.cpp:2672`) →
`UnitInfo::ExecuteMove` (`unitinfo.cpp:1633`) → `GroundPath::Execute`
(`groundpath.cpp:210`), which spends `speed` (`Paths_CalculateStep`,
`paths.cpp:292`: a cell 4 quarter-points = 1 point, a diagonal 1.5) and at
`speed == 0`/a block sets `ORDER_STATE_EXECUTING_ORDER` (`groundpath.cpp:329-396`)
— the route remainder is kept until a new order.

**The turn model (cross-check with the oracle).** `GAME_STATE_11_TURN_ACTIVE` is
set in `GameManager_UpdateGui` (`game_manager.cpp:2423`) and cleared by the
`GameManager_ProgressBuildState` call (`:2456` for the player, `:2469` for the
computer) → `GAME_STATE_8_IN_GAME` (`:8206`) even **before** the interactive loop
`while (GameState == GAME_STATE_8_IN_GAME) GameManager_ProgressTurn()`
(`:2515-2517`). So the oracle processes orders during the player's turn too (a
single click moves the unit right away), and `TURN_ACTIVE` gates only the turn
preparation; the `PLAN.md` record "the orders are executed at the end of the
turn" does not apply to the whole turn and needs no separate turn-model task.
The turn-end difference is exactly the `Access_AreTaskEventsPending` drain.

**Root.** The port waited only for `UnitInfo::route_pending` (a path +
`IN_PROGRESS`/`IN_TRANSITION`), so an order in `INIT` did not keep the turn
open: `end_local_turn` ran the turn machine right away, the team applied on the
next tick and executed already during the next team's turn. This is the path of
the 08/P3 `ORDER_MOVE`/`INIT` order — a group attack (`hud::build_group_move_order`)
and an air unit (`hud::build_air_move_order`); a single ground click goes by
packet 38 (`IN_PROGRESS`) and was unaffected.

**Fix.** `GameState::task_events_pending` (`game.rs`) repeats the movement part
of the oracle predicate: `has_move_order() && state != ExecutingOrder` plus the
previous `route_pending` (the builder's path). The `ClosingTurn` drain now
requests the path and walks the route with the `speed` remainder at the turn
end — by the same rules as the movement during the own turn, and identically in
Turn Based and in the combined (real) mode: both branches close the turn through
`GameUniverse::end_local_turn`. The wait scope — the same, only the closing
team's units (foreign orders must not hold the turn); the other oracle predicate
branches (fire/explode/activate/tape/scaling, the `INIT` of a non-movement
order, the delayed reaction lists) stay with the regular tick.

**CRC.** The canonical bytes and digests change only for the scenario where the
closing team had an unapplied movement order: the route is walked at the turn
end, not during the next team's turn. The phase-5 pins (`phase5_ai_determinism`:
`factory`/`combat`/`research`/`recon`/…) were **not re-pinned** — the full run
`nextest -p max_core -p max_app` is green, the digests did not shift. Golden QA
(`move-input`, `sp-tb`, `ai-turn`, …) was re-checked against the previous runs:
the frames did not change (0 pixels).

**The regression is locked:**
* `max_core/tests/end_turn_movement.rs` —
  `a_pending_move_order_is_executed_at_the_turn_end` (the 08/P3 `INIT` order,
  the unit walks 4 cells for 4 points at the turn end; on a regression it fails
  with "four cells east at the turn end"),
  `a_pending_move_order_without_speed_does_not_advance` (no points — it stands,
  the route is kept),
  `a_pending_move_order_is_not_executed_during_the_next_team_turn` (a route
  longer than the budget: 2 cells walked at the turn end, the remainder does
  not go during the enemy turn),
  `a_pending_move_order_of_a_combined_turn_is_executed_at_the_turn_end`
  (the real mode `SimultaneousMoves`);
* `max_core/src/game_tests.rs::the_turn_close_predicate_covers_pending_move_orders`
  — the predicate: `INIT`/`NEW_ORDER`/`MOVE_GETTING_PATH`/`ISSUING_PATH` keep the
  turn open, `EXECUTING_ORDER` — no, a foreign order — no, the builder's path —
  yes.

## 2026-12-01 — the end-of-turn drain does not drop the route, the Shift route, the hand over the UI, attacking own units

Four fixes from the owner's manual run. Common feature #1: at the turn end the
unit's route was **dropped** instead of walked — a regression from `32a233ce`
(the `ClosingTurn` drain started processing movement orders in the
`GAME_STATE_9_END_TURN` phase).

### 1. The turn end: the route is walked, not cleared

**Symptom.** A unit with an assigned route stops at the first cell (or does not
go at all), the path disappears, the route arrows disappear — "the path is just
dropped at the end of the turn".

**Oracle.** `GroundPath::Execute`, the route's inaccessible-cell branch
(`origins/max-cpp-port/src/groundpath.cpp:398-427`):

```c
if (unit->GetOrder() == ORDER_BUILD ||
    UnitsManager_TeamInfo[unit->team].team_type == TEAM_TYPE_ELIMINATED ||
    (GameManager_GameState == GAME_STATE_9_END_TURN && GameManager_TurnTimerValue == 0)) {
    unit->BlockedOnPathRequest();          // the route is dropped
} else if (... || Paths_RequestPath(unit, AccessModifier_SameClassBlocks)) {
    unit->SetOrderState(ORDER_STATE_NEW_ORDER);   // a path re-request, keep walking
}
```

`GameManager_TurnTimerValue` — the turn clock (`settings["timer"]`, default
180 s; `game_manager.cpp:3893-3915`), with the limit off and after the expiry —
0.

**Root.** In the port (`unit_order.rs`, `ground_path_execute`) the clock
conjunction was lost: the condition reduced to `game_state == EndTurn`. The
turn-close drain is the only place where this phase is set, so **any**
inaccessible route cell at the turn end dropped the route
(`BlockedOnPathRequest`: `path = None`, `orders = AWAIT`), while the oracle in a
regular (not expired) turn requests a new path and keeps moving. Reproduction
(the test `a_blocked_route_cell_at_the_turn_end_is_re_routed_not_dropped`): a
tank with a 4-cell route and 4 points, an own unit on the second cell — before
the fix the tank entered one cell and lost the route remainder with 3 points of
movement.

**Fix.**
* `GameState::turn_timer_zero()` — the port of `GameManager_TurnTimerValue == 0`
  for the closing turn: the flag lies in `ClosingTurn` (outside the snapshot/CRC,
  as the drain itself), the app sets it
  (`GameUniverse::end_local_turn_timed_out` from `App::local_clock`:
  `setup.timer == 0 || timer_left <= 0`);
* `ground_path_execute` uses the full oracle condition: at a regular turn close
  the cell is re-requested (`NewOrder`), the unit continues the route in the
  drain; at zero clock — `BlockedOnPathRequest`, as in the oracle.

**Tests.**
* `max_core/tests/end_turn_movement.rs::a_blocked_route_cell_at_the_turn_end_is_re_routed_not_dropped`
  — going around an obstacle at the turn end, the route remainder kept, the
  speed spent;
* `...::a_blocked_route_cell_of_a_timed_out_close_drops_the_route` — at zero
  clock (`end_local_turn_timed_out`) the route is dropped, as in the oracle;
* `...::the_turn_close_keeps_the_remainder_of_the_route` — a route longer than
  the budget: walked exactly by `speed`, the remainder (`Some(4)`) kept.

**CRC/pins.** The clock flag lives outside the snapshot; only the drain behavior
for the "inaccessible cell at the turn end" scenario changes. The phase-5 pins
were not re-pinned.

### 2. Shift+click plots the route, the unit does not move

**Oracle.** The cursor with Shift held is **`CURSOR_WAY`** (`WAY_PTR`):
`GameManager_GetUnitActionCursor` (`game_manager.cpp:5989`) for ground units and
`GameManager_GetWindowCursor` (`:4459`) for air; at an inaccessible cell or an
own unit under the cursor — not `WAY`, but `FRIEND`/`UNIT_NO_GO`. This cursor's
LMB (`:6893-6898`, the minimap `:6693-6697`) issues `ORDER_MOVE` with the state
**`ORDER_STATE_MOVE_INIT`** (not `INIT`). `UnitsManager_InitUnitPath`
(`units_manager.cpp:4787-4801`) in the `MOVE_INIT` branch requests the path, and
`PathRequest::Finish` (`pathrequest.cpp:193-205`) answers with `RestoreOrders()`:
the route stays in `unit->path`, the order returns to the previous one — **the
unit does not move**. The route is drawn for the selected unit
(`GameManager_RenderScanRangeIndicators`, `:936-951` → `GroundPath::Draw`,
`groundpath.cpp:436-556`): the current turn's cells are green, the later turns'
— blue. The route starts on `Done` (`UnitsManager_PerformAction`,
`units_manager.cpp:779-796`).

**Root.** The port had no Shift branch on the map click: the click built a
regular packet-38 order (`IN_PROGRESS`), and the unit walked right away. The
`WAY` cursor was already implemented.

**Fix.**
* `hud::build_route_plot_order` — the 08/P3 `ORDER_MOVE`/`MOVE_INIT` packet;
* `ui::session_map_order_at` — by Shift and an accessible (and not occupied by
  an own unit) cell issues this order: the route is plotted, the unit stands,
  the arrows appear after the pathfinder's answer;
* `App::activate_unit_menu_item` (`Done`) — `UnitsManager_PerformAction`: a unit
  with a plotted route and a point remainder gets `ORDER_MOVE`/`INIT` and walks.

**Tests.** `max_app/tests/playtest_fixes.rs::shift_click_plots_the_route_without_moving_the_unit`
(the `Way` cursor, the `MoveInit` state, the unit in place with the same points,
the route kept and drawn) and `a_plain_click_still_orders_the_move` (without
Shift — a regular order and movement).

### 3. The default cursor over the UI — the blue hand

**Oracle.** `Cursor_GetDefaultWindowCursor` (`cursor.cpp:63-73`,
`Cursor_DefaultWindowCursorLut`): **all** windows except the map
(`WINDOW_MAIN_MAP`, index 38 — `CURSOR_MAP`) and the scroll bars
(`WINDOW_SCROLL_*` — arrows) return `CURSOR_HAND`.

**Root.** The port returned `CURSOR_UNIT_NO_GO` over the panel's non-interactive
areas (statistics, log, coordinates, turn counter) — a red ban where the
original has the hand.

**Fix.** `cursor::session_cursor`: a point outside the map and outside the
controls — `CursorId::Hand`. The ban stays where it is in the original: an
inactive command menu item (`open_window_cursor`) and an impossible order on the
map (`window_cursor`).

**Tests.** `max_app/tests/playtest_fixes.rs::the_cursor_is_a_hand_over_panel_buttons_and_inactive_areas`
and `the_cursor_is_a_hand_over_the_corner_portrait` (re-pinned: over
`STAT_WINDOW` `Hand` is expected).

### 4. Attacking own units with the active Attack command

**Oracle.** The `targeting_mode` does not filter own units:
`GameManager_GetWindowCursor` (`game_manager.cpp:4397-4410`) checks
`Access_IsValidAttackTarget(selected, team_unit, point)` **without the team
check** and returns `CURSOR_ENEMY`; this cursor's LMB (`:6854-6862`) —
`GameManager_SetUnitOrder(ORDER_MOVE_TO_ATTACK, EXECUTING_ORDER, …)`, and
`GameManager_SetUnitOrder` (`:4156-4172`) takes the "target found" branch only
for a foreign unit, so against an own unit the order becomes `ORDER_FIRE`/`INIT`
by the cell; the shot itself finds the unit through
`Access_GetTeamUnit(grid, team, SELECTABLE)` (`UnitInfo::Attack`,
`unitinfo.cpp:2711-2743`) — friendly fire. `Access_IsValidAttackTarget`
(`access.cpp:1968-1993`) depends only on the **types**, not the team.

**Root.** The click branch on an own unit ignored `targeting_mode` (only
selected the unit), and `hud::build_attack_order` rejects an own target.

**Fix.** `ui::session_click_unit`: at `targeting_mode`, shots, a target in range
and a valid target type — the `ORDER_FIRE` order by the cell
(`hud::build_ground_fire_order`, as for an empty cell in the Attack mode);
otherwise the click stays a selection (the oracle's `CURSOR_UNIT_NO_GO`). The
cursor already returned `ENEMY` (a type-only check).

**Test.** `max_app/tests/playtest_fixes.rs::the_attack_command_targets_an_own_unit`:
the Attack menu → the `Enemy` cursor over an own unit → the click gives
`ORDER_FIRE` with `fire_on` on the ally's cell.

### CRC/pins/golden

* Snapshot and CRC: no new fields (the drain clock flag is outside the
  snapshot), the behavior change is only in the turn-close drain and the
  player's UI orders; the phase-5 pins (`phase5_ai_determinism`) were not
  re-pinned.
* Golden QA: the cursor is not part of the frame (a separate SDL cursor),
  Shift/attack change only the owner's new scenarios — the run of all `.qa` and
  the frame cross-check are below, in `qa/plans/golden-triage.md`.

## 2026-12-02 — burning the starting deposit at the landing

**Owner decision.** The starting deposit (`start_gold` + the clan credits) is
money **only for the pre-landing purchases** (`CargoMenu`); the unspent
remainder burns and does not participate in the match economy. After the landing
the team starts with an empty treasury, and the built-in AI buys upgrades only
for the **earned** gold (a gold plant, `unitinfo.cpp:2918-2922`).

**Oracle.**

* `cargomenu.cpp:546-566` (`CargoMenu::BuyUnit`) writes off the unit price from
  `TeamMissionSupplies::team_gold`; `upgradecontrol.cpp:134-140` — the upgrade
  price; `cargomenu.cpp:430-459` (`CargoMenu::CommitUpgradeChanges`) saves the
  remainder into `TeamMissionSupplies::team_gold` and drives
  `stats_gold_spent_on_upgrades`. So the deposit is a separate mobilization-phase
  wallet, not the treasury.
* The Klei port (`origins/max-cpp-port`) at the landing **carries the remainder into the
  treasury**: `game_manager.cpp:4983` —
  `UnitsManager_TeamInfo[team].team_units->SetGold(supplies->team_gold)` (in
  `GameManager_ProcessTeamMissionSupplyUnits`, `game_manager.cpp:4967`). The port
  repeated this literally (`deploy.rs`: `units.set_gold(team_gold)`), so
  `AiPlayer::BeginTurn` (`aiplayer.cpp:2508-2522`) on turn 3 spent the deposit on
  upgrades — the trace `build/llm-smoke/gold-report.md` (−118 gold).
* The original's canon (owner decision) — the remainder **burns**. This is a
  deliberate divergence from the Klei oracle: the line `game_manager.cpp:4983`
  is not ported.

**Fix.** `max_core/src/deploy.rs::deploy_team_supplies`
(`GameManager_ProcessTeamMissionSupplyUnits`): the treasury is always
`set_gold(0)`; the `team_gold` parameter was removed from the signature,
`TeamDeployment::gold` stays the `CargoMenu` bookkeeping and does not reach the
treasury. The mobilization purchases are untouched (`Mobilization`/
`TeamDeployment.supplies/upgrades/gold_spent_on_upgrades`). The AI's pre-landing
purchases in the port are still not implemented (`deploy.rs`, "Intentional
limitations"): the AI deposit now also burns instead of leaking into the
treasury.

**CRC/pins: no re-pin was needed.** Verified by a run:

* The `phase5_ai_determinism` scenarios (A.2–A.6) seed the treasury directly
  (`tests/support/phase5.rs::red_base(..., gold)`) and do not use the landing —
  all three digests matched the "AI CRC scenarios" table (above).
* `p7` (the C++ ⇄ Rust mini-replay), `phase4_save*`, `max_app/tests/app.rs` (the
  SAVE1 pins) work with ready states/saves, not with the landing.
* The full `cargo nextest run --workspace`: 3213 passed, 1 failed (the
  pre-existing `max_assets::asset_inventory`, a 82,418 B divergence, see
  `docs/architecture/ai-plugin-design.md` §G), 6 skipped — no CRC pin
  shifted.
* The full-match-with-landing digests are not pinned anywhere; the LLM smoke is
  a manual trace, not a test. So the CRC table did not change.

**Tests (per `test-organization.md`).**

* `max_core/src/deploy_tests.rs::deploy_team_builds_base_and_loadout` — the
  treasury after the landing is 0.
* `max_core/tests/phase1_deploy.rs::deployed_base_keeps_both_teams_alive_after_a_turn`
  — 0 right after the landing and after a round (no income).
* `max_app/tests/start_phases.rs::unspent_starting_deposit_burns_at_landing` —
  (a) the deposit is available in `CargoMenu` (`Mobilization::credits ==
  start_gold`) and accounted in `TeamDeployment.gold`, (b) after the landing the
  treasury is 0;
  `mobilization_buys_units_and_spends_credits` — the purchases go from the
  deposit, the remainder burns.
* `max_core/tests/ai_a5.rs::begin_turn_cannot_spend_the_burned_starting_deposit` —
  (c) the AI landed with a deposit of 150 does not buy an upgrade; after the
  earned gold accrual it buys.
* QA: `cargo-full.qa` → `assert gold=0`; `production.qa` → `assert gold=0`;
  `upgrade.qa` → `assert gold=0` + the QA command `credits 150` (an income
  replacement, so that the upgrades screen stays checkable);
  `qa_driver::cargo_full_script_passes_through_the_real_input_path`
  — `gold == 0`.

**Golden: no re-shot.** A/B (`git stash`, all 22 `ci.sh` scenarios: `qa_run` +
the byte-for-byte PNG comparison): **182 frames, 182 identical, 0 different.**
The `qa_golden_check` run gives the same pre-existing baseline drifts as on HEAD
(`upgrade/upgrade-done` 4499 px / 1.465 %, `production/*` 4408–8494 px,
`cargo/` 0.223–0.895 % — below the threshold); they are recorded in
`qa/plans/golden-triage.md` and are unrelated to the fix.

## 2026-12-03 — the AI starting purchases (RollTeamMissionSupplies) and the constructor at the site

Two items of the owner's live check. The first — the oracle behavior
implementation, the second — fixing a visible defect.

### 1. The AI pre-landing purchases (`RollTeamMissionSupplies`)

**Oracle.**

* `aiplayer.cpp:1305-1645` (`AiPlayer::RollTeamMissionSupplies`): the deposit
  (`settings["start_gold"]` + `Clans::GetCredits(clan)`, `:1314-1318`), then the
  free loadout `GetMissionLoadout` (`SC_L0001`) and the strategy purchases
  (`AddUnitToTeamMissionSupplies`, `:1257-1284`: `Ai_GetNormalRateBuildCost` +
  `cargo / 5`, the cargo clamp, a 20-unit limit), at the end —
  `ChooseInitialUpgrades` (`:2056-2073`): the upgrades by
  `ChooseStrategicBuildOrders(true)` and `ChooseUpgrade`/`UpgradeUnitType` (the
  same as in the turn cycle `:2503-2522`).
* The call — `AiPlayer::SelectStrategy` (`aiplayer.cpp:4075`), i.e. from
  `Ai_SetupStrategy` (`game_manager.cpp:3098`) **before**
  `PopulateMapWithResources` (`:3106`) and the landings (`game_manager.cpp:3110`).
  The deposit is the mobilization-phase wallet (`cargomenu.cpp:546-566`
  `BuyUnit`, `upgradecontrol.cpp:134-140`, `cargomenu.cpp:430-459`
  `CommitUpgradeChanges`); the remainder burns (owner decision 2026-12-02).

**Implementation.**

* A new module `max_core/src/ai/supplies.rs`: `AiMissionSupplies` (`units` +
  `team_gold`), `add_unit_to_team_mission_supplies`,
  `victory_conditions_factor` (`:1286-1303`), `roll_team_mission_supplies` — all
  nine strategies by the oracle lines, including the `factor`/`not_axis`
  branches and the clamps. `choose_initial_upgrades` (in `ai/research.rs`) is no
  longer `#[cfg(test)]` and accepts the **wallet** and the **call budget**
  separately — as in C++, where the `team_gold` parameter limits the call, and
  the write-off goes into `TeamMissionSupplies::team_gold`
  (`aiplayer.cpp:2063-2064`).
* `max_core/src/deploy.rs`: `ai_mission_supplies` rolls the loadouts of **all**
  computer slots before the first landing (the oracle order), then
  `deploy_starting_units_with` lands them; the human slots keep
  `TeamDeployment::supplies` (their `CargoMenu`).
* `max_app/src/lib.rs` (`build_world_into`): `Ai_Init` + `Ai_SetupStrategy` for
  the computer slots run BEFORE the landing (`game_manager.cpp:3088-3104`), with
  their own RNG stream from the match seed (`Randomizer_SetSeed` →
  `Ai_SetupStrategy` → a repeated `SetSeed` in
  `GameManager_PopulateMapWithResources`, `game_manager.cpp:4730`), so the
  purchases do not depend on the map generation and the wreckage level. The
  match settings (`opponent`, `team_strategy`, `victory_*`) now travel in
  `NewGameConfig` — otherwise they applied after the landing already.
  `App::start_local_game` no longer calls `ai_init`/`ai_setup_strategy`:
  `Ai_SetupStrategy` is idempotent (`AiPlayer::strategy_selected`), otherwise
  the second call would re-roll the strategy over the already landed units.
* `max_core/src/ai/strategy.rs`: the `strategy_selected` field (not part of the
  snapshot/V70 and the AI digest).

**The external drivers contract.** `DriverPhase::Deploy` is declared, but the
host does not deliver it (`DriverHost::start_turn` — the first phase); a slot
with an external driver lands exactly like the builtin. Documented in
`deploy.rs` ("AI pre-deployment purchases") and
`docs/architecture/ai-plugin-design.md` §4.1: the pre-deploy hook (the
training tree/LLM) is a separate task, until it all computer slots' behavior is
an oracle purchase.

**CRC/pins.** `phase5_ai_determinism` (6 scenarios) was **not re-pinned** — the
phase-5 scenarios seed the base directly (`support/phase5.rs::red_base`) and do
not use the landing; the `nextest -p max_core` run — 1063/1063 green. `p7` (the
C++ ⇄ Rust mini-replay) is unaffected: the replay has no AI turns. The
full-match-with-landing digests are not pinned anywhere.

**Tests (per `test-organization.md`).**

* unit `max_core/src/ai/supplies_tests.rs` — 11 tests: the free loadout + the
  strategy list, "the deposit is not overspent" (9 strategies, an independent
  ledger `build_cost + cargo/5` + the upgrades), the upgrades from the deposit,
  not from the treasury, a zero deposit, `AXIS_INC` without engineers, the
  `victory factor` 0/1/2, the 20-unit limit, the determinism, the cargo tariff,
  landing the purchased loadout through `deploy_starting_units_with`.
* unit `ai/research_tests.rs::choose_initial_upgrades_spends_mission_gold` — the
  deposit wallet, the treasury untouched.
* integration `max_core/tests/ai_a5.rs::begin_turn_cannot_spend_the_burned_starting_deposit`
  — after the landing the treasury is 0; `stats_gold_spent_on_upgrades` = the
  mobilization purchase snapshot and does not grow during a goldless turn.
* integration `max_app/tests/app.rs` (the P2 vector and a real map: more
  starting units than the free loadout — the AI purchases) and
  `max_app/tests/start_phases.rs::default_config_keeps_the_old_behavior`.

### 2. The constructor separate from the construction site

**Symptom (a live match).** During construction the constructor ended up not at
the site: the 2×2 ghost (the tape) could stand separately from the builder, and
the site confirmation could be cancelled with "invalid cell".

**Oracle.** `MobileBuildMenu::Build` (`buildmenu.cpp:872`) →
`UnitsManager_IssueBuildOrder` (`:921`) sets `ORDER_BUILD`/
`ORDER_STATE_SELECT_SITE` **right away** at the menu confirmation, so the
constructor freezes, and the tape is bound to its cell
(`GameManager_GetBuilderUnitCursor`, `game_manager.cpp:5829`: the 2×2 anchor —
one of the four covering the builder's cell). `GameManager_PathBuild`
(`game_manager.cpp:4566`) sets `move_to = TempTape->grid`.

**Root (the port).** The port deliberately does not touch the match state in the
site-selection mode (`buildsite.rs`, "Deliberate differences"), so the
constructor **keeps walking** while the player picks the site (a documented
difference from C++). The ghost was drawn by the `anchor` field set by the last
mouse move, and the confirmation validated the same stale anchor — if the
constructor managed to leave that 2×2 (or the camera after closing `BuildMenu`
moved to the builder, `ba20fb9e`), the tape stayed "behind", and the click
cancelled the order.

**Fix.** `buildsite::BuildSiteSelect::anchor_at` recomputes the anchor from the
builder's **current** cell (a candidate not covering it is replaced by a
covering one); `valid`, `cursor_id`, `status_line`, `draw_ghost` (render) and
`confirm_build_site` go through it. The supporting unit tests:
`buildsite_tests.rs::a_walking_builder_keeps_the_ghost_on_its_cell` and
`a_damaged_anchor_is_replaced_on_the_builder`.

**Tests (regression).**

* `max_app/tests/build_site_follow.rs` — 2 integration: a site confirmed while
  the constructor is walking (3 cells from the mode open) is placed **on** the
  builder (`site_covers`), and then the builder works without leaving the site
  footprint. On the pre-fix code both fail ("the site is placed on the
  confirmation frame" — the order is cancelled), after — green.
* `max_app/tests/build_site.rs::ghost_follows_a_walking_builder` — the ghost in
  the frame moves to the builder's new cell.

**Golden.** `production.qa` — PASS; the `golden/production` references were
re-shot (21 frames drifted 1.20–2.84 %: the ghost on the constructor + the
animation phase at a longer AI turn). The breakdown —
`qa/plans/golden-triage.md`,
the 2026-12-03 section. The other reference sets require the same triage at the
next full `ci.sh` run.

**Update 2026-12-03 (from the owner's report).** The diagnosis above is
recognized as wrong: the port did not set `ORDER_BUILD`/`SELECT_SITE` on `Done`,
so the constructor kept walking, and the anchor recomputation from the
**current** cell only masked it. Now `Done` immediately issues 08/P4
`ORDER_BUILD`/`SELECT_SITE` with the route reset (`buildmenu.cpp:915-921`) — the
builder freezes; the ghost is picked by the mouse from the four 2×2s covering
its cell (`game_manager.cpp:5829`); the confirmation places the site at
`move_to = TempTape->grid` (`game_manager.cpp:4566`), the cancel restores the
previous order (`game_manager.cpp:3529`). The supporting tests:
`tests/build_site_oracle.rs` (the freeze, four anchors, confirmation, the
invalid-cell refusal), `buildsite_tests.rs::select_site_order_freezes_the_builder_and_drops_its_route`,
`the_anchor_is_always_one_of_the_four_cells_around_the_builder`; the old
`tests/build_site_follow.rs` was removed.

### Observation: the AI turn length grew

With the oracle starting army (150 credits → 13–18 units instead of 3) the AI
turn in TB lasts up to `LOCAL_AI_TICK_LIMIT` (12,000 ticks) in a match **without**
a turn time limit: `AiPlayer::CheckEndTurn` (`aiplayer.cpp:2828`) holds the turn
while `tasks_pending` (the units act) — exactly as in the original, where the
turn is cut by the timer (`GameManager_HandleTurnTimer`, minimum 15 s).
Consequences: `soak` (2 AIs × 6 turns) and the QA scenarios with the AI run
noticeably longer; `production.qa` — 35.7 s. A separate owner decision is
required on whether to apply the C++ clamp `max(endturn, 45)` to the computer
turns (now the port takes `settings["endturn"]` as is, and `0` = no window).

**The measured validation consequence.** The integration `max_app/tests/soak.rs`
(6 turns × 2 AIs × 2 runs) was **not brought to the end** in this session: a
round costs ≈24,000 frames (12,000 per AI turn, up to the fuse), the run — over
an hour of CPU time; with 3 units the same test took seconds. The test did not
change (the properties are the same); either the C++ AI-turn window clamp or a
test length reduction is needed — an owner/QA decision. The other suites:
`nextest -p max_core` 1063/1063, `nextest -p max_app` (without `soak`) 1370
passed / 4 skipped.

## 2026-12-04 — attacking a standing engineer/constructor and the in-range shot timing (owner remarks 1–2)

Two live-check remarks: (1) the AI does not attack the enemy's stationary
engineers/constructors; (2) the scouts, being able to attack, do not fire but
wait for the next turn. Both layers were checked — the built-in AI
(`max_core::ai`) and the scripted tree `plugin.bt-tree`.

### 1. The target — a stationary engineer/constructor

**Oracle.**

* `TaskKillUnit::TaskKillUnit` (`taskkillunit.cpp:40-55`): for an unarmed target
  `required_damage = 1`, `hits` is not doubled; `TaskKillUnit::UpdateDemand`
  (`:511-532`) gives `wanted = target->hits` and the tolerance
  `hits = wanted × 5/4`. The target class — any unit, not only an armed one.
* `AiAttack_GetTargetValue` (`aiattack.cpp:46-66`) counts the value by the type
  (`ATTRIB_RANGE`/`ATTRIB_TURNS`/`ATTRIB_SCAN`), the target's weapon is not
  required; `AiAttack_SelectTargetToAttack` (`:554`) and
  `AiAttack_ProcessAttack` (`:330`) do not filter by `ATTRIB_ATTACK > 0`.
* The built-in AI sets `RemindAttack` on every own unit with `shots > 0` in
  `AiPlayer::BeginTurn` (`aiplayer.cpp:2550`, `:2563`) →
  `AiAttack_EvaluateAttack` (`aiattack.cpp:701`) → `ProcessAttack`; the target —
  any spotted unit in range (or in the scan, with an approach). The separate
  branch `AiAttack_IsWithinReach` + `TaskKillUnit` is not the only attack path.

**The port check.**

* builtin: `Reminder::Attack` (`ai/reminders.rs`) → `evaluate_attack`
  (`ai/attack.rs`) → `select_target_to_attack`; there are no armedness filters.
  The "tank/scout stands 3 cells from a stationary ENGINEER" scenario gives
  `ORDER_MOVE_TO_ATTACK` and damage in the same AI turn. The behavior did **not
  change**, no builtin fixes.
* tree: `pick_engagement` (`bt/tree.rs`) iterates `visible_enemies()` and
  `armed_units()` without a target-type filter; `P(t)`
  (`heuristics::target_priority`) only ranks (an unarmed target gets a lower
  priority, but is not excluded); `CanAdvance`/`AdvanceOnEnemy` do not override
  the combat branch — at an accepted engagement `pick_advance` returns `None`.
  There is no filter blocking the target.
* **A separate observation (not changed in this task).** `pick_engagement`
  requires fulfilling the oracle group demand
  (`projected × 4 ≥ hits × demand_quarters`). For a lone scout against a
  stationary ENGINEER this is 12 × 4 = 48 < 14 × 5 = 70, so the combat branch
  refuses; with a visible armed enemy `FinishOff` (`finish_target`:
  `own < enemy_value × ratio`) also does not turn on, and the scout just stands
  nearby. The built-in AI in this case fires through `RemindAttack`
  (`evaluate_attack` does not require the demand). This is not a type filter and
  not the item-2 timing; changing the rule is a separate owner/analyst decision
  (a demand reduction or adding reminder semantics to the tree), not included
  in the fix.

### 2. The timing: an in-range shot went to the next turn

**Oracle.** `Access_AreTaskEventsPending` (`access.cpp:2270-2306`) holds the turn
close while there is `ORDER_FIRE`, `ORDER_EXPLODE`, `ORDER_ACTIVATE`, …,
non-`EXECUTING` movement and the `UnitsManager_DelayedAttackTargets` lists. So a
shot ordered before the turn end must execute in **its own** turn.

**Root (the port).** `GameState::task_events_pending` ported only the movement.
The `plugin.bt-tree` trace (a tank 3 cells from an ENGINEER): on tick 0 the tree
issues `ORDER_MOVE_TO_ATTACK`/`INIT`, on tick 1 — `EndTurn`; at the turn close
the tank is already in `MOVE_TO_ATTACK`/`EXECUTING_ORDER`, `pursue_enemy`
manages to set `UnitsManager_Units[team]`, but the drain
(`closing_turn_pending`) does not wait for `Fire` and ends; `ORDER_FIRE/INIT`
stays for the next tick — i.e. for the next team's turn. The owner sees "the AI
does not fire until the next turn starts".

**Fix.** `max_core/src/game.rs`:

* `task_events_pending` waits (`access.cpp:2273-2274`) for the closing team's
  `Fire`/`Explode` and `units_active[team]` (a scheduled reaction,
  `units_manager.cpp:3526`);
* the new `unit_attack_ready_to_fire` repeats the `UnitsManager_PursueEnemy`
  fire condition (`units_manager.cpp:3516-3568`): `MOVE_TO_ATTACK`/
  `EXECUTING_ORDER`, the target alive/visible/not `IDLE`, there are
  `shots`+`ammo`, `Access_IsWithinAttackRange`; then a multi-shot salvo is not
  cut by the turn border;
* `disable_fire` and `delayed_reaction != 0` are excluded (otherwise the turn
  could never close); the oracle's generic `ORDER_STATE_INIT` is **deliberately
  not ported** — the tree sends `Sentry`/`INIT` in `ReleaseStaleAttacks`, and
  such a turn would never close.

### 3. Tests (per `test-organization.md`)

* `max_core/tests/turn_close_attack.rs` — integration: a tank and a scout
  receive the combat packet `MOVE_TO_ATTACK`/`INIT` against a stationary
  ENGINEER and close the turn right away; it is checked that
  `turn_close_pending` holds and the damage is dealt before the handover to the
  next team. On the pre-fix code it fails (`before 14, after Some(14), 2
  ticks`).
* `max_drivers/tests/bt_attack_timing.rs` — the same scenario through the real
  `plugin.bt-tree` (`EventDriverHost` + `fair_training_manifest`) and a real
  turn close; both the `ORDER_MOVE_TO_ATTACK` itself against the engineer and
  the damage in the own turn are checked. On the pre-fix code it fails.
* `max_core/tests/phase5_ai_combat.rs::a_standing_enemy_engineer_in_range_is_attacked_in_the_ai_turn`
  — the built-in AI: spots a standing ENGINEER (sentry + visibility), sets
  `MOVE_TO_ATTACK` and deals damage in its own turn.
* `max_app/tests/ai_turn_timer.rs` — the scenario sets `Fire`/`INIT` on the RED
  missile unit right before `local_end_turn`; now the turn close first plays out
  the shot (`settle_turn_close`), as the oracle, and only then the AI turn
  starts. Without this fix the AI tick counter was 0: the test expected the shot
  to go into a foreign turn.
* `max_app/tests/turn_based.rs::first_turn_end_turn_with_a_missile_in_flight_returns_to_the_player`
  — the player presses End Turn with a missile "in flight"; now `local_end_turn`
  holds the `Advancing` phase while `Fire`/the projectile is played out, and
  only then the AI turn starts. The test plays out the close (`sample_effects`
  in the drain loop) and still checks the absence of a hang and the turn return
  to the player.

### 4. CRC/re-pin

The fix does not change the builtin's goals/priorities and adds no state fields:
only the moment when an already issued order executes changes. The phase-5 CRC
scenarios (`phase5_ai_determinism`) and `p7` close the turn through `06` +
`enter_end_turn`, not through `end_local_turn`/the drain, so **no re-pin was
needed**.

**Runs.** `cargo check --workspace` — green. `cargo nextest run --workspace`
(the filter `not test(short_headless_soak_completes_and_is_deterministic)`) —
**3293 passed, 7 skipped, 0 failed**. The long `max_app::soak`
(`short_headless_soak_completes_and_is_deterministic`, 6 turns × 2 AIs × 2
runs, known from the 2026-12-03 record) ran separately and did not finish in
**63 minutes** of CPU time; no failures and no errors. This is not a new defect
and not a consequence of the fix (the length is set by `LOCAL_AI_TICK_LIMIT` per
AI turn, a 13–18-unit army); the test is left for a separate run/owner decision,
as recorded on 2026-12-03.

**An observation on the tests that expected the old timing.** Two integration
tests built the "the player presses End Turn with an unfinished shot" scenario
and expected the phase to become `AiTurn` right away:
`max_app/tests/ai_turn_timer.rs` (the missile unit receives `Fire`/`INIT` before
the turn end) and
`max_app/tests/turn_based.rs::first_turn_end_turn_with_a_missile_in_flight_returns_to_the_player`
(a missile "in flight"). Now they play out the turn close (`settle_turn_close` /
the `Advancing` loop), as the app and the oracle do, and check the previous
properties (the shot budget, the absence of a hang, the turn return to the
player).

### 5. QA/golden

* `qa_run ai-turn.qa` — PASS (2705 frames), `qa_run sp-full.qa` — PASS (1276
  frames, 14 PNG), `qa_run sp-tb.qa` — PASS (2061 frames, 3 PNG); `qa_run
  combat-tb.qa` fails at step 35 **and on HEAD** (before the fix
  `unit-order=MoveToAttack` instead of `Fire` after 2 ticks) — a pre-existing
  scenario defect, unrelated to this fix.
* A/B (the fix vs HEAD, `git stash`): `ai-turn` 4/4, `sp-full` 14/14 and `sp-tb`
  3/3 frames byte-identical — no visual change. `qa_golden_check` shows the same
  drift as HEAD (the AI scenarios are shot at a different tick; `sp-tb-turn1`
  2.98 %, `options.png` 2.13 % etc.) — no reference re-shot is required.

## 2026-12-04 (evening) — the AI site under the builder and the turn border (owner repro, The Cooler)

Two defects from a live match: RED (human) vs `plugin.bt-tree` (GREEN) on
**The Cooler** (world 3 → `SNOW_4.WRL`). The repro — `build/cooler-repro.ps1`
(SendInput clicks, PrintWindow frames, the `[team]`/`[site]` trace from
`MAX_DEBUG_INPUT`).

### 1. The AI site far from the builder

**Oracle.** `UnitInfo::StartBuilding` (`unitinfo.cpp:2751-2794`) places the
tape/cones at `move_to` (`DeployConstructionSiteUtilities`, `:3802-3827`), and
the constructor only "drives into" the tape (`PositionInTape`,
`units_manager.cpp:3187`) — the site must cover the builder's cell. The player
picks such an anchor (`GameManager_PathBuild`, `game_manager.cpp:4566-4598`),
the AI first walks to the site (`TaskCreateBuilding::Execute` → `TaskMove`,
`BeginBuilding` → `BuildOrder` at `grid == site`, `taskcreatebuilding.cpp:735-860`,
`:227-236`).

**Root.** `events::apply_packet_08` accepted `08/P4 ORDER_BUILD` with any
`move_to` and placed the tape right away; the tree picked the site by the map
(the best Chebyshev corner at the ore/base), not looking at the builder. For
CONSTRCT `PositionInTape` works only inside the tape, so the builder stuck
forever in `ORDER_AWAIT_TAPE_POSITIONING`.

**Repro.** `build/cooler-repro-before` (HEAD): `builder 8204@(75,68) tape
(76,71) distance 3` on turns 2–6, the builder does not move.
`build/cooler-repro-after`: (75,68) → (74,70) → (76,71), on turn 6 `distance 0`
— it stands **on** the tape (`13-turn6-green-site.png`).

**Fix.** `production::site_covers_builder` + the refusal in
`events::apply_packet_08` (a mobile builder accepts `ORDER_BUILD` only at an
anchor covering its cell; the unit keeps the previous order, deterministically
on all peers). The `bt-tree` driver: if the builder is not at the anchor —
`ORDER_MOVE` to the site, `BuildOrder` only on arrival; the target is stored in
the blackboard (`AiBlackboard::construction_site`), otherwise the score (the
distance to the hub, and the hub is the centroid of the own units) "drives" the
builder between two neighboring corners; if the builder already stands on a
suitable cell (a building at the base, a mine on the ore) — the site is placed
right away.

### 2. "GREEN before RED": the turn border

A live repro on both builds shows that **the round is opened by RED (slot 0)**:
`GameManager_TeamTurnTurnBased` starts from `PLAYER_TEAM_RED`
(`game_manager.cpp:451-458`), `turn_counter` 1→7, GREEN does not move during
RED's turn. The real defect of the same class is the narrowed close-drain
predicate: `task_events_pending` looked only at the closing team and only at
movement/fire, losing the oracle clauses `AWAIT_TAPE_POSITIONING`/
`AWAIT_SCALING`/`ACTIVATE`/`AWAIT_DISABLE|STEAL`/`DESTROY` and the foreign teams
(`Access_AreTaskEventsPending`, `access.cpp:2270-2315` walks all five lists of
all teams). Because of this, foreign tasks (the site preparation, the building
growth, the routes) kept executing during the human's turn — in the "before"
repro on every RED turn GREEN has a live `ORDER_BUILD`/
`AWAIT_TAPE_POSITIONING` order.

**Fix.** The predicate is the oracle-global one; the port additions are kept:
"will fire on the next pass" (the closing team only, `1a17d71d`), the closing
team's builder route (`UnitInfo::route_pending`) and `UnitsManager_Units[team]`.
The generic `ORDER_STATE_INIT` clause is deliberately not included (the tree
sends `Sentry`/`INIT`; the oracle clause would hang the turn — the comment in
`game.rs`).

### 3. Tests

* `max_core/tests/build_site_guard.rs` (new): a far site is rejected (no
  order/tape, determinism), an anchor under the builder is accepted, a 1×1
  engineer — only its own cell.
* `max_core/tests/turn_order.rs` (new): the first and every next round is opened
  by slot 0; a foreign constructor in `AWAIT_TAPE_POSITIONING` holds the turn
  border.
* `max_app/tests/turn_based.rs::the_human_slot_zero_opens_every_round` — the
  live match start path.
* `max_drivers/tests/bt_training.rs` — a mine/plant: first `Move`, then `Build`
  at the anchor (`walk_to_the_site_and_build`); the Defensive turrets build
  again; `cycle5_report` — "not worse" (10/10 → 10/10).
* `max_core/src/game_tests.rs::the_turn_close_predicate_covers_pending_move_orders` —
  a foreign team holds the turn border.

### 4. QA/golden

`sp-tb`, `move-input`, `build-site-anchor`, `production`, `sp-full` — PASS;
`save-load` — PASS (`units=20` → 29/30: the AI sites under the builder,
save/load without losses); `ai-turn` — PASS (`tick 400` instead of 1: in
Simultaneous Moves the turn close waits for the AI's parallel scout).
`production` golden 30/30 = 0 px; the other drifts — exactly the same
pre-existing numbers (the "in-range attack" section, 2026-12-04): the difference
is only in the status/log lines. No re-shot. Details —
`qa/plans/golden-triage.md`, the "2026-12-04 (evening)" section.

## 2026-12-04 (evening, 2) — TB: freezing foreign teams, the slot order, the full salvo

Three owner defects from a live Turn Based match: (1) an inactive team's unit
moved during a foreign turn; (2) the turn order `RED → GREEN → BLUE → GRAY`;
(3) the attack
fired once instead of all the available shots.

### 1. A foreign team does not execute orders during a foreign turn

**Oracle.** `GameManager_TeamTurnTurnBased` (`game_manager.cpp:451-498`): a
team's turn is its own orders; the turn border is `while
(Access_AreTaskEventsPending()) GameManager_ProgressTurn();` (`:488-490`).
Although the predicate (`access.cpp:2270-2315`) walks all teams' lists, the Turn
Based invariant is that a team's orders belong to **its** turn: they are issued
and executed while its turn is active, and played out by the close drain of
**its** turn. The previous reading of the predicate as "global" (`68427f6e`)
left foreign tasks (a route, a build) in the closing team's drain, and the
regular order pass executed them during a foreign turn — the live defect "the
green one walks during RED's turn".

**Root.** `task_events_pending` read all teams' tasks, and `process_orders`
processed all units in any phase (`GameState::order_pass_frozen` was absent).

**Fix** (`max_core/src/game.rs`):

* `task_events_pending(team)` — only the **closing** team's units (plus its
  `delayed_attack_targets[team]` and `units_active[team]`);
* `order_pass_team` + `order_pass_frozen`: in Turn Based the order pass executes
  only the acting team — the closing one during the drain, otherwise
  `active_turn_team`. Foreign units are skipped in `process_unit_orders` and get
  no movement budget (`grant_movement_budget`);
* the exceptions — the engine combat states: `ORDER_FIRE` (a reaction,
  `UnitsManager_CheckReaction`/`CheckDelayedReactions`, `units_manager.cpp:4709`,
  `:4888`) and `ORDER_EXPLODE`/`ORDER_STATE_DESTROY` (the death explosion).
  Otherwise a sentry would not respond to movement, and the death animation
  would freeze until its team's turn;
* `SimultaneousMoves`/real-time — no filter: there all teams act
  (`GameManager_ProcessTick` processes all lists).

**Tests.** `max_core/tests/turn_order.rs`:
`a_foreign_move_order_is_frozen_during_the_active_turn` (a foreign `ORDER_MOVE`
does not move the unit during RED's turn and does not hold the close; on its own
turn — it moves), `a_foreign_site_being_prepared_neither_holds_nor_runs_in_the_foreign_turn`
(a foreign `AWAIT_TAPE_POSITIONING` neither holds the border nor works during a
foreign turn). `game_tests::the_turn_close_predicate_covers_pending_move_orders`
was updated: a foreign task does not hold the border.

### 2. The turn order RED → GREEN → BLUE → GRAY

**Oracle.** `GameManager_TeamTurnTurnBased` (`game_manager.cpp:458-459`):
`for (team = PLAYER_TEAM_RED; team < PLAYER_TEAM_MAX - 1; ++team)` — slots 0..3
ascending; `begin_round` resets the cursor to 0 (`:458`), so every round is
opened by RED.

**Result.** The turn machine (`begin_round`/`upcoming_team`/`next_team`,
`start_team`: `round_team = slot + 1`) is correct; confirmed and locked without
a code change:

* `max_core/tests/turn_order.rs::the_round_visits_the_slots_in_oracle_order_for_twelve_turns`
  — 12 turns: `0,1,2,3,0,1,2,3,0,1,2,3` (3 rounds);
* `max_app/tests/turn_based.rs::the_live_loop_visits_every_slot_in_oracle_order_for_eight_rounds`
  — 32 team turns through the live local loop (`local_update`/`local_end_turn`,
  real computer turns and the drain) — the same sequence.

### 3. An attack fires all the available shots

**Oracle.** `UnitsManager_PursueEnemy` (`units_manager.cpp:3516-3603`): a valid
target out of range, whose approach is not performed on this pass (the target is
moving and has not stopped yet) — the order is **kept** and repeated on the next
pass (`result = false`); the order resets only when the target disappeared/is
invalid (`SetEnemy(nullptr)` + `AWAIT`/`CLEAR_PATH`, `:3582-3593`). Every
scheduled shot `UnitsManager_CheckDelayedReactions` (`:4888-4921`) turns into
`ORDER_FIRE`, and `UnitInfo::PrepareFire` (`unitinfo.cpp:4805-4813`) writes off
one `shots` and one `ammo` — this is how the `ATTRIB_ROUNDS`-shot salvo goes in
one turn.

**Root.** `unit_order::pursue_enemy` merged the oracle's two branches: out of
range or without shots it set `AWAIT`/`CLEAR_PATH` and **lost the order**. An
attack on a moving target broke off after the first shot, and in the AI `LONG`
scenario the combat never started at all (0 damage over 30 runs, `Approach
orders` without `Attack orders`).

**Fix** (`max_core/src/unit_order.rs`):

* `pursue_enemy` — 1:1 with the oracle: the order is kept while the target is
  valid, and resets only in the disappeared/invalid-target branch (`!can_pursue`
  → `ScheduleDelayedTasks(true)` → `SetEnemy(nullptr)` → `AWAIT`/`CLEAR_PATH`);
* `Access_RenewAttackOrders` (`access.cpp:1174-1193`, called from
  `GameManager_RefreshOrders`, `game_manager.cpp:865-866`) was ported into
  `GameState::refresh_orders` → `renew_attack_orders`: a stopped order
  (`HasMoveOrder`, `EXECUTING_ORDER`, `speed > 0`, `engine == 2`) transitions to
  `ORDER_STATE_INIT`, and the close drain plays out the approach and the salvo
  remainder in **its own** turn (a group — `Access_GroupAttackOrder(leader,
  false)`).

**Incidental defects found by the drain (a live turn-hang risk).**

1. A finished building with `prior` = `IDLE`/`BUILDING_READY` (a double
   `SpawnNewUnit`) after the "growth" returned to `BuildingReady` and again to
   `AWAIT_SCALING/EXPAND` — an infinite loop, and `Access_AreTaskEventsPending`
   counts `ORDER_AWAIT_SCALING`, so the turn close never ended. Fixed:
   `building_ready` does not restart the growth of an already growing building
   and gives a degenerate building `AWAIT`; `process_order_await_scaling` does
   not restore `AWAIT_SCALING` into itself (the unit tests
   `unit_order::tests::a_completed_building_with_a_degenerate_prior_stops_growing`,
   `a_finished_scaling_animation_never_restores_itself`).
2. A movement order in `NEW_ORDER`, whose path request was lost (removed by a
   newer order) or whose path already stands while the group has not gathered,
   waited forever: `Access_AreTaskEventsPending` (`access.cpp:2281-2300`) in this
   state re-requests the path / calls `Access_ProcessNewGroupOrder`. The port
   did not do this — the turn close never ended. Fixed in `process_order_move`
   (the `NEW_ORDER` state): `request_path` and `process_new_group_order`; the
   integration tests
   `end_turn_movement::a_new_order_route_at_the_turn_end_requests_its_path_and_walks`,
   `a_new_order_route_with_a_stale_path_at_the_turn_end_settles` and
   `unit_order::tests::a_new_order_move_without_a_request_asks_for_the_path_again`.

**Tests.** `max_core/tests/turn_based_combat.rs`:
`a_combat_unit_fires_all_of_its_rounds_at_the_target_in_one_turn` (the
`ATTRIB_ROUNDS` salvo at the close, `INIT` and `EXECUTING_ORDER`),
`a_combat_unit_fires_all_of_its_rounds_in_the_active_turn` (in the active turn),
`a_turn_based_sentry_fires_all_of_its_rounds_at_a_moving_target` (the sentry
reaction in TB); `max_app/tests/turn_based.rs::a_player_attack_volley_spends_every_round_in_one_turn`
(the player click through `hud::build_attack_order`). AI scenarios: `LONG` again
gives combat (`bt_training::cycle3_scenario_matrix`), `ai_build_chain` — the
building goes.

### 4. CRC re-pins and calibrations

The TB behavior changed (the foreign-team freeze and the full salvo), so:

* AI CRC (`phase5_ai_determinism`) — all six scenarios re-pinned (the "AI CRC
  scenarios" table above): a different order pass and a different combat outcome
  in the fixed rounds. `production` changed only `state_digest`
  (`0xE925 → 0xDE5E`): the units and shots are the same, the snapshot carries the
  task state;
* `max_drivers/tests/bt_training.rs` — the harness still closes the turn through
  `06` + `END_TURN` (without the machine drain), but before the close plays out
  the remaining turn window: the orders of the last poll (approach/attack) must
  resolve in their own turn, as in the oracle
  `while (Access_AreTaskEventsPending())`. Without this the salvo went to the
  next turn, and with the foreign-team freeze it did not execute at all
  (CLOSE/LONG without combat);
* `max_drivers/tests/ai_vs_ai.rs` — gate 1 plays a "tough" world (`hits = 250`):
  after the correct turn-based combat four tanks died within the 20-frame
  budget and the match ended earlier than the frame limit (the gate compares
  the per-frame trace);
* `max_core/tests/ai_build_chain.rs` — 20/24 rounds → 40: a foreign team's
  builder no longer gets "free" ticks during foreign turns, the build tempo per
  round roughly halved;
* `max_app/tests/sabotage_notice.rs` — the sabotage tick plays as the GREEN turn
  (a foreign team is frozen until its turn);
* `game_tests::the_turn_close_predicate_covers_pending_move_orders` — the "a
  foreign task holds the border" expectation was replaced with the opposite
  (owner decision).

### 5. QA/golden

The `sp-tb`, `ai-turn`, `combat-tb` runs — see `golden-triage.md`, the
"2026-12-04 (evening, 2)" section (the re-shot/drift per frame).

## 2026-12-04 (evening, 3) — speed per shot, coast, splash

The mechanics per the spec `analysis/mechanics-coast-shot-splash.md`.

**1. Speed per shot (new behavior).** `UnitInfo::UpdateInfoDisplay`
(`unitinfo.cpp:4195-4211`) was ported into `combat::update_info_display`; called
from `combat::prepare_fire` in the turn-based branch after `--shots` for units
without `ATTRIB_MOVE_AND_FIRE` (`unitinfo.cpp:4815-4817`). In real time the speed
is not consumed (`:4807-4810`); `group_speed` does not change. The formula —
`speed -= floor((shots+1)·S/R) − floor(shots·S/R)`, saturated at 0; after every
shot `speed == floor(shots·S/R)`. The gate is **only** the `GameManager_RealTime`
setting, not `play_mode`: in `Simultaneous Moves` with the real time off a shot
also consumes the speed (a 1:1 port). Tests: unit
`combat::tests::a_shot_spends_a_share_of_speed_outside_move_and_fire` (TANK
6→3→0, ARTILLRY 12→6→0, MISSLLCH 6→0, ROCKTLCH 6→3→0, ALNTANK 8→5→2→0;
`SCOUT`/`COMMANDO`/`FIGHTER`/`BOMBER`/`ALNPLANE` without consumption at
`shots−1`; real-time without consumption; `Simultaneous Moves` +
`real_time = false` consumes; the saturation at 0, `group_speed`); integration
`turn_based_combat::a_turn_based_volley_spends_the_whole_speed_budget`; invariant
C8 in `development/simulation-invariants.md`.

**2. Coast — the code did not change.** End-to-end regression tests (the "tanks
drive on the coast" symptom does not reproduce, see §1.5 of the spec):
`max_core/tests/coast_movement.rs` (a tank goes around a coast strip and does not
enter it; a tank's `ORDER_MOVE` onto a coast cell is blocked, an amphibian's —
executes; `COMMANDO` enters, `CORVETTE`/a tank — no; a coast cell costs 1
movement point) and
`max_app/tests/move_input.rs::a_tank_cannot_be_clicked_onto_coast_but_an_amphibian_can`
(a real `SNOW_1.WRL` map, a mouse click: a tank — no-go, an amphibian — the order
and the entry).

**3. Splash — the code did not change.** Regression tests:
`phase2_combat.rs::a_heavy_rocket_launcher_hits_exactly_one_target` (`MISSLLCH`
radius 0 damages exactly one target; `ROCKTLCH` radius 2 — the `SC_ATTRI` data
pinned) and the extended `area_attack_scales_damage_with_distance` (a target
three cells from the epicenter is untouched).

### Re-pins

* AI CRC (`phase5_ai_determinism`) — **no re-pin was needed**: all six scenarios
  gave the previous values of the "AI CRC scenarios" table (`strategy`
  `0x782A/0x7E20/0xCFAC`, `production` `0x7682/0x0404/0xDE5E`, `factory`
  `0x0A68/0xC68B/0xF037`, `combat` `0x9970/0xF074/0xA3DE`, `research`
  `0x3936/0xE7DE/0x718D`, `recon` `0xC4CB/0xBC19/0x0784`). The speed consumed by
  a shot is restored at the team's turn start (`game.rs:3542`,
  `UnitInfo::UpdateProduction`), and the scenario snapshots are taken at the
  round edge — the difference does not reach the digest slice (verified by a
  run, the values matched).
* P7 (`max_core/tests/p7.rs`) — **no re-pin was needed**:
  `mini_replay_matches_cpp_digest_bit_for_bit` matched the C++ vector
  (`tools/sim_vectors/vectors.txt`), `network_crc_matches_cpp_vector_bytes` —
  the packet 45 CRC; the pinned `phase4_crc` digests of `SAVE1.CAM`/`SAVE2.CAM`
  (`0x408A`/`0x20EB`, replay `0x5561`/`0x4BC7`, state `0x1381`/`0xF9A6`) did
  not change. The reason: the P7 vector is 10 ticks without a shot, its
  `speed/shots` fields do not change; the `replay_digest`/`state_checksum`
  layout did not change.
* `max_core`: 1089/1089 tests green, including `phase5_ai_determinism`, `p7`,
  `phase4_crc` and `crc`/`save`; the full CI-fast nextest — see the Developer's
  report (soak — a separate long run).
* Golden `combat-tb` (10 frames) and `missile-line` (3) were **re-shot**
  (`qa_golden_check --update`), after the re-pin — 0 px. The isolated mechanics
  contribution (A/B: the same branch with the `update_info_display` disabled) —
  177 px (0.058 %) on the `missile-line-*` and `combat-tb-explosion*/trail/
  impact/rocket` frames (the `Speed` line 6→0 for `MISSLLCH`), 103 px
  (0.034 %) on `combat-tb-tank-fired/-restored` (6→3 for `TANK`);
  `combat-tb-fired/-units` — 0 px. The rest of the old references' drift
  (1.513–1.741 %, the tank frames 38.0–38.2 %, `missile-line`
  2.864–3.279 %) — the pre-existing scenario and UI staleness (`pursue_enemy`
  1:1 drops an `ORDER_IDLE` target, `click enemy` took the wrong tank, the old
  names/statuses), the details and the table — `golden-triage.md`, "2026-12-04
  (evening, 4)".
* `ai-turn` 1.362–1.385 % and `sp-tb-turn1` 2.979 % / `turn2`/`turn4` 0.991 % —
  **exactly the pre-existing baseline** from `golden-triage.md` ("2026-12-04
  (evening, 2)"), no new drifts (the references were not re-shot).
* The QA layer (not the oracle): `spawn [at] … enemy …` sets `AWAIT` on the unit
  (the target is valid for `UnitsManager_PursueEnemy`, but does not react and
  does not take AI tasks); `click enemy` selects the unit of the given type
  nearest to the selected unit (earlier — the last in the list, so the order
  went to a foreign tank). `combat-tb.qa` after the salvo waits for
  `MOVE_TO_ATTACK` (at `shots == 0` the order is kept,
  `units_manager.cpp:3516-3603`) and in the AI-turn block checks only the close
  (`endturn-frames < 2000`) and the final `GameOver`: the AI army (owner
  decision 2026-12-03) destroys the scenario's three units. The
  `combat-tb-after-ai` frame was removed from the set and deleted — it is not a
  combat frame and is unreproducible after the army composition change.

## 2026-12-06 — the `factory` snapshot digest re-pin (the in-core AI turn close and the reminder budget)

**Change.** `phase5_ai_determinism.rs::FACTORY_CRCS`, the third value:
`0xF037` → `0x43F6` (17398). `state_checksum` (`0x0A68`) and
`replay_digest_crc` (`0xC68B`) stay: no unit was destroyed, gained a shot or
changed its cells — the shift is entirely in the AI part of the snapshot.

**Oracle rule that moved it.** The AI turn close and the reminder drain.
`AiPlayer::CheckEndTurn` closes the AI turn **inside** the tick at the `>120`
retry limit: `GameManager_RefreshOrders(player_team, true)` plus
`finished_turn` (`aiplayer.cpp:2845-2849`). `TaskManager::ExecuteReminders`
(`task_manager.cpp:277-322`) drains reminders only while
`TickTimer_HaveTimeToThink()` holds; the rest stays queued and runs on the next
frame. The port now does the same in-core:
`ai::strategy::strategy_turn::check_end_turn` runs the `>120` close itself, and
`ai::task_manager::execute_reminders` spends the deterministic
`REMINDER_TICK_BUDGET = 64` per call (a wall clock is forbidden by HR-3.4).
Commit: `8c36a015` "fix(ai): close the AI turn in-core and budget the reminder
drain" (owner item 2).

**Why the digest moved, exactly.** The pin round (round 4) ends with 19 deferred
`TurnEnd` reminders. After the fix the same 19 task ids sit in the queue in a
different order — `TaskObtainUnits` #20 is at the head instead of the tail:

```
before 8c36a015: [52, 50, 47, 49, 46, 42, 44, 41, 39, 30, 31, 18, 32, 19, 33, 34, 35, 36, 20]
after           : [20, 52, 50, 47, 49, 46, 42, 44, 41, 39, 30, 31, 18, 32, 19, 33, 34, 35, 36]
```

The queue order is part of `AiState::digest_into`
(`ai/task_manager/digest.rs` writes the reminder entries in queue order), so the
snapshot CRC changes while the set of reminders, the task list, the unit state
and the RNG path stay. Byte proof: the two `TaskManager::digest_into` buffers
have the same length (868 bytes) and differ in exactly 19 bytes — the low byte of
each deferred reminder's task id (offsets 737–827, stride 5).

**The AI task list at the pin round (the oracle composition, 48 tasks).**
`CheckAssaults`, `AttackReserve`, `DefenseReserve`, `AssistMove`, `PlaceMines`,
`Survey`, `Explore`, `ManageBuildings`, the five assistants, 19
`TaskObtainUnits`, four `TaskCreateBuilding` plans (LightVehiclePlant at
[14,15], PowerGenerator at [14,14], Depot at [12,15], MiningStation at [12,11])
and `TaskCreateUnit` for TANK ×4, SURVEYOR, SCOUT, AWAC, ESCORT, SUBMARNE,
ENGINEER; one spotted unit (the green tank at (11,13)). This is the task set of
the oracle flow (A.3/A.4/A.6); the TANK order is the weight-table request and
`phase5_ai_determinism` asserts it separately. The list is **identical** before
and after `8c36a015` — the shifted datum is the reminder order, not the tasks.

**Verification (the re-pin is oracle-verified, HR-3.2).** A temporary probe ran
the factory scenario at the successive revisions (not committed):

| Revision | `state_digest` | Note |
|---|---|---|
| `2252b70f` | `0xF037` | parent of `8c36a015`; all 8 `phase5_ai_determinism` tests pass |
| `8c36a015` | `0x43F6` | item 2: the in-core turn close + the reminder budget |
| `e18b1623` | `0x43F6` | item 1 (the AI landing site) |
| `52688960` | `0x43F6` | item 3.1 (the builder-cancel drive-back) |
| HEAD | `0x43F6` | — |

At `e18b1623` (before 3.1) `phase5_ai_determinism` already reports
`(2664, 50827, 17398)` for `factory`, and only that test fails — so the 3.1 fix
changes none of the six phase-5 pins. The `factory` constructor never builds in
this scenario (it walks from (8,8) and is still en route at the pin round), so
the cancel drive-back cannot reach it.

**Owner premise corrected.** The re-pin was requested as "the expected
consequence of the 3.1 cancel drive-back (`unitinfo.cpp:4280-4286`)". The bisect
shows the value moved with the item-2 commit, not with 3.1; the 3.1 fix is
covered by its own tests (`builder_cancel`, `production`) and the
`build-cancel`/`production` goldens. Re-pinning under the 3.1 justification
would not be oracle-verified (HR-3.2), so the pinned comment and this record
name the verified cause. The digest is deterministic: two runs of the scenario
give the same three values.

**Gate.** `phase5_ai_determinism` — 8/8 tests, six scenarios (6/6) on their pins;
`cargo nextest run --profile ci` — 3429 tests, 3429 passed, 28 skipped, run twice:
each run retried one timing-sensitive gate and passed it (`max_ai_llm` replay /
`max_app net::p2p gate_g`, both under the retry overrides in
`.config/nextest.toml`); `cargo fmt --check` and the
`cargo clippy --workspace --all-targets -D warnings` ledger — green.

## 2026-12-08 — connected build sites and the destruction repair (the phase-5 re-pin)

**Owner decision.** Prefer **connected build sites**: a new building should land
next to the base complex, or within one or two connector cells of it. The same
item also locks the destruction repair (a destroyed connector splits the complex;
the AI orders a new connector on its next turn).

**Oracle verdict (read-only, `docs/ai/connected-sites-oracle.md`).**

* §2.3 — the original never tests connectivity when it picks a site. Its only
  proximity term is the distance to the **fixed initial base**
  (`taskmanagebuildings.cpp:617`), and only for non-mining buildings; a mining
  station is chosen by resources alone (`:593-612`). Connectivity is deferred:
  place, then `ReconnectBuildings`.
* §3.3 — the every-turn `ReconnectBuildings`
  (`taskconnectionassistant.cpp:37` → `taskmanagebuildings.cpp:2441-2519`) is
  already the repair: a whole-board recompute that re-orders `CNCT_4W` cells for
  every building outside the anchor's component.

The build-site preference is therefore a **deliberate deviation**, not a port.
The oracle has `MarkBuildingAreas`/`LimitBlockSize` corridors
(`taskmanagebuildings.cpp:162-259`) that the port does not; nothing else keeps a
new plan beside the base, and a detached building owns a 1-member complex with no
stock until its connector finishes (`QA-4AI-01`). The bonus only orders valid
cells; when no connected cell is free the search still falls back to the whole
radius, so the oracle's "place, then connect" contract holds.

**Implementation (`crates/max_core/src/ai/tasks/create/create_building_plan.rs`).**

* `SiteComplex` — the largest 8-connected component of the team's live stationary
  buildings and connectors — and a score bonus: `+8` touching the complex, `+4`
  one connector cell away, `+1` two. The bonus is deliberately small: it breaks
  ties between equally distant sites (that is where the oracle's distance term
  leaves a choice) and never overrides the oracle's distance or resource terms, so
  the plan set and the builder schedule stay close to the original. A mining
  station's bonus is divided by ten — zero at this weight — so a deposit always
  decides and the connected term never moves a mine off the ore.
* The pre-search shortcut ("the origin is already free — take it") is **skipped
  for a mining station**: it bypassed the scored search, and with it both the
  connected bonus and the ore score. The other types keep the shortcut — their
  site has no score of its own, and re-searching an already valid site on every
  call is churn the oracle does not have.

**Builder-transfer fidelity fixes (found while landing the preference).** The
denser plan layout exposed three latent builder-allocation defects; all three are
corrected to the oracle (`ai_build_chain`, the "AI builds nothing / radar over the
light plant" regression guard, is 4/4 again):

1. `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3529-3534`): the mobile builder places
   the building on its **tape** (`construction_utility_for_builder`, parent-first);
   when the tape is gone the stale queue is dropped instead of spawning at
   `target_grid`. The `target_grid` fallback laid a building over another plan's
   site ("two plans on one site").
2. `TaskCreateBuilding::Finish` (`taskcreatebuilding.cpp:335-350`): remove **this**
   task from the builder and clear only when no task is left. The previous
   `clear_unit_tasks` dropped the next plan's task as well, and that plan waited
   for a builder forever.
3. `TaskCreateBuilding::Execute` for `MOVING_OFF_SITE`/`FINISHED`
   (`taskcreatebuilding.cpp:843-849`): finish when the builder is `AWAIT` **or**
   has already been handed to the next plan. The extra "the builder still has this
   task" test kept finished buildings out of `TaskManageBuildings::units` and
   stalled every later plan of the base.

**Destruction repair — locked by a test.**
`ai_connectors.rs::a_destroyed_connector_splits_the_complex_and_is_replaced_on_the_next_turn`:
build the base → the detached factory merges; destroy the connector in the gap →
`destroy_unit` → `UnitsManager_RemoveConnections`/`DetachComplex` splits the graph
(the two complexes differ); the next AI turn's `ReconnectBuildings` orders a
replacement `CNCT_4W` at the lost cell; the rebuilt connector merges the
complexes and the factory sees the base stock again. No production code changed
for the repair — the test proves the ported pass end to end, exactly as §3.4 of
the oracle asks.

**The new pins (old → new).**

| Scenario | Turns | `state_checksum` | `replay_digest_crc` | `state_digest` | What moved |
|---|---|---|---|---|---|
| `strategy` | 6 | `0x782A` → `0xAD96` | `0x7E20` → `0xE9CA` | `0xCFAC` → `0x82B9` | mine and build site (8,10) → (9,10) — the 4×4 survey is 40 instead of 20 — the constructor follows; Radar (8,9) → (8,10), PowerGenerator (7,10) → (8,9) |
| `production` | 12 | `0x7682` → `0x4918` | `0x0404` → `0x5536` | `0xDE5E` → `0x1271` | mine (8,10) → (9,10), constructor (7,11) → (8,11); plans Radar (8,9) → (8,10), PowerGenerator (7,10) → (8,9), LightVehiclePlant (10,10) → (9,8) |
| `factory` | 4 | `0x0A68` (unchanged) | `0xC68B` (unchanged) | `0x43F6` (unchanged) | plans only: PowerGenerator (13,13) → (15,15), Depot (11,14) → (16,14). The AI task digest covers the task id/type/team/priority/parent/flags, not the `CreateBuilding` kind fields (`ai/task_manager/digest.rs:30-41`), and no planned building completes in 4 rounds |
| `combat` | 6 | `0x9970` → `0x4CCC` | `0xF074` → `0xC20A` | `0xA3DE` → `0x87DC` | the base construction: mine and build site (8,10) → (9,10), Radar (8,9) → (8,10). The assault sequence itself is unchanged |
| `research` | 4 | `0x3936` (unchanged) | `0xE7DE` (unchanged) | `0x718D` (unchanged) | control: the mine is pre-placed by `add_research_lab`, so the site search does not run |
| `recon` | 8 | `0xC4CB` → `0x3806` | `0xBC19` → `0x28CD` | `0x0784` → `0xE20F` | mine and build site (10,12) → (11,9), the plans follow; the scout is one budget window behind at the round edge ((4,4) → (5,5)) — the changed base plan shifts the computer turn close |

**Why the mining station moved.** The pre-search shortcut placed the scenarios'
first mine on the cluster centre, where the 4×4 survey was 20; the scored search
now runs and puts it on the richer deposit (40). This is the same
`ore×1000 − distance` formula the port already documented, which the shortcut had
been defeating for the first plan.

**Byte proof / determinism.** Snapshot lengths: `strategy` 746878, `production`
746689, `factory` 747344, `combat` 747032 — all unchanged; `recon` 746926 →
746924 (the builder's path is one step shorter). The layout did not change, only
cell/path values. `assert_deterministic` still runs every scenario twice before
the pin comparison, and each pair is bit-identical.

**Gate.** `phase5_ai_determinism` 8/8 (six scenarios on their pins); the new
`ai_connectors` destruction test green (3/3 in the file); `ai_build_chain` 4/4
(the builder-transfer regression guard); the two new `create_building_plan` unit
tests green; `cargo nextest run --profile ci` — **3523 tests, 3523 passed**
(2 flaky: the `max_ai_llm` replay and the `max_app` p2p `gate_g`, both passed on
the profile's retries), 28 skipped; `cargo fmt --check` and the
`cargo clippy --workspace --all-targets -D warnings` ledger green; the CI locks
(`check_maxnet_boundary`, comments language, render read-only, UTF-8/BOM, test
placement, insta policy, file sizes, unsafe justification, saves manifest) green.
QA/golden: the full stage-3 bank (22 `.qa` scenarios) and all 17 golden checks
ran green — every `qa_run` and every `qa_golden_check` exited 0 (the reference
frames report only the pre-existing sub-percent drift, no failure).

## 2026-12-08 (2) — the defense reserve by strategy and threat (the phase-5 re-pin)

**Owner item.** Port the defense by strategy and threat: the `TaskDefenseReserve`
composition (`taskdefensereserve.cpp:184-264`) and the `PlanDefenses`/`GoalPercent`
threat-sized replenishment (`:301-418`), wired into the existing reserve task, with
tests (the `Missiles` profile keeps its missile line in reserve; a bigger threat sizes
a bigger reserve).

**Oracle rules that moved the code.**

* **Composition** (`taskdefensereserve.cpp:189-263`): eight `DefenseManager`s, each a
  `WeightTable` of `AddRule(team, type, weight)` calls — `ALNTANK`/`GUNTURRT` ×1 and
  `TANK` ×12 / `BOMBER` ×6 / `COMMANDO` ×4 for the basic land pool, `ARTYTRRT`/
  `ANTIMSSL` ×1 plus `ARTILLRY` ×4, `ROCKTLCH` ×5, `MISSLLCH` ×10, `ANTIAIR` ×1,
  `FIGHTER` ×12, `SP_FLAK` ×6, `CORVETTE` ×12, the sea pools with
  `MSSLBOAT` ×20, `BATTLSP`/`BOMBER`/`FASTBOAT` ×6 — with one exclusion per strategy
  (Air/FastAttack/ScoutHorde drop `TANK`; TankHorde drops `BOMBER` and `SUBMARNE`;
  Missiles drops `ARTILLRY`; FastAttack/ScoutHorde drop the launcher line;
  Espionage adds `COMMANDO` ×4). `WeightTable::Add`'s `Builder_IsBuildable` test drops
  the four alien types, so `ALNTANK`/`ALNASGUN`/`ALNPLANE`/`JUGGRNT` never enter the
  pool.
* **Sizing** (`:301-418`): the reserve is filled **never** from the enemies' unit
  lists. `GetBaseDistances` (`:49-106`) builds a chamfer distance map (orthogonal 2,
  diagonal 3, the `x * height + y` layout of the oracle) from the team's stationary
  units, and `GetBaseThreat` (`:111-126`) accepts a spotted unit only when it is an
  armed active enemy whose last known position is within `2 * AiAttack_GetReach` of a
  building. The team's own building value is split land/sea by
  `IsAdjacentToWater` (`:128-157`, which walks the footprint ring with the even
  direction offsets and keeps the running position between directions); the land and
  sea budgets are halved between the basic and the advanced manager, the air budget is
  split by the land/sea share of the buildings, and the stealth budgets (an
  infiltrator and a submarine sighting) are taken whole. Every pool aims for
  `GoalPercent = 50` of the spotted value (`:368,405-408`).
* **`PlanDefenses`** (`defense_manager.cpp:151-209`): a **copy** of the rule table,
  entries pruned by `ATTRIB_TURNS > Task_EstimateTurnsTillMissionEnd`,
  `ATTRIB_SPEED == 0` (a turret is never planned), `REGENERATING_UNIT`, an
  unbuildable type or an exhausted builder slot; then `WeightTable::RollUnitType`
  until `asset_value + build_costs >= asset_value_goal`, one production slot per
  planned unit, and the missing types are handed to a `TaskObtainUnits`.
  `EvaluateNeeds` (`:139-149`) preserves one slot for the types planned last turn.
  `MaintainDefences` (`:113-137`) repairs, reloads or upgrades the pool members.

**Implementation (`game-client/crates/max_core/src/ai/tasks/combat/defense_reserve.rs`).**
`DefenseManager` (`units`, `weight_table`, `unit_types`, `asset_value`,
`asset_value_goal`), `defense_reserve_new` (the ctor table), `defense_reserve_is_unit_usable`/
`_add_unit`/`_remove_unit`, `defense_reserve_maintain`, `base_distances`,
`base_threat`, `is_adjacent_to_water`, `plan_defenses`, `defense_reserve_end_turn`.
`TaskKind::DefenseReserve { managers, site }` replaced the flat `units` pool
(`kind.rs`); `dispatch.rs` runs the begin-turn reminder + recruit, the end-turn sizing
and the `ClearUnitsList` of `RemoveSelf`; `dispatch_events.rs` keeps the task alive
when a member dies (`Task::EventUnitDestroyed` has no oracle override);
`queries.rs` gates `IsUnitUsable` through the managers.

**Behaviour changes (oracle-justified, all pinned).**

1. The pool is **budgeted**: `IsUnitUsable` accepts a mobile unit only while
   `asset_value < asset_value_goal`, and the ctor starts the goal at 1 — so a reserve
   without a spotted threat holds the single unit it accepted. The old port
   accumulated every armed ground/amphibious unit.
2. A **turn-end pass** now exists: `BeginTurn` (`:295-299`) schedules
   `RemindTurnEnd`, so `EndTurn` — maintenance, the eight `PlanDefenses` calls and the
   `TaskObtainUnits` request — runs every AI turn. Without it the reserve never sized
   itself (the port had no `end_turn` handler for the task).
3. The air/sea/stealth pools participate: the old `ground || amphibious` filter is
   gone (the managers decide, e.g. a `BOMBER` in the basic land pool, a `CORVETTE` in
   the sea stealth pool).
4. The task **outlives its members** (`TaskDefenseReserve::RemoveUnit`): an emptied
   reserve keeps planning instead of removing itself — the old port deleted the task
   unless a unit was recruited on the first turn.

**Driver layer (`build-strategy-oracle.md` §1 B5, previously absent).**
`bt/profile/reserve.rs` carries the same ctor table as `ReserveRule`s
(`rules_for`, applied with the buildability test), `StrategyProfile::reserve` /
`reserve_weight` / `reserve_goal_percent` (`RESERVE_GOAL_PERCENT = 50`), a new
`UnitRole::DefenseReserve` production pick and the tree branch
`Sequence[Feature(reserve non-empty), FactoryNeedsUnit, Invert(ArmedUnitsBelow(army)),
ReserveBelowQuota(radius = threat_radius + 2, GoalPercent), ProduceUnit(DefenseReserve)]`
(`bt/driver.rs`). `Condition::ReserveBelowQuota` (`bt/tree/conditions.rs`) reads only
the `PlayerView`: it sums `heuristics::unit_value` of the armed visible enemies within
the radius of the hub and compares it with the own armed units standing there — the
fair-play form of `GetBaseThreat` + `GoalPercent` (the builtin keeps the original's
spotted-unit reads, the driver never sees `AiState`). A quiet base has no visible
threat, so the branch is inert until an enemy approaches. Tests:
`bt/profile_tests.rs` (`the_missiles_reserve_is_the_missile_line`,
`the_reserve_composition_follows_the_strategy_table`, `the_random_profile_has_no_reserve`,
`the_reserve_has_no_unbuildable_types`, `the_reserve_goal_is_the_oracle_percent`).

**Tests (builtin).** `ai/tasks/combat/defense_reserve_tests.rs`: the `Missiles` line
(`MissileCrawler` 10 / `RocketLauncher` 5 / `MissileLauncher` 1, no `AssaultGun`), the
per-strategy exclusions, the unbuildable types, the chamfer `base_distances`, the
water ring of a 2×2 footprint, `PlanDefenses` quota growth with the asset goal, the
pool filter. `phase5_ai_combat.rs`:
`the_missiles_reserve_holds_a_missile_unit` (a `MissileCrawler` of a `Missiles` base
joins `DEFENSE_TYPE_ADVANCED_LAND`), `the_reserve_quota_grows_with_the_spotted_threat`
(one spotted tank sizes the land pools to 3, three tanks to 9),
`defense_reserve_accumulates_the_base_army` (the budget cap: an unarmed sighting keeps
the goal at 0 and the reserve at the unit it accepted).

**The new pins (old → new).**

| Scenario | Turns | `state_checksum` | `replay_digest_crc` | `state_digest` | Snapshot |
|---|---|---|---|---|---|
| `strategy` | 6 | `0xAD96` | `0xE9CA` | `0x82B9` → `0x29F1` | 746878 (unchanged) |
| `production` | 12 | `0x4918` | `0x5536` | `0x1271` → `0xF59A` | 746689 (unchanged) |
| `factory` | 4 | `0x0A68` | `0xC68B` | `0x43F6` → `0x36C8` | 747344 (unchanged) |
| `combat` | 6 | `0x4CCC` | `0xC20A` | `0x87DC` → `0xDCD3` | 747032 → 747037 |
| `research` | 4 | `0x3936` | `0xE7DE` | `0x718D` → `0x9E7F` | 747256 (unchanged) |
| `recon` | 8 | `0x3806` | `0x28CD` | `0xE20F` → `0x9F54` | 746924 (unchanged) |

**Why the digest moved, exactly (bisect, HR-3.2).** Only the third value moves in every
row: the packet-45 unit checksum and the replay digest — the two values that carry the
units — are **unchanged in all six scenarios**, so no unit was destroyed, gained a shot
or changed its cells. The snapshot digest also covers the AI state
(`ai/task_manager/digest.rs`: the task list with its ids, the reminder queues, the
unit→task map and `next_task_id`). The reserve's turn-end pass creates a short-lived
`TaskObtainUnits` every AI turn, so `next_task_id` advances and every later task id
differs; in `combat` the pin round also still holds the reserve's `TurnEnd` reminder —
one type byte plus the four id bytes in `digest_into`, which is exactly the +5 bytes
of that snapshot.

*Proof by bisect (temporary probe, not committed):* with the single line
`ctx.remind_turn_end(header.id, false)` of `defense_reserve_begin_turn` commented out,
all six scenarios return to their **old** pins (the whole `phase5_ai_determinism`
binary is green against the previous constants) — the re-pin is caused by the reserve's
turn-end pass and by nothing else. The AI digest buffer of the pin round measures
610 / 540 / 868 / 612 / 674 / 479 bytes (strategy / production / factory / combat /
research / recon) without the reminder; with it, only `combat` grows (612 → 617 bytes,
one reminder), the other buffers keep their length and differ in content (the shifted
task ids). The six runs stay bit-identical run-to-run (`assert_deterministic`).

**The application pins (the same cause).**

* `max_app/tests/app.rs::demo_save1_five_ticks_matches_reference_digest` — the SAVE1
  demo, five ticks: `state_digest` `0xFFE8` → `0xB148`, `state_checksum` `0xA96F` →
  `0x408A`, `replay_crc` `0xC93D` → `0xA4E5`, snapshot 790012 → 789965 bytes. The save
  is a simultaneous-moves match, so the computer's `BeginTurn` starts on the first demo
  tick: its reserve's `MaintainDefences` starts the pooled units on their orders (a
  reload runs a unit to the repair shop) and its `PlanDefenses` queues the
  `TaskObtainUnits`; the units, their count and the turn do not change.
* `max_app/tests/ai_turn_timer.rs` — the three turn-close gates
  (`real_time_ai_turn_runs_for_the_endturn_setting`,
  `turn_based_keeps_the_oracle_counter_trigger`,
  `missing_setting_falls_back_to_the_counter`) keep their triggers: the AI turn still
  ends on the 2700th frame of a 45 s window and on `end_turn_retry_counter > 120`. What
  changed is the frame the assertion reads the phase on: the port closes a turn with
  `while (Access_AreTaskEventsPending()) GameManager_ProgressTurn();`
  (`game_manager.cpp:488-490`), and the reserve's `EndTurn` runs **inside** that
  window (`MaintainDefences` starts a route, a reload or an upgrade), so the close now
  has a pending task event to drain. The gates call `finish_close_drain` (bounded, 600
  frames) and assert the handover after it — the AI turn's own length is unchanged.

**Gate.** `phase5_ai_determinism` 8/8 on the new pins; `phase5_ai_combat` 7/7;
`p7` + `phase4_*` + `phase5_*` 105/105; `max_drivers` 134/134 (the new reserve branch
changes no focused decision test); `cargo nextest run --profile ci` — **3538 tests,
3538 passed** (1 flaky: the `max_app` p2p `gate_d_…quorum` socket gate, passed on the
profile's retries), 28 skipped; `cargo fmt --check` and the clippy ledger green; the CI
locks (comments language, UTF-8/BOM, test placement, insta policy, file sizes, unsafe
justification, saves manifest, property ids, render read-only, wiki) green.

**QA bank (native run of the ci.sh stage 3 scripts).** 19 of the 22 scenarios pass and
16 of the 17 golden checks report **no drift** (`ai-turn` 0.000 % on all four frames,
`production` 30 frames, `combat-tb` 10, `research-help` 10, …). Three scenarios now fail
their own AI-behaviour assertions and one golden frame drifts:

* `save-load.qa` — `assert units=26` gets 29: the reserve's `PlanDefenses` requests
  three units inside the script's window, so the count after the load differs. The
  script predicts the pre-port (passive) AI.
* `research.qa` / `research-help.qa` — `end_turn` finds `phase=Finished`: the AI's
  reserve now fields units and the match is over before the script's last step.
* `sp-tb-turn4.png` — 1.914 % drift (5880 px, max Δ 251). The `sp-tb` row had a
  pre-existing baseline drift in the 2026-12-04 record (`turn1` 2.979 %, `turn2`/`turn4`
  0.991 %); with the stronger AI the drift moved to `turn4` (`turn1`/`turn2` are now
  0.000 %). The reference frames were **not** re-shot.

These are **AI-behaviour consequences of the ported oracle rule** (the reserve now
sizes and fields a defensive force, as the original does), not rendering changes; the
three scripts and the `sp-tb` reference belong to QA/owner triage (`qa/scripts/README.md`),
so they are reported here rather than re-based silently.

**Resolved 2026-12-08 (QA re-baseline).** The three points are re-based under the
owner reason `defense reserve actually supplied and fights (owner decision
2026-12-08)`: `save-load.qa` asserts 29 units (the load loses nothing),
`research`/`research-help` field a six-Crawler garrison so the 16-turn tick
completes (turn 29), and `sp-tb-turn4.png` is re-shot (the reserve's units at
RED's base). The record is `qa/plans/golden-triage.md` §2026-12-08; the QA gate
is 22/22 scenarios and 17/17 golden sets.

## 2026-12-16 — reconnaissance: resource search and radar coverage

Implemented per [ai-scouting-oracle.md](ai-scouting-oracle.md) §4:

- **E1 radar need/site (closed).** `ai/tasks/build/radar.rs` ports
  `EvaluateNeedForRadar`/`FindSiteForRadar` (armed-building scan rings, building
  and danger clearing, standing/planned radar clearing, the
  `(255 - mark) << 16 + approximate distance` score). The radar assistant
  creates `TaskCreateBuilding(RADAR)` directly, and the `CreateBuilding`/
  `ChangeSite` site search calls `FindSiteForRadar` for a RADAR.
- **E2 driver exploration (closed).** `AiBlackboard` remembers the own units'
  scan squares and the survey-capable units' 3×3 survey squares. The surveyor
  finishes the unsurveyed edge of a known deposit and then explores the nearest
  unscouted hub ring; the scout explores the same frontier when no deposit is
  known.
- **E3 driver scan upgrades (closed).** `pick_upgrade` appends the generic
  `CheckReconnaissanceNeeds` scan orders (`SCANNER`/`AWAC`/`FASTBOAT`/`SCOUT`
  plus the `COMMANDO`/`SUBMARNE` counters) when a spotted enemy out-ranges the
  recon type.
- **CRC.** The phase-5 pins of `strategy`, `production`, `combat`, `research`
  and `recon` moved only `state_digest` (`0x29F1`→`0x9ED7`, `0xF59A`→`0x8B7E`,
  `0xDCD3`→`0xB383`, `0x9E7F`→`0x0E9A`, `0x9F54`→`0x0B78`): these scenarios have
  no armed stationary building, so the old "no radar" plan the simplification
  always added leaves the task list (`state_checksum`/`replay_digest_crc`
  unchanged). `factory` is unchanged (below the RADAR `ATTRIB_TURNS` control).
  `SAVE1.CAM` moves only `state_digest` `0xF576`→`0x5670` and the snapshot
  789965→790035 bytes: GREEN owns three RADARs, so the old guard skipped, while
  the oracle need marking covers the armed buildings outside those radars with
  one more RADAR plan; the packet-45 checksum and replay digest stay.
- **QA.** `research.qa` now fields six Missile Crawlers from the landing plus the
  original six before the 16 research turns (the stronger AI strike ended the
  12-turn build at turn 8) and re-shoots `research-done.png`; the post-load
  `save-load.qa` roster floor is 28 (one RED unit falls in the next AI turn, the
  load assertion `units=29` still holds); `sp-tb-turn4.png` is re-shot because
  GREEN/BLUE no longer spend the opening on the unconditional RADAR. The other
  stage-3 scenarios and golden sets pass unchanged; the triage is in
  `qa/plans/golden-triage.md` 2026-12-16.

## 2026-12-16 — combat domains: the attack land/sea switch (A1/A2/A3 closed)

Implemented per [ai-combat-domains-oracle.md](ai-combat-domains-oracle.md) §3.7.
Defense already had the oracle's eight domain managers (`defense_manager.rs`,
`defense_reserve.rs`); the attack composition (`weights.rs`, `common.rs`) was
already 1:1. The missing piece was the domain switch:

- **A1 `EvaluateLandAttack`** — new
  `ai/tasks/combat/attack_land_sea.rs::attack_evaluate_land_attack` ports
  `taskattack.cpp:811-937`: the first live primary target; the
  `GetExtendedWeightTable(target, 0x03)` sea-composition probe (a positive-weight
  type that is sea-mobile and not land-mobile; no sea composition means a land
  attack); the access map (land cells and visible `BRIDGE` ground cover marked
  `2`); the 8-connected `ContinentFiller`/`MAXFloodFill` flood marking each
  primary target's land component `3`; the `0x01`-filtered worth comparison over
  recruitable `MobileLandSea` units (`ATTRIB_TURNS`; sea flag or
  `access_map == 3`; full ammo; non-air; `Task_IsRecruitable`; positive weight);
  and the `LANDPLT`/stationary fallback.
- **A2 `BeginTurn`** — `attack_begin_turn` now mirrors
  `taskattack.cpp:281-289`: on `ATTACK_STATE_INIT` or a zero
  `Randomizer_Generate(21)` roll it narrows `access_flags` to `AIR | LAND` or
  `AIR | SEA` (air always kept); the roll is short-circuited on `INIT` like the
  oracle. The first kill task is created before the switch, because the port
  defers the oracle's constructor target creation to the first `BeginTurn`.
- **A3** — the already-ported `UpdateReconUnit` and `GetSafeDistances` branches
  now see the narrowed flags: a ground attack requests `SCOUT`/`SCANNER`/`AWAC`
  and scans with `SCANNER`; a sea attack requests `FASTBOAT`/`AWAC` and scans
  with `FASTBOAT`.
- **CRC.** The `combat` phase-5 pin moves only `state_digest`:
  `0xB383`→`0x4B43` (`state_checksum` `0x4CCC` and `replay_digest_crc` `0xC20A`
  stay, snapshot length unchanged). Triage: the spotted land `TRAINHAL` has no
  surviving sea composition after the surface-reach filter, so `BeginTurn`
  narrows to `AIR | LAND` and the recon request changes from the sea `Escort` to
  the land `Scout` — the AI task list changes, the unit and RNG state do not.
  The other five scenarios keep their pins.
- **Tests.** New unit module `attack_land_sea_tests.rs` (10 tests: early land
  return, sea composition, coastal land-vs-sea worth, the `LANDPLT`/stationary
  fallbacks, the no-target default, `BeginTurn` narrowing and recon branches for
  both domains, the 1/21 keep/re-decide roll) and the integration scenario
  `phase5_ai_combat::a_spotted_sea_target_creates_a_sea_attack`.
- **Gates.** `cargo nextest run --profile ci` — 3878 passed, 28 skipped;
  `cargo fmt --check`, the workspace `cargo clippy` gate and the repository
  locks green; the CI QA scripts and their golden checks show no out-of-threshold
  frame.

## 2026-12-16 — economy: the construction-map spacing, the connector plan and the driver's starting loadout (E-marking, S1, S2, S3, G3 closed)

Implemented per [ai-four-strategy-groups.md](../ai/ai-four-strategy-groups.md) §2 and
[ai-disconnected-base-oracle.md](ai-disconnected-base-oracle.md) §3.3:

- **E-marking (closed).** `ai/tasks/create/site_marking.rs` ports
  `TaskManageBuildings::MarkMiningAreas` and `MarkBuildingAreas`
  (`taskmanagebuildings.cpp:162-259`) with `ClearBuildingAreas`' stationary-building
  marks and `ClearPlannedBuildings`' plan footprints. The generic site search
  (`find_build_site_for_task`) now accepts only a candidate anchor below `AREA_FREE`
  (`EvaluateSite`, `:850`) and applies the oracle's `AREA_RESERVED` score penalty
  (`EvaluateSiteValue`, `:618-632`): a mine anchors in a deposit reserve, and once a
  mine exists only deposits within the ten-cell margin of an own structure keep
  their reserve; non-mine buildings anchor on the reserved/blocked cross bands around
  the base. The oracle's water/coast/air terrain conversion and `LimitBlockSize` are
  not ported — the port's accessibility/free-cell checks stand in for them (the
  marking pass itself is 1:1). The previous "the origin is already a valid site"
  shortcut is gone (it bypassed the marking).
- **S1 (closed).** A connector whose exact cell is occupied when the builder arrives
  is no longer aborted: `create_building_begin` keeps the task and retries next turn
  (`create_building_work.rs`). This is a deliberate port deviation — the oracle's
  `FindBuildSite` aborts (`taskcreatebuilding.cpp:971-975`); the retry matches the
  port's `route_connector` fallback and keeps the connection alive.
- **S2 (closed).** `connector_cell_is_free` and `plan_connector` consider only
  **actively building** plans (`MarkBuildings` marks `IsActivelyBuilding`,
  `taskmanagebuildings.cpp:1770`); an uncommitted plan no longer suppresses a
  connector on the only free route. This is oracle-faithful: uncommitted plans are
  not on the oracle's connection map.
- **S3 (closed).** `init_tasks` re-registers a placed stationary building whose order
  settled to `ORDER_IDLE` (`strategy_turn.rs:215`); only units in a factory hold
  (`ORDER_STATE_STORE`) or waiting for their builder (`ORDER_STATE_BUILDING_READY`)
  are still skipped. `ReconnectBuildings` therefore sees the base again after a load.
  Deliberate deviation: the oracle's `GetOrder() != ORDER_IDLE` guard would skip such
  a building too, but the port's `create_building_finish` already registers idle
  buildings at completion, so the resume has to register the same set.
- **G3 (closed).** The `bt-tree` slot's starting posture is computed from the planet
  surface at setup (`max_drivers::strategy::starting_strategy_for_surface`) and forced
  through `NewGameConfig::team_strategy` before the landing (`local/turn/driver.rs`),
  so the pre-landing `RollTeamMissionSupplies` roll (`aiplayer.cpp:1305-1645`) buys
  that strategy's units and upgrades with the starting deposit; the unspent deposit
  is still burned at landing. The surface start and the first-view start agree
  (`strategy_difficulty::the_surface_start_matches_the_view_start`).
- **Tests.** `site_marking_tests.rs` (5: mine margin/first-mine reserves, building
  reserved cross, active-vs-uncommitted plan crosses, hold unit); `build_tests` (S3
  idle-building resume, mine demand with a deposit); `create_building_plan_tests`
  (S1 blocked connector retry); `route.rs` tests (S2 uncommitted vs active plan);
  `ai_connectors` (every detached building gets a connector plan, 24-round merge
  budgets); `local_driver_slot` (the `bt-tree` slot lands its strategy loadout).
- **CRC.** The construction-map spacing moves the first mine anchor from the free
  cell to a reserved deposit cell (production/strategy `(9,10)` → `(9,9)`; combat
  `(9,10)` → `(9,9)`; factory's anchor is now `(11,9)`; recon `(11,9)` → `(12,10)`),
  and the following PowerGenerator/LightVehiclePlant/HeavyVehiclePlant plans move to
  the marked cross bands; the builder routes and the AI task ids follow. `strategy`
  `0xAD96/0xE9CA/0x9ED7` → `0x5D62/0x9A54/0xA229`; `production`
  `0x4918/0x5536/0x8B7E` → `0x8F04/0xF473/0xE386`; `factory`
  `0x0A68/0xC68B/0x36C8` → `0x0A68/0x008D/0xDFC0`; `combat`
  `0x4CCC/0xC20A/0x4B43` → `0xAFAE/0xA790/0x91D6`; `recon`
  `0x3806/0x28CD/0x0B78` → `0x2301/0x1088/0xF498`. `research` is the control (the
  mine is pre-placed) and keeps `0x3936/0xE7DE/0x0E9A`.
- **QA/golden.** `production/factory-unit-launched.png` re-shot (the AI plan sites
  moved; the frame shows the AI units on the new anchors). `research-help.qa` moved
  the Habitat spawn from `(26,21)` to `(28,18)`: the AI's scout now stands at
  `(27,21)` when the script spawns, occupying the old 2×2 anchor; five frames
  (`help-game`, `help-game-keys`, `help-research`, `research-menu`, `research-plan`)
  re-shot. The triage is in `qa/plans/golden-triage.md` 2026-12-16. All other
  stage-3 golden sets and the stage-3 scenarios pass.
- **Gates.** `cargo nextest run --workspace --profile ci` — 3893 passed, 28 skipped
  (the HD fallback test needs a larger test-thread stack on Windows: `RUST_MIN_STACK`);
  `cargo fmt --check`, the workspace `cargo clippy` gate (with the documented
  allowlist) and the repository locks green.

## 2026-12-17 — defense: the reserve's indirect recruitment (the last defense deviation closed)

Implemented per [ai-four-strategy-groups.md](../ai/ai-four-strategy-groups.md) §4: the
pre-existing begin-turn direct recruit is removed from
`tasks/combat/dispatch.rs::defense_reserve_begin_turn`. The function now does what
`TaskDefenseReserve::BeginTurn` (`taskdefensereserve.cpp:295-299`) does — schedules the
turn-end pass (the existing port walk home stays as the `Execute` → `SupportAttacker`
stand-in). The reserve is filled only by the oracle's indirect recruitment:

- `PlanDefenses` (`defense_manager.cpp:151-209`) rolls the manager `weight_table` into
  the `TaskObtainUnits` demand list (`TaskObtainUnits::AddUnit(unit_type)`).
- `TaskManager::FindTaskForUnit` (`task_manager.cpp:430-595`) offers an available unit
  to the closest task whose `IsUnitUsable` accepts it; `TaskDefenseReserve::IsUnitUsable`
  (`taskdefensereserve.cpp:268-278`) and `DefenseManager::IsUnitUsable`
  (`defense_manager.cpp:51-67`) gate the unit type on the weight table and the asset
  budget.

- **Test.** `defense_reserve_tests::begin_turn_does_not_recruit_and_the_handover_enforces_the_weight_table`:
  `BeginTurn` leaves the eight pools empty; the handover places a `Tank` through the
  `CombinedArms` basic-land rule; a `Scout` outside every rule table is rejected.
- **CRC.** The six phase-5 pins do not move:
  `strategy` `0x5D62/0x9A54/0xA229`, `production` `0x8F04/0xF473/0xE386`,
  `factory` `0x0A68/0x008D/0xDFC0`, `combat` `0xAFAE/0xA790/0x91D6`,
  `research` `0x3936/0xE7DE/0x0E9A`, `recon` `0x2301/0x1088/0xF498` — the runtime
  handover already delivered the same units as the removed scan in these scenarios, so
  no re-pin is needed.
- **QA/golden.** The 26 CI stage-3 `.qa` scenarios pass; the 20 CI golden checks report
  **0 drift** (including `ai-turn`, `production`, `sp-tb`, `combat-tb`, `research` and
  `research-help`). The four non-CI golden sets (`sp-full`, `hs-2`, `victory`,
  `edge-cases`) show the documented pre-existing baseline drifts
  (`qa/plans/golden-triage.md`; `sp-full`, `hs-2`, `victory` have no golden set in CI,
  and the `edge-cases` set is not part of the golden gate).
- **Gates.** `cargo nextest run --profile ci` with `RUST_MIN_STACK=16777216` (the HD
  fallback test overflows the default Windows test stack): 3897 passed, 28 skipped
  (1 flaky: `max_ai_llm::replay_without_llm::the_scripted_llm_is_reproducible_run_to_run`,
  passed on the profile's retry); `cargo fmt --check`, the workspace `cargo clippy`
  gate and the repository locks green.
- **Docs.** The deviation notes in `ai-four-strategy-groups.md` §4.3/§6/§7 and
  `ai-combat-domains-oracle.md` §2.5 are closed.

## 2026-12-17 — the construction site stays next to its constructor (owner repro `saves/save4.dta`)

**Symptom (save4, turn 139).** The AI base had a construction site standing at
`(81,58)` with its constructor idle at `(71,59)`, and the planner could re-select a
site at the base centre while its builder was on the far side of the base.

**Oracle.** `TaskManageBuildings::FindSite`/`EvaluateSiteValue`
(`taskmanagebuildings.cpp:892-921,590-636`) scores only the distance to the fixed
manager anchor (`building_site`, `:617`); `TaskCreateBuilding::FindBuildSite`
(`taskcreatebuilding.cpp:928-980`) delegates site selection and does not test the
builder's position. The port therefore keeps a **deliberate deviation** (owner
decision 2026-12-17): the construction site must stay within the search radius of
the assigned builder.

**Root (two parts).**

1. The site search was anchored on the manager's base (or the previously planned
   site) even after a builder was assigned. A builder far from that anchor was sent
   across the base to the site, and a re-search could move the site without regard
   to where its constructor stood.
2. The AI task queue is not part of the V70 save. After a load a constructor that
   had finished or aborted a construction was rebuilt as an idle unit while its
   tape, cones and slab stayed on the map; the rebuilt queue had no task for them,
   so the site stood alone.

**Fix.**

* `find_build_site_for_task` (split into
  `ai/tasks/create/create_building_site.rs`, HR-2.2) keeps a site already inside
  the radius around the planned site. When the assigned builder stands farther
  than the radius, the search re-anchors on the builder's cell, requires the
  candidate to be reachable from it (`ReachableMap`, like the following move path),
  and accepts an unmarked free cell near the builder when no marked placement band
  is there (a mining station still needs its deposit reserve). The construction-map
  marking and the connected-site bonus still apply.
* `AiPlayer::init_tasks` removes orphan construction sites whose builder is idle,
  has no queue and no parent building, and has no building on the site footprint
  (`strategy_turn.rs::clear_orphaned_construction_sites`).

**Tests.** `create_building_plan_tests::a_build_site_is_placed_at_the_assigned_constructor`
(a builder 28 cells from the base gets the site at its own cell, not at the base);
`build_tests::load_removes_a_construction_site_whose_builder_is_idle` (the load
repair removes an idle builder's tape/cones/slab and keeps an `ORDER_BUILD`
builder's site). The existing `ai_build_chain` material-fetch and mine-expansion
tests stay green.

**CRC.** The six phase-5 pins do not move: the pinned scenarios' builders stay
inside the search radius (the mine/plant routes and the AI task lists are
unchanged). The changed search is exercised only by the far-builder regression and
the owner repro.

**QA/golden.** The 26 CI stage-3 `.qa` scenarios pass; the 20 CI golden checks
report **0 drift** (including `production`, `ai-turn`, `sp-tb`, `combat-tb`,
`panels`, `research-help` and `visual-screens`). The four non-CI golden sets are
outside the gate, as before.

**Gates.** `RUST_MIN_STACK=16777216 cargo nextest run --profile ci` — 3940 passed,
28 skipped; `cargo fmt --check`, the workspace `cargo clippy` gate and the
repository locks green for the changed files.

**Docs.** `ai/connected-sites-oracle.md` §2.4 records the builder-proximity
deviation.

## 2026-12-17 — the construction tape is the site identity (owner repro `saves/save5.dta`)

**Symptom (save5, turn 38).** The AI constructor `8286` stood at `(83,55)` in
`ORDER_BUILD`/`ORDER_STATE_BUILD_IN_PROGRESS` with `target_grid`/`move_to` at
`(83,54)`, while its own `LRGTAPE`/`LRGCONES`/`LRGSLAB` site was at `(81,53)`
(`tape.parent_unit = 8286`). The constructor was outside its site footprint, the
residual of the save4 defect described in
`docs/analysis/constructor-site-root-cause.md`.

**Root.** The V70 save does not persist the `TaskCreateBuilding` site; like the
oracle, the load re-derives it. The oracle re-derives `site = unit->grid`
(`taskcreatebuilding.cpp:84`) and is lossless because the builder always stands
on the tape (`unitinfo.cpp:3531`). The port had used the movement goal
(`target_grid`/`move_to`) as the site identity in `active_build_site`,
`start_building`, the load resume and the cancel cleanup. A re-task can rewrite
that goal while the deployed tape stays where it was; after a load the resume
anchored the task on the builder's drifted cell instead of the tape, so the
constructor ended up away from its own site.

**Fix.**
* `production::construction_tape_for_builder` resolves the site through the
  tape of the constructed footprint: the tape at the builder's cell first
  (`Access_GetConstructionUtility`), then the parented tape of the same builder.
  `target_grid`/`move_to` is no longer a site authority.
* `resume_builder_construction` (`ai/tasks/build/lifecycle.rs`) resumes on the
  tape cell; a builder saved off the footprint is re-pinned there (`grid`,
  `target_grid`, `move_to`), restoring the oracle's invariant.
* `active_build_site` (now taking the state; exposed through
  `StateRef::active_build_site`) returns the tape cell.
* `start_building` deploys against the tape, or the builder's own cell on a fresh
  order, never against the movement goal; the non-constructor cancel cleanup
  removes the utilities at the tape cell.
* `spawn_new_unit` already anchors the completed building on the tape; that
  cell-only discipline is unchanged.

**Tests.** `build_tests::load_style_begin_turn_repins_a_drifted_builder_onto_its_tape`
(a drifted `Build`/`BuildInProgress` constructor resumes on the parented tape
cell, with `grid`/`target_grid`/`move_to` and the task `site` equal to the tape);
`unit_order_tests::active_build_site_boundaries` and
`active_build_site_recovers_a_drifted_builder_through_the_tape_parent` (the site
comes from the tape, not from `target_grid`). The owner fixture was loaded
locally as well: constructor `8286` moves from `(83,55)`/`(83,54)` to the tape
`(81,53)` after `Ai_BeginTurn`. The save is owner-local (`saves/` is ignored),
so it is not a committed fixture.

**CRC.** The six phase-5 pins do not move; `phase5_ai_determinism` stays green
without a re-pin. The changed paths run only on a resumed builder or on a site
lookup that used the tape all along in the pinned scenarios.

**QA/golden.** The 26 CI stage-3 `.qa` scenarios pass; the 20 CI golden checks
report **0 drift** (including `production`, `ai-turn`, `sp-tb`, `combat-tb`,
`panels`, `research-help` and `visual-screens`).

**Gates.** `RUST_MIN_STACK=16777216 cargo nextest run --profile ci` — 3942 passed,
28 skipped; `cargo fmt --check`, the workspace `cargo clippy` gate and the
repository locks green.

## 2026-12-17 — the complete construction-site contract: reserved exits, mine footprint, load repair (owner repro `saves/save8.dta`)

**Symptom (save8, turn 102).** Three defects of one structural class:
(1) the human engineers `135`/`132` stood idle on their 1×1 `SMLTAPE` with a
stale `target_grid` and the orphan sites remained after load, and the AI's
constructors carried a stale movement goal; (2) the GREEN mines `8442`, `8453`
and `8417` sat on footprints of 2 / 4 / 0 resources while their
`raw/fuel/gold_mining` allocation was 16 — the pre-fix displacement residue;
(3) the GREEN factories were packed flush in a solid block with no `CNCT_4W`
and no free exit cell.

**Root.** The port had only the marking half of `TaskManageBuildings::FindSite`
(`MarkMiningAreas`/`MarkBuildingAreas`) and dropped the exit/access half
(`ClearPathways`, `LimitBlockSize`/`ClearBlocks`, the `IsSafeSite` ring walk),
scored a mine on a 4×4 window instead of its own 2×2 footprint, and never
repaired a mine displaced before the marked pass existed. The engineer defect
is the `save5` tape-as-site residual documented in
`docs/analysis/constructor-site-root-cause.md`; the full analysis is
`docs/analysis/ai-site-placement-root.md`.

**Fix.**

* `ai/tasks/create/site_marking.rs` — ported `ClearPathways`
  (`taskmanagebuildings.cpp:320-350`: the lone open exit, or two collinear
  exits of a 2×2 plant, becomes `AREA_PATHWAY`) and
  `LimitBlockSize`/`ClearBlocks`/`FillBlockMap` (`:486-588`, with the per-block
  `SiteMarker` flood fill `sitemarker.cpp:65`): every connected built-in block
  gets a unique marker `>= 10` and an over-six-cell blocked band becomes
  `AREA_PATHWAY`. The active plans carry their `UnitType` so the connector,
  bridge and water-platform exclusions hold.
* `ai/tasks/create/create_building_site.rs` — the mine is scored on
  `Survey_GetTotalResourcesInArea(site, 1)` (`:593-600`) and refused unless
  `IsFavorableMiningSite` (`:638-685`) holds: total `>= 10` in the mine's own
  2×2 footprint and `>= 8` of the most-demanded resource. `IsSafeSite`
  (`:731-837`) now rejects a footprint cell above `AREA_FREE` (so a reserved
  `AREA_PATHWAY` cannot be built over), rejects an enclosed candidate (the same
  `>= 10` block marker on two separated perimeter arcs), requires a usable
  perimeter cell and applies `IsViableMiningSite` (`:687-729`). The manager
  passes its `cargo_demand` through `find_site_for_task` and
  `find_build_site_for_task`.
* `ai/strategy/strategy_turn.rs` — `repair_displaced_mines`: the first
  `Ai_BeginTurn` re-surveys every `MININGST` of the team through
  `UnitsManager_SetInitialMining` (`units_manager.cpp:1484`) when its footprint
  is barren or an allocation exceeds the re-surveyed deposit. The building is
  not moved.
* `production::clear_orphaned_construction_sites` — the load repair is now in
  `production::construction_site` and runs for **every** team in
  `GameState::load_state` (the human 1×1 `SMLTAPE` sites of save8), in addition
  to the AI queue rebuild. `resume_builder_construction` already resolves the
  site through the parented tape and re-pins `grid`/`target_grid`/`move_to`.

**Tests.** `site_marking::tests::clear_pathways_reserves_the_last_open_exit_of_a_plant`,
`limit_block_size_turns_an_oversized_blocked_band_into_a_pathway`,
`a_candidate_enclosed_by_one_building_is_rejected`;
`create_building_plan::tests::a_barren_2x2_footprint_is_not_saved_by_ore_in_the_border`,
`a_mine_site_with_only_eight_footprint_units_is_rejected`;
`build::tests::load_style_begin_turn_clamps_a_displaced_mine_to_its_footprint`,
`load_style_begin_turn_keeps_an_on_deposit_mine`,
`load_removes_an_orphaned_small_tape_of_an_idle_engineer`. The owner fixture
`save8.dta` was checked locally: the load removes the orphan tapes, the first
green `Ai_BeginTurn` clamps mines `8442`, `8453`, `8330` and `8417` to their
footprints (for example `8417` becomes `0/0/0` and `8330` becomes `14/2/0`
instead of `9/4/3`).

**CRC.** All six phase-5 pins are re-pinned; the site search runs in every
scenario, and the scenario base now carries the fuel cell a real starting area
has (the mine gate requires the most-demanded resource). Triage:

| scenario | plan change | old `state/replay/state_digest` | new |
|---|---|---|---|
| strategy | mine (9,9) → (10,9), PowerGenerator (8,10) → (9,10) | `0x5D62/0x9A54/0xA229` | `0x3A4C/0x6E4A/0xFF91` |
| production | mine built at (10,9), PowerGenerator (9,10), LightVehiclePlant (9,11) | `0x8F04/0xF473/0xE386` | `0xE04B/0x4E66/0xEBA4` |
| factory | the demanded gold has no deposit here, so the MiningStation plan leaves the list; the other plans stay at (14,15)/(16,15)/(14,17) | `0x0A68/0x008D/0xDFC0` | `0x0A68/0x47C1/0x5C3E` |
| combat | mine (9,9) → (10,9), PowerGenerator (8,10) → (9,10) | `0xAFAE/0xA790/0x91D6` | `0xC14B/0x61A2/0xD690` |
| research | LVP/Habitat/HeavyVehiclePlant plans at (13,12)/(15,12)/(17,16); the pre-placed mine stays at (14,14) | `0x3936/0xE7DE/0x0E9A` | `0x3936/0xCC98/0x652C` |
| recon | mine (12,10) → (11,12), PowerGenerator (11,11) → (10,12) | `0x2301/0x1088/0xF498` | `0xC61F/0xFE71/0x9B35` |

The changed decisions are the reserved exits, the blocked-band limit and the
mine footprint gate; the deterministic run twice in each scenario still
produces bit-identical snapshots.

**QA/golden.** The 26 CI stage-3 `.qa` scenarios pass; the 20 CI golden checks
report **0 drift** (including `production`, `ai-turn`, `sp-tb`, `combat-tb`,
`panels`, `research-help` and `visual-screens`).

**Gates.** `RUST_MIN_STACK=16777216 cargo nextest run --profile ci` — 3950
passed, 28 skipped (one pre-existing flaky `max_ai_llm` replay test passed on
retry); `cargo fmt --check`, the workspace `cargo clippy` gate and the
repository locks green for the changed files.

## 2026-12-17 — factory exit cells reserved and exit rings cleared (AI-vs-AI observation #1)

**Symptom.** The 100-turn full-visibility AI-vs-AI observation
(`docs/qa/ai-vs-ai-observation-2026-12-17.md`, Q-AI-01/Q-AI-02) showed all four
factories in `Build/UnitReady` with `factory_exit_cell` returning `None`: the
second `MiningStation` covered the light plant's exit cell and parked own units
filled the rest of the ring; production stopped at turn 42.

**Oracle.** The original keeps the factory exit free in two layers:
`TaskManageBuildings::ClearPathways` (`taskmanagebuildings.cpp:320-350`) reserves
the last open perimeter cell and `IsSafeSite` (`:731-837`) requires a usable
perimeter cell; when the ready unit has no accessible ring cell, `TaskActivate`
(`taskactivate.cpp:168-185`) requests `TaskClearZone` through
`AiPlayer::ClearZone` (`aiplayer.cpp:3367-3383`), and `TaskClearZone`
(`taskclearzone.cpp`) moves a friendly unit out of the zone.

**Root.** The port reserved `AREA_PATHWAY` only when one (or two collinear) ring
cells were left, so in the dense base a new site could still take the cell the
engine would use as the exit while several cells stayed open. The BT driver's
`flat_site` ignored own factory exit cells, and its tree had no branch moving own
units off the exit ring; the `TaskActivate` → `ClearZone` request was not
represented.

**Fix.**

* `ai/tasks/create/site_marking.rs` — `ClearPathways` takes a `reserve_ring`
  flag: for a unit factory (`production::is_factory`) it reserves the first open
  cell of the engine's `activation_exit_cell` walk (N, E, S, W, corners included)
  as `AREA_PATHWAY`, for own plants and for active factory plans. The oracle's
  last-open rule is kept for the other structures. The rest of the ring stays
  buildable, so the connected second mine remains at (20,20)/(60,60).
* `bt/heuristics/geometry.rs` — `unit_exit_ring`, `factory_exit_cell` (the first
  ring cell outside the own stationary footprints) and `blocks_factory_exit`;
  `flat_site` rejects a footprint covering that cell.
* `bt/tree/construction.rs`, `bt/tree/conditions.rs`, `bt/builder.rs` — the
  `FactoryExitBlocked` → `ClearFactoryExits` branch. Idle own mobile units
  (`Await`/`Sentry`, `can_be_ordered`, not stored, not building) on any own
  factory ring receive a `Move` to the nearest free cell outside every factory
  ring (Chebyshev ring order; destinations claimed by one unit per tick). This is
  the driver counterpart of `TaskClearZone`.
* Tests — `site_marking::tests::a_factory_reserves_its_exit_cell`,
  `bt_training::a_building_site_never_covers_a_factory_exit_ring`,
  `bt_training::the_tree_moves_own_units_out_of_a_factory_exit_ring`.

**Re-check.** `cargo test -p max_drivers --test ai_vs_ai_observation -- --ignored
--nocapture`: 100/100 rounds, 0 rejected orders. At turn 100 all four factories
are `Build/ExecutingOrder` with a queue and a free exit; no `exit=NONE` with a
queued client; the second mines stay in complex 2 at (20,20)/(60,60)
(`conn=0x30`); spawns continue through turn 98 (final units RED 32, GREEN 30).

**CRC.** The six `phase5_ai_determinism` rows do not change; the test is green
without a re-pin. The pinned scenarios have no plan whose anchor covered an exit
cell, so the new reservation leaves their decisions unchanged.

**Golden.** All 27 stage-3 QA scenarios pass. 19 of the 20 golden checks have 0
drift; `production` `build-done.png` differs by 22 445 pixels (7.306 %) with the
same count on clean HEAD (reproduced from a stash), a pre-existing local
difference of the notification bar, not introduced by this change.

**Gates.** `RUST_MIN_STACK=16777216 cargo nextest run --profile ci` — 3957
passed, 29 skipped; `cargo fmt --check`, the workspace `cargo clippy` gate and
the repository locks (verified in a clean worktree with the changed files) green.

## 2026-12-18 — the placement gate enforces the free-footprint invariant (save3 overlap)

**Symptom.** `qa-uat/saves/save3.dta` (turn 115): GREEN `EcoSphere` 8445 at
(65,13) overlaps GREEN `GoldRefinery` 8444 at (66,13) on cells
(66,13)/(66,14); their `LRGSLAB` foundations overlap too. The EcoSphere site was
committed after the GoldRefinery had completed.

**Oracle.** `TaskManageBuildings::IsSafeSite` (`taskmanagebuildings.cpp:753-759`)
refuses a site unless every footprint cell is `<= AREA_FREE`; `ClearBuildingAreas`
(`:308-317`) marks every team stationary building with no order/state filter.
`UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3529-3534`) places the building on the
site decal without a footprint check, so the invariant lives in the
selection/commit chain.

**Root.** The port split the oracle's occupancy gate: `is_safe_site` read a
construction map built from `area_units`, which skipped `ORDER_IDLE`/
`ORDER_STATE_BUILDING_READY` (and `Store`) buildings, and the placement gate
`ProductionManager::spawn_new_unit` performed no footprint check. A stale,
re-pinned or concurrently overlapped plan was therefore laid over an existing
building.

**Fix.**

* `production/manager_production.rs` — `spawn_new_unit` refuses a non-factory
  placement whose footprint is not free (`site_is_free_except` over the builder
  and the site's own decals at the anchor), drops the stale order and removes the
  site decals, mirroring the no-tape path. `construction_site_decals_at`
  (`production/construction_site.rs`) allows only decals anchored at the site, so
  a foreign decal is still an obstacle.
* `ai/tasks/create/site_units.rs` (split from `site_marking.rs` under HR-2.2) —
  the spacing half keeps the handed-over list; `occupancy_units` for
  `ClearBuildingAreas` includes the whole stationary list, so a building waiting
  for its builder's exit occupies the map and `is_safe_site` rejects an
  overlapping candidate.
* `ai/tasks/build/lifecycle.rs` — `resume_builder_construction` re-validates the
  saved site's footprint; an overlapped in-progress construction is aborted
  (builder freed, decals removed) instead of resumed.
* Tests — `tests/building_overlap.rs` (placement over a settled building and over
  an `Idle`/`BuildingReady` building is refused; the builder is freed),
  `site_marking::tests` (`a_building_waiting_for_its_builder_exit_marks_the_occupancy_map`,
  `a_unit_in_the_hold_does_not_draw_the_spacing_cross`), and
  `build_overlap_tests::a_resumed_site_over_an_existing_building_is_aborted`.

**CRC.** The six `phase5_ai_determinism` rows do not change; the test is green
without a re-pin. The pinned scenarios never complete a building while another
site search runs in the same `ORDER_IDLE`/`ORDER_STATE_BUILDING_READY` window, so
the occupancy marking and the placement gate leave their plans unchanged.

**Golden.** 19 of the 20 CI golden checks report **0 drift** (`ai-turn`,
`sp-tb`, `combat-tb`, `visual-screens`, `network-menu`, `pipeline`,
`load-scenarios`, `upgrade`, `research`, `cargo`, `move-input`, `unit-menu`,
`allocate`, `preferences`, `xfer`, `missile-line`, `build-cancel`, `panels`,
`research-help`). `production` has a pre-existing local drift
(`build-done.png` 24 553 pixels / 7.993 %; `build-done-leaving.png` and
`build-done-waiting.png` 3 414 pixels / 1.111 %): the same counts reproduce on
clean HEAD, and every production frame is **byte-identical** between this change
and the clean-HEAD control, so the drift is the existing Windows environment
difference, not this change.

**Gates.** `RUST_MIN_STACK=16777216 cargo nextest run --profile ci` — 4041
passed, 29 skipped (3 timing-sensitive retries); `cargo fmt --check`, the
workspace `cargo clippy` gate and the repository locks green for the changed
files.

## 2026-12-19 — construction acceleration: profit-or-stock ladder and fetch at the chosen rate

**Task.** The owner asked the AI to build faster (fewer turns) when the
building complex's material profit is high or its raw stock is large, with the
builder taking the raw and building accelerated
(`docs/analysis/construction-acceleration.md`).

**Changes.**

- **Shared policy.** `production::construction_acceleration_rate`
  (`production/build_rules.rs`) is the owner's ladder: 4× when net raw profit
  per turn is `≥ 20` or the raw stock is `> 200`, 2× when profit is `≥ 10` or
  stock is `> 100` (the oracle factory anchor `materials.raw > 100`), otherwise
  1×. The thresholds are owner policy, not oracle values.
- **Built-in AI.** `production::complex_raw_profit` (`production/complex_cargo.rs`,
  split from `construction_site.rs` under HR-2.2) sums
  `cargo_get_net_production_for_total(...).raw` over the complex stationary
  members. `create_building_build_rate` and `create_unit_build_rate` keep the
  oracle 2× triggers and guards (`opponent ≥ Average`; the raw reserve for the
  new ladder), add the ladder, and clamp by `max_possible_build_rate` / the
  complex's ability to pay the accelerated turn. A mobile builder without a
  complex uses the complex of the nearest raw-material building — the fetch
  pool. `check_materials` and `create_building_request_materials` fetch the
  demand of the chosen rate (`construction_demand`, the whole cascade from a
  full cargo); the request passes the whole demand to `TaskGetMaterials` as the
  oracle does, not the missing amount (the task completes at
  `storage ≥ materials_needed` and transfers `materials_needed - storage`, so
  the old partial-cargo request dropped the fetch immediately and never
  fetched the accelerated amount).
- **Reference tree.** `bt::tree::acceleration` implements the same ladder from
  the observation: stock is the stationary raw-cargo complex members' storage
  plus the builder's cargo; profit is the powered mines' `raw_mining ×
  difficulty / 4` (Average 4, Master 5, God 6); the reserve guard mirrors
  `TaskManager_NeedToReserveRawMaterials`. The mobile builder fetch and active
  top-up use the demand at the chosen/current rate; the factory build orders in
  `economy`, `defense` and `builder_pool` set the ladder rate. The difficulty
  reaches the tree through the blackboard `opponent` field written by
  `BtDriver::tick`.

**Tests.** `ai::tasks::create::production::tests`:
`a_builder_accelerates_on_a_large_complex_stock`,
`a_builder_accelerates_on_a_high_complex_profit`,
`a_builder_stays_at_the_normal_rate_without_surplus`,
`the_factory_rate_follows_the_profit_or_stock_ladder`.
`bt_training`: `a_builder_accelerates_on_a_large_complex_stock` (4×),
`a_builder_keeps_the_normal_rate_without_surplus` (1×). The construction test
helper now provisions a full cargo (the 1× provision no longer covers the
accelerated fetch).

**CRC.** Only the `production` row of `phase5_ai_determinism` moved, and only
its AI state digest: `0xEBA4` → `0x302A`; `state_checksum` `0xE04B` and
`replay_digest_crc` `0x4E66` are unchanged. Triage: at the pin round the
LightVehiclePlant plan has the constructor on 12 raw against a 20 raw 1×
demand. The old request passed the missing 8 to `TaskGetMaterials`, whose
completion test is `storage ≥ materials_needed`, so the task removed itself
(nothing in the snapshot); the whole-demand request (task 50,
`materials_needed = 20`) is live. No unit moved or changed orders. The other
five rows, the phase-4 CRC pins and the goldens are unchanged.

**Observation.** The repeated 100-turn AI-vs-AI run (same seed `20261217`,
Average) finishes both expansion mines on turn 12 instead of turn 18; the
constructor material basis is 100 complex raw + 60 cargo = 160 (above the 2×
stock anchor, below the 4× one) and its mine produces 5 raw/turn (below the 10
profit anchor), so the ladder's stock step and the oracle mining-station
trigger both select 2× (the 4× step and the profit branch are pinned by the
focused tests). The 2× mine consumes 48 raw instead of 24, so the later
Habitat/EcoSphere/AirUnitsPlant plans starve and the run ends with fewer
structures and units than the control (RED 15 / GREEN 15 versus 17 / 16). The
full result and the policy trade-off are in
`docs/qa/ai-vs-ai-observation-2026-12-17.md` §10.

**Gates.** `RUST_MIN_STACK=16777216 cargo nextest run --profile ci` — 4167
tests: 4167 passed (one pre-existing p2p gate flaked and passed on its retry),
29 skipped; `cargo fmt --all -- --check` and the workspace `cargo clippy` gate
green. The repository locks (comments language, UTF-8/BOM, test placement, file
sizes, unsafe justification, saves manifest, render and insta policies) are
green for the changed files; the whole-tree scan on this local checkout only
flags the git-ignored `build/cargo-home` third-party sources and `qa/out`
artifacts, which are not part of the tree. QA: all 26 stage-3 `.qa` scenarios
pass; `qa/scripts/save-load.qa` is re-baselined from 29 to 31 units at turn 3
for the accelerated AI production (the save/load property is unchanged). All
20 golden pairs report **0 drift**.

## 2026-12-19 — acceleration thresholds raised; critical-threat countermeasures

**Task.** The owner restricted construction acceleration to a real material
surplus or a critical threat, raised the 2×/4× thresholds so the base keeps its
raw for later plans, and asked for the conjuncture countermeasures to be built
faster under an active threat (`docs/analysis/construction-acceleration.md` §5).

**Changes.**

- **Thresholds.** Shared ladder: 2× at profit `≥ 20` or stock `> 200`, 4× at
  profit `≥ 40` or stock `> 300` (was `≥ 10`/`> 100` and `≥ 20`/`> 200`). The
  oracle's unconditional 2× triggers (a mining station, a near-full builder
  cargo, a factory complex above 100 raw) are removed from both AI rate
  decisions; the difficulty gate, raw-reserve guard and affordability clamps
  stay.
- **Critical threat (reference tree).** `bt::tree::acceleration` reads the
  defense conjuncture: a type is critical when the current alarm names it or it
  is the `dominant_threat()` at or above the alarm's per-type weight
  (`ALARM_TYPE_WEIGHT = 8`). Its countermeasure is built at least at 2× without
  a surplus: `GunTurret` (Ground/Naval), `AntiAir` (Air),
  `TrainingHall`/`Infantry`/`Infiltrator` (Infiltration). A low dominant weight
  (a merely spotted enemy) does not turn routine defense into an emergency,
  which also keeps the QA golden scenarios stable. The built-in AI has no
  conjuncture state; its decision uses the raised surplus ladder only.
- **QA baseline.** `qa/scripts/save-load.qa` returns to **29** units at turn 3
  (the earlier 31 came from the removed acceleration); the save/load property
  and both reload counts are pinned there.

**Tests.** `max_core::ai::tasks::create::production::tests`: raised stock and
profit 4× cases, the 1× ladder, the removed `MiningStation` and `> 100` oracle
triggers, and 120 raw staying 1×. `bt_training`: the 4× stock and 1× control
cases plus four critical-threat countermeasure cases (`GunTurret`, `AntiAir`,
`TrainingHall`, `Infantry`). The timing-based AI tests moved their round
budgets inside the default 50-round duration; the build-chain test uses the
support block as its continued-planning proof. CRC pins changed as triaged in
§5.5 of `construction-acceleration.md`.

**Observation.** Same 100-turn run, seed `20261217`, Average: both expansion
mines finish on turn 18; RED raises the Habitat on turn 29 and the EcoSphere on
turn 40, GREEN starts the support block with the AirUnitsPlant on turn 44; the
match ends with 17/16 units and 12/11 structures (above the 15/15 and 10/10 of
the accelerated §4 run). Low-weight dominant threats do not fire the
critical-threat acceleration, so the QA golden frames stay stable. No rejected
orders, timeouts, fallbacks or failures
(`docs/qa/ai-vs-ai-observation-2026-12-17.md` §11).

**Gates.** `RUST_MIN_STACK=16777216 cargo nextest run --profile ci` (the
Windows stack size for the HD fallback test): 4171 tests passed, 29 skipped;
`cargo fmt --all -- --check` and the workspace `cargo clippy` gate green;
changed-file locks (comments, UTF-8/BOM/mojibake, test placement, file sizes)
green; the QA scenario bank passes (including the `production` spawn-cell
timing and `save-load` 29-unit baseline), and all 20 golden pairs report
**0 drift**.

## 2026-12-19 — attack delivery logistics: drive + bridge / air transport / sea transport

Implemented per [logistics-transports.md](logistics-transports.md) §3.2 items 1–4
(the structural `TransporterMap` parity of item 5 stays open):

- **Delivery cost model** (`ai/tasks/move_tasks/delivery.rs`): the water crossing
  is costed for three modes with `score = production turns × raw consumption
  rate + travel turns` (`production::total_cost` of the producing builder; an
  owned transport or factory amortizes its build cost to zero). Bridge = per-cell
  `BRIDGE` raw + engineer travel; air = `AIRPLT`/`AIRTRANS` + ferry; sea =
  `SHIPYARD`/`SEATRANS` (or the light plant/APC for infantry) + ferry. The chosen
  mode replaces the raw `block_count` threshold and carries the missing factory.
- **Bridge fallback**: the bridge mode issues one `TaskCreateBuilding(Bridge)`
  per crossing cell (deduplicated, attached to the team's construction manager
  when one exists); `TaskCreateBuilding` keeps a bridge's exact site like a
  connector.
- **Air transport and factories**: `is_transporter_type`/`choose_transporter`
  admit `AIRTRANS` (owned aircraft or a standing air plant); the APC is also
  considered when the team owns a light plant. The plan requests the missing
  `Shipyard`/`AirUnitsPlant` through the construction manager
  (`build::request_delivery_factory` → `TaskManageBuildings::CreateBuilding`).
- **Proactive pool**: `TaskAssistMove::BeginTurn` ports the oracle formulas —
  `AIRTRANS` while `count < (land_units + 10) / 20`, `APC` while
  `count < (infantry + commandos + 8) / 10`.
- **Tests**: `delivery_tests` — narrow bridge vs wide sea vs owned air, the
  missing air plant, and bridge-order deduplication; `tests/ai_logistics.rs` —
  a sea delivery plans the shipyard, the assist-move pool orders an `AIRTRANS`,
  an attack move issues bridge construction, a move without an engineer requests
  a sea transport.
- **CRC / pins**: the six `phase5_ai_determinism` scenarios pass **without a
  re-pin**; `p7` unchanged. The `max_app` SAVE1 five-tick pin moved only the AI
  state: `state_digest` `0x5670` → `0x9B4D`, snapshot 790035 → 790089 bytes
  (packet-45 checksum `0x408A` and replay digest `0x317D` stay). Cause: the
  first computer `BeginTurn` now keeps the proactive pool (orders `AIRTRANS`/`APC`);
  A/B triage with only that handler disabled restores the old digest (recorded at
  the pin and in `qa/plans/golden-triage.md` 2026-12-19).
- **Observation**: same 100-round run, seed `20261217`, Average — identical to
  §12 (`docs/qa/ai-vs-ai-observation-2026-12-17.md` §13): 100/100 rounds, final
  units 18/15, accepted orders 216/129, no rejections/timeouts/fallbacks/failures.
  The harness drives the reference tree, which this task does not change.
- **Gates**: `RUST_MIN_STACK=16777216 cargo nextest run --profile ci` — 4186
  passed (1 flaky retried) and 29 skipped; `cargo fmt --check` and the workspace
  `cargo clippy` gate green; changed-file locks green; the 26 stage-3 QA
  scenarios pass and all 20 CI golden sets report **0 drift** (no PNG re-pinned).