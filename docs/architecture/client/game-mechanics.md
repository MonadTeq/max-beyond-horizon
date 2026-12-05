# M.A.X. game mechanics (verified against the C++ port)

A summary of the rules ported and verified against the `origins/max-cpp-port` oracle
(the source is a line-by-line analysis of the functions, references below). The
file is a "contract": any change to the economy/production/combat requires a
cross-check against it, so that a fix to one mechanism does not break another.

Notation: `raw` — materials, `fuel` — fuel, `gold` — gold, `power` — energy,
`life/workers` — workers.

---

## 1. Resources and their consumption

- `Cargo_ApplyUnitConsumption(unit_type, speed_multiplier, cargo)` (`cargo.cpp`):
  `raw -= Cargo_GetRawConsumptionRate(unit_type, speed_multiplier)`,
  `fuel -= Cargo_GetFuelConsumptionRate(unit_type)`,
  `power -= Cargo_GetPowerConsumptionRate(unit_type)`,
  `life -= Cargo_GetLifeConsumptionRate(unit_type)`,
  `gold -= Cargo_GetGoldConsumptionRate(unit_type)`.
- `Cargo_GetRawConsumptionRate(unit_type, multiplier)`: multiplier 1→1, 2→4, 4→12.
- `Cargo_GetGoldConsumptionRate`: `COMMTWR = 5`, all other types **0** — i.e.
  factory production **does not** consume gold (only `COMMTWR`).
- `Cargo_GetFuelConsumptionRate`: `POWERSTN = 6`, `POWGEN = 2`, the rest 0.
- `Cargo_GetPowerConsumptionRate`: factories/SHIPYARD/LANDPLT/AIRPLT/LIGHTPLT/
  TRAINHAL/GREENHSE/RESEARCH/COMMTWR/MININGST = 1; `POWERSTN` — a producer
  (negative consumption); `POWGEN` — a producer.
- `Cargo_GetLifeConsumptionRate`: `POWERSTN`/`POWGEN`/`HABITAT` — workers.

## 2. Complex, connectors, capacities

- A complex = a connected graph of buildings joined by **connectors**
  (`UnitsManager_UpdateConnectors`, `units_manager.cpp:2051-2225`); merging —
  `AttachToPrimaryComplex`/`AttachComplex` (by the lowest id), splitting —
  `TestConnections`/`DetachComplex`.
- `IsComplexMember`: `(CONNECTOR_UNIT|BUILDING|STANDALONE) && !GROUND_COVER &&
  id != NO_ID`; a completed but not yet unfolded building
  (`ORDER_IDLE/BUILDING_READY`) **does not join** the complex until
  `BuildingReady`.
- The capacity/stock of a complex is the sum over its members:
  `Complex::GetCargoInfo` = `Cargo_GetInventory` (`storage`) +
  `Cargo_GetCargoCapacity` (`ATTRIB_STORAGE` per cargo type). Each storage has
  its own volume: `ADUMP`(raw)/`FDUMP`(fuel)/`GOLDSM`(gold) = 50; `MININGST` = 25;
  `CONSTRCT` = 60; `SPLYTRCK`/`FUELTRCK`/`GOLDTRCK` = 50.
- `Complex::Transfer(delta)` changes the cache and distributes the difference
  over the warehouses in the order of `UnitsManager_StationaryUnits`
  (`TransferCargo`).
- Every turn `Access_UpdateResourcesTotal` recomputes the cache as
  `Cargo_GetNetProduction + Cargo_GetInventory`, and `UnitInfo::UpdateProduction`
  distributes it over the warehouses. A transfer (x-fer) is performed from the
  **common stock** of the complex.

## 3. Production

- **Mobile builder** (constructor/engineer, `MOBILE_LAND_UNIT`): pays
  `Cargo_GetRawConsumptionRate(unit_type, build_rate)` from **its own `storage`**
  (`UnitInfo::UpdateProduction`, `unitinfo.cpp:2904`); on a shortage — a pause,
  `build_time` does not change, a negative value is not allowed.
- **Factory** (SHIPYARD/LIGHTPLT/LANDPLT/TRAINHAL/AIRPLT): with `ORDER_BUILD &&
  state != UNIT_READY` — `Cargo_ApplyUnitConsumption(unit_type, max_build_rate)`
  from the **common stock of the complex** (raw + power + life; `fuel` only via
  power producers, `gold` is not spent). **Start** requires the first turn to be
  paid for (raw+power+life, item 5): otherwise the order is not issued
  (`NotEnoughPower/Workers/Materials`), the queue is not lost. A shortage during
  construction → a pause (`PausedNoMaterials`/`PausedNoPower`/…), `build_time`
  does not change, the queue is preserved.
- Completion: `build_time <= build_rate` → `SpawnNewUnit`; the rate is cut
  according to the stock (`BuildMenu_GetMaxPossibleBuildRate`).
- **Built unit** (factory): stands on the factory's cell, `ORDER_IDLE/STORE`,
  `parent`=factory, `scaler_adjust=4`; it is brought out by the player
  (`ORDER_ACTIVATE` → `ActivateUnit`: `--storage`, `SetParent(nullptr)`, for an
  aircraft `ORDER_MOVE/INIT` + `ScaleUnit(EXPAND)`, for a ground unit — the
  clicked cell). `repeat_build` continues.
