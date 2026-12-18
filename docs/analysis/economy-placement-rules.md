# Economy building placement rules — oracle vs port

Five rules of economy building placement, cross-checked against the Klei C++
oracle (`origins/max-cpp-port/`) and the Rust port
(`game-client/crates/max_core/`). For every rule: the oracle behaviour with
`file:line`, the port status with `file:line`, and what (if anything) to change.

Sources:

- Oracle — `origins/max-cpp-port/src/taskmanagebuildings.cpp`,
  `taskcreatebuilding.cpp`, `taskobtainunits.cpp`, `taskconnectionassistant.cpp`,
  `task_manager.cpp`, `aiplayer.cpp`.
- Port — `game-client/crates/max_core/src/ai/tasks/create/*`,
  `ai/tasks/build/*`, `ai/supplies.rs`, `ai/tasks/create/site_marking.rs`.

---

## 1. Mines may be placed flush if it pays (more resources)

**Rule.** Adjacent mines are allowed when they are profitable (more deposit
resources). The driver is deposit coverage, not an adjacency bonus.

**Oracle.**

- `TaskManageBuildings::EvaluateSiteValue` (`taskmanagebuildings.cpp:590-636`) —
  for `MININGST` the site value is `raw + gold + fuel` of the mine's own 2×2
  footprint (`Survey_GetTotalResourcesInArea(site, 1)`), plus a ×100 weighting
  only when the demanded cargo is in deficit (`:602-612`). There is **no**
  neighbour-mine bonus.
- `TaskManageBuildings::IsFavorableMiningSite` (`taskmanagebuildings.cpp:638-685`)
  — hard floor `raw + gold + fuel >= 10`; with a deficit it also demands the
  needed resource (≥ 8 raw/fuel, or any gold) (`:648-674`).
- `TaskManageBuildings::MarkMiningAreas` (`taskmanagebuildings.cpp:162-197`) —
  reserves a 2×2 anchor on every surveyed deposit of ≥ 8 units; once a mine
  exists, only deposits within the 10-cell margin of an existing building stay
  reserved (`:174`, `:184-194`). This is what keeps the next mines near the base
  — not an adjacency bonus.
- `TaskManageBuildings::IsSafeSite` (`taskmanagebuildings.cpp:731-837`) — the
  ring-walk enclosure check (`:790-798`) rejects a candidate only when the **same
  built-in block marker (≥ 10)** appears on two separated perimeter arcs, i.e.
  one building wraps around the site. A flush neighbour lies on a single arc, so
  it does not trip the check.

**Port.**

- `is_favorable_mining_site` (`create_building_site.rs:71-113`) — ports the
  ≥ 10 floor and the deficit matching.
- `is_safe_site` (`create_building_site.rs:183-300`) — ports the ring-walk
  enclosure check verbatim (`:255-265`), applied to mines exactly as in the
  oracle.
- Mine scoring (`create_building_site.rs:627-639`) — `raw + gold + fuel`, then
  `value = score*1000 − distance + connected-site bonus + marker penalty`.
- `mark_mining_areas` (`site_marking.rs:266-311`, deposit ≥ 8 at `:317-319`) —
  ports the reserve / 10-cell-margin behaviour.

**What to change.** Nothing. The marker ≥ 10 enclosure check does **not** block
adjacent mines (it blocks enclosure only), and the port already matches the
oracle's resource-first placement.

---

## 2. Factories keep one free cell around them (when space allows)

**Rule.** Unit-production buildings are placed with one cell of free space around
them.

**Oracle.**

- `TaskManageBuildings::MarkBuildingAreas` free-clearance pass
  (`taskmanagebuildings.cpp:223-232`) — every own structure clears its immediate
  ring to `AREA_FREE` (value 4, i.e. a non-anchor cell), so a new building is
  not placed flush against an existing one. This is the "one free cell around a
  factory" effect; it applies to every structure, not only factories.
- `TaskManageBuildings::ClearPathways` (`taskmanagebuildings.cpp:320-350`) — for
  the plant types only, the **last open** perimeter cell (or two collinear cells
  of a 2×2 plant) becomes `AREA_PATHWAY`, so the exit cannot be built over.
- `TaskManageBuildings::ClearPlannedBuildings` calls `ClearPathways` for the
  built plants (`:460-472`) and for committed plans (`:474-483`).

**Port.**

- `mark_building_areas` free-clearance pass (`site_marking.rs:384-402`) — ports
  the oracle's ring exactly (same offsets).
- `is_pathway_structure` (`site_marking.rs:484-495`) — the plant list that owns a
  `ClearPathways` call.
- `clear_pathways` (`site_marking.rs:557-623`) — ports the last-open /
  two-collinear rule (`:610-622`) and **adds** the `reserve_ring` extension
  (`:583-608`, owner task 2026-12-17): a unit factory also reserves the first
  open cell of the engine's activation walk.

