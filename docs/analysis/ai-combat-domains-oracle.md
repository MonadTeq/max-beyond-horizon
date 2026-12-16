# AI combat domain separation oracle (ground / air / sea)

Author: Analyst (DeepSeek v4 Pro). Purpose: record, with line-precise Klei-oracle
(`origins/max-cpp-port`) citations, how the original separates combat **by domain**
(ground / air / sea) in **attack** and **defense**, and map each rule onto the Rust
port (`max_core/src/ai`), stating exactly what is and is **not** split by domain.
This is the source of truth for the owner's three combination strategies:

1. ground attack + ground defense;
2. air attack + air defense;
3. sea attack + sea defense.

## Canon

- Oracle (read-only): `origins/max-cpp-port/src/` — `taskattackreserve.cpp`,
  `taskdefensereserve.cpp`, `defense_manager.{hpp,cpp}`, `taskattack.cpp`,
  `aiattack.cpp`, `aiplayer.cpp`, `taskfrontalattack.cpp`.
- Port: `game-client/crates/max_core/src/ai/` —
  `tasks/combat/defense_manager.rs`, `tasks/combat/defense_reserve.rs`,
  `tasks/combat/attack_reserve.rs`, `tasks/combat/attack_lifecycle.rs`,
  `tasks/combat/attack_targets.rs`, `tasks/combat/attack_assessment.rs`,
  `tasks/combat/frontal_attack.rs`, `attack/attack_assault.rs`,
  `attack/attack_order.rs`, `build_orders/weights.rs`.
- Related: [ai-port-status.md](ai-port-status.md) (§A.4 combat),
  [ai-scouting-oracle.md](ai-scouting-oracle.md) (§2.6 attack recon),
  [ai-production-threat-oracle.md](ai-production-threat-oracle.md).

> **Naming note.** The oracle identifiers are the C++ `ResourceID`s
> (`CORVETTE`, `SUBMARNE`, `FASTBOAT`, `BATTLSHP`, `MSSLBOAT`, `JUGGRNT`,
> `COMMANDO`, `ARTILLRY`, `ROCKTLCH`, `MISSLLCH`, `GUNTURRT`, `ARTYTRRT`,
> `ANTIMSSL`, `ALNTANK`, `ALNASGUN`, `ALNPLANE`, `SP_FLAK`). The port's DSL
> names are the Rust enum variants: `Corvette`, `Submarine`, `Escort`, `Gunboat`,
> `MissileCruiser`, `Juggernaut`, `Infiltrator`, `AssaultGun`, `RocketLauncher`,
> `MissileCrawler`, `GunTurret`, `Artillery`, `MissileLauncher`, `AlienTank`,
> `AlienAssaultGun`, `AlienPlane`, `MobileAntiAir`. The surface types are the
> `MOBILE_AIR_UNIT` / `MOBILE_SEA_UNIT` / `MOBILE_LAND_UNIT` flags (both sides).

---

## 1. How the original separates combat by domain — summary

The two reserves are **asymmetric by design**:

- **Defense is explicitly split into eight domain pools.** `TaskDefenseReserve`
  owns eight `DefenseManager`s (`taskdefensereserve.cpp:34`), one per
  `DEFENSE_TYPE_*` role: basic/advanced/anti-air/stealth × land/sea
  (`taskdefensereserve.cpp:36-45`). There is **no** dedicated "air" manager —
  air threats are countered by `LAND_ANTIAIR` and `SEA_ANTIAIR` (fighters +
  mobile AA + AA planes); stealth is `LAND_STEALTH` (vs `COMMANDO`) and
  `SEA_STEALTH` (vs `SUBMARNE`).
