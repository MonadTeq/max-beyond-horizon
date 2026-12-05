# Training base for the scripted AI: game practices, original strategies, Chebyshev heuristics, harness

Source for the Developer (v4 Flash). Prepared by the Analyst (2026-12-02).

**Purpose.** Material for «training» the scripted AI (the decision tree) on
basic game practices. The tree works on the **Chebyshev metric** (the chessboard
metric): all the estimates proposed in §3 use only rings
max(|dx|, |dy|). The `file:line` references point to the current repository
state; `game-client/…` is the port (max_core and the drivers), `origins/max-cpp-port/…` is
the Klei Oracle.

**Canonical base:** [`PLAN.md`](../../PLAN.md) §1.2.1,
[`domain-map.md`](../../domain-map.md), [`glossary.md`](../../glossary.md),
[`analysis/ai-port-status.md`](../analysis/ai-port-status.md),
[`architecture/ai-plugin-design.md`](../architecture/ai-plugin-design.md).

**Terminology.** Unit names are the DSL (`UnitType`) from domain-map.md; at the
first mention the original C++ token is given in parentheses. Resources — per
the glossary: raw (materials), fuel, gold (ore), power (energy), workers,
credits (treasury credits).

**Confidence level.** The facts about the built-in AI are the 1:1 port of
phases A.1–A.6 (`ai-port-status.md:14-28`, `:343-365`). The places where the
port deliberately deviates from the oracle are marked «port deviation». The
constant weights proposed in §3 are **tree data, not canon** (an analogue of the
demo tree's weights, see §3.1).

---

## 1. Basic game practices (per the oracle and the port)

### 1.1 Economy: the «mining station → power → plant» chain

The rates have a single source, `victory.rs` (the port of `cargo.cpp`):

| Resource | Producer | Consumer | Rate |
|---|---|---|---|
| raw | mining station (`MININGST`) by allocation | plants 3/turn (speed ×1), builders 2/turn, `TRAINHAL` 1/turn | `game-client/crates/max_core/src/victory.rs:582-598` |
| fuel | mining station by allocation | `POWERSTN` 6/turn, `POWGEN` 2/turn | `victory.rs:601-607` |
| gold | mining station by allocation | `COMMTWR` 5/turn → credits | `victory.rs:637-641` |
| power | `POWERSTN` +6, `POWGEN` +1 | every plant/`RESEARCH`/`GREENHSE`/`COMMTWR`/`MININGST` −1 | `victory.rs:610-625` |
| workers | `HABITAT` +3 | `TRAINHAL`/`GREENHSE`/`RESEARCH` −1 | `victory.rs:628-634` |

**Practice rules** (what the tree must be able to do):

1. **The mining station comes first.** Without `MININGST` there is no raw, no
   fuel and no gold. `UnitsManager_SetInitialMining` gives a freshly built
   mining station its initial allocation and `POWER_ON`
   (`ai-port-status.md:453-461`). A mining station's allocation is the
   raw/fuel/gold triple (`total_mining`, the AI's planning cap is 16 per
   station), and extraction follows it every turn.
2. **Power is the bottleneck.** The economy switches stations on by the formula
   «stations = (demand + 3) / 6» (the first planning stage, port
   `game-client/crates/max_core/src/power.rs:420-458`): with a demand below 3 no
   `POWERSTN` is switched on, and the base is carried by generators (`POWGEN`:
   2 fuel → 1 power) or by nothing. One research center + a mining station
   (demand 2) are served by three generators
   (`game-client/crates/max_core/tests/support/phase5.rs:278-286`).
   Without a positive fuel balance the generators do not start at all.
3. **A plant pays from the complex.** `TaskCreateUnit::WaitForMaterials` is the
   threshold of 10 raw units in the plant's complex
   (`game-client/crates/max_core/src/ai/tasks/create.rs:156-167`);
   the AI's production roll additionally requires raw > 10 and fuel > 10
   (`game-client/crates/max_core/src/ai/tasks/build.rs:1101-1108`).
4. **A builder pays from its own cargo.** `CheckMaterials`: the builder's cargo
   must cover the whole construction — `turns_to_build × the builder's rate`
   (constructor: 2/turn) (`create.rs:126-147`); when short —
   `TaskGetMaterials` from a storage/truck (`ai-port-status.md:490-499`,
   `:531-535`).
5. **The economy is settled at the start of the team's turn** in the oracle's
   order: extraction and distribution → raw charged to mobile builders → payment
   by a plant from the already accrued stock → construction progress
   (`ai-port-status.md:438-451`; port: `game-client/crates/max_core/src/game.rs:2926`,
   `:2989`). A complex's storage is recomputed from its composition
   (`Access_UpdateResourcesTotal`); a manual write to the `Complex` field does
   not survive a turn (`ai-port-status.md:570-573`).

### 1.2 Complexes, storage and allocation

- The buildings of one base must join one complex; the connectors
  (`TaskConnectionAssistant`) are not yet implemented in the port (an AccessMap
  layout is needed, P7) —
  `game-client/crates/max_core/src/ai/tasks/build.rs:1662-1679`.
- Storage: `ADUMP` (raw), `FDUMP` (fuel), `GOLDSM` (gold) — `domain-map.md:28-30`.
  The AI adds storage when the mining station fills the existing one
  (`build.rs:1404-1477`, the end of the base manager's turn).
- Overflow of a mining station without storage means lost extraction: the
  practice «a mining station with no storage nearby» is bad.
- Allocation: each type has its own extraction limit from the cell's resources
  (`raw_mining_max`/`fuel_mining_max`/`gold_mining_max`); the AI's demand
  (`UpdateMiningNeeds`) derives the deficit from the consumption rates and the
  `capacity_limit = 16` per mining station (`build.rs:863-1016`).

### 1.3 Reconnaissance

- **The surveyor** (`SURVEYOR`, DSL `Surveyor`) marks up the cell resources:
  when coverage is added it scans the 3×3 square around itself and sets the
  team's visibility bit in `ResourceMapEntry` (`survey_area`,
  `game-client/crates/max_core/src/ai/threat.rs:747-784`).
  `MINELAYR`/`SEAMNLYR`/`COMMANDO` also mark up, but only the surveyor sets the
  resource bit.
- **Scanning** is a circle of radius `ATTRIB_SCAN` in cells
  (`Access_IsWithinScanRange`, `origins/max-cpp-port/src/access.cpp:353-360`); the
  traversal area is the ±scan square
  (`game-client/crates/max_core/src/ai/threat.rs:955-989`). Only units not in
  `ORDER_IDLE`, with the `SELECTABLE` flag, scan (`scan_radius`,
  `threat.rs:439-473`). The scanners: `SCANNER`, `AWAC`, `RADAR`,
  `FASTBOAT` (Escort), `SUBMARNE`, the scouts.
- **Stealth.** The thermal map has three layers: complete, sea (only `CORVETTE`
  raises it), land (only `COMMANDO`/`INFANTRY`)
  (`threat.rs:177-366`). A submarine under water is not visible without the sea
  layer; a commando is not visible without the land layer (`threat.rs:541-612`).
- **AI practice.** `TaskExplore` requests SCOUT, AWAC, FASTBOAT, SUBMARNE
  (COMMANDO — expert only) and leads them into unexplored cells
  (`ai-port-status.md:255-277`); `TaskSurvey` traverses unknown resources;
  the attack recon unit is `UpdateReconUnit` (`ai-port-status.md:136-144`).
  `CheckReconnaissanceNeeds`: a recon type is ordered when the detected armed
  enemies shoot farther than its scan
  (`game-client/crates/max_core/src/ai/build_orders.rs:322-377`).
- **Radar.** `TaskRadarAssistant` places `RADAR` if there is no radar and the
  mission still lasts long enough (`build.rs:1616-1659`; the full
  `EvaluateNeedForRadar` is not implemented in the port — a port deviation,
  `ai-port-status.md:91`).

### 1.4 Expansion: where to place bases and mining stations

**Choosing the continent and the landing point** (`SelectStrategy` + `Continent`):

- continents are 8-connected flood fills of land (`land_continents`,
  `game-client/crates/max_core/src/ai/strategy.rs:2957-3038`); a continent with a
  flat 4×4 site is viable (`strategy.rs:2705-2720`, `:2801-2829`);
- the landing point is no closer than `proximity_range + 4` (by default 14+4=18)
  to the enemies' start points **on both axes** (a Chebyshev square,
  `strategy.rs:2723-2751`, `:2794`);