**What to change.** Nothing. The oracle's "one free cell" is the `AREA_FREE`
clearance ring plus the exit reserve, and the port already has both. The oracle
does **not** reserve a full hard ring around a factory — there is no "full ring"
feature to port.

---

## 3. Engineers pull connectors to a still-building structure in advance

**Rule.** Engineers lay the connector chain toward a building **before** it
finishes.

**Oracle.**

- `TaskConnectionAssistant::BeginTurn` → `ReconnectBuildings`
  (`taskconnectionassistant.cpp:37`).
- `TaskManageBuildings::ReconnectBuildings` (`taskmanagebuildings.cpp:2441-2519`)
  — after connecting the built component (`:2452`), it marks the construction
  squares of every plan that is `IsActivelyBuilding()` (`:2454-2473`) and then
  runs `ReconnectBuilding(..., MARKER_CONSTRUCTION_SQUARE)` for those
  under-construction plans (`:2492-2506`). The connector is therefore ordered
  **in parallel** with the still-running construction, not after it completes.
- `ReconnectBuilding` (`:2063-2132`) — the `MARKER_CONSTRUCTION_SQUARE` branch
  (`:2067-2070`) is the "connect a plan that is not finished yet" path;
  `MakeConnectors` (`:1352-1381`) orders the `CNCT_4W`.

**Port.**

- `reconnect_buildings` (`connection.rs:176-231`) — ports both passes: built
  (`:193-207`) and construction (`:210-228`, gated on
  `task.kind.is_actively_building()`).
- `mark_construction_connections` (`connection.rs:420-457`) — ports
  `FindMarkedSite` + the construction-component flood (`:2441-2519`'s first
  loop).
- `route.rs` `reconnect_building`/`connect_building` (`route.rs:92-219`) — the
  ray march with the `Target::Construction` marker.

**What to change.** Nothing. The port already connects a building while it is
still under construction (`Target::Construction`), matching the oracle. The
"connectors only after the building" concern does not hold for the current port.

---

## 4. Storage is added when the complex reaches 75% load (not 80%)

**Rule.** The storage "need" (`MaterialStorage`/`FuelStorage`/`GoldVault`) starts
when the complex load hits a threshold.

**Oracle.**

- `TaskManageBuildings::EndTurn` (`taskmanagebuildings.cpp:2332-2343`) — the
  threshold is `cargo >= (capacity * 3) / 4`, i.e. **75%** (integer division),
  and the capacity cap is `capacity < 500`:

  - `MaterialStorage` (`ADUMP`): `raw_mining_max > 0` and
    (`cargo.raw >= (capacity.raw*3)/4` **or** `capacity.raw < 2*adump_capacity`)
    and `capacity.raw < 500`.
  - `FuelStorage` (`FDUMP`): `fuel_mining_max > 0` and
    `cargo.fuel >= (capacity.fuel*3)/4` and `capacity.fuel < 500`.
  - `GoldVault` (`GOLDSM`): `gold_mining_max > 0` and
    `cargo.gold >= (capacity.gold*3)/4` and `capacity.gold < 500` and buildable.

**Port.**

- `manage_buildings_end_turn` (`lifecycle.rs:168-203`) — the exact same three
  checks: `(capacity * 3) / 4`, `capacity < 500`, and the raw early trigger
  (`capacity.raw < 2 * adump_capacity`).

**What to change.** Flag for the owner: the oracle threshold is **75%**, not
80%. The port already ports 75% exactly. There is no "goal-weight Utilization"
or "30% reserve" anywhere in the storage path — the decision is the `EndTurn`
dump check above. If the owner wants an explicit 80%, that is a deliberate
deviation from the oracle and must be a conscious decision, not a fix.

---

## 5. Builders: at least two constructors and three engineers, kept alive

**Rule.** Keep a minimum of 2 constructors + 3 engineers and reproduce them.

**Oracle.** There is **no hard-coded** "2 constructors + 3 engineers" constant;
the builder pool is emergent:

- Starting loadout — `RollTeamMissionSupplies` (`aiplayer.cpp:1305-1633`): the
  default `SC_L0001` loadout is 1 `CONSTRCT` + 1 `ENGINEER` + 1 `SURVEYOR`,
  augmented per strategy by `AddUnitToTeamMissionSupplies(ENGINEER/CONSTRCT, …)`.
- Reactive reproduction — `TaskCreateBuilding::RequestBuilder`
  (`taskcreatebuilding.cpp:111-128`) asks `TaskObtainUnits` for the builder type
  a build needs; `TaskObtainUnits::EndTurn` (`taskobtainunits.cpp:234-288`)
  orders a missing `CONSTRCT`/`ENGINEER` through `TaskManager::CreateUnit`
  (`:268-269`); `TaskObtainUnits::RequestUnits` (`:295-343`) throttles the order
  with `buildable_count = (builder_count*2 + 1) − unit_count` (`:331`).
