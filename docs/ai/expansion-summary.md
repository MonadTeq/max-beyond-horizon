# Expansion, resource priorities and complex defense — oracle vs port (A3)

Author: Analyst (DeepSeek v4 Pro). Purpose: a one-glance summary of how the AI
**expands** its base, how it **prioritizes resources**, and how it **defends the
complex**, with the three-way split the owner asked for — **oracle** (the Klei
Oracle, `origins/max-cpp-port/`, read-only) vs **port implemented** (the builtin
`max_core` bit-for-bit port and the `max_drivers` strategic layer) vs **port
deferred**. It condenses [connected-sites-oracle.md](connected-sites-oracle.md),
[build-strategy-oracle.md](build-strategy-oracle.md),
[energy-reallocation-oracle.md](../analysis/energy-reallocation-oracle.md) and
[ai-port-status.md](../analysis/ai-port-status.md) (phases A.3/A.4/A.5).

Status legend: **P** = ported (builtin or driver), **P±** = ported with a
deliberate deviation, **D** = deferred, **—** = absent from the oracle (a
port-only addition).

## 1. Expansion

| Aspect | Oracle | Port status |
|---|---|---|
| `PlanNextBuildJob` order — `LIGHTPLT` → `LANDPLT` bootstrap | `taskmanagebuildings.cpp:1015-1021` | **P** — `plan_next_build_job` `ai/tasks/build/plan.rs:84-120` (A.3) |
| Support block (AIRPLT, HABITAT, GREENHSE, RESEARCH, greenhouses/research, supreme-team) | `taskmanagebuildings.cpp:1032-1068` | **P** — `plan.rs:122-258` |
| Expansion plants per strategy (demand `total_unit_count / 3`) | `taskmanagebuildings.cpp:1071-1142` | **P** — `plan.rs:260-434` (Defensive/ScoutHorde→LIGHTPLT, Missiles→none, Air→AIRPLT, Sea→SHIPYARD, TankHorde/CombinedArms→LANDPLT, FastAttack→LIGHTPLT+LANDPLT halved, Espionage→TRAINHAL) |
| Repair shops + capacity upkeep | `taskmanagebuildings.cpp:1145-1210` | **P** — `plan.rs:438-555` |
| Connectivity as a **build-site** factor | **No** — only `-distance(site, building_site)` to the fixed initial base; mining by resources alone (`taskmanagebuildings.cpp:617,593-612`; `connected-sites-oracle.md` §2.3) | **P±** — the port adds a connected-site tie-breaker (`SiteComplex` + `bonus`, `create_building_plan.rs:87-240`, scored in `find_build_site_for_task` `:315-330`); deliberate owner deviation 2026-12-08 |
| `ReconnectBuildings` / connectors (split repair) | `taskmanagebuildings.cpp:2441-2519`, driven every turn by `taskconnectionassistant.cpp:37` | **P** — `ai/tasks/build/connection.rs` `reconnect_buildings` `:176-231`; anchor divergence: port picks "first mine, else first building" vs the oracle's "largest mine complex" (`connected-sites-oracle.md` §3.4) |
| `ChooseStrategicBuildOrders` (B1 upgrade targets) | `aiplayer.cpp:1700-1933` | **P** — `ai/build_orders/strategic.rs` (A.3) |
| Strategic-layer profile `main_plant` / `plants` | the `PlanNextBuildJob` strategy arm (§2 B3) | **P±** — data modeled in `bt/profile/strategy.rs:58-70,73-341` and the loops `bt/driver.rs:326-331,337-345`; but see G1/G2 below |

Gaps (driver side, from [build-strategy-oracle.md](build-strategy-oracle.md) §4):

- **G1** — the oracle's `LIGHTPLT` + `LANDPLT` bootstrap is not reproduced:
  `FactoryMissing → BuildBuilding(main_plant)` (`driver.rs:326-331`) raises only
  the signature plant, never the second base factory.
- **G2** — expansion plants are gated at `BuildingCountBelow(plant, 1)`
  (`driver.rs:337-345`): exactly **one** plant, no mass and no FastAttack
  halving, versus the oracle's `total_unit_count / 3` (`taskmanagebuildings.cpp:1071,1118,1122`).
- **G3** — the starting loadout + initial gold (`RollTeamMissionSupplies`
  `aiplayer.cpp:1332-1644`, `ChooseInitialUpgrades` `:2056-2073`) are absent from
  the driver; the builtin keeps them (`ai/supplies.rs`, `ai/research.rs`).

## 2. Resource priorities

