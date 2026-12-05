# Spec for the Developer: coast, speed per shot, splash

Date: 2026-12-04. Author: Analyst (DeepSeek v4 Pro). Addressee: Developer (the Rust port,
`game-client/crates/max_core`).

Sources of truth (in the project's priority order): **Interplay Oracle** (the original
game's data: `origins/max-original/*`, the decoded resources in
`origins/max-original-dasm/tools/SC_UNITS.json`, `PATCHES.RES:SC_ATTRI`/`SC_CLANS`, the map
format `origins/max-original-dasm/formats/wrl.md`), then **Klei Oracle** (`origins/max-cpp-port/` —
"file:line"). The oracles were not modified.

Terminology — per `domain-map.md`: `RocketLauncher`/`ROCKTLCH` — "Rocket Launcher",
`MissileCrawler`/`MISSLLCH` — "Missile Crawler".

---

## 1. Coast (`SURFACE_TYPE_COAST`)

### 1.1. How the original classifies a cell

**Interplay Oracle.** A coast cell in a `.WRL` map is a **separate surface value**,
not "water+land". In the map pass table, byte `2` means "coast"
(`origins/max-original-dasm/formats/wrl.md` §1.6: `0`=land, `1`=water, `2`=coast,
`3`="air"/impassable).

**Klei Oracle.** `enums.hpp:60-66`: `SURFACE_TYPE_LAND=0x1`, `WATER=0x2`,
`COAST=0x4`, `AIR=0x8` — bit flags, but the map stores **exactly one value per cell**
(coast = `0x4`, without the `LAND` bit and without the `WATER` bit):

- `world.cpp:380-412`: `PassData = {LAND, WATER, COAST, AIR}`;
  `surface_map[i] = pass_table[tile_ids[i]]` — a cell's value is entirely determined
  by its tile's pass-table byte.
- Reading the surface: `Access_GetSurfaceType` (`access.cpp:936-948`).
- The "modified" surface: `Access_GetModifiedSurfaceType` (`access.cpp:950-984`) —
  for the ground view a bridge/water platform standing on water/coast makes the cell
  `LAND`; for the sea view (`mode=true`) the platform also gives `LAND`, while the
  bridge leaves the cell as it was (water/coast — a bridge is invisible to a ship).

Real maps contain coast: DESERT_1 — 828 `COAST` cells, SNOW_1 — 634 (checked by the
file bytes, offsets per `formats/wrl.md` §6).

### 1.2. Who can enter the coast

**Klei Oracle** — `Access_IsAccessible` (`access.cpp:107-257`), the only entry point:

- the starting cell cost `result = 4` (quarter-points) (`:114`);
- the surcharge **only for pure water**: `if ((surface_type & SURFACE_TYPE_WATER) &&
  (unit_flags & MOBILE_LAND_UNIT) && unit_type != SURVEYOR) result = 4 + 8;`
  (`:119-121`). For coast (`0x4`) the condition is false — no surcharge;
- the final filter: `if (!(ResourceManager_GetUnit(unit_type).GetLandType() &
  surface_type)) result = 0;` (`:247-249`) — **a unit enters a cell if and only if its
  `land_type` contains the cell surface's bit**. For coast that is the
  `SURFACE_TYPE_COAST` (`0x4`) bit.

**Interplay Oracle** — each type's `land_type` from `SC_UNITS`
(`origins/max-original-dasm/tools/SC_UNITS.json`):

| `land_type` | Types (examples) | Coast |
|---|---|---|
| `LAND` (`0x1`) | 52 types: `TANK`, `ARTILLRY`, `ROCKTLCH`, `MISSLLCH`, `SP_FLAK`, `MINELAYR`, `SCANNER`, `SPLYTRCK`, `BULLDOZR`, `REPAIR`, `FUELTRCK`, … | **forbidden** |
| `WATER` (`0x2`) | 10 types: `CORVETTE`, `FASTBOAT`, `BATTLSHP`, `SUBMARNE`, `MSSLBOAT`, `JUGGRNT`, `SEAMNLYR`, `DOCK`, `SHIPYARD` | **forbidden** |
| `LAND\|WATER\|COAST` (`0x7`) | 8 amphibians: `SCOUT`, `CONSTRCT`, `ENGINEER`, `SURVEYOR`, `CLNTRANS` + the utilities `CNCT_4W`, `LRGTAPE`, `SMLTAPE` | allowed |
| `LAND\|COAST` (`0x5`) | `COMMANDO`, `INFANTRY` | allowed (water forbidden) |
| `WATER\|COAST` (`0x6`) | `SEATRANS`, `CARGOSHP`, `WTRPLTFM`, `BRIDGE` | allowed (land forbidden) |
| `ALL` (`0xF`) | aircraft: `FIGHTER`, `BOMBER`, `AIRTRANS`, `AWAC`, `ALNPLANE` | allowed (air) |

