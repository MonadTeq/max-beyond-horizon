# The original's strategies, per the oracle (A1)

Author: Analyst (DeepSeek v4 Pro). Purpose: the complete, oracle-cited catalog of
the ten `AiStrategy` values of the original — selection, activation conditions,
what each strategy changes (buildings, units, research), how it switches off,
and the original's explicit cheating with a Fair Play decision per item. This
document is the canonical source for the strategic layer of the AI
(`docs/ai/`); the shorter §2.1 digest lives in
[scripted-ai-training.md](../development/scripted-ai-training.md#L275).

## Canon

- [ai-plugin-design.md](../architecture/ai-plugin-design.md) — N1 (line 163),
  N2 (164), N3 (165), N4 (166), N5 (167), N6 (168), N7 (169), N8 (170), N9
  (171), N10 (172), N11 (173), N12 (174); §3.4 the command contract (264);
  §4.5 the fallback ladder (468); §4.6 the event stream (488); §9.6 oracle
  notes on the cheating (1654–1661) and the accepted owner verdict (1666–1672).
- [scripted-ai-training.md](../development/scripted-ai-training.md) §2.1
  (282–379) — the strategy digest this document expands with line-precise
  oracle citations.
- [ai-port-status.md](../analysis/ai-port-status.md) "What matches 1:1" (12–17)
  and the divergences table (19–30).
- Oracle (read-only): `origins/max-cpp-port/src/aiplayer.cpp`, `ai.cpp`,
  `enums.hpp`, `continent.cpp`, `survey.cpp`, `taskmanagebuildings.cpp`,
  `taskcreatebuilding.cpp`, `taskdefensereserve.cpp`, `taskkillunit.cpp`,
  `taskattack.cpp`, `maxregistryhandler.cpp`, `scripter.cpp`.
- The layer design that consumes this study:
  [strategic-layer-design.md](strategic-layer-design.md) (the Architect's
  draft; owner decisions of 2026-12-06 — one layer, Lua later, both triggers).
- Terminology: [glossary.md](glossary.md) — the layer terms (`Strategy`,
  `Directive`, `enemy_pressure`, …) in their canonical sense.

## 1. The enum and its single consumer

`AiStrategyType` (`enums.hpp:306-318`): `AI_STRATEGY_RANDOM` (0), `DEFENSIVE`
(1), `MISSILES` (2), `AIR` (3), `SEA` (4), `SCOUT_HORDE` (5), `TANK_HORDE` (6),
`FAST_ATTACK` (7), `COMBINED_ARMS` (8), `ESPIONAGE` (9), `AI_STRATEGY_MAX` (10).

The strategy is a per-team field of `AiPlayer` (`aiplayer.hpp:55`) written
exactly once per match by `AiPlayer::SelectStrategy` (`aiplayer.cpp:3719-4089`),
called from `Ai_SetupStrategy` (`ai.cpp:116-120`) during mission setup.
`Ai_SetupStrategy` also renames the team to "Computer".

The Rust port keeps the same shape: `max_core::enums::AiStrategy`, the field
`AiPlayer::strategy` (`max_core/src/ai/strategy.rs:110-122`) and
`ai_setup_strategy` (`max_core/src/ai/setup.rs:55-80`).

## 2. Selection — the complete mechanics

`SelectStrategy` (`aiplayer.cpp:3719-4089`; port
`max_core/src/ai/strategy/strategy_choice.rs:54-368`):

1. **Map model** — an `AccessMap` of the whole 112×112 map: land = 2, water and
   coast = 1, the rest = 0 (`aiplayer.cpp:3727-3744`). Terrain is public
   knowledge in the original (the human also sees the full map), so this step
   is not cheating by itself.
2. **Continents** — every land cell seeds a flood fill; the fill is kept only
   when `IsViableContinent(false, team)` holds, i.e. the mass has a 4×4 flat
   landing site **without** the proximity check (`aiplayer.cpp:3746-3757`).
3. **TankHorde force** — with `opponent >= OPPONENT_TYPE_AVERAGE`: the largest
   continent is measured, then every continent is examined under the gate
   `largest ≤ 80 || this continent ≥ 80` (`aiplayer.cpp:3765-3784`): an
   examined continent passing the proximity-checked `IsViableContinent(true)`
   adds 1, a non-viable one **poisons** the score to 100. With the largest
   ≤ 80 every continent is examined, so one non-viable continent kills the
   force; in the mixed case (largest > 80) the smaller viable continents are
   ignored, so the force is possible with more than one viable continent in
   total. The score is forced to 1/6/12/24 (Average/Expert/Master/God) only
   when it ends at exactly 1 (`:3786-3804`).
4. **Viable continent list** — `TestIsolated` per continent, then keep only
   `IsViableContinent(true, team)`; when the largest is > 80 cells, drop all
   continents < 80 cells (`aiplayer.cpp:3807-3830`).
5. **Scores** (`aiplayer.cpp:3845-3880`; `count` — viable continents; `close` —
   `IsCloseProximity`, a bounding-box size test: both bbox sides ≤ 2 ×
   `proximity_range` (`continent.cpp:113-119`); `isolated` — isolated):

   | Strategy | Score | Gate |
   |---|---|---|
   | Missiles | `count` | always |
   | Defensive | `count` | Apprentice+; on Average+ and TankHorde not forced — another `count` |
   | ScoutHorde | `1` when `isolated > 0`, else `count` | Average+ and TankHorde = 0; ×2 on Master+, another ×2 on God |
   | Air | `2 × close` | always |
   | Sea | `2 × isolated` | always |
   | FastAttack | `count − close` | always |
   | CombinedArms | `2 × (count − close)` | always |
   | Espionage | `count` | Expert+ |
   | TankHorde | forced step 3 | one large landmass, Average+ |

6. **Forced override** — `menu_team_strategy_setting[team]` is matched
   case-insensitively against the ten names (`aiplayer.cpp:3884-3907`); a
   recognized name **with a zero score** does not force anything and the
   weighted roll runs instead. `random` and unknown names behave the same way.
7. **Weighted roll** — when the result is still `RANDOM`: sum the scores of all
   strategies; exclude (set to 0) the strategies already taken by other
   computer teams, but only if at least one potential strategy remains;
   `Randomizer_Generate(total) + 1` walks the scores in enum order
   (`aiplayer.cpp:3909-3955`).
8. **Continent filter by strategy** (`aiplayer.cpp:3957-3982`): Sea keeps only
   isolated continents; FastAttack and CombinedArms drop close-proximity ones;
   Air keeps only close-proximity ones.
9. **Start-position knowledge** — when more than one continent remains, every
   continent whose filler cell matches another computer team's **starting
   position** is erased (`aiplayer.cpp:3984-3998`); `Continent::IsDangerousProximity`
   also keeps the landing site away from enemy starts (`continent.cpp:32-47`,
   `proximity_range + 4`, `continent.cpp:54-55`). This is setup-time knowledge
   a human does not have (see §5).
10. **Map-center preference** — Defensive/Air/Sea/Espionage keep only the outer
    half by distance from the map center (`aiplayer.cpp:4000-4026`); ScoutHorde
    keeps continents within 2× the minimum center distance
    (`aiplayer.cpp:4028-4051`).
11. **Landing and rolls** — one continent is rolled by size;
    `SelectLandingSite(team, strategy)` (`aiplayer.cpp:4053-4072`,
    `continent.cpp:135`); then `RollTeamMissionSupplies(SelectTeamClan())`,
    `RollGreenhouseRatio()`, `RollMinefieldDensity()` (`aiplayer.cpp:4075-4078`).
    No viable continent at all → the team is set to `TEAM_TYPE_NONE` and the
    match drops the team (`aiplayer.cpp:4082-4088`).

The strategy is also surfaced to the settings/UI and the scripter:
`maxregistryhandler.cpp:104-130`, `scripter.cpp:1889-1898` (the tokens
`RANDOM`, `DEFENSIVE`, … `ESPIONAGE`).

## 3. What each strategy changes

Common to all: the clan roll (§3.1), the greenhouse ratio and the minefield
density (§3.2), the starting loadout (§3.3), the weight multipliers (§3.4), the
strategic build orders (research/upgrades, §3.5), the expansion plants (§3.6),
the defense-reserve composition (§3.7) and the two special-case exceptions
(§3.8).

### 3.1 Clan by strategy — `SelectTeamClan` (`aiplayer.cpp:1109-1189`; port `strategy_choice.rs:369-426`)

| Strategy | Clan (roll of 7, `generate(7) != 0` → primary) |
|---|---|
| Defensive | SevenKnights, else AxisInc |
| Missiles | AyersHand, else AxisInc |
| Air | TheChosen, else AxisInc |
| Sea | CrimsonPath, else AxisInc |
| ScoutHorde | SacredEight (always) |
| TankHorde | Musashi (always) |
| FastAttack | SacredEight (always) |
| CombinedArms | VonGriffin / AyersHand / Musashi (a second roll), else AxisInc |
| Espionage | CrimsonPath, else VonGriffin |
| Random | unreachable — `SDL_assert(0)` (`aiplayer.cpp:1179-1181`) |

The clan is written to `menu_team_clan_setting` and
`ResourceManager_InitClanUnitValues` applies the clan attribute modifiers
(`aiplayer.cpp:1184-1188`).

### 3.2 Greenhouse ratio and minefield density

`RollGreenhouseRatio` (`aiplayer.cpp:1191-1215`; port
`strategy_choice.rs:427-440`):

| Strategies | Ratio |
|---|---|
| Defensive, Air, Sea | `generate(6) + 7` → 7…12 |
| ScoutHorde, TankHorde | 5 |
| Missiles, FastAttack, CombinedArms, Espionage | `generate(4) + 4` → 4…7 |

`RollMinefieldDensity` (`aiplayer.cpp:1217-1255`; port
`strategy_choice.rs:441-477`) — only with `opponent >= AVERAGE`:

| Strategies | Density |
|---|---|
| Defensive | `(generate(7) + generate(7)) × 12` → 0…144, always |
| Air, Sea | 49/100 chance (`generate(100) + 1 < 50`) of `(g5 + g5) × 6` → 0…48, else 0 |
| Missiles, FastAttack, CombinedArms, Espionage | 24/100 chance (`generate(100) + 1 < 25`) of 0…48, else 0 |
| ScoutHorde, TankHorde | 0 |

### 3.3 Starting loadout — `RollTeamMissionSupplies` (`aiplayer.cpp:1305-1645`; port `max_core/src/ai/supplies.rs:158-661`)

After the mission handler fills the loadout (`aiplayer.cpp:1325-1330`), the
strategy arms add units while `AddUnitToTeamMissionSupplies` (`:1257-1284`)
still fits the ≤ 20 unit cap and the team gold. The campaign/skirmish split in
the bullets below is the `GetVictoryConditionsFactor()` gate (`:1286-1303`):
2 — non-DURATION or DURATION ≥ 200 turns — takes the campaign path (`> 1`),
0/1 (DURATION under 200) the skirmish one. `ChooseInitialUpgrades` (§3.5)
spends a strategy-specific fraction of the gold **inside** the roll.
Signature purchases per strategy:

- **Defensive** (`:1333-1379`): Engineer, Scanner, MissileCrawler, Tank,
  Constructor (8), a Surveyor and a MineLayer (16) on campaign maps, and
  upgrades for `(g(5) + 4)/16` of the gold; in skirmish — a Scout, upgrades for
  half the gold and a Tank/MissileCrawler block.
- **Missiles** (`:1381-1416`): Scanner, MissileCrawler, Tank, Engineer, Scout,
  Constructor, upgrades for `(g(5) + 4)/16`, then Tank + MissileCrawler pairs
  while gold lasts.
- **Air** (`:1418-1456`): Scout, Scanner, MissileCrawler, Constructor (4),
  Engineer (8), upgrades for `(g(4) + 1)/16`; in skirmish — upgrades for half
  the gold, then MissileCrawlers; on campaign maps — Constructor (40) waves.
- **Sea** (`:1458-1502`): Scanner, MissileCrawler, Engineer, Constructor,
  upgrades for `(g(4) + 1)/16`, MobileAntiAir, three Scouts; skirmish —
  upgrades for half the gold, then Scouts; campaign — Constructor (40) waves.
- **ScoutHorde** (`:1504-1513`): Engineer, upgrades for `(g(4) + 2)/8`, then
  Scouts while gold lasts.
- **TankHorde** (`:1515-1536`): Scanner, Scout, Tank, Scout, Tank, Scout, Tank,
  Repair, upgrades for `(g(6) + 1)/8`, two more Tanks, an Engineer on campaign
  maps, then Tanks while gold lasts.
- **FastAttack** (`:1538-1573`): Engineer, Scout, AssaultGun, Scout,
  AssaultGun, Constructor, upgrades for `(g(5) + 3)/12`, a Surveyor on campaign
  maps, then Scout + 2×AssaultGun + Scout groups.
- **CombinedArms** (`:1575-1607`): Scanner, MissileCrawler, Tank, Scout,
  Engineer, Constructor, a Surveyor on campaign maps, one more MissileCrawler
  and Tank, upgrades for `(g(10) + 3)/16`, then Scout + MissileCrawler + Tank
  groups.
- **Espionage** (`:1609-1641`): Engineer, Scanner, MissileCrawler, Scout,
  Constructor, upgrades for `(g(11) + 2)/16`; skirmish — Tank + MissileCrawler
  pairs; campaign — Constructor (20) waves.

### 3.4 Weight multipliers — `UpdateWeightTables` (`aiplayer.cpp:99-158`; port `weight_tables.rs:673-722`)

`RebuildWeightTables(type, factor)` multiplies the type's weight in **all 18**
weight tables (`aiplayer.cpp:70-97`). Per strategy:

| Strategy | Multipliers |
|---|---|
| Defensive | GunTurret ×3, AntiMissile ×3, AntiAir ×3 |
| Missiles | MissileCrawler ×5, MissileCruiser ×5 |
| Air | Fighter ×5, Bomber ×5 |
| Sea | Escort, Corvette, Submarine, Gunboat, MissileCruiser — ×2 each |
| ScoutHorde | Scout added to the tank/assault-gun/ground-defense/missile-launcher tables (+1/+2/+1/+1) and Scout ×10 |
| TankHorde | Tank ×10 |
| FastAttack | AssaultGun ×3, Bomber ×2, MobileAntiAir ×2, Corvette ×2, Escort ×2 |
| CombinedArms | Tank ×5, MissileCrawler ×5 |
| Espionage | Submarine ×4, Infiltrator ×4, MissileCrawler ×2, MissileCruiser ×2 |
| Random | nothing (no switch arm; `aiplayer.cpp:99-158` has no `RANDOM` arm) |

These multipliers are what the training tree mirrors as **data** —
`StrategyProfile::weights` (`max_drivers/src/bt/profile.rs:115-185`, the table
values in `max_drivers/src/bt/profile/tables.rs`).

### 3.5 Strategic build orders (research/upgrades) — `ChooseStrategicBuildOrders` (`aiplayer.cpp:1700-1933`; port `max_core/src/ai/build_orders/strategic.rs:102`)

`mode == true` (the pre-landing `ChooseInitialUpgrades` path, `:2056-2073`)
adds only the reconnaissance needs and the first orders; `mode == false` (the
per-turn `BeginTurn` path, `:2497-2521`) adds the full list and immediately
calls `ProcessBuildOrders` (`:1928-1930`). The per-strategy lists:

- **Defensive** (`:1742-1760`): AntiMissile/RANGE+ATTACK; then Radar/SCAN,
  GunTurret/ATTACK+ROUNDS+ARMOR+HITS+RANGE, AntiAir/ROUNDS+RANGE+ATTACK.
- **Missiles** (`:1762-1781`): MissileCrawler/RANGE; then Scanner/SCAN+SPEED,
  MissileCrawler/ATTACK+SPEED, MissileCruiser/RANGE+ATTACK+SPEED,
  Escort/SCAN+SPEED.
- **Air** (`:1783-1801`): Fighter/ATTACK+RANGE, Bomber/ATTACK; then
  Fighter/ROUNDS+HITS+ARMOR, AWAC/SCAN, Bomber/ROUNDS+HITS+ARMOR.
- **Sea** (`:1803-1830`): Gunboat/ATTACK+ARMOR+HITS, MissileCruiser/RANGE;
  then Submarine/ATTACK+SCAN, Gunboat/ROUNDS, MissileCruiser/ATTACK,
  Escort/ATTACK+ROUNDS+RANGE+SPEED+SCAN, Corvette/ATTACK+ROUNDS+SPEED+SCAN.
- **ScoutHorde** (`:1832-1837`): Scout/ATTACK+ARMOR+HITS+SPEED.
- **TankHorde** (`:1839-1851`): Scout/SPEED, Tank/ATTACK+ROUNDS+HITS+ARMOR+
  SPEED+RANGE.
- **FastAttack** (`:1853-1885`): Scout/SCAN, AssaultGun/ATTACK+ROUNDS+RANGE;
  then AssaultGun/SPEED, Scout/ATTACK+SPEED, MobileAntiAir/ATTACK+ROUNDS+
  RANGE+SPEED, Bomber/ATTACK, Escort/*, Corvette/RANGE+ROUNDS+ATTACK+SPEED+
  SCAN.
- **CombinedArms** (`:1887-1904`): MissileCrawler/RANGE, Tank/ATTACK+ARMOR+
  HITS; then Scanner/SCAN+SPEED, MissileCrawler/ATTACK+SPEED, Tank/ROUNDS+
  SPEED.
- **Espionage** (`:1906-1924`): Infiltrator/SCAN+SPEED, MissileCrawler/RANGE;
  then Submarine/ATTACK+SCAN, Scanner/SCAN, AWAC/SCAN, MissileCruiser/RANGE,
  APC/SPEED.

Reconnaissance needs (`mode == true`, `:1703-1717`): Missiles/CombinedArms
check the Scanner scan vs spotted enemy ranges, Air checks the AWAC, Sea checks
the Escort.

### 3.6 Expansion plants — `TaskManageBuildings::PlanNextBuildJob` (`taskmanagebuildings.cpp:1011-1219`, the strategy switch at `:1073-1143`; port `plan_next_build_job`, `max_core/src/ai/tasks/build/plan.rs`, the strategy match at `:262-435`)

After the shared economy buildings, the strategy expands into
`total_unit_count / 3` plants:

| Strategy | Expansion |
|---|---|
| Defensive | LIGHTPLT only |
| Missiles | none |
| Air | AIRPLT (one first, then mass) |
| Sea | SHIPYARD (one first, then mass) |
| ScoutHorde | LIGHTPLT |
| TankHorde | LANDPLT |
| FastAttack | LIGHTPLT + LANDPLT (the demand is halved) |
| CombinedArms | LANDPLT |
| Espionage | TRAINHAL (one first, then mass) |

### 3.7 Defense reserve — `TaskDefenseReserve` (`taskdefensereserve.cpp:184-264`)

The reserve rules depend on the strategy:

- no Tank ×12 for Air/FastAttack/ScoutHorde (`:192-195`);
- Infiltrator ×4 added for Espionage (`:197-199`);
- no Bomber ×6 for TankHorde (`:201-203`);
- no AssaultGun ×4 for Missiles (`:209-211`);
- no RocketLauncher ×5 / MissileCrawler ×10 for FastAttack and ScoutHorde
  (`:213-216`);
- no Fighter ×12 for FastAttack (`:220-222`), no MobileAntiAir ×6 for Air
  (`:224-226`);
- no Submarine ×6 / Gunboat ×6 for Air/FastAttack/ScoutHorde (`:232-239`), no
  Submarine for TankHorde (`:234-236`);
- no Bomber ×6 for Sea and TankHorde (`:244-246`);
- no Escort ×6 for Air (`:254-256`), no Fighter ×12 for Sea/FastAttack/
  ScoutHorde (`:258-261`).

### 3.8 Special-case exceptions

- `TaskKillUnit`: the SCOUT entry of the extended weight table is allowed for a
  land hunt only when the strategy **is** ScoutHorde (`taskkillunit.cpp:103-104`);
- `TaskAttack::PlanMoveForReconUnit`: the recon leader steps off non-land only
  when the strategy is **not** ScoutHorde (`taskattack.cpp:1673-1675`);

## 4. Activation and switch-off

1. **Activation** — one-shot, during mission setup (§2). There is **no
   mid-game re-selection anywhere in the oracle**: `strategy` is written only in
   `SelectStrategy` (`aiplayer.cpp:3882-3954`), resolved once in `BeginTurn`
   (§4 item 2) and read everywhere else.
2. **`AI_STRATEGY_RANDOM` is not a playable strategy** — it is the
   "not yet chosen" state. If a match somehow reaches the first turn with
   `RANDOM` (e.g. the score table produced nothing), `BeginTurn`'s `need_init`
   block resolves it from the team clan (`aiplayer.cpp:2249-2275`): TheChosen →
   Air, CrimsonPath → Sea, AyersHand → Missiles, SacredEight → FastAttack,
   SevenKnights → Defensive, the rest → CombinedArms. Port:
   `max_core/src/ai/strategy/strategy_turn.rs:163-171`.
3. **Switch-off** — the strategy never switches off; it is a match constant. It
   is saved and loaded with the player (`FileSave` writes it first,
   `aiplayer.cpp:4095`; `FileLoad` reads it first, `:4132`; the V70 format has
   one extra `unused_field`, `:4134-4137`). A forced setting whose score is
   zero silently falls back to the roll (§2 item 6) — the only "strategy
   change" the oracle knows. Consequences for the strategic layer: any
   mid-match strategy switching is a **new driver-layer mechanism** (A3), not
   an oracle behavior, and must not touch the builtin port (N1).

## 5. The original's cheating — the explicit list and the Fair Play decision

The builtin port (`max_core/src/ai`) is a bit-for-bit port and keeps every item
below **as is** (N1, the CRC gates of
[ai-port-status.md](../analysis/ai-port-status.md) §Phase 5). The decision
table is about what the **driver layer** may inherit.

| # | Cheat (oracle fact) | Where | Builtin port | Driver layer (Fair Play) |
|---|---|---|---|---|
| C1 | Mining expansion scans the **raw deposit map without the survey mask**: `IsViableMiningSite` reads `ResourceManager_CargoMap` `& 0x1F` ≥ 8 over the whole region — the AI knows ≥ 8 deposits it never surveyed | `taskmanagebuildings.cpp:687-729`, the read at `:700-702`; the caller `IsSafeSite` at `:819-820` (`:731-837`) | keep 1:1 (the port's site ore preference still reads raw amounts — `max_core/src/ai/tasks/create/create_building_plan.rs:45-52`, a port addition over the C++ volume search) | **not carried** — the projection carries only explored cells: `PlayerView.map.resources` is gated by `ResourceMapEntry::is_visible_to` (`max_core/src/observer.rs:510-513`), and the tree's `E_mine` scores only `view.map.resources` (`max_drivers/src/bt/heuristics/scoring.rs:63-120`). Owner record: «the AI does not inherit the original's cheating — a deliberate difference, not a bug» (`ai-plugin-design.md:1666-1672`) |
| C2 | Bridge-path planning reads the raw deposit map to avoid high-cargo cells | `TaskCreateBuilding::PopulateMap`, `taskcreatebuilding.cpp:1300-1308` | keep 1:1 | **not carried** — the same projection gate as C1 |
| C3 | `SelectStrategy` analyzes **the whole map's continents** (surface, proximity, isolation) before landing | `aiplayer.cpp:3727-3830` | keep 1:1 (setup-time) | **not needed in that form** — the driver never picks a landing site: `DriverPhase::SiteSelect`/`Deploy` are declared but the host does not deliver them yet (`ai-plugin-design.md:342-352`); a driver that wants a geography read must recompute continents from the public `ViewMap.surface` (`observer.rs:152-166`) — terrain is not fogged, so this is Fair Play by construction |
| C4 | The landing avoids **enemy starting positions**: continents holding another team's start are erased, and `IsDangerousProximity` rejects sites within `proximity_range + 4` of an enemy start | `aiplayer.cpp:3984-3998`, `continent.cpp:32-47,54-55` | keep 1:1 (setup-time) | **not carried** — `PlayerView` has no enemy start positions (the honest projection), so a driver cannot know them; no event may add them (N12: not derivable from the view) |
| C5 | `IsFavorableMiningSite` goes through `Survey_GetTotalResourcesInArea` with `mode == false` | `taskmanagebuildings.cpp:638-659` → `survey.cpp:206-208` | keep 1:1 | **not an unmasked read** — note for accuracy: `mode == false` builds the mask as `0x0000 | hash_team_id` (`survey.cpp:169-181`), so this path counts only cells the team surveyed; the *unmasked* knowledge of the site choice comes from C1's scan feeding the region search. The §9.6 note lists both paths (`ai-plugin-design.md:1654-1657`); the honest reading is: C1 is the unmasked leak, C5 is masked |
| C6 | The AI knows where its own units stand even while hidden — own-unit knowledge is trivially fair (a human always sees his own units) | — | as is | **carried** — `PlayerView.own_units` is the full projection (`observer.rs:168-271`) |
| C7 | Threat maps are built from **spotted** enemy units only (`DetermineThreats` iterates `spotted_units`) | `aiplayer.cpp:644-716` | keep 1:1 | **carried honestly** — the driver builds its own `ThreatMap` from `PlayerView.visible_units` with the visible/spotted weight split (`max_drivers/src/bt/blackboard.rs:36-111`), never from `AiState` (`ai-plugin-design.md` §4.6.8) |

Decision summary: the builtin keeps C1–C5 bit-for-bit (N1 wins there); the
driver layer gets C6/C7 in the honest form and **nothing** of C1/C2/C4
(N5/N12). C3 is replaced by a fair recomputation from the public surface when
(and only when) the driver needs geography.

## 6. Port map (oracle → Rust)

| Oracle | Port |
|---|---|
| `enums.hpp:306-318` | `max_types/src/enums/teams.rs:227` `AiStrategy`, re-exported as `max_core::enums` (`max_core/src/lib.rs:124`); the `ALL` list used by the BT — `max_drivers/src/bt/profile/strategy.rs:427-429` |
| `ai.cpp:116-120` | `max_core/src/ai/setup.rs:55-80` `ai_setup_strategy` |
| `aiplayer.cpp:3719-4089` | `max_core/src/ai/strategy/strategy_choice.rs:54-368` |
| `aiplayer.cpp:1109-1189` | `strategy_choice.rs:369-426` |
| `aiplayer.cpp:1191-1215,1217-1255` | `strategy_choice.rs:427-477` |
| `aiplayer.cpp:1305-1645` | `max_core/src/ai/supplies.rs:158-661` |
| `aiplayer.cpp:99-158` | `max_core/src/ai/weight_tables.rs:673-722` |
| `aiplayer.cpp:1700-1933` | `max_core/src/ai/build_orders/strategic.rs` (the switch at `:42-56`, the body at `:102`) |
| `aiplayer.cpp:2056-2073` | `max_core/src/ai/supplies.rs` (the `ChooseInitialUpgrades` path) |
| `aiplayer.cpp:2249-2275` | `max_core/src/ai/strategy/strategy_turn.rs:163-171` |
| `taskmanagebuildings.cpp:1011-1219` (`PlanNextBuildJob`; the strategy switch at `:1073-1143`) | `max_core/src/ai/tasks/build/plan.rs` (`plan_next_build_job`; the strategy match at `:262-435`) |
| `taskdefensereserve.cpp:184-264` | `max_core/src/ai/tasks/combat/defense_reserve.rs` (`defense_reserve_new` — the eight managers and the `AddRule` table) |
| `taskdefensereserve.cpp:301-418,49-157` | `max_core/src/ai/tasks/combat/defense_reserve.rs` (`defense_reserve_end_turn`: `base_distances`, `base_threat`, `is_adjacent_to_water`, `plan_defenses` at `GoalPercent = 50`) |
| §3.7 reserve composition (driver data) | `max_drivers/src/bt/profile/reserve.rs` + `Condition::ReserveBelowQuota`/`UnitRole::DefenseReserve` |
| strategy data of §2.1 | `max_drivers/src/bt/profile/strategy.rs:48-315` + `profile/tables.rs` |
