# Build-strategy oracle — how the chosen `AiStrategy` drives building (A1)

Author: Analyst (DeepSeek v4 Pro). Purpose: the build-focused companion to
[strategies-oracle.md](strategies-oracle.md) (the A1 catalog): what each of the
ten strategies forces the AI to **build** — factories/plants, the units its
strategic build orders upgrade, the weight multipliers that steer the factory
queue, the starting loadout it buys, the defense reserve it keeps — with
line-precise oracle citations, and the exact gap between that oracle behavior
and the **driver** (`max_drivers/src/bt`, the strategic layer's executor).

The split that matters: the **builtin** port (`max_core/src/ai`) is a bit-for-bit
port and has all five channels; the **driver** (`max_drivers`) models the same
behavior as §2.1 **data** and is where the remaining gaps are. This document is
for the driver side.

## Canon

- Oracle (read-only): `origins/max-cpp-port/src/aiplayer.cpp`,
  `taskmanagebuildings.cpp`, `taskdefensereserve.cpp`.
- The A1 catalog this expands: [strategies-oracle.md](strategies-oracle.md) §3.3–§3.7.
- The driver profile + tree: `game-client/crates/max_drivers/src/bt/profile.rs`,
  `bt/profile/{strategy,tables}.rs`, `bt/driver.rs`, `bt/tree/economy.rs`.
- Port status: [ai-port-status.md](../analysis/ai-port-status.md) §Phase A.3/A.5.
- The layer design the driver serves:
  [strategic-layer-design.md](strategic-layer-design.md) (D1–D8; `Directive →
  profile.plants/weights`, `training_tree_for`, `profile.for_strategy`).

## 1. The five building channels

| # | Channel | Oracle (file:line) | Builtin port (`max_core`) | Driver (`max_drivers`) |
|---|---|---|---|---|
| B1 | Strategic build orders (upgrade targets, type + attribute) | `ChooseStrategicBuildOrders` `aiplayer.cpp:1700-1933` | `ai/build_orders/strategic.rs` | `profile.upgrades` (data) → `BuyUpgrade`, `production_weight` |
| B2 | Weight multipliers (steer the factory queue) | `UpdateWeightTables` `aiplayer.cpp:99-158` (+ `RebuildWeightTables` `:78-97`) | `ai/weight_tables.rs:673-722` | `profile.weights` (data) → `production_weight` → `ProduceUnit` |
| B3 | Expansion plants (which factory to raise) | `PlanNextBuildJob` `taskmanagebuildings.cpp:1011-1143` (bootstrap `:1015-1021`, strategy switch `:1073-1142`) | `ai/tasks/build/plan.rs` | `profile.plants` (data) → the `training_tree_for` plant loop |
| B4 | Starting loadout + initial gold | `RollTeamMissionSupplies` `aiplayer.cpp:1305-1645` (strategy switch `:1332-1644`), `ChooseInitialUpgrades` `:2056-2073` | `ai/supplies.rs:158-661` | **closed 2026-12-16**: the driver's starting posture is computed from the surface and forced for the slot; the builtin roll buys the B4 loadout (see §4 G3) |
| B5 | Defense reserve composition | `TaskDefenseReserve` ctor `taskdefensereserve.cpp:184-264`, `EndTurn` `:301-418` | `ai/tasks/combat/defense_reserve.rs` (the eight managers, `GoalPercent`) | `profile.reserve` data (the same ctor table) -> `ReserveBelowQuota` -> `ProduceUnit(DefenseReserve)`; see §3 |

## 2. Per-strategy build table (the oracle)

DSL names follow `max_types` (`UnitType::MissileLauncher` = `ANTIMSSL`, …); the
oracle tokens are in parentheses. The "orders" column is the union of
`ChooseStrategicBuildOrders` `mode == false` (`aiplayer.cpp:1742-1924`); "weight"
is `UpdateWeightTables` (`:99-158`); "plant" is the `PlanNextBuildJob` strategy
arm (`taskmanagebuildings.cpp:1073-1142`); "loadout" is the signature of the
`RollTeamMissionSupplies` arm (`aiplayer.cpp:1333-1641`).

| Strategy | Strategic build orders (B1) | Weight ×N (B2) | Expansion plant (B3) | Starting loadout signature (B4) | Defense reserve notes (B5) |
|---|---|---|---|---|---|
| **Defensive** | MissileLauncher/RANGE+ATTACK; Radar/SCAN; GunTurret/ATTACK+ROUNDS+ARMOR+HITS+RANGE; AntiAir/ROUNDS+RANGE+ATTACK (`:1742-1760`) | GunTurret ×3, MissileLauncher ×3, AntiAir ×3 | LIGHTPLT (`:1074-1077`) | Engineer, Scanner, MissileCrawler, Tank, Constructor(8), MineLayer(16); gold `(g(5)+4)/16`, skirmish `/2` (`:1333-1379`) | no Fighter/Tank exclusions; full ground+air reserve |
| **Missiles** | MissileCrawler/RANGE; Scanner/SCAN+SPEED; MissileCrawler/ATTACK+SPEED; MissileCruiser/RANGE+ATTACK+SPEED; Escort/SCAN+SPEED (`:1762-1781`) | MissileCrawler ×5, MissileCruiser ×5 | **none** (`:1080-1081`) | Scanner, MissileCrawler, Tank, Engineer, Scout, Constructor; gold `(g(5)+4)/16`; Tank+MissileCrawler pairs (`:1381-1416`) | no AssaultGun ×4 (`:209-211`) |
| **Air** | Fighter/ATTACK+RANGE+ROUNDS+HITS+ARMOR; AWAC/SCAN; Bomber/ATTACK+ROUNDS+HITS+ARMOR (`:1783-1801`) | Fighter ×5, Bomber ×5 | AIRPLT — one first, then mass (`:1083-1091`) | Scout, Scanner, MissileCrawler, Constructor(4), Engineer(8); gold `(g(4)+1)/16`, skirmish `/2` (`:1418-1456`) | no Tank ×12 (`:192-195`), no MobileAntiAir ×6 (`:224-226`), no Submarine/Gunboat ×6 (`:232-239`), no Escort ×6 (`:254-256`) |
| **Sea** | Gunboat/ATTACK+ARMOR+HITS+ROUNDS; MissileCruiser/RANGE+ATTACK; Submarine/ATTACK+SCAN; Escort/*; Corvette/ATTACK+ROUNDS+SPEED+SCAN (`:1803-1830`) | Escort ×2, Corvette ×2, Submarine ×2, Gunboat ×2, MissileCruiser ×2 | SHIPYARD — one first, then mass (`:1094-1102`) | Scanner, MissileCrawler, Engineer, Constructor, MobileAntiAir, Scouts; gold `(g(4)+1)/16`, skirmish `/2` (`:1458-1502`) | no Bomber ×6 (`:244-246`), no Fighter ×12 (`:258-261`) |
| **ScoutHorde** | Scout/ATTACK+ARMOR+HITS+SPEED (`:1832-1837`) | Scout added to tank/assault-gun/ground-defense/missile-launcher tables (+1/+2/+1/+1), Scout ×10 | LIGHTPLT (`:1105-1108`) | Engineer; gold `(g(4)+2)/8`; Scouts while gold lasts (`:1504-1513`) | no Tank ×12, no RocketLauncher/MissileCrawler ×10, no Submarine/Gunboat ×6, no Fighter ×12 (`:192-195,213-216,232-239,258-261`) |
| **TankHorde** | Scout/SPEED; Tank/ATTACK+ROUNDS+HITS+ARMOR+SPEED+RANGE (`:1839-1851`) | Tank ×10 | LANDPLT (`:1111-1114`) | Scanner, Scouts, Tanks, Repair; gold `(g(6)+1)/8`; Tanks while gold lasts (`:1515-1536`) | no Bomber ×6 (`:201-203`), no Submarine ×6 (`:234-236`) |
| **FastAttack** | Scout/SCAN+ATTACK+SPEED; AssaultGun/ATTACK+ROUNDS+RANGE+SPEED; MobileAntiAir/ATTACK+ROUNDS+RANGE+SPEED; Bomber/ATTACK; Escort/*; Corvette/RANGE+ROUNDS+ATTACK+SPEED+SCAN (`:1853-1885`) | AssaultGun ×3, Bomber ×2, MobileAntiAir ×2, Corvette ×2, Escort ×2 | LIGHTPLT + LANDPLT, demand halved (`:1117-1124`) | Engineer, Scouts, AssaultGuns, Constructor; gold `(g(5)+3)/12`; Scout+2×AssaultGun groups (`:1538-1573`) | no Tank ×12, no RocketLauncher/MissileCrawler ×10, no Fighter ×12 (land+sea), no Submarine/Gunboat ×6 (`:192-195,213-216,220-222,232-239,258-261`) |
| **CombinedArms** | MissileCrawler/RANGE+ATTACK+SPEED; Tank/ATTACK+ARMOR+HITS+ROUNDS+SPEED; Scanner/SCAN+SPEED (`:1887-1904`) | Tank ×5, MissileCrawler ×5 | LANDPLT (`:1127-1130`) | Scanner, MissileCrawler, Tank, Scout, Engineer, Constructor, Surveyor; gold `(g(10)+3)/16`; Scout+MissileCrawler+Tank groups (`:1575-1607`) | (default reserve) |
| **Espionage** | Infiltrator/SCAN+SPEED; MissileCrawler/RANGE; Submarine/ATTACK+SCAN; Scanner/SCAN; AWAC/SCAN; MissileCruiser/RANGE; APC/SPEED (`:1906-1924`) | Submarine ×4, Infiltrator ×4, MissileCrawler ×2, MissileCruiser ×2 | TRAINHAL — one first, then mass (`:1133-1141`) | Engineer, Scanner, MissileCrawler, Scout, Constructor; gold `(g(11)+2)/16`; skirmish Tank+MissileCrawler (`:1609-1641`) | Infiltrator ×4 added (`:197-199`) |
| **Random** | unreachable — resolved to a concrete strategy before the first turn (`aiplayer.cpp:2249-2275`) | no arm in `:99-158` | no arm | resolved via the clan | resolved via the clan |

> All ten strategies share the bootstrap `LIGHTPLT` **then** `LANDPLT`
> (`PlanNextBuildJob` `taskmanagebuildings.cpp:1015-1021`) *before* the strategy
> arm of B3 adds/expands the strategy plant; and every arm closes with the
> shared repair shops (`DEPOT`/`HANGAR`/`DOCK`/`BARRACKS`, `:1145-1162`).

## 3. What the driver already connects

| Oracle behavior | Driver data / branch | Where |
|---|---|---|
| B1 build orders | `StrategyProfile::upgrades` (the `UpgradeOrder` list) | `profile/tables.rs:16-564`, `profile.rs:123` |
| B1 as production bias | `production_weight` = `weights` × `UPGRADE_TARGET_BONUS` (2) | `profile/strategy.rs:486-494`, `profile.rs:192` |
| B1 as purchases | `BuyUpgrade` spends earned gold on `profile.upgrades` (cycle 5) | `driver.rs:229-234` |
| B2 multipliers | `StrategyProfile::weights` → `multiplier()` → `production_weight()` → `ProduceUnit` | `profile/strategy.rs:470-494`, `tree/economy.rs:66-109` |
| B3 strategy plant | the `profile.plants` loop `BuildingCountBelow(plant, 1) → BuildBuilding(plant)` | `driver.rs:329-340` |
| B5 static turrets | `profile.defense` (Defensive only) + the `defense_builder` Engineer | `profile/tables.rs:566-570`, `driver.rs:288-301,357-368` |
| B5 defense reserve | `StrategyProfile::reserve` (the ctor table), `reserve_goal_percent` | `profile/reserve.rs`, `profile/strategy.rs` |
| B5 in the tree | `ReserveBelowQuota` + `UnitRole::DefenseReserve` | `tree/conditions.rs`, `tree/economy.rs`, `driver.rs:302-330` |
| B5 as a turret list | `DEFENSIVE_DEFENSE` = GunTurret, MissileLauncher, AntiAir | `profile/tables.rs:566-570` |
| Strategy → profile | `StrategyProfile::for_strategy` (the ten match arms) | `profile/strategy.rs:48-315` |
| Clan resolution of `Random` | `StrategyProfile::for_clan` | `profile/strategy.rs:30-45` |

The `Directive → profile` path of the strategic layer
(`strategic-layer-design.md` §3.1) is what carries these fields into the tree:
`apply_directive` writes `blackboard.current_strategy`, and the tree is rebuilt
with `training_tree_for(profile)`.

## 4. What the driver did not do (the gaps; G1/G2 and G4 closed)

### G1 — the `LIGHTPLT` + `LANDPLT` bootstrap is not reproduced (closed 2026-12-16)

The oracle's `PlanNextBuildJob` always raises `LIGHTPLT` **then** `LANDPLT`
(`taskmanagebuildings.cpp:1015-1021`) before any strategy arm. The driver has
only a `FactoryMissing → LightVehiclePlant` branch
(`driver.rs:319-326`), and `FactoryMissing` is
`own_producers().is_empty()` (`conditions.rs:238`) where a producer is any of
the five factories (`Shipyard`/`LightVehiclePlant`/`HeavyVehiclePlant`/
`AirUnitsPlant`/`TrainingHall`, `build_rules.rs:107-113`). The training fixture
pre-places the **first** `profile.plants` entry (`profile.rs:124-126`), so the
slot starts with its signature plant already present and `FactoryMissing` never
fires — the `LIGHTPLT` bootstrap is skipped too. Net: **only FastAttack** (whose
plant list is `[LightVehiclePlant, HeavyVehiclePlant]`, `tables.rs:577-578`)
ends up with both bootstrap factories; every other strategy lacks the `LIGHTPLT`
and/or the `LANDPLT` the oracle always builds.

**Closed (2026-12-16).** The training tree now extends its branches with
`profile_factory_branches` (`bt/tree.rs::factory_branches`): two unconditional
`BuildingCountBelow(..., 1)` → `BuildBuilding` sequences, `LightVehiclePlant` then
`HeavyVehiclePlant`, run before the strategy plant arm for every profile. The old
`FactoryMissing → main_plant` fallback is removed from the live tree; `main_plant`
remains profile data for the starting-loadout stand-in and the profile tests. The
training tests `a_slot_without_a_factory_orders_the_light_plant`,
`the_air_profile_starts_with_the_light_plant_bootstrap` and
`the_missiles_profile_starts_with_the_light_plant_bootstrap` pin the shared order.

### G2 — expansion plants are `count == 1`, not the oracle's demand (closed 2026-12-16)

The `profile.plants` loop (`driver.rs:332-340`) gates every plant at
`BuildingCountBelow(plant, 1)` — exactly **one** plant of each listed type, no
mass. The oracle scales the expansion by `total_unit_count / 3`
(`taskmanagebuildings.cpp:1071`) and halves it for FastAttack (`:1118,1122`),
so Air/Sea/Espionage expand to *several* plants ("one first, then mass",
`:1084-1089,1095-1100,1134-1139`) while the driver stops at one. FastAttack's
half-and-half split collapses to `[LightVehiclePlant, HeavyVehiclePlant]`
(`tables.rs:577-578`) — correct as a *type* list, but not as the halved demand.

**Closed (2026-12-16).** `Condition::PlantExpansionBelow { unit_type, divisor }`
computes the demand as `factory_count / divisor`: divisor `3` for the
normal arm, `6` for FastAttack (the oracle's `total_unit_count / 3` and its
`/ 2`), and no expansion branch for Missiles/Random. `AIRPLT`/`SHIPYARD`/`TRAINHAL`
keep the oracle's unconditional first-plant branch. The training test
`a_six_factory_base_expands_the_light_plant_by_demand` pins the six-factory
Defensive case that the fixed `count == 1` gate missed.

### G3 — the starting loadout and the initial gold are absent from the driver (closed 2026-12-16)

The driver never runs the B4 channel: no `RollTeamMissionSupplies` loadout
(`aiplayer.cpp:1332-1644` — the per-strategy `AddUnitToTeamMissionSupplies`
signature units) and no `ChooseInitialUpgrades` at match start
(`aiplayer.cpp:2056-2073`). The training fixture supplies the starting army and
the starting plant, so a live `External` slot cannot buy its strategy's opening
loadout or spend its starting gold. `profile.upgrades_enabled`/`BuyUpgrade`
(cycle 5) cover **earned** gold only. The builtin keeps both
(`max_core/src/ai/supplies.rs:158-661`); the gap is driver-side.

**Closed (2026-12-16).** The `bt-tree` slot's starting posture is now computed from
the planet surface and the match difficulty at setup
(`max_drivers::strategy::starting_strategy_for_surface`), which is the same
difficulty-gated analysis the driver's `MatchStart` evaluation uses
(`max_drivers/tests/strategy_difficulty.rs::the_surface_start_matches_the_view_start`).
`App::start_local_game` forces that posture through `NewGameConfig::team_strategy`
(`max_app/src/local/turn/driver.rs::force_bt_tree_starting_strategies`), so the
world generator's pre-landing `RollTeamMissionSupplies` roll buys the posture's
units and upgrades with the starting deposit; the unspent deposit is still burned
at landing. `max_app/tests/local_driver_slot.rs::the_bt_tree_slot_lands_its_starting_strategy_loadout`
pins the landed army and the per-slot strategy. The loadout roll itself stays in
`max_core` (one implementation, the builtin), the driver owns the posture choice.

### G4 — the defense-reserve composition is not modeled

The driver's `profile.defense` is only the Defensive profile's **static turret
declaration** (`GunTurret`/`MissileLauncher`/`AntiAir`,
`tables.rs:566-570`), which is the B1 turret order, not the reserve. B5 was
closed on 2026-12-08: the builtin plays the oracle's `TaskDefenseReserve` in
full (`ai/tasks/combat/defense_reserve.rs` — the per-strategy `AddRule` table,
`GetBaseDistances`/`GetBaseThreat`, `PlanDefenses` at `GoalPercent = 50`), and
the driver carries the same table as data (`bt/profile/reserve.rs`,
`StrategyProfile::reserve`/`reserve_weight`/`reserve_goal_percent`) plus the
threat-gated branch: `Condition::ReserveBelowQuota` compares the visible armed
enemies around the hub with the own armed units standing there, and
`UnitRole::DefenseReserve` queues the strategy's reserve type while the home
defense is short. The driver reads only the `PlayerView` (`heuristics::unit_value`
of the visible enemies), so its quota is the fair-play form of the oracle's
spotted-value sizing.

### G5 (minor) — ScoutHorde's multi-table injection is flattened

`UpdateWeightTables` adds the Scout to the tank/assault-gun/ground-defense/
missile-launcher tables (+1/+2/+1/+1) *before* the ×10
(`aiplayer.cpp:125-131`). The driver models only `Scout ×10`
(`tables.rs:280-283`). In the driver's `buildable_units`-based model the effect
of the injection (a Scout in every land role) is already reached by the ×10 on
the light plant's menu, so this is a notation difference, not a behavior loss;
it is recorded for the bit-for-bit cross-check.

## 5. Gap table — strategy | what it should build | where the port gap is

| Strategy | Should build (oracle) | Driver gap |
|---|---|---|
| Defensive | LIGHTPLT + LANDPLT, then more LIGHTPLT; GunTurret/MissileLauncher/AntiAir/Radar | G1 (no LANDPLT, and no extra LIGHTPLT), G4 (turret list present, reserve absent) |
| Missiles | LIGHTPLT + LANDPLT (no strategy plant); MissileCrawler/MissileCruiser army | G1 (no LIGHTPLT — fixture starts LANDPLT only), G3 (no missile army loadout) |
| Air | LIGHTPLT + LANDPLT + AIRPLT (mass); Fighter/Bomber | G1 (only AIRPLT — no LIGHTPLT/LANDPLT), G2 (one AIRPLT, no mass) |
| Sea | LIGHTPLT + LANDPLT + SHIPYARD (mass); navy | G1 (only SHIPYARD — no LIGHTPLT/LANDPLT), G2 (one SHIPYARD) |
| ScoutHorde | LIGHTPLT + LANDPLT + more LIGHTPLT; Scout horde | G1 (no LANDPLT), G5 (table injection flattened) |
| TankHorde | LIGHTPLT + LANDPLT + more LANDPLT; Tanks | G1 (no LIGHTPLT — fixture starts LANDPLT only), G2 (no mass LANDPLT expansion) |
| FastAttack | LIGHTPLT + LANDPLT (halved each); AssaultGun/MobileAntiAir | G2 (no halved demand; the type list is correct) |
| CombinedArms | LIGHTPLT + LANDPLT + more LANDPLT; Tank/MissileCrawler | G1 (no LIGHTPLT — fixture starts LANDPLT only), G2 (no mass LANDPLT expansion) |
| Espionage | LIGHTPLT + LANDPLT + TRAINHAL (mass); Infiltrators | G1 (only TRAINHAL — no LIGHTPLT/LANDPLT), G2 (one TRAINHAL) |
| Random | resolved via the clan before building | none (resolved in `for_clan`) |

The G1/G2 entries above describe the gap before the 2026-12-16 closure recorded
in §4 and §6.

G6 (below) closes the post-mine continuation gap: the support block, the repair
shops and the building-connector branch were missing from the training tree and
now mirror the `PlanNextBuildJob` / `TaskConnectionAssistant` behaviour.

## 6. What to change (status)

1. **G1 — reproduce the oracle's `LIGHTPLT` + `LANDPLT` bootstrap (closed
   2026-12-16).** The tree now uses `profile_factory_branches` (`bt/tree.rs`):
   `BuildingCountBelow(LightVehiclePlant, 1) → BuildBuilding(LightVehiclePlant)`
   then `BuildingCountBelow(HeavyVehiclePlant, 1) → BuildBuilding` (the oracle's
   `:1015-1021` order) before the strategy arm, for every profile. The old
   `FactoryMissing → main_plant` fallback that the fixture made unreachable is
   removed from the live tree. This gives every strategy the two base factories
   it missed (the `LIGHTPLT` for Air/Sea/TankHorde/CombinedArms/Missiles/
   Espionage, the `LANDPLT` for Air/Sea/Defensive/ScoutHorde/Espionage).
2. **G2 — make the plant expansion demand real (closed 2026-12-16).** The fixed
   `BuildingCountBelow(plant, 1)` is replaced by
   `Condition::PlantExpansionBelow { unit_type, divisor }`: the demand is
   `factory_count / 3` for the normal arm and `factory_count / 6` for FastAttack
   (the oracle's `total_unit_count / 3` then `/ 2`); Missiles/Random add no
   expansion branch, and `AIRPLT`/`SHIPYARD`/`TRAINHAL` keep the unconditional
   first-plant branch. The `FastAttack` halving and the Air/Sea/Espionage "one
   first, then mass" both follow.
3. **G3 — port the starting channel into the driver (closed 2026-12-16).** The
   `bt-tree` slot's starting posture is computed from the surface
   (`max_drivers::strategy::starting_strategy_for_surface`) and forced for the
   slot before the landing; the builtin `RollTeamMissionSupplies` roll buys that
   posture's units and upgrades. See §4 G3 and `docs/analysis/ai-port-status.md`
   2026-12-16. The full `SiteSelect`/`Deploy` driver phases remain a future
   extension; the posture + loadout channel is live.
4. **G4 — closed 2026-12-08.** The reserve composition reaches the driver as
   `StrategyProfile::reserve` (`bt/profile/reserve.rs`, the flattened `AddRule`
   table of `taskdefensereserve.cpp:186-264` with the buildability test), and the
   reserve task itself is ported in the builtin
   (`ai/tasks/combat/defense_reserve.rs`), so both layers now carry B5. The tree
   branch (`ReserveBelowQuota` -> `ProduceUnit(DefenseReserve)`) consumes the data;
   its production choice is the driver's own mechanism, not an oracle rule.
5. **G5 — note only.** No code change; document the ScoutHorde injection as a
   deliberate flattening, or re-add it if the driver ever gains the 18-table
   `WeightTable` model.
6. **G6 — the post-mine continuation (closed 2026-12-17).** After the two
   bootstrap plants the tree now carries the oracle's support block
   (`taskmanagebuildings.cpp:1032-1051`): `AirUnitsPlant`, `Habitat`, `EcoSphere`
   and `ResearchCentre`, gated by both bootstrap plants. The land repair shops of
   `:1145-1163` follow the expansion arms: `Depot` for the heavy plant, `Hangar`
   for the air plant and `Barracks` for the training hall (`Dock`/water shops stay
   out while the site search is land-only). An Engineer `ConnectorNeeded` →
   `ReconnectBuilding` branch raises one `CNCT_4W` per turn toward a building that
   sits outside the primary complex, mirroring `TaskConnectionAssistant` /
   `TaskManageBuildings::ReconnectBuildings`. The focused tests are
   `a_builder_continues_the_base_plan_after_the_mine` and
   `a_detached_building_gets_a_connector_from_the_engineer` in
   `max_drivers/tests/bt_training.rs`; the re-run observation is
   [ai-vs-ai-observation-2026-12-17.md](../qa/ai-vs-ai-observation-2026-12-17.md)
   §7.