**Result.** Only the types with the `COAST` bit drive on the coast: amphibians,
infantry/infiltrator, sea transports, bridges/platforms and aircraft. **Tanks,
artillery and both missile launchers do not** (their `land_type = LAND`).

### 1.3. Movement cost across the coast

- Entering the coast costs the same as entering land: `4` quarter-points = **1
  movement point** (`Access_IsAccessible` returns `4`; diagonal
  `4*3/2=6 → (6+3)/4=2` per `paths.cpp:318-328`). The water surcharge `12` does not
  apply on the coast.
- Comparison for an amphibian: land `4`, coast `4`, water `12` (3 movement points).
  The `SURVEYOR` exception — its water is `4` (regular, `unit-name-review.md:62`).
- The AI cost map: `AccessMap::Init` (`accessmap.cpp:372-396`) +
  `ApplySurfaceBase` (`accessmap.cpp:152-166`): land `4`, coast `4`, water —
  `water_value` (`8` for types with the `LAND` bit, except `SURVEYOR`, otherwise `4`).
- The turn budget and route markers pay the same cost
  (`Access_IsWithinMovementRange`, `groundpath.cpp:486-492`).

### 1.4. Bridge/platform, stopping, disembarking

- A bridge (`BRIDGE`) on water/coast: for a ground unit the cell counts as `LAND`
  (`access.cpp:169-192`); a water platform (`WTRPLTFM`) — `LAND` for everyone
  (`access.cpp:231-234`). **Regular**: a tank can drive over a bridge lying on the
  coast — for it the cell is land.
- **Stopping on the coast**: there is no prohibition — the rule is the same
  (`Access_IsAccessible`): a unit with the `COAST` bit can end its turn on the coast.
- Disembarking/transport (`taskmove.cpp`):
  - a passenger with the `WATER` bit does not request a sea transport
    (`AttemptTransport`, `taskmove.cpp:370-372`);
  - the disembark point is the first route cell where the passenger type is
    accessible: `Access_IsAccessible(passenger_type, …, AccessModifier_NoModifiers)`
    (`TranscribeTransportPath`, `taskmove.cpp:860`), i.e. on the coast only the types
    with the `COAST` bit disembark;
  - if a cell is impassable for the passenger but passable for a bridge — a bridge
    is built (`taskmove.cpp:913-915`).

### 1.5. Current port state

All chain links were checked; **by the code the port already repeats the oracle**:

- type data: `max_core/src/access.rs:125-312` (`UNIT_TYPE_PROPERTIES`,
  `TANK=0x1`, `SCOUT=0x7`, `COMMANDO=0x5`, `SEATRANS=0x6`, `CORVETTE=0x2` — checked
  against `SC_UNITS` for all 93 types);
- the entry rule: `is_accessible` (`access.rs:379-549`) — a port of
  `access.cpp:107-257`: the water surcharge `:418-423`, the `land_type & surface`
  filter `:543-545`; `modified_surface_type` (`access.rs:345-368`);
- the AI map: `pathfinding.rs:325-376` (`build_access_costs`), the coast branch
  `:353-358` (cost `4` only with the `COAST` bit);
- movement execution: `unit_order.rs:1529-1717` (`ground_path_execute`) re-checks
  every step cell (`:1638-1645`); the cell border crossing is re-checked in
  `unit_move` (`:2261-2280`); route markers — `:1100-1102`;
- map data: `setup.rs:421-449` (`derive_surface_map`), the parser
  `max_assets/src/wrl.rs` (the pass table is read at the correct offset,
  `PASS_TABLE_SURFACES = [LAND, WATER, COAST, AIR]`, `:60-62`);
- the map and minimap clicks use `is_accessible` with the selected unit's type
  (`max_app/src/ui.rs:5722-5728`, `max_app/src/cursor.rs:628-704`).

The tests locking the rule are green (2026-12-04 run: `cargo nextest run -p
max_core --no-default-features` — **142/142** unit tests of
`access::`/`pathfinding::`/`combat::`/`unit_order::`, **14/14**
`phase2_combat` + `turn_based_combat`): `pathfinding_tests.rs:381-416`
(a tank does not enter coast/water, a corvette does not enter the coast),
`access_tests.rs` (amphibians pay the water surcharge) and others.

**The "tanks drive on the coast" symptom contradicts the current code and its
tests.** None of the checked paths (click, minimap, A* route, step execution, cell
border crossing, a map from `.wrl`) lets a tank enter a `COAST` cell.