- continent isolation is a cost-bounded traversal (orthogonal 4, diagonal 6,
  cap 24) to foreign land (`strategy.rs:2831-2910`);
- the strategy dictates the continent filter (§2.1), including the distance from
  the map center (`strategy.rs:1102-1134`); the point itself is an equiprobable
  flat 4×4 site of the chosen continent (`strategy.rs:1136-1157`, `:2914-2945`).

**A site for a building** (`find_build_site_for_task`):

- the candidate: the whole site (1×1 or 2×2) is passable and not occupied by
  units/foreign construction plans
  (`game-client/crates/max_core/src/ai/tasks/create.rs:281-311`, `:340-411`);
- the search is a square of radius 8 around the desired point; **for a mining
  station** the site's value = the sum of resources in the 4×4 window
  (x−1..x+2, y−1..y+2), then proximity (in the port, the squared distance)
  (`create.rs:368-411`); in C++ it is a volume search over the reconnaissance
  resources (a port deviation, `create.rs:336-339`);
- a mining station must stand on ore/fuel/gold: with no resource in the window
  a mining station yields nothing.

**Base growth practice** (see §1.6): plants, housing/eco-spheres/research,
repair depots, then the strategic expansion of plants; defense —
`TaskDefenseAssistant` (a turret; in the port the site layout is not
implemented — `build.rs:1682-1699`), the defensive reserve
`TaskDefenseReserve` (`ai-port-status.md:127-135`), minefields by
`minefield_density` (§2.1).

### 1.5 Combat

**Ranges and visibility.**

- The firing range is a circle of radius `ATTRIB_RANGE` in cells
  (`Access_IsWithinAttackRange`, `game-client/crates/max_core/src/access.rs:638-684`):
  for submarines/corvettes it is additionally checked that the line of fire does
  not cross land (`access.rs:648-683`).
- `ATTRIB_ATTACK_RADIUS` is the damage radius around the impact point; when
  estimating a threat the AI adds it to the range (`strategy.rs:2278-2279`).
- The target must be visible to the team (`visible_to_team`), otherwise there is
  no shot (`game-client/crates/max_core/src/combat.rs:704-706`).

**Return fire and sentry** (`UnitsManager_ShouldAttack`, port
`combat.rs:683-754`; the shot — `CheckReaction`, `combat.rs:758-779`):

- anti-air units (`ANTIAIR`/`MOBILEAA`/`FASTBOAT`) answer only air targets;
- `ORDER_IDLE`/`DISABLE`/explosion — no fire; a stealthy attacker
  (`COMMANDO`/`SUBMARNE`) not visible to the victim does not fire;
- a computer team considers everyone an enemy; in Turn Based and in
  `ORDER_SENTRY` fire opens always; in real time return fire is only against a
  unit with shots whose range reaches at least one unit of the team
  (`combat.rs:719-753`);
- sentry is «watch duty»: the unit stands and reacts with fire to a target that
  enters the radius (`process_order_sentry`,
  `game-client/crates/max_core/src/unit_order.rs:3826`).

**AI offensive (port A.4).**

- the reserve `TaskAttackReserve` accumulates armed units and hands them to
  attacks (`ai-port-status.md:127-135`); the limit of attack tasks is 3 to 8 by
  the team's military value (step 600, `strategy.rs:664-716`);