- **Attack has one reserve with no surface split.** `TaskAttackReserve` is a
  single `units` pool (`taskattackreserve.cpp:27`). The domain is applied
  **downstream**, in three places: (a) the 18 domain-oriented weight tables
  that decide the response composition (`aiplayer.cpp:945-1054`); (b) the
  `TaskAttack` land-vs-sea switch (`taskattack.cpp:281-289`, `:811-937`) that
  narrows `access_flags` and therefore the recon type; (c) the per-target
  surface-reach filter in `GetExtendedWeightTable` (`aiplayer.cpp:3498-3513`).

So "ground/air/sea attack" is **not** three attack reserves — it is one reserve
whose composition and spotting are steered by the target's domain. The defense,
conversely, is a genuine eight-way domain split. This asymmetry is the key fact
for the combination strategies.

---

## 2. Defense — the eight domain managers

### 2.1 Oracle — the eight pools and their `AddRule` table

`TaskDefenseReserve::TaskDefenseReserve` (`taskdefensereserve.cpp:184-264`)
builds the eight managers with a per-strategy `AddRule` table. The enum
(`taskdefensereserve.cpp:36-45`) and the index order are the pool identity:

| Index | Manager | Counters (oracle IDs) |
|---|---|---|
| 0 | `BASIC_LAND` | `ALNTANK`, `GUNTURRT`, `TANK` (unless AIR/FAST_ATTACK/SCOUT_HORDE), `COMMANDO` (ESPIONAGE), `BOMBER` (unless TANK_HORDE) |
| 1 | `ADVANCED_LAND` | `ALNASGUN`, `ARTYTRRT`, `ANTIMSSL`, `ARTILLRY` (unless MISSILES), `ROCKTLCH`/`MISSLLCH` (unless FAST_ATTACK/SCOUT_HORDE) |
| 2 | `LAND_ANTIAIR` | `ANTIAIR`, `FIGHTER` (unless FAST_ATTACK), `SP_FLAK` (unless AIR), `ALNPLANE` |
| 3 | `LAND_STEALTH` | (filled by `PlanDefenses` from the `COMMANDO` threat budget) |
| 4 | `SEA_STEALTH` | `CORVETTE` (12) |
| 5 | `BASIC_SEA` | `SUBMARNE`/`BATTLSHP` (gated), `GUNTURRT`, `JUGGRNT`, `BOMBER` (unless SEA/TANK_HORDE) |
| 6 | `ADVANCED_SEA` | `MSSLBOAT` (20), `ARTYTRRT`, `ANTIMSSL` |
| 7 | `SEA_ANTIAIR` | `ANTIAIR`, `FASTBOAT` (unless AIR), `FIGHTER` (gated), `ALNPLANE` |

Note the cross-domain rules already present in the table: the **land** managers
include `BOMBER` and `FIGHTER` (air units defending a land base), and the **sea**
managers include `GUNTURRT`/`ARTYTRRT`/`ANTIMSSL` (land turrets defending a
coastline). The domain split is about *what threat the pool counters*, not about
the defender's own surface.

### 2.2 Oracle — `DefenseManager` mechanics

`defense_manager.cpp` — one pool:

- `IsUnitUsable` (`:51-67`): the type must be in the rule table **and** the pool
  must be under its budget (`asset_value < asset_value_goal`); a stationary unit
  (`speed == 0`) is always accepted — it cannot walk away.