### 1.6. What to change (Developer)

1. **First reproduce the run's scenario**: the map (planet), the unit type, the cell
   coordinates. If the symptom does not reproduce on the current HEAD — lock the
   behavior with the missing end-to-end test "an `ORDER_MOVE` order for a tank into
   a coast cell refuses/goes around on land" (`Access_IsAccessible` and `AccessMap`
   are covered today, but not the full order pipeline on a real coast map).
2. If the symptom reproduces — localize by points:
   - read `surface_at(x, y)` of the problem cell (expected `0x4`);
   - check for a bridge/platform on the cell (`modified_surface_type` — then it is
     `LAND` regularly and the tank drives **over the bridge**, which is not a
     defect);
   - check the surface in the saved match (V70) — in a save the map lies as bytes,
     as in `.wrl` (`save.md`);
   - verify `unit_type_land_type(Tank) == 0x1` at runtime.
3. Do not change anything in `is_accessible`/`build_access_costs` before the
   reproduction: the change "forbid the coast to ground units" is already not
   needed, and "allow everyone" is a departure from the oracle.

---

## 2. Speed per shot

### 2.1. The oracle rule

**The only point of speed consumption per shot** — `UnitInfo::UpdateInfoDisplay`
(`origins/max-cpp-port/src/unitinfo.cpp:4195-4211`):

```c
int32_t base_speed = GetBaseValues()->GetAttribute(ATTRIB_SPEED);
int32_t base_rounds = GetBaseValues()->GetAttribute(ATTRIB_ROUNDS);
int32_t unit_speed = speed;
unit_speed -= (((shots + 1) * base_speed) / base_rounds) - ((shots * base_speed) / base_rounds);
if (unit_speed < 0) unit_speed = 0;
speed = unit_speed;
```

It is called **after** the `shots` decrement from the tail of `PrepareFire`
(`unitinfo.cpp:4805-4818`):

```c
--ammo;                              // :4805 — always
if (GameManager_RealTime) {          // :4807
    if (shots > ammo) shots = ammo;  // real time: speed is NOT consumed
} else {
    --shots;                         // :4813 — turn-based mode
    if (!GetBaseValues()->GetAttribute(ATTRIB_MOVE_AND_FIRE)) {
        UpdateInfoDisplay();         // :4815-4817 — speed consumption
    }
}
```

The formula's semantics (integer division, `shots` — the **new** value, after the
decrement):

- the shot cost = `floor((s+1)·S/R) − floor(s·S/R)`, where `s` is the `shots` value
  after the shot; the sum over all `R` shots distributes the whole speed `S` (the
  first shots are slightly costlier when `S/R` is not integer);
- the identity after the shots: **`speed = floor(shots · S / R)`**;
- examples (`S`=`ATTRIB_SPEED`, `R`=`ATTRIB_ROUNDS` from `SC_ATTRI`):
  `TANK` (6/2): 3+3 → after the salvo `speed=0`; `ARTILLRY` (12/2): 6+6;
  `ROCKTLCH` (6/2): 3+3; `MISSLLCH` (6/1): one shot costs **6** → `speed=0`;
  `ALNTANK` (8/3): 3+3+2;
- `ATTRIB_MOVE_AND_FIRE == 1` — no consumption (`SCOUT`, `COMMANDO`, `FIGHTER`,
  `BOMBER`, `ALNPLANE`; checked per `SC_ATTRI` — there are no others).

The reverse direction (movement reduces the shots) is already ported in the oracle
and works:

- `Paths_CalculateStep` (`paths.cpp:359-366`): on every step
  `shots = min(shots, rounds · speed / base_speed)` for non-`MOVE_AND_FIRE` —
  in the port `unit_order.rs:1232-1241`;
- air: `Paths_TakeStep` (`airpath.cpp:475-479`) — in the port
  `unit_order.rs:1284-1287`.

Additional facts:

- sabotage (stealth) spends `shots` but does **not** consume speed
  (`units_manager.cpp:4263-4264`) — the port already does so (`combat.rs:1080`);
- the salvo link: in turn-based mode a salvo of `ATTRIB_ROUNDS` shots passes through
  `PrepareFire` entirely (see `ai-port-status.md` "full salvo", 2026-12-04), so in
  total the unit's **whole** `ATTRIB_SPEED` is spent;
- confirmation from the scripting layer: `scripter.cpp:914-915` — the
  `ATTRIB_SPEED` condition is true when `speed != base_speed` (i.e. the speed is
  "damaged" exactly by firing/movement);