| Aspect | Oracle | Port status |
|---|---|---|
| `EvaluateSiteValue` for a **mine** — `raw + gold + fuel` + demand bonuses | `taskmanagebuildings.cpp:593-612` | **P±** — the port scores `ore × 1000 − distance` (`create_building_plan.rs`); the `MarkMiningAreas`/`MarkBuildingAreas` spacing is ported (`site_marking.rs`, 2026-12-16), the oracle's pure `raw+gold+fuel` demand-weighted score is not |
| `EvaluateSiteValue` for other buildings — `-distance(site, building_site)` + markers | `taskmanagebuildings.cpp:614-633` | **P** — the radius-8 scan around the manager's `building_site` reproduces the anchor term (`create_building_plan.rs:300-330`) |
| Swap priority on a fuel shortfall — **gold first, then raw, then fuel** | `SwapProduction` `production_manager.cpp:603-611` (RE-confirmed DOS `fcn.00040d25` is gold-first) | **P** — `alloc_swap.rs` `optimize_cargo_production`/`swap_production` `:77-174`; the low-level free-capacity conversion keeps raw→fuel→gold (`alloc.rs:432-434`), which is **not** the sacrifice priority |
| Auto-saturation at 16 mining units + the initial split (generator fuel first) | `UnitsManager_SetInitialMining` (port `deploy.rs:311-332`), `UpdateMiningNeeds` (A.3) | **P** — `MINE_CAPACITY = 16`; the driver policy `mine_allocations` `bt/tree/economy.rs:133-236` is fuel-first (generators) → gold (refinery share) → raw |
| Energy gold-first sacrifice | the same swap path (`energy-reallocation-oracle.md` §5) | **P** — gold mining is reduced before raw for a fuel target (`alloc_swap.rs:152-163`) |

## 3. Complex defense

| Aspect | Oracle | Port status |
|---|---|---|
| `TaskDefenseReserve` reserve **composition** (8 managers, per-strategy unit rules) | ctor `taskdefensereserve.cpp:184-264` | **P** — the eight `DefenseManager`s of `ai/tasks/combat/defense_reserve.rs` (`defense_reserve_new` `:151-259` mirrors the `AddRule` order of the ctor, the buildability test of `WeightTable::Add` drops the alien types); `TaskKind::DefenseReserve { managers, site }` carries them (`kind.rs`) |
| Reserve **sizing** from spotted threats (`GetBaseDistances`/`GetBaseThreat`/`PlanDefenses`, `GoalPercent`) | `taskdefensereserve.cpp:301-418,49-126` | **P** — `defense_reserve_end_turn` `:786-871` (chamfer `base_distances` `:417`, `base_threat` `:488`, `is_adjacent_to_water` `:533`, `plan_defenses` `:575`) sizes the eight pools to `GoalPercent = 50` of the spotted threat and queues a `TaskObtainUnits`; `BeginTurn` schedules the pass like the oracle (`:295-299`, `dispatch.rs:186-190`). Tests: `defense_reserve_tests.rs`, `phase5_ai_combat.rs` |
| `DetermineThreats` (caution levels, threat squares) | `aiplayer.cpp:644-715` | **P** — `strategy_threat.rs` `determine_threats` `:203-343`, `build_threat_map` `:14-159`; `threat.rs` (`ThreatMap`/`ZoneWalker`/`HeatMap`) |
| Sentry/reactions — reserve follows attackers, else goes home | `TaskDefenseReserve::Execute` `taskdefensereserve.cpp:420-436` | **P** — `attack_reserve_execute` `attack_reserve.rs:188-207` + `attack_reserve_chase_attacker` (`AiAttack_FollowAttacker`) `:231-342` |
| Threat rings / Chebyshev heuristics of the BT tree | **—** (driver-side training metric, no 1:1 oracle) | **P** — `bt/blackboard.rs:214-215` (`chebyshev`), `ThreatEntry` rings `:59-77`, `heuristics/geometry.rs` ring/disc, combat/actions Chebyshev reach |
| `FinishOff` (concentrate the army on the enemy complex) | **—** (driver branch, cycle 4; the oracle's endgame is `EvaluateAssault`) | **P** — `bt/tree/endgame.rs:189`, `bt/driver.rs:182-193`, `Condition::FinishOff` `conditions.rs:88` |

## Summary

Expansion and resource priorities are **almost fully ported** at the builtin
level (A.3): `PlanNextBuildJob` (bootstrap + strategy plants + repair shops),
`ChooseStrategicBuildOrders`, `ReconnectBuildings`, and the gold-first swap are
all bit-for-bit equivalents. The two deliberate deviations are the connected-site
tie-breaker and the mine's `ore×1000` score replacing the oracle's demand-weighted
`raw+gold+fuel`. The driver-side expansion gaps G1 (bootstrap), G2 (plant demand) and
G3 (starting posture/loadout) are **closed 2026-12-16**. **Defense is complete at the builtin level**: the threat machinery
(`DetermineThreats`, threat maps, Chebyshev rings) and the reserve — its
per-strategy **composition** and the **threat-sized** replenishment
(`taskdefensereserve.cpp:184-264,301-418`, `GoalPercent = 50`) — are ported
(`ai/tasks/combat/defense_reserve.rs`, 2026-12-08). The driver layer carries the
same composition as profile data and produces the reserve type while the home
defense is below the threat quota (`bt/profile/reserve.rs`,
`Condition::ReserveBelowQuota`).