- `AddUnit` (`:69-90`): clears the type from `unit_types` (the "already
  planned" list), adds the unit, adds its build cost to `asset_value`.
- `RemoveUnit` (`:92-106`): subtracts the cost, drops the unit.
- `MaintainDefences` (`:113-137`): repair (`hits != base` and `opponent >=
  APPRENTICE`) → reload (`ammo < rounds * 2`) → upgrade (mobile, non-regenerating).
- `EvaluateNeeds` (`:139-149`): every planned type reserves one production slot
  of its builder for the turn (`unit_counts[builder]--`).
- `PlanDefenses` (`:151-209`): fills the pool to `asset_value_goal` by rolling
  the rule table, pruning too-slow / `REGENERATING_UNIT` / no-builder /
  no-slot rows, and queueing the rolled types through the shared
  `TaskObtainUnits`.

Each manager is **independent** (own `units`, `weight_table`, `unit_types`,
`asset_value`). There is **no** re-balance between managers: a unit is assigned
once, at `AddUnit` time, to the first manager that accepts it
(`taskdefensereserve.cpp:284-293`, in enum order).

### 2.3 Oracle — the threat→budget mapping (`EndTurn`)

`TaskDefenseReserve::EndTurn` (`taskdefensereserve.cpp:301-418`) is the domain
sizing:

- The team's own stationary buildings are split by `IsAdjacentToWater`
  (`:128-157`) into a **land** and a **sea** asset total (`:321-331`).
- **Air threats** (spotted armed `MOBILE_AIR_UNIT` within `2 × AiAttack_GetReach`
  of the team's buildings, `GetBaseThreat` `:111-126`, `GetBaseDistances`
  `:49-106`) become `total_assets_air`, then are split between `LAND_ANTIAIR`
  and `SEA_ANTIAIR` proportionally to the land/sea share of the buildings
  (`:355-377`).
- **Sea/land threats** are split by type: `COMMANDO` → `total_assets_stealth_land`,
  `SUBMARNE` → `total_assets_stealth_sea`, `MOBILE_SEA_UNIT` → sea, everything
  else → land (`:384-403`).
- `GoalPercent = 50` (`taskdefensereserve.hpp:30`). The basic and advanced pools
  get **half** of the land/sea budget each; the stealth pools get their budget
  **whole** (`:410-415`).

Defenses are sized **never** from the enemies' unit lists, only from the armed
enemy units the team has spotted within their reach of its buildings
(`taskdefensereserve.cpp:350-352`).

### 2.4 Port status — defense

**Fully domain-split, 1:1.** The eight managers and their budgets are the
oracle's:

| Oracle | Port (`max_core/src/ai`) |
|---|---|
| the eight indices + enum | `tasks/combat/defense_manager.rs:22-36` |
| `GoalPercent = 50` | `defense_manager.rs:40` |
| `DefenseManager` fields | `defense_manager.rs:44-57` |
| `AddRule` table (the ctor) | `defense_manager.rs:137-233` (`defense_reserve_new`) |
| `IsUnitUsable`/`AddUnit`/`RemoveUnit` | `defense_manager.rs:86-121` |
| `MaintainDefences` | `defense_reserve.rs:131-177` (`defense_reserve_maintain`) |
| `EvaluateNeeds` | `defense_reserve.rs:181-191` (`evaluate_needs`) |
| `PlanDefenses` | `defense_reserve.rs:353-441` (`plan_defenses`) |
| `GetBaseDistances` (chamfer 2/3) | `defense_reserve.rs:199-264` (`base_distances`) |
| `GetBaseThreat` | `defense_reserve.rs:269-305` (`base_threat`) |
| `IsAdjacentToWater` | `defense_reserve.rs:314-344` |
| `EndTurn` budget mapping | `defense_reserve.rs:446-648` (`defense_reserve_end_turn`: building split `:477-497`, air→`LAND_ANTIAIR`/`SEA_ANTIAIR` `:512-549`, sea/land/stealth `:551-581`, eight `plan_defenses` `:583-635`) |

The composition and the threat quota are pinned by `defense_reserve_tests.rs`
and `phase5_ai_combat.rs` (see `ai-port-status.md` §A.4). Defense **is**
separated into ground/sea/anti-air/stealth pools exactly as the oracle does.

### 2.5 What to change — defense

Nothing blocking. The eight-way split, the per-strategy rules, the threat-sized
budgets and the land/sea building split are already 1:1. The former begin-turn
direct recruit is closed (2026-12-17): `defense_reserve_begin_turn` only
schedules the turn-end pass (`taskdefensereserve.cpp:295-299`), and recruitment
runs through the oracle's indirect paths — `PlanDefenses` → `TaskObtainUnits`
demand (`defense_manager.cpp:151-209`) and `TaskManager::FindTaskForUnit`
offering to `DefenseManager::IsUnitUsable` (`task_manager.cpp:430-595`,
`defense_manager.cpp:51-67`).

---

## 3. Attack — one reserve, domain applied downstream

### 3.1 Oracle — `TaskAttackReserve` has no surface split

`TaskAttackReserve` (`taskattackreserve.cpp`) is a single pool
(`SmartList<UnitInfo> units`, `:27`). There are **no** GROUND/AIR/SEA
sub-reserves:

- `IsUnitUsable` (`:75-92`): any armed unit (`ATTRIB_ROUNDS > 0`) at full ammo
  with `speed > 0`, or a builder/plant (`ENGINEER`/`CONSTRCT`/`LANDPLT`/
  `LIGHTPLT`/`AIRPLT`/`SHIPYARD`/`TRAINHAL`).
- `AddUnit` (`:98-130`): the armed mobile unit joins the pool and is **offered
  to the closest same-team task** that accepts it (a kill task, the defense
  reserve, …) — no domain filter. Without a taker it stays in the reserve.
- `EndTurn` (`:234-265`): reload / repair / upgrade (the only `MOBILE_AIR |
  MOBILE_SEA | MOBILE_LAND` use is the upgrade-eligibility check at `:249`).
- `Execute` (`:267-283`): `AiAttack_EvaluateAssault` → else `ChaseAttacker`.

The factory/builder production branch (`:136-228`) is not domain-relevant; it is
the `GetFilteredWeightTable(INVALID_ID, 3)` unit production and the
`CONSTRCT`/`ENGINEER` building branch (ported in phase A.3, not here).

### 3.2 Oracle — the domain composition: the 18 weight tables

The response composition per domain is the `AiPlayer` weight tables
(`aiplayer.cpp`):

- `GetWeightTable(unit_type)` (`:945-1054`) maps a spotted enemy type to its
  response table: sea types → `fastboat`/`corvette`/`submarine`/`battleships`/
  `missileboat`/`support_ships`; land types → `tanks`/`assault_guns`/
  `missile_launcher`/`commando`/`infantry`/`scout`/`ground_defense`; air types →
  `aircrafts`/`bomber`/`air_defense`. `INVALID_ID` (`:1029-1046`) composes
  `air_defense + bomber + submarine` (+ `commando` at expert) plus the table of
  **every spotted enemy type** — this is the "no specific target yet" army.
- `GetFilteredWeightTable` (`:3387-3409`): `0x01` drops `STATIONARY`, `0x02`
  drops `REGENERATING_UNIT`.
- `GetExtendedWeightTable` (`:3459-3517`): alien targets → `COMMANDO` (expert)
  or the `ADUMP` table; a stationary target touching water adds `CORVETTE`
  (+ `SUBMARNE` at average+); then **land/water attack types whose weapon range
  does not reach the target's surface are zeroed** (`:3498-3513`,
  `IsSurfaceTypePresent` + `ZoneWalker`).