- `TaskAttack` is the state machine WAIT → GATHER_FORCES → ADVANCE →
  NORMAL_SEARCH → ATTACK (`game-client/crates/max_core/src/ai/tasks/mod.rs:62-79`,
  the transitions — `game-client/crates/max_core/src/ai/tasks/combat.rs:1490-1654`):
  readiness is computed from the total projected damage against the targets'
  `required_damage`; «the attack zone is reached» in the port means the leader
  is within firing range (a port deviation, `ai-port-status.md:164-169`);
- `TaskKillUnit` per target: the damage required = the target's hits (or 1 for
  an unarmed one), the margin is `hits × 5/4` plus the defenders' fire
  (`combat.rs:305-356`); units are recruited by
  `GetExtendedWeightTable(target, 0x01)` (`combat.rs:358-371`);
- caution: `Ai_IsDangerousLocation` — a cell is dangerous if the damage map in
  it is ≥ the unit's hits (`game-client/crates/max_core/src/ai/mod.rs:672-691`);
  retreat is `TaskRetreat` to a safe cell (`combat.rs:2907-3000`);
- sabotage: a commando from a cell next to an electronic unit (the chance is by
  `max_percent`, steal/disable)
  (`game-client/crates/max_core/src/ai/attack.rs:127-153`, `:606-741`).

**Target value** — §2.3.

### 1.6 Production: what to build early and mid-game

The AI's planning order (`PlanNextBuildJob` + `CheckNeeds`/the assistants,
`game-client/crates/max_core/src/ai/tasks/build.rs:358-1053`):

1. **The first Light Vehicle Plant** (`LIGHTPLT`) — always first
   (`build.rs:365-382`).
2. **The second is the Heavy Vehicle Plant** (`LANDPLT`) (`build.rs:384-401`).
3. **The support block** (once both plants exist): `AIRPLT`, `HABITAT`,
   `GREENHSE`, `RESEARCH` — one each (`build.rs:404-482`).
4. **Eco-sphere proportions** (after `AIRPLT` is built): demand =
   `greenhouse_ratio × plant_count / 10` (the ratio values — §2.1); the demand
   for `RESEARCH` = the number of `GREENHSE`; the team with the highest points
   builds more eco-spheres than all the others (`build.rs:484-538`).
5. **The strategic expansion of plants** by strategy (§2.1,
   `build.rs:543-716`), demand = a third of the total plant count.
6. **Repair depots** for each plant type (`DEPOT`/`HANGAR`/`DOCK`/
   `BARRACKS`) and their capacity: one depot per `capacity × 2` customers
   (`build.rs:719-837`).
7. **Mining stations by deficit** (`UpdateMiningNeeds` →
   `TaskCreateBuilding(MININGST)`; the priority is lower if a mining station
   already exists — `build.rs:1023-1053`), storage at the end of the turn,
   `COMMTWR` with a positive gold balance (`build.rs:1005-1013`).
8. **Assistants**: `CheckPower` — stations under power deficit and low air
   storage (`total_storage < 50`; the demand by the §1.1 formula), generators
   when the demand exceeds the generation (`build.rs:1234-1333`);
   `CheckWorkers` — `HABITAT` by the consumption cap/3
   (`build.rs:1186-1231`); `TaskRadarAssistant` — radar (§1.3).

**Unit production** (`plan_unit_production`, `build.rs:1069-1149`):
a free plant with the complex's stock raw>10 and fuel>10 rolls
`GetFilteredWeightTable(INVALID_ID, 0x03)` → `RollUnitType` → `TaskObtainUnits`
of one type. The table's composition and the strategy multipliers — §2.2.
With no detected enemy a Heavy Vehicle Plant may have no candidates —
production does not start (`ai-port-status.md:559-564`).

**Mission start supplies** (`RollTeamMissionSupplies`) are not implemented in
the port (`ai-port-status.md:25`); the starting deposit burns up on landing and
does not take part in the economy (`ai-port-status.md:848-908`).

### 1.7 Research and upgrades

- **Topic selection** (`DetermineResearchProjects`): the team's fastest topic by
  `turns_to_complete` with corrections: RANGE /2, SHOTS ×(5 − level%5), SPEED ×2;
  the start is ATTACK without corrections, COST is not considered
  (`game-client/crates/max_core/src/ai/research.rs:58-132`). Every switched-on
  `RESEARCH` is moved to the chosen topic.
- **Upgrade selection** (`ChooseUpgrade`): the cheapest of the strategic
  orders; a generic order wins only if it is twice as cheap, after the first
  replacement — strictly cheaper (`research.rs:140-200`).
- **Purchase**: a loop at the start of the turn while the price ≤ the team's
  treasury (`purchase_upgrades`, `research.rs:255+`; the call order —
  `strategy.rs:1399-1410`). Upgrades are bought with earned gold
  (`ai-port-status.md:848-870`).
- **The upgrade step** follows the attribute's base value (1/2/5/10)
  (`UpgradeUnitType`, `research.rs:216+`).
- **Upgrade orders by strategy** — §2.1 (the strategic lists) and the common
  list (`build_orders.rs:690-784`); the strategic list builds types for the
  strategy, the generic one is a universal priority set
  (MissileLauncher/RANGE, Radar/SCAN, GunTurret/ATTACK…, Scanner/SCAN, Scout/SPEED…).

---

## 2. The original's strategies (`AiStrategy`)

An enumeration of 10 strategies and the behavior of port A.1–A.6. The base
source is `game-client/crates/max_core/src/ai/strategy.rs` (selection, continents,
clans) and `game-client/crates/max_core/src/ai/build_orders.rs` (orders), the
oracle — `origins/max-cpp-port/src/aiplayer.cpp`.

### 2.1 What each strategy does

**The common step scheme** (the same for all):

1. `SelectStrategy`: the strategy weights by the map's geography and the
   difficulty (`strategy.rs:866-1045`) — see the weight table below;
2. the continent filter for the strategy and the distance from the center
   (`strategy.rs:1048-1134`);