- at the turn start the speed is restored to `ATTRIB_SPEED` (port: `game.rs:3542`).

### 2.2. Current port state — **the mechanic is absent**

- `combat.rs:505-602` (`prepare_fire`): there is `--ammo` (`:591`), the real-time
  branch (`:593-596`), `--shots` (`:598`) — **there is no call of the
  `UpdateInfoDisplay` analog**, the speed is not consumed;
- the reverse direction exists (`unit_order.rs:1232-1241`, `:1284-1287`);
- there are no "speed after a shot" tests: invariant C4
  (`combat_tests.rs:1134-1175`) checks only `ammo`/`shots`;
- game effect: a tank after 1 shot must have 3/6 speed, after 2 — 0/6; now it is
  6/6. The unit panel (`unitstats`) also shows an inflated speed.

### 2.3. What to change (Developer)

1. In `combat::prepare_fire`, in the turn-based branch after
   `unit.shots = unit.shots.wrapping_sub(1)` add the port of
   `unitinfo.cpp:4195-4211` for `ATTRIB_MOVE_AND_FIRE == 0`:

   ```
   speed -= (shots+1)*S/R − shots*S/R,  saturated at 0 (u16)
   ```

   (`S = ATTRIB_SPEED`, `R = ATTRIB_ROUNDS` of the base values; `R > 0` for all
   firing types — non-combat units have `rounds = 0`, but the fire order is not
   available to them). Do **not** touch `group_speed` (the oracle does not change
   it).
2. Regression tests (unit + end-to-end): `TANK` 6→3→0; `ARTILLRY` 12→6→0;
   `MISSLLCH` 6→0 (one shot); `ROCKTLCH` 6→3→0; `SCOUT`/`COMMANDO` — no consumption;
   `real_time` — no consumption; after a salvo in TB the speed is not negative and
   `shots` is consistent (`shots = rounds·speed/S`).
3. Extend the invariant catalog (`simulation-invariants.md`, next to C4): "a shot
   of a non-`MOVE_AND_FIRE` unit consumes a `ceil(S/R)`-distributed share of the
   speed".
4. CRC/golden: the behavior changes — re-pin the CRCs and references per the
   procedure (`qa/golden/combat-tb` etc.).

---

## 3. Splash (area damage)

### 3.1. The oracle rule