`TaskKillUnit` consumes this per target: `AiPlayer::GetExtendedWeightTable
(target, 0x01)` (`taskkillunit.cpp:91`).

### 3.3 Oracle — the land/sea attack switch (`EvaluateLandAttack`)

This is the piece that turns a generic assault into a **ground** or a **sea**
attack:

- `TaskAttack::Init` sets `access_flags = MOBILE_AIR | MOBILE_SEA | MOBILE_LAND`
  (`taskattack.cpp:271-279`).
- `TaskAttack::BeginTurn` (`taskattack.cpp:281-289`):

  ```cpp
  if (op_state == ATTACK_STATE_INIT || !Randomizer_Generate(21)) {
      if (EvaluateLandAttack()) {
          access_flags = MOBILE_AIR_UNIT | MOBILE_LAND_UNIT;
      } else {
          access_flags = MOBILE_AIR_UNIT | MOBILE_SEA_UNIT;
      }
  }
  ```

  i.e. at task creation and at a 1/21 chance each turn, the attack re-decides
  land vs sea and **narrows** `access_flags` (air is always kept).

- `EvaluateLandAttack` (`taskattack.cpp:811-937`):
  - builds an `AccessMap` marking land cells as `2` (`:847-853`) and visible
    `BRIDGE`s as `2` (`:855-860`);
  - floods a `Continent` around each primary target that stands on land
    (`:862-874`);
  - counts `worth_of_land_units` vs `worth_of_sea_units` over
    `UnitsManager_MobileLandSeaUnits` — recruitable, non-air units with full
    ammo that the extended weight table accepts, split by the `MOBILE_SEA_UNIT`
    flag or land accessibility (`:876-895`);
  - returns `worth_of_land_units > worth_of_sea_units` (`:900`), with a
    `LANDPLT`/stationary-position fallback when nothing is recruitable
    (`:902-924`).