3. a continent roll by size and the 4×4 landing point (`strategy.rs:1136-1157`);
4. the clan by strategy (`select_team_clan`, `strategy.rs:1183-1241`): Defensive →
   SevenKnights (6/7) / AxisInc; Missiles → AyersHand; Air → TheChosen;
   Sea → CrimsonPath; ScoutHorde → SacredEight; TankHorde → Musashi;
   FastAttack → SacredEight; CombinedArms → VonGriffin/AyersHand/Musashi;
   Espionage → CrimsonPath / VonGriffin;
5. `greenhouse_ratio` and `minefield_density` (`strategy.rs:1244-1294`);
6. `UpdateWeightTables` — the type multipliers in all 18 tables
   (`game-client/crates/max_core/src/ai/weight_tables.rs:673-724`);
7. `init_tasks` — assistants, reserves, reconnaissance/mine clearing
   (`strategy.rs:1441-1675`);
8. every turn: `BeginTurn` → strategic/generic orders → upgrade purchase
   → research → reminders (`strategy.rs:1301-1438`); construction and units —
   by the base manager (§1.6).

**Selection weights** (`strategy.rs:942-974`; `count` — the number of viable
continents, `close` — in close proximity to each other, `isolated` —
isolated):

| Strategy | Weight | Conditions |
|---|---|---|
| Missiles | count | always |
| Defensive | count | Apprentice+; on Average+ (if TankHorde is not forced) — another +count |
| ScoutHorde | 1 (if there are isolated ones) otherwise count | Average+ and TankHorde weight = 0; ×2 on Master, another ×2 on God |
| Air | 2 × close | always |
| Sea | 2 × isolated | always |
| FastAttack | count − close | always |
| CombinedArms | 2 × (count − close) | always |
| Espionage | count | Expert+ |
| TankHorde | 1/6/12/24 | the largest continent ≥ 80 cells and exactly one viable (Average/Expert/Master/God) |

The choice: the forced `menu_team_strategy_setting` applies only with a
non-zero weight; otherwise one weighted RNG roll, excluding the strategies
already taken by other computer teams (`strategy.rs:978-1044`). Under
`Random` the strategy is derived from the clan: TheChosen→Air, CrimsonPath→Sea,
AyersHand→Missiles, SacredEight→FastAttack, SevenKnights→Defensive, the rest→
CombinedArms (`strategy.rs:1452-1461`).

**Behaviour by strategy** (plants/orders/mines):

- **Defensive** — lands far from the map center (`strategy.rs:1102-1118`);
  clan SevenKnights; ratio 7–12, more mines than anyone (0–144,
  `strategy.rs:1271-1275`); weights: GunTurret ×3, MissileLauncher ×3, AntiAir
  ×3 (`weight_tables.rs:675-679`); orders: MissileLauncher/RANGE+ATTACK,
  Radar/SCAN, GunTurret/all attributes, AntiAir/ROUNDS+RANGE+ATTACK
  (`build_orders.rs:505-522`); expansion — only LIGHTPLT (`build.rs:543-555`).
- **Missiles** — clan AyersHand; ratio 4–7; mines in 25 % of cases (0–48);
  weights MissileCrawler ×5, MissileCruiser ×5; orders: MissileCrawler/RANGE+
  ATTACK+SPEED, Scanner/SCAN+SPEED, MissileCruiser/RANGE+ATTACK+SPEED,
  Escort/SCAN+SPEED (`build_orders.rs:524-543`); it builds no plant expansions
  (`build.rs:557`).
- **Air** — continents in close proximity, landing far from the center;
  clan TheChosen (Air); ratio 7–12; mines in 50 % of cases (0–48);
  weights Fighter ×5, Bomber ×5; orders: Fighter/ATTACK+RANGE+ROUNDS+HITS+ARMOR,
  AWAC/SCAN, Bomber/ATTACK+ROUNDS+HITS+ARMOR (`build_orders.rs:545-562`);
  AIRPLT expansion (`build.rs:559-588`).
- **Sea** — isolated continents only, landing far from the center;
  clan CrimsonPath; ratio 7–12; mines in 50 % of cases (0–48); weights ×2:
  Escort, Corvette, Submarine, Gunboat, MissileCruiser; orders:
  Gunboat/ATTACK+ARMOR+HITS+ROUNDS, MissileCruiser/RANGE+ATTACK, Submarine/
  ATTACK+SCAN, Escort/all, Corvette/ATTACK+ROUNDS+SPEED+SCAN
  (`build_orders.rs:564-590`); SHIPYARD expansion (`build.rs:590-619`).
- **ScoutHorde** — landing near the map center (`strategy.rs:1121-1134`);
  clan SacredEight; ratio 5, no mines; weights: +Scout into the tables and
  Scout ×10; orders: Scout/ATTACK+ARMOR+HITS+SPEED (`build_orders.rs:592-597`);
  LIGHTPLT expansion (`build.rs:621-632`).
- **TankHorde** — forced by one large landmass; clan Musashi; ratio 5, no
  mines; weights Tank ×10; orders: Scout/SPEED, Tank/ATTACK+ROUNDS+HITS+
  ARMOR+SPEED+RANGE (`build_orders.rs:599-611`); LANDPLT expansion
  (`build.rs:634-645`).