- `TaskManager::IsUnitNeeded` (`task_manager.cpp:51-129`) stops producing
  `CONSTRCT` when `turns_till_mission_end < 25` (`:63`).

**Port.**

- `create_building_request_builder` (`create_building_plan.rs:76-96`) — ports
  `RequestBuilder`.
- `obtain_units_end_turn` (`obtain_units.rs:134-237`, `Constructor|Engineer →
  create_unit` at `:207-209`) and `request_units` (`obtain_units.rs:239-266`,
  "a builder does not build itself" at `:254-256`) — port the reproduction.
- `create_unit.rs` — ports `TaskCreateUnit`.
- `task_manager/creation.rs:69` — ports the `CONSTRCT` mission-end gate.
- `supplies.rs` — ports `RollTeamMissionSupplies`.
- `plan_unit_production` (`demand.rs:238-317`) — rolls factory output from the
  18 weight tables; the tables carry combat types only, so builders are produced
  **reactively** (via `RequestBuilder` → `ObtainUnits` → `CreateUnit`), exactly
  as in the oracle.

**What to change.** Nothing required for parity. The port already reproduces
builders on demand and ports the starting loadout. If the owner wants a literal
"≥ 2 constructors + ≥ 3 engineers" floor enforced, that is a new, non-oracle
rule and needs a separate decision (the oracle has no such constant).

---

## Summary

| # | Rule | Oracle threshold / mechanism | Port | Action |
|---|---|---|---|---|
| 1 | Mines flush if profitable | `IsFavorableMiningSite` ≥ 10 deposit; no adjacency bonus; enclosure ≠ adjacency | matches | none |
| 2 | Factory 1-cell clearance | `MarkBuildingAreas` `AREA_FREE` ring + `ClearPathways` exit reserve | matches (+ exit reserve extension) | none |
| 3 | Connector before building finishes | `ReconnectBuildings` `:2492-2506` (under-construction pass) | matches (`Target::Construction`) | none |
| 4 | Storage need threshold | `(capacity * 3) / 4` = **75%**, `capacity < 500` | matches at 75% | flag: owner said 80% — oracle is 75% |
| 5 | 2 constructors + 3 engineers | emergent (loadout + reactive `TaskObtainUnits`/`TaskCreateUnit`) | matches | none (explicit floor = new rule) |

---

## Implementation status — owner task 2026-12-18

The owner requested the five product rules and explicitly decided the two non-oracle
thresholds: storage at **80%** and the hard builder floor **2 constructors + 3
engineers**. The implementation follows those decisions.

- **Built-in AI (`max_core`).**
  - Rule 4: `manage_buildings_end_turn` now uses `(capacity * 4) / 5` for all
    three cargo kinds (`ai/tasks/build/lifecycle.rs`); the raw early trigger and the
    `capacity < 500` cap stay.
  - Rule 5: `plan_unit_production` raises the floor from the constants
    `MIN_CONSTRUCTORS = 2` and `MIN_ENGINEERS = 3` before the weight-table roll
    (`ai/tasks/build/demand.rs`). It orders one missing builder per turn as a direct
    `TaskCreateUnit` into a free factory; the pending task counts toward the floor.
  - Rules 1-3 keep the oracle parity described above.
- **Reference tree (`max_drivers` bt-tree).** All five rules are implemented in the
  driver: the mine site value is the mine's own 2×2 footprint
  (`kept_footprint_ore`, `MINING_SITE_FLOOR`), a factory reserves its one-cell ring
  while other structures stay flush-capable, engineers get an advance-connector
  branch for construction sites, storage branches trigger at 80%, and the builder
  pool branches reproduce missing builders (preempting a busy compatible factory at
  the floor).
- **Tests.** `max_core::ai::tasks::build::tests`:
  `plan_unit_production_reproduces_a_missing_constructor`,
  `plan_unit_production_reproduces_a_missing_engineer`,
  `the_storage_threshold_is_eighty_percent`.
  `max_drivers::bt_training`:
  `a_flush_mine_is_allowed_when_its_own_footprint_pays`,
  `a_factory_keeps_a_one_cell_clearance_ring`,
  `an_engineer_connects_a_structure_that_is_still_building`,
  `storage_is_ordered_at_eighty_percent_load_per_cargo_kind`,
  `the_factory_reproduces_a_missing_constructor`,
  `the_factory_reproduces_a_missing_engineer`.
- **CRC.** `phase5_ai_determinism` re-pinned only the `factory` row
  (`FACTORY_CRCS`: `0x47C1/0x5C3E` → `0x1919/0x6CD2`), because the TankHorde base now
  queues its missing Constructor/Engineer first; the other five rows and `p7` stay.
- **Observation.** The repeated 100-turn run is recorded in
  [`../qa/ai-vs-ai-observation-2026-12-17.md`](../qa/ai-vs-ai-observation-2026-12-17.md)
  §9.