### 3.4 Oracle — recon and safe distances by `access_flags`

- `GetSafeDistances` (`taskattack.cpp:1102-1155`): the ground scan subtracts
  `SCANNER` if `access_flags & MOBILE_LAND_UNIT`, otherwise `FASTBOAT`
  (`:1137-1146`).
- `UpdateReconUnit` (`taskattack.cpp:1157-1200`): by domain —
  `MOBILE_SEA_UNIT` → `FASTBOAT`/`AWAC` (`:1181-1185`), `MOBILE_LAND_UNIT` →
  `SCOUT`/`SCANNER`/`AWAC` (`:1187-1192`), else (air-only) → `AWAC` (`:1194-1197`).

So the **attack's** ground/air/sea identity is `access_flags`, and its only
observable effects are the recon type and the safe-distance scan source.

### 3.5 Oracle — attack sites / assault / frontal attack are domain-agnostic

- `AiAttack_ChooseSiteForAttacker` (`aiattack.cpp:176-263`): the only surface
  logic is the amphibious special case — a unit that is both land and water
  mobile but not air (`:191-193`); otherwise reachability is `Access_IsAccessible`.
- `AiAttack_GetReach` (`:264-277`), `AiAttack_EvaluateAssault` (`:852-1086`),
  `AiAttack_GetTargetFlags` (`:1244-1290`) — no `MOBILE_*`/`SURFACE_TYPE_*`
  use (grep-verified): targets are chosen from `spotted_units` regardless of
  surface.
- `TaskFrontalAttack` (`taskfrontalattack.cpp`) — no `MOBILE_*`/`SURFACE_TYPE_*`
  flags at all: the group assault is domain-agnostic.

### 3.6 Port status — attack

**Composition is ported; the land/sea switch is not.**

| Oracle | Port (`max_core/src/ai`) | Split? |
|---|---|---|
| `TaskAttackReserve` single pool | `tasks/combat/attack_reserve.rs:11-33,45-115` | single pool, 1:1 (correct) |
| `GetWeightTable` (18 tables + `INVALID_ID`) | `build_orders/weights.rs:11-72` | 1:1 |
| `GetFilteredWeightTable` | `build_orders/weights.rs:79-104` | 1:1 |
| `GetExtendedWeightTable` (surface-reach zeroing) | `build_orders/weights.rs:136-206` | 1:1 |
| `TaskKillUnit` uses `GetExtendedWeightTable(target, 0x01)` | `tasks/combat/common.rs:308-319` | 1:1 |
| `TaskAttack::Init` `access_flags` = all three | `tasks/combat/dispatch.rs:15-17`, `attack_lifecycle.rs:55-60` | ported (init only) |
| **`TaskAttack::BeginTurn` land/sea narrowing** | **absent** | **NOT ported** |
| **`EvaluateLandAttack`** | **absent** (no `worth_of_land`/`worth_of_sea`/`Continent` flood in `combat`) | **NOT ported** |
| `UpdateReconUnit` sea/land/air branches | `attack_lifecycle.rs:201-247` | ported (but dead: always takes the sea branch, see below) |
| `GetSafeDistances` `SCANNER` vs `FASTBOAT` | `attack_targets.rs:174-264` (`:245`) | ported (but always `SCANNER`, see below) |
| `AiAttack_EvaluateAssault` | `attack/attack_assault.rs:16-344` | 1:1, domain-agnostic |
| `AiAttack_ChooseSiteForAttacker` | `attack/attack_order.rs:273-344` | 1:1 (via `Access_IsAccessible`) |
| `TaskFrontalAttack` | `tasks/combat/frontal_attack.rs:200-565` | 1:1, domain-agnostic |