- **FastAttack** — continents not in close proximity; clan SacredEight;
  ratio 4–7; mines 25 % (0–48); weights: AssaultGun ×3, Bomber ×2, MobileAntiAir
  ×2, Corvette ×2, Escort ×2; orders: Scout/SCAN, AssaultGun/ATTACK+ROUNDS+
  RANGE+SPEED, MobileAntiAir/*, Bomber/ATTACK, Escort/*, Corvette/*
  (`build_orders.rs:613-645`); LIGHTPLT and LANDPLT expansion (the demand is
  halved, `build.rs:647-669`).
- **CombinedArms** — continents not in close proximity; the clan is random out
  of VonGriffin/AyersHand/Musashi; ratio 4–7; mines 25 %; weights Tank ×5,
  MissileCrawler ×5; orders: MissileCrawler/RANGE, Tank/ATTACK+ARMOR+HITS,
  Scanner/SCAN+SPEED, MissileCrawler/ATTACK+SPEED, Tank/ROUNDS+SPEED
  (`build_orders.rs:647-664`); LANDPLT expansion (`build.rs:671-682`).
- **Espionage** — landing far from the center; clan CrimsonPath / VonGriffin;
  ratio 4–7; mines 25 %; weights: Submarine ×4, Infiltrator ×4, MissileCrawler
  ×2, MissileCruiser ×2; orders: Infiltrator/SCAN+SPEED, MissileCrawler/RANGE,
  Submarine/ATTACK+SCAN, Scanner/SCAN, AWAC/SCAN, MissileCruiser/RANGE,
  APC/SPEED (`build_orders.rs:666-684`); TRAINHAL expansion
  (`build.rs:684-713`).
- **Random** — until the first turn there is no strategy (the tables have no
  multipliers, `weight_tables.rs:722`); in `init_tasks` the strategy is derived
  from the clan (`strategy.rs:1452-1461`).

### 2.2 Weight tables (port phases A.1–A.6)

The 18 tables of `AiPlayer` (`aiplayer.hpp:93-110`; the port —
`strategy.rs:200-234`, the filling — `weight_tables.rs:54-666`). The tables
are mapped to task classes and target types: ground_defense, scout, tanks,
assault_guns, missile_launcher, air_defense, aircrafts, bomber, «9», fastboat,
corvette, submarine, battleships, missileboat, support_ships, commando,
infantry, generic.

Key mechanisms:

- **`RollUnitType`** — one RNG roll `generate(total_weight)`, a walk in
  insertion order (`game-client/crates/max_core/src/ai/weight.rs:141-162`);
- **`RebuildWeightTables(type, factor)`** — multiplying a type's weight in all
  18 tables (`weight_tables.rs:728-748`); the strategy multipliers — the §2.1
  table;
- **`GetWeightTable(INVALID_ID)`** (production) — a composition: air defense +
  bomber + submarine + (expert) commando + the tables of all detected types;
  unknown types — generic (`build_orders.rs:75-142`);
- **`GetFilteredWeightTable(flags)`** — 0x01 removes `STATIONARY`, 0x02 —
  `REGENERATING_UNIT` (`build_orders.rs:143-173`); plant production uses the
  0x03 flags (`build.rs:1110-1112`);
- **`GetExtendedWeightTable(target, flags)`** — per target: alien+expert →
  COMMANDO only; another alien → the ADUMP table; a stationary target by water
  → +CORVETTE (Average+: +SUBMARNE); the types whose weapon does not reach the
  target's surface are zeroed (`build_orders.rs:198-275`);
- the difficulty threshold (`opponent`): Apprentice/Average/Expert — include
  entries in the tables (`weight_tables.rs:56-58`).

### 2.3 ThreatMap and target value

**The threat map** (`AiPlayer::GetThreatMap`, port `strategy.rs:2081-2226`):

1. **The risk level by unit type** (`ThreatMap::GetRiskLevel`,
   `game-client/crates/max_core/src/ai/threat.rs:1168-1182`): APC — 7, Submarine —
   6, Infiltrator — 5, Surveyor — 2, air — 3, the rest — 1.
2. **Caution levels**: AvoidNextTurnsFire (the fire of this and the following
   turns: reach rings with movement), AvoidAllDamage (fire + march),
   AvoidReactionFire (fire from standstill only), None (`strategy.rs:2288-2404`).
3. **Stationary defense** (`DetermineDefenses`, `strategy.rs:2229-2262`):
   every armed building with shots paints damage −attack×shots in the
   `range − 3` circle (if there is no MOVE_AND_FIRE).
4. **Detected enemies** (`DetermineThreats`, `strategy.rs:2265-2405`):
   rings of radius `range + attack_radius`, for AvoidNextTurnsFire also
   movement rings ((speed+1)×n/(n+1) for the remaining shots); the damage =
   attack × shots, limited by the rounds.
5. **Layers**: damage_potential_map (damage) and shots_map (shots), both i16
   (`threat.rs:1108-1124`); negative values (own defense) are zeroed —
   `NormalizeThreatMap` (`strategy.rs:2492-2499`); the air map is summed with
   the ground one (`strategy.rs:2142-2147`, `:2485-2489`).
6. **The visibility mask** by the opponents' thermal maps: the layer depends on
   the risk level (sea — stealth_sea, land stealthy — stealth_land, water —
   a special case, otherwise — complete) (`strategy.rs:2149-2186`).
7. **Mines**: the density of the own `mine_map` is added to the damage, +1 shot
   per cell; detected enemy mines — pointwise attack/+1 (`strategy.rs:2188-2223`).
8. **Armor**: `ThreatMap::Update(armor)` recomputes the damage as
   damage + shots × (armor map − unit armor) (`threat.rs:1211-1223`); the cell
   estimate for a unit is `get_damage_potential` (`strategy.rs:2031-2055`).

**Target value** (`ai/attack.rs`):

- **`GetTargetValue`** (`attack.rs:49-74`): an expensive unit (turns > 4) — its
  range (≥10, commando/submarine, turns<8), otherwise 10; a cheap one — its
  scan.
- **`GetTargetWorth`** (`attack.rs:326-346`): (rounds × damage × turns × 7) /
  (hits × 12), clamp 1..7.
- **`GetTargetFlags`** (`attack.rs:360-423`) — priority (less is better):
  an armed target + (attack/8)×8 (attack>35 → +0x38); visible +0x80; alien
  +0x08; a sabotage target +chance/13 and +0x40 to a mobile one; a shot that
  kills the target +0x40 and +0x38 to key buildings; the result = 0xFF − the
  sum.
- **`IsPriorityTarget`** (`attack.rs:349-353`): an opponent's
  `GREENHSE`/`MININGST` — a priority if the enemy's points are higher than
  one's own.
- **Target selection** (`SelectTargetToAttack`, `attack.rs:434-577`): the
  minimum score (flags + cooldown <<7), on a tie — the **lower** return damage
  (damage_potential, if it is ≥ the attacker's hits), then the lower hits;
  mines — only with attack_radius or turns<6.
- **Key facilities** (`IsKeyFacility`, `strategy.rs:575-590`): MININGST,
  GREENHSE, COMMTWR, RESEARCH, LIGHTPLT, LANDPLT, SHIPYARD, AIRPLT, TRAINHAL,
  POWGEN, POWERSTN. A detected key facility/constructing constructor →
  `TaskAttack` (`strategy.rs:481-531`, `:1649-1661`).

---

## 3. Chebyshev: the metric inventory and the formulas for the tree

### 3.1 Where the metric is already Chebyshev (or on its edge)

| Place | What it does | Source |
|---|---|---|
| Sound attenuation `GetDistanceAttenuation` | `min(max(|dx|,|dy|), 112)`, linear 1 − d/112 — a pure Chebyshev metric | `origins/max-cpp-port/src/sound_manager.cpp:853-857`; port `game-client/crates/max_app/src/sfx.rs:343-346` |
| Dangerous landing proximity `Continent::IsDangerousProximity` | «an enemy closer than `r`» = both axes |dx| ≤ r and |dy| ≤ r — a Chebyshev square (r = proximity_range+4, by default 18) | `strategy.rs:2723-2751`, `:2794` |
| Close proximity of continents `IsCloseProximity` | width ≤ 2r and height ≤ 2r — a Chebyshev bounding box | `strategy.rs:2690-2694` |
| The scan traversal area | the ±scan square (a Chebyshev disk), with the filter circle inside | `threat.rs:955-989`; the circle — `origins/max-cpp-port/src/access.cpp:353-360` |
| Resource markup by the surveyor | the 3×3 square — a Chebyshev ring of radius 1 | `threat.rs:747-784` |
| Minefield density when a mine is spotted | a ring of radius 1 around the mine | `strategy.rs:592-608` |
| Recon destination search `find_search_destination` | a cell walk **in Chebyshev-radius order** (rings max(|dx|,|dy|)) | `game-client/crates/max_core/src/ai/tasks/search.rs:266-288`; the C++ spiral — `origins/max-cpp-port/src/tasksearchdestination.cpp:139`, `:204`; a port deviation — `ai-port-status.md:311-314` |
| Movement step `Paths_CalculateStep` | orthogonal — 1, diagonal — 1.5 (a king with a diagonal penalty); a cell = 4 quarter-points | `origins/max-cpp-port/src/paths.cpp:292-329`; `ai-port-status.md:641-645` |
| The driver's demo tree (reference) | `chebyshev()`, `ThreatMap::threat_at/count_at` by radius; the conditions/actions `ThreatNearOwnUnit { radius }`, `RetreatFromThreat { radius, steps }`, `AttackNearestEnemy { max_range }` | `game-client/crates/max_drivers/src/bt/blackboard.rs:99-102`, `:81-96`; `game-client/crates/max_drivers/src/bt/tree.rs:98-131`; the tree — `game-client/crates/max_drivers/src/bt/driver.rs:55-90` |

**A warning to the Developer — where the metric is NOT Chebyshev** (do not
substitute it in the tree):

- `Access_GetApproximateDistance` = 2·max + min — a Euclidean approximation in
  half-cells (`origins/max-cpp-port/src/access.cpp:386-399`, port
  `game-client/crates/max_core/src/access.rs:615-623`);
- the scan and attack radii are Euclidean circles dx²+dy² ≤ r²
  (`access.cpp:353-360`, `:409+`);
- `ZoneWalker`/`CircumferenceWalker` — a traversal of the Euclidean circle
  (`origins/max-cpp-port/src/circumferencewalker.cpp:26-150`, port
  `threat.rs:52-171`); they paint the threat maps and search for attack sites;
- `squared_distance` — everywhere in the proximity comparisons
  (`access.rs:569-573`, `strategy.rs:1704-1736`, `:1896-1917`).

The decision tree builds **its own** estimates (the input is only `PlayerView`,
never the built-in AI's `AiState`; `observer.rs:24-30`,
`ai-plugin-design.md:398-400`). A precedent for a driver's own threat map is the
BT driver: the weights «visible = 1, detected = 2» are declared as driver data,
not canon (`blackboard.rs:33-51`).

### 3.2 Basic definitions

For cells A = (xA, yA), B = (xB, yB):

- **Chebyshev distance**: d∞(A,B) = max(|xA−xB|, |yA−yB|).
- A **ring** R(p, k) = { c : d∞(p, c) = k }; a **disk** D(p, k) = { c : d∞(p, c) ≤ k }.
- **The oracle's march cost** (orthogonal 1, diagonal 1.5, in quarter-points a
  cell = 4): C(A,B) = d∞ + ½·min(|dx|,|dy|) = ½·(|dx| + |dy| + d∞) — «Chebyshev
  with a diagonal surcharge». d∞ is the lower bound on the king's moves, C is
  the estimate with the oracle's surcharge.

### 3.3 Threat rings (combat and retreat)

Input: a list of visible enemies E = { e }, for each — a cell and a weight w(e).

**Enemy weight** (tree data): by default w(e) = 1 (visible) / 2 (detected) — as
in the reference driver (`blackboard.rs:48-51`); the amplification — up to
w(e) = attack(e) × shots(e) (this is how the built-in AI paints a threat,
`strategy.rs:2422`).

**The ring estimate of a cell**:

T(c) = Σ_e w(e) · g(d∞(e, c)), where g(k) = (R(e) − k) / R(e) for k ≤ R(e), otherwise 0;
R(e) = range(e) + attack_radius(e) — the built-in AI's threat radius
(`strategy.rs:2278-2279`); the threat range with movement is R(e) + speed(e)/2
(an analogue of AvoidNextTurnsFire, `strategy.rs:2289-2315`).

**Tree rules** (the thresholds are data, the canonical basis in parentheses):

- a cell is dangerous for a unit u if T(c) ≥ hits(u) (oracle: damage_potential ≥
  hits — `ai/mod.rs:672-691`, `strategy.rs:2031-2055`);
- retreat: from D(u, k_threat) into the cell with the minimum T and the maximum
  d∞(u, the nearest enemy), the step being along the ring (reference:
  `RetreatFromThreat`, radius 3, 3 cells — `driver.rs:85-88`);
- taking a position: among the cells with d∞(u, target) ≤ range(u) choose the
  cell with the minimum T (an analogue of `choose_site_for_attacker`,
  `attack.rs:827-898`);
- the condition «threat is close» for a tree branch: ∃ e: d∞(u, e) ≤ k_threat.

### 3.4 Expansion rings (bases, mining stations, plants)

**The estimate of a cell for a mining station** (the input — the resources
visible to the slot):

E_mine(c) = α·Ore(c) − β·d∞(c, hub) − γ·T(c) − δ·(1 − Flat(c)),
where Ore(c) = Σ of the resources in the 4×4 window (x−1..x+2, y−1..y+2) — the
built-in AI's window (`create.rs:379-389`); hub is the team's center of mass (an
analogue of `team_cluster_coordinates`, `strategy.rs:2607-2636`); Flat(c) = 1 if
the window is land without foreign units (an analogue of `is_flat_site` 4×4 and
`is_valid_building_site`); α, β, γ, δ are tree weights. The candidates are
walked in d∞ rings around the hub or around known ore, radius ≤ 8 (the built-in
AI's search window — `create.rs:368-372`).

**The estimate of a cell for a plant/housing/research**:

E_build(c) = α'·Connectivity(c) − β'·d∞(c, hub) − γ'·T(c), Connectivity — the
share of adjacent ring-1 cells occupied by the own base (a prototype of the
`ConnectionAssistant` connectors, `build.rs:1662-1679`).

**Choosing a continent for a base** (the input — the land map from
`ViewMap.surface`):

- the continent's score: S(cont) = size − κ·d∞(center(cont), map_center), the
  sign of κ by strategy: defensive (Defensive/Air/Sea/Espionage) — κ > 0 (the
  farther from the center the better), ScoutHorde — κ < 0 (closer to the
  center), the rest — κ = 0 (the basis — the built-in AI's filters,
  `strategy.rs:1102-1134`);
- the site's safety: d∞(c, enemy_start) > proximity_range + 4 on each axis (a
  square, `strategy.rs:2723-2751`) — in the tree: a check by d∞ with a margin;
- the landing point is a random flat 4×4 site of the chosen continent (canon
  `strategy.rs:2914-2945`).

### 3.5 Target proximity (target selection and the order)

**The estimate of a target t for a unit u** (combines the built-in AI's value
and Chebyshev proximity):

P(t) = w₁·(0xFF − flags(t)) + w₂·Worth(t) − w₃·d∞(u, t) / Reach(u) − w₄·(hits(t) − Damage(t))/hits(t),

where flags(t)/Worth(t) are port A.4 (§2.3, `attack.rs:326-423`; it is
permissible to use the same data, since they are pure functions of the target's
type/state); Reach(u) = range(u) + attack_radius(u); Damage(t) is the group's
total projected damage against the target (an analogue of
`TaskKillUnit::UpdateDemand` with a 5/4 margin, `combat.rs:305-356`); w₁…w₄ are
tree weights. The built-in AI's rule on a score tie: take the target with the
**lower** return damage (the potential ≥ the attacker's hits), then with the
lower hits (`attack.rs:544-567`) — in the tree these are the w₂/w₄ terms.

**The march estimate**: M(t) = C(u, t) / speed_cells_per_turn(u); with M > 1
the target is «out of turn»: a closing branch (a step onto the ring
d∞(u, t) − speed) or a reserve-waiting branch (an analogue of the state machine
`combat.rs:1490-1654`).

**Order priority** with several targets: order the targets by P(t), assign each
unit group in descending order; the limit of parallel attacks — as with the
built-in AI, 3 to 8 by military value (step 600,
`strategy.rs:664-716`).

### 3.6 Computational techniques (for the Developer)

- compute the ring sums via a ring histogram: S(k) = Σ_{d∞=k} v(c) and the
  prefix Σ_{k≤K} — one pass over the neighborhood instead of repeated ones;
- all ring radii are whole cells; the rings are clipped by the map border (a
  sample — `search.rs:266-288`);
- the tree works from `PlayerView`: in `FogOfWar` the rings are built only from
  visible units/resources, in `Full` (dev) — from all (§4.1); there is no and
  cannot be a separate built-in AI threat map in the tree (§4.2
  `ai-plugin-design.md`).

---

## 4. The training harness: Full observation, a scenario against builtin, metrics

### 4.1 «Sees everything» modes: what to use for what

| Mechanism | What it does | Effect on the simulation | When to use |
|---|---|---|---|
| `Visibility::Full` (the driver's observation) | all units and all resources in `PlayerView` | **none**: `observe` is a pure projection, it does not change `seq`/snapshot/CRC | training and debugging the scripted AI |
| `AiState.all_visible` (`GameManager_AllVisible`) | all units visible to all teams inside the simulation | **yes**: the flag enters the digest (`ai/mod.rs:143-145`) | visibility tests only |
| `--no-fow` / `no_fow=1` | all units are drawn (presentation) | none | manual match inspection (`ai-port-status.md:544-552`) |

**The order of switching Full on** (training): a build with the flag
`dev-unfair-observer` (`game-client/crates/max_core/Cargo.toml:32-37`,
`observer.rs:74-93`); the driver manifest — `Fairness::Unfair`
(`game-client/crates/max_drivers/src/manifest.rs:25-31`, `:77-78`); in a release
build Full is absent and an unfair driver is not installed (gate G5:
`game-client/crates/max_core/tests/observer.rs:146-178`,
`game-client/crates/max_drivers/tests/driver_host.rs:344-365`); in the UI it is
marked with the label «ИИ видит всё» (quoted UI label, RU)
(`ai-plugin-design.md:393-396`).

### 4.2 A scenario against builtin

**The precedent** is the LLM smoke: `App::start_local_game_with_llm_transport`
(`game-client/crates/max_app/src/local.rs:915-921`), a deepseek-flash match against
the built-in AI, 20 turns, `world=5`, `seed=7`, `opponent=1`,
`start_gold=150`, Turn Based, VictoryType::Duration — the analysis in
`build/llm-smoke/gold-report.md:1-7`, `:23-41`. For the scripted tree the same
harness: the tree's slot is `SlotDriver::External` (`driver_slot.rs` semantics,
`game-client/crates/max_core/tests/driver_slot.rs:1-30`), the opponent is `Builtin`
(the built-in AI), the turn is closed through the host; a timeout/error — the
fallback ladder `Pass → BuiltinForTurn → BuiltinForMatch` (by default
`BuiltinForTurn`, `ai-plugin-design.md:442-459`).

**Determinism of iterations**: the match seed is set by the host (`match_seed`),
the driver does not touch the RNG (N2); the slot map is outside the
snapshot/CRC (gate G1, `driver_slot.rs:73-88`). One seed → a reproducible
replay; the training set is a fixed «worlds × seeds» grid (like `world=5` in the
smoke), the metrics are averaged over the seeds.

**The core scenario framework** is the phase 5 harness
(`game-client/crates/max_core/tests/support/phase5.rs`): an AI base (RED, Computer)
+ a passive opponent (GREEN, Player), `red_base`/`green_base` (`:170-216`),
rounds through the turn machine `play_rounds_observed` (`:373-437`), sampling
of tasks within a turn `AiObservation` (`:447-527`), CRC pins (`:663-671`). For
the tree against builtin, GREEN is made a Computer slot with `Builtin`.

**The tree's input**: `PlayerView` (a snapshot) + the `AiVisibleEvent` log + the
history aggregate after a resync (`ai-plugin-design.md:461-499`; the reference
driver — `game-client/crates/max_drivers/src/bt/*`, the tick operation budget —
`tree.rs:41-84`, `driver.rs:52`). Orders — through the ownership filter and the
`max_orders_per_turn` limit (`ai-plugin-design.md:420-440`).

### 4.3 Quality metrics for the iterations (a proposal, 5 items)

All values are read from `PlayerView`/the event history (the field sources —
`game-client/crates/max_core/src/observer.rs:123-426`); in `Full` mode — without
fog. They are computed at turn boundaries; the result is the average over the
seed grid.

| № | Metric | Definition | Data source |
|---|---|---|---|
| M1 | **Economic pace** | Δ(credits + spent_on_upgrades) per match, normalized per turn; plus the delta of the complexes' net raw/fuel stocks | `ViewEconomy.gold`, `stats_gold_spent_on_upgrades` (`observer.rs:373-397`), `Complex.raw/fuel` |
| M2 | **Resource capture** | the total allocation of the mining stations Σ total_mining (and the share of surveyed resource cells covered by mining stations within extraction radius) | `ViewUnit.total_mining` (`observer.rs:247-253`), `ViewMap.resources` (`observer.rs:155-169`) |
| M3 | **Military value and exchange** | Σ of the value (turns × the raw rate, `strategy.rs:2563-2572`) of the own armed units; the exchange ratio = Σ the value of the enemy's losses / (1 + Σ the value of the own losses) | `ViewEconomy.team_unit_counters`, `casualties` (`observer.rs:388-391`) × the type's value |
| M4 | **Reconnaissance/spotting** | the share of map cells in the scan coverage of the own units (the `ATTRIB_SCAN` radii from the types' static data) or the number of detected enemies per match (`EnemySpotted` events) | `ViewUnit.grid` + the `ATTRIB_SCAN` type data; the event log/history (§4.6.2) |
| M5 | **Match outcome** | the `team_points`/`score_graph` trajectory and the turn of victory/defeat (or the share of the limit reached by the end of the turn limit) | `ViewEconomy.team_points`, `score_graph` (`observer.rs:382-393`), `ViewPhase.victory_type/limit` (`observer.rs:124-140`) |

**The iteration protocol**: (a) a fixed grid of worlds and seeds; (b) each
iteration of the tree runs the grid against builtin (an opponent of a fixed
difficulty `opponent`) and collects the M1–M5 table; (c) regression — thresholds
per metric (an analogue of golden thresholds); (d) determinism — two runs of one
seed give the same replay (a check that the tree does not depend on the event
order). The tests are placed per `test-organization.md`: integration scenarios
of the tree against builtin — `tests/*.rs`, QA reports/match traces —
`qa/`.

**A warning about CRC**: any edits to the built-in AI shift the phase 5 pins
(`ai-port-status.md:375-387`); the tree harness (the driver) does not touch
them — the slot map is outside the snapshot (`driver_slot.rs:73-88`).

---

## 5. Open questions (to be clarified with the owner before implementation starts)

1. **The training goal**: must the tree reproduce the built-in AI's decisions (a
   supervised reference) or is it enough to outperform it on M1–M5? This
   determines which built-in AI actions are recorded as «correct».
2. **The observation mode of the final version**: training on `Full` is obvious;
   but the product's target mode is `FogOfWar`. Is a «distillation» of the tree
   onto honest observation required after training?
3. **The metrics' thresholds** (what counts as a «trained» tree) and the
   «worlds × seeds × opponent difficulty» grid are data set by the owner.
4. **The degree of using the built-in AI's data**: the §3.5 formulas reference
   the target value of port A.4; if the tree must be independent of
   `max_core::ai`, these functions have to be recomputed from `PlayerView` (this
   is separate work for the Developer).