- **Building construction** (mobile builder): a site (`LRGTAPE`+`LRGCONES`+
  `LRGSLAB` for buildings, otherwise the small ones; water — without cones,
  angle 1); the builder drives into the center (`PositionInTape`); on completion —
  `UNIT_READY`, markers `BLDMRK1..5` around the ring; **the building unfolds after
  the builder leaves** (`BuildingReady`), the slab remains. **The builder cannot be
  brought out during construction** (`CURSOR_UNIT_NO_GO`) — only an explicit
  `stop` cancels it (`CancelBuilding`).

## 4. Mine and extraction

- `MININGST` with `ORDER_POWER_ON`/`NEW_ALLOCATE`: `cargo.gold += gold_mining ×
  difficulty/4`, `raw`, `fuel` likewise; `difficulty_factor` = 4 (human),
  5 (computer `MASTER`), 6 (`GOD`); `free_capacity = 16 − total_mining`.
- `raw_mining + fuel_mining + gold_mining ≤ 16`; the distribution — the
  `Allocate` dialog (ALLOCFRM).

## 5. Power and workers

- Consumption/production — the rates of item 1 (`cargo.cpp:203-233`): `POWERSTN` +6,
  `POWGEN` +1, while `SHIPYARD`/`LIGHT/LAND/AIRPLT`/`TRAINHAL`/`GREENHSE`/`RESEARCH`/
  `COMMTWR`/`MININGST` — 1 each. The balance of a complex —
  `Σ Cargo_GetNetProduction` (`cargo.cpp:70-130`) + the inventory
  (`Access_UpdateResourcesTotal`, `access.cpp:912-934`).
- **Starting production** (`UnitInfo::StartBuilding`, `unitinfo.cpp:2751-2794`)
  immediately debits `complex->material`, `complex->power`, `complex->workers`
  from the common stock and calls `GameManager_OptimizeProduction`
  (`game_manager.cpp:2555-2584`). If the deficit is not covered (power, fuel,
  workers, materials), `ValidateIndustry` (`production_manager.cpp:677-711`)
  does not let the order start (`ORDER_STATE_BUILD_ABORT`); in the port —
  `BuildError::NotEnoughPower/Fuel/Workers/Materials`, the queue is preserved.
- **Every turn** `TeamUnits::OptimizeComplexes` (`teamunits.cpp:170-175`) →
  `ProductionManager_OptimizeProduction` (`production_manager.cpp:830-901`)
  turns producers on/off and shuts consumers down. The shutdown order on a
  power deficit: `RESEARCH` → `GREENHSE` → `COMMTWR` → construction sites
  (`ValidateIndustry`) → `MININGST` (`OptimizeMiningIndustry`).
- Generators are switched on automatically when there is demand and a fuel stock
  (`OptimizePowerProduction`/`OptimizePowerConsumption`, `production_manager.cpp:
  481-562`, `CheckPowerNeed` `:642-664`); without fuel (`POWGEN` 2, `POWERSTN` 6
  per turn) a producer does not work. Consumers switched off because of a deficit
  are **not** switched back on automatically by C++ — the player (`power on`) or
  the AI does it.
- `HABITAT` (`life = -3`), when workers are short, is switched on by
  `UpdateUnitLifeConsumption` (`production_manager.cpp:366-380`); `TRAINHAL`/
  `GREENHSE`/`RESEARCH` spend 1 worker each.
- **Message above the map** — `ComposeIndustryMessage`/`DrawResourceMessage`
  (`production_manager.cpp:308-330/465-479/792-804`), `MESSAGE_BOX_NOTICE`:
  «Adjustments made:», «Cannot turn X on, power needed.», «More power needed,
  X turned off./on.». The material is chosen by the first deficit: `raw material`,
  `fuel`, `gold`, `power`, `workers`.

## 6. Combat

- The projectile is chosen by the weapon type
  (`ROCKET`/`TORPEDO`/`ALNTBALL`/`ALNABALL`/`ALNMISSL`), it flies in a straight line
  pixel by pixel (`AirPath::Execute`), the trail is `Paths_DrawMissile`
  (`RKTSMOKE`/`TRPBUBLE`, 3 particles per cell).
- A hit → an explosion on the target (`HITEXPLD`/`BLDEXPLD`/`LND/AIR/SEAEXPLD`),
  a miss — `HITEXPLD`; the explosion cycles frames (`frames`, one frame per
  2 ticks), at half of the animation it releases `parent` and destroys the killed
  unit; a ground unit leaves a wreck (`SMLRUBLE`/`LRGRUBLE`,
  `UnitsManager_BuildClearing`), which is cleared by a bulldozer.
- A shot: `PrepareFire` (`firing_recoil_frames`, a flash of `firing_image_base`),
  sound `SFX_TYPE_FIRE`; an explosion — `GEN_XPLD`.

## 7. Movement

- The angle of travel: `Paths_UpdateAngle` (a turn of 45° per tick, movement only
  in the direction of the hull), the turret rotates together with the hull.

---

References: all functions — in `origins/max-cpp-port/src/{cargo,complex,production_manager,
units_manager,unitinfo,access,game_manager,airpath,paths}.cpp`; the details of the
port and the tests — `docs/analysis/visual-1to1-status.md` (§39–§41),
`docs/architecture/
state-model.md`.