**The consequence of the missing switch.** Because `access_flags` is never
narrowed (it stays `AIR | SEA | LAND`):

- `attack_update_recon_unit` (`attack_lifecycle.rs:228-246`) checks the
  `MOBILE_SEA_UNIT` branch first, so a **ground** attack always requests
  `Escort`/`Awac` (sea/air spotters) instead of `Scout`/`Scanner`/`Awac`.
- `attack_safe_distances` (`attack_targets.rs:245`) always uses `Scanner` for
  the ground scan (the `MOBILE_LAND_UNIT` bit is always set), never `Escort`
  even for a sea attack.

The oracle's `BeginTurn` also consumes a `Randomizer_Generate(21)` roll; the
port consumes no such roll, so the RNG path already diverges for attacks.

### 3.7 What to change — attack

| # | Gap | Oracle | Where |
|---|---|---|---|
| A1 | **`TaskAttack::EvaluateLandAttack` is missing** — the land-vs-sea decision (the `AccessMap` land marking, bridge marking, `Continent` flood around the primary targets, the `worth_of_land_units` vs `worth_of_sea_units` count over recruitable non-air units, the `LANDPLT`/stationary fallback) | `taskattack.cpp:811-937` | new function in `tasks/combat/` (e.g. `attack_land_sea.rs`), consuming the existing `AccessMap`/`Continent` primitives in `ai/strategy/strategy_continents.rs` |
| A2 | **Wire the switch into `BeginTurn`** — replace the "re-set all three only if zero" block with the oracle's `if (op_state == INIT || !Randomizer_Generate(21)) { access_flags = EvaluateLandAttack() ? AIR|LAND : AIR|SEA }` | `taskattack.cpp:281-289` | `attack_lifecycle.rs:50-60` (`attack_begin_turn`); this also adds the missing `Randomizer_Generate(21)` RNG roll |
| A3 | (verification) after A1/A2 the already-ported `attack_update_recon_unit` and `attack_safe_distances` branches become meaningful; add a `phase5_ai_combat` scenario with a sea-side target to pin the `FASTBOAT`/`SUBMARNE`-vs-land branch | `taskattack.cpp:1137-1200` | `attack_lifecycle.rs`, `attack_targets.rs`, `phase5_ai_combat.rs` |

Note there is **no** "separate air attack reserve" to port: the oracle folds air
into `access_flags` (always present) + composition (`aircrafts`/`bomber`) + the
`AWAC` recon branch, exactly mirroring the defense's `LAND_ANTIAIR`/`SEA_ANTIAIR`
folding.

---

## 4. The three combination strategies — mapping