The splash is controlled by the **`ATTRIB_ATTACK_RADIUS`** attribute ("Blast
radius"), not by the weapon/projectile type.

**Interplay Oracle** (`PATCHES.RES:SC_ATTRI`, read by `teamunits.cpp:43-64` →
`SetAttribute(ATTRIB_ATTACK_RADIUS, attribs.blast_radius)`, `:63`):

- `blast_radius > 0` exists on **exactly one type of the 93** — `ROCKTLCH`
  (**RocketLauncher**, "Rocket Launcher" — the **light** mobile missile launcher,
  8 turns, attack 15, range 7, 2 shots/turn): **radius 2**;
- all the others have **0**, including `MISSLLCH` (**MissileCrawler**, "Missile
  Crawler" — the **heavy** one: 12 turns, attack 22, range 10, 1 shot/turn),
  `ARTYTRRT`, `MSSLBOAT`, `JUGGRNT`, `BOMBER`, `BATTLSHP` and everyone else —
  **single-target damage**.
- The light one's `SC_UNITS` description confirms: "…affect all units within 2
  squares of the target" (`unit-name-review.md:58`); the heavy one has nothing of
  the kind (`:59`).

**Klei Oracle** — application:

- `UnitInfo::Attack` (`unitinfo.cpp:2700-2749`): `if (ATTRIB_ATTACK_RADIUS) →
  AttackAreaTargets(fire_on)` (`:2736-2744`), otherwise a single target
  `Access_GetAttackTarget` (`:2740`).
- `GetAreaAttackTargets` (`unitinfo.cpp:3920-3959`): a `ZoneWalker` walk — a
  Euclidean disc of radius `ATTRIB_ATTACK_RADIUS` from the **impact point**; targets
  are `SELECTABLE`, not `ORDER_IDLE`, valid per `Access_IsValidAttackTarget`
  (visibility is **not** required); a bridge/platform is skipped if the cell is
  occupied (the hit is taken by the unit on it); building deduplication (several
  cells in the hash) with the minimal distance.
- `AttackAreaTargets` (`unitinfo.cpp:3961-3967`): every target receives
  `AttackUnit(this, distance, angle)` — the distance `Access_GetApproximateDistance`
  is passed as `attack_potential`.
- Damage falloff with distance: `UnitsManager_GetAttackDamage`
  (`units_manager.cpp:4958-4980`): `attack_potential > 1` →
  `attack = (5 − potential) · attack / 4`; minimum 1 damage; against a submarine
  from a bomber — additionally `/2`.
- Timing: for missile units (`FIRES_MISSILES`) the hit lands at the projectile
  **fall** moment — `UnitInfo::ExecuteMove` (`unitinfo.cpp:1657-1667`):
  `parent->Attack(grid_x, grid_y)`; for the rest — at the end of the recoil
  `ProgressFire` (`unitinfo.cpp:4855-4857`).
- Target pins: `UnitsManager_PinAttackTargets` (`units_manager.cpp:2542-2566`):
  radius > 0 → pin all area targets (`:2550-2553`), otherwise one (`:2556-2560`).
  This is synchronization (network); **the damage at the fall is recomputed anew**
  from the impact point.

### 3.2. How the heavy one differs from the light one

| | `ROCKTLCH` RocketLauncher (light) | `MISSLLCH` MissileCrawler (heavy) |
|---|---|---|
| `SC_ATTRI` Blast radius | **2** (area) | **0** (single target) |
| Attack / range / shots | 15 / 7 / 2 | 22 / 10 / 1 |
| Turns to build | 8 | 12 |

### 3.3. Current port state

- Data: `BASE_UNIT_VALUES` (`unit_values_tables.in`, generated from `SC_ATTRI`,
  checked against the serialized TeamUnits of the real save
  `origins/max-original/SAVE1.CAM`): `ROCKTLCH attack_radius=2` (line 115),
  `MISSLLCH attack_radius=0` (line 117), the other 91 types — 0.
- Logic: `combat.rs:437-495` (`attack`: the radius branch `:484-485`),
  `get_area_attack_targets` (`:366-410`), `attack_area_targets` (`:413-428`),
  `get_attack_damage` (`:70-91`, the `(5−potential)/4` falloff); the hit at the
  projectile fall — `unit_order.rs:2090-2095` (`missile_path_execute`) and
  `:1486-1494` (`execute_move`, a projectile without a path); pins —
  `game.rs:2404-2442`, unpinning — `game.rs:2372-2397`.
- Tests green (2026-12-04 run): `area_attack_hits_all_targets_in_radius`
  (`combat_tests.rs:88-115`), `area_attack_scales_damage_with_distance`
  (`phase2_combat.rs:173-226`, center 5 damage / neighbor 1), the integration
  `missile_weapon_classes_impact_after_flight` etc.

**Conclusion:** in the current port code the splash is selected by the base values'
`attack_radius`, and the data matches the Interplay Oracle — **`MISSLLCH` cannot hit
an area**. The symptom "the heavy missile launcher damages several units at once"
contradicts the code and the data.

### 3.4. What to change (Developer)

1. Reproduce the run's scenario (type, target, impact cell). If it does not
   reproduce on the current HEAD — lock the missing regression test: a
   `MissileCrawler` against a group of enemies damages **exactly one** target; a
   `RocketLauncher` — all targets in the radius-2 disc with damage falloff (5 → 1
   against a tank), targets outside the radius are untouched.
2. If the symptom reproduces — read at the shot moment
   `unit.base_values.attack_radius` (expected 0 for `MissileCrawler`, 2 for
   `RocketLauncher`) and the impact cell's surface/composition; check the
   `unit_values_tables.in` table (whether it was regenerated from a wrong source)
   and the values in the saved V70 match (`save.md`: `attack_radius` is a
   serializable `UnitValues` field).
3. The rule "splash = `ATTRIB_ATTACK_RADIUS`, single-target otherwise" must **not**
   be changed: it covers both the Interplay data (only `ROCKTLCH` has radius 2) and
   all the other 92 types.

---

## Summary of the changes for the Developer

| # | Mechanic | Port status | Action |
|---|---|---|---|
| 1 | Coast | by the code matches the oracle (data + `is_accessible` + map + step execution), tests green | reproduce the symptom; add an end-to-end `ORDER_MOVE` test on a coast map; localize by the §1.6 points |
| 2 | Speed per shot | **absent**: `prepare_fire` does not consume the speed (`combat.rs:591-601`) | port `unitinfo.cpp:4195-4211` into the turn-based branch of `prepare_fire`; tests; the invariant; CRC/golden re-pin |
| 3 | Splash | by the code and data matches the oracle (only `ROCKTLCH` radius 2), tests green | reproduce the symptom; add the regression test "MissileCrawler — one target, RocketLauncher — an r=2 disc" |

Before change #2, the coordinator/owner must approve: the behavior change will
affect the CRCs, the combat golden frames and the match balance expectations (speed
after firing).