| Combination | Attack mechanism (oracle) | Defense mechanism (oracle) | Port status |
|---|---|---|---|
| **ground + ground** | `EvaluateLandAttack → access_flags = AIR\|LAND` (`taskattack.cpp:811-937,281-289`); composition via `tanks`/`assault_guns`/`missile_launcher`/`infantry`/`ground_defense` (`aiplayer.cpp:982-1010,1023-1027`); recon `SCOUT`/`SCANNER` (`:1187-1192`) | `BASIC_LAND`/`ADVANCED_LAND` (`taskdefensereserve.cpp:189-216`), `LAND_STEALTH` vs `COMMANDO` (`:390-391,410`) | defense 1:1; attack composition 1:1; **the land switch is missing (A1/A2)** |
| **air + air** | `access_flags` always keeps `MOBILE_AIR` (`:272,284,287`); composition `aircrafts`/`bomber`/`air_defense` (`:953-958,993-995,1013-1016`); recon `AWAC` (`:1182,1189,1195`) | `LAND_ANTIAIR` + `SEA_ANTIAIR` (`:218-228,252-263`), split by the buildings' land/sea share (`:355-377`) | 1:1 on both sides (air is folded, not a separate reserve) |
| **sea + sea** | `EvaluateLandAttack → access_flags = AIR\|SEA` (`:287`); composition `fastboat`/`corvette`/`submarine`/`battleships`/`missileboat`/`support_ships` (`:949-980`); `GetExtendedWeightTable` adds `CORVETTE`/`SUBMARNE` for a water-touching target (`aiplayer.cpp:3489-3495`); recon `FASTBOAT`/`AWAC` (`:1181-1185`) | `BASIC_SEA`/`ADVANCED_SEA` (`:230-250`), `SEA_STEALTH` vs `SUBMARNE` (`:393-394,413`) | defense 1:1; attack composition 1:1; **the sea branch is unreachable until A1/A2** |

---

## 5. Summary table

| Area | Oracle (`file:line`) | Port status | What to change |
|---|---|---|---|
| defense: eight domain managers | `taskdefensereserve.cpp:34,36-45` | 1:1 (`defense_manager.rs:22-36`) | — |
| defense: `AddRule` table | `taskdefensereserve.cpp:184-264` | 1:1 (`defense_manager.rs:137-233`) | — |
| defense: `DefenseManager` pool/budget | `defense_manager.cpp:51-106` | 1:1 (`defense_manager.rs:86-121`) | — |
| defense: `EndTurn` threat→budget (air/land/sea/stealth) | `taskdefensereserve.cpp:301-418`, `:49-157` | 1:1 (`defense_reserve.rs:446-648`, `:199-344`) | — |
| attack: `TaskAttackReserve` (single pool, no split) | `taskattackreserve.cpp:27,75-130` | 1:1 (`attack_reserve.rs`) | — |
| attack: domain composition (18 tables) | `aiplayer.cpp:945-1054,3387-3517` | 1:1 (`build_orders/weights.rs`) | — |
| attack: `EvaluateLandAttack` (land/sea switch) | `taskattack.cpp:811-937` | **absent** | A1 |
| attack: `BeginTurn` `access_flags` narrowing | `taskattack.cpp:281-289` | **absent** (init only) | A2 |
| attack: recon / safe distances by `access_flags` | `taskattack.cpp:1102-1200` | ported, but dead (always sea/`SCANNER`) | A3 (reached after A1/A2) |
| attack: assault / frontal / target flags | `aiattack.cpp:852-1086,1244-1290`, `taskfrontalattack.cpp` | 1:1, domain-agnostic | — |

---

## 6. Implementation status

- **Defense — done.** The eight-way domain split (ground/sea ×
  basic/advanced/anti-air/stealth) is a 1:1 port and is test-pinned
  (`defense_reserve_tests.rs`, `phase5_ai_combat.rs`).
- **Attack composition — done.** The domain-oriented weight tables and the
  per-target surface-reach filter are 1:1 (`build_orders/weights.rs`,
  `common.rs:308-319`).
- **Attack domain switch — open (A1/A2).** `TaskAttack::EvaluateLandAttack` and
  its `BeginTurn` wiring are the one missing piece for the owner's "ground/air/sea
  in attack". Until it lands, the attack's recon/safe-distance branches are
  effectively pinned to the sea/`Scanner` path regardless of the actual domain.
  This is the concrete, single-item work for the Developer (v4 Flash), with the
  cross-check against `taskattack.cpp` and a `phase5_ai_combat` sea-side scenario
  to pin the new branch.
