# max_core — design of the deterministic M.A.X. simulation crate (PLAN v6.0)

> Status: **the design for rewriting the core in Rust**.
> Behavior oracle: `origins/max-cpp-port/src/` (immutable, C++).
> State specification: `docs/state-model.md` (15 enums, 11 structs, V70).
> Network contract: `docs/protocol.md` (lockstep, packets 00–54).
> RE catalog of the original: `origins/max-original-dasm/functions-named.csv` (the original game's source-file names: `task*.cpp`, `paths_manager.cpp`, `winloss.cpp`, …).
> Refactoring scaffold: `game-client/crates/max_core/src/` (`lib.rs`, `map.rs`, `team.rs`, `unit.rs`, `order.rs`).

---

## 1. Goals and boundaries of the crate

### 1.1 Goal

`max_core` — a **pure deterministic model of M.A.X.** that runs the full
lockstep simulation the way the C++ port does (and therefore the way the
original game does): the map and resources, units, teams, orders, turns,
combat, economy, research, AI tasks, victory/defeat conditions, RNG
bit-for-bit.

The crate's function:

```
input:  game settings (seed, rules) + a stream of commands/events (packets 08/38/41/…, barriers)
        + discrete "ticks" from the network layer
output: the game state (GameState) + events for UI/network + CRC digests for desync checks
```

### 1.2 In scope

| Area | Contents |
|---|---|
| Types and constants | all enums/structs of state-model.md, the unit attribute tables (93×14), clans and their modifiers |
| Map | 112×112 `SurfaceMap`, `ResourceMap` (amount/type/visibility), resource generation, continents, alien buildings |
| Units | `UnitInfo` (the simulation field set), 5 list layers, id→unit and cell→units hashes, spawn/destroy/move |
| Teams | `TeamInfo`/`CTInfo`, `TeamUnits` (base/current attributes, complexes), economy, research |
| Orders | the `UnitOrder` (32 types) × `UnitOrderState` (47 states) machine, `UnitsManager_ProcessOrders` |
| Turn | the tick game loop, end of turn, production, supply, scoring |
| Combat | damage calculation, reactive fire, stealth, pending attacks, live attacks |
| Paths | ground/air/builder pathfinding, fill, distance fields (all — synchronous, single-threaded) |
| AI | `TaskManager`, all `task*.cpp`, `AiPlayer` strategies, weight tables, threat/heat maps (the simulation part) |
| Victory/defeat | `winloss.cpp`, generic conditions and hard-coded mission predicates |
| Serialization | V70 `GameState` ⇄ bytes (`&[u8]`/`Vec<u8>`) — **no file I/O**; needed for fixture tests and replays; the canonical byte digest of the state for CRC parity |

### 1.3 NOT in scope

| Area | Where |
|---|---|
| Network (ENet/UDP, packets, barriers, timeouts, reconnect) | `max_net` — it only delivers **commands and ticks** into max_core and picks up events |
| File I/O, loading `.dta`/`.wrl`/`.res` | the consuming crate (Horizon/CLI/tests); `max_core` works with `&[u8]` |
| Time (`timer_get`, pauses, the turn timer as wall-clock) | timers are **input ticks**; timer counters are state |
| Rendering, sprites, animation, sound | `max_render`/`max_assets`; the `UI` projection fields of `UnitInfo`/`TeamInfo` (state-model.md) do not enter the simulation |
| Menus, lobby, planet selection | outside the crate; setup data arrives ready-made |
| Lua mission scripts (`scripter.cpp`) | mission rules are **data** (see §7, risk 8) |

### 1.4 Architectural principles (priority hierarchy)

1. **Bit-for-bit determinism with C++** — more important than idiom: structure traversal order, wrapping arithmetic and the RNG call order are reproduced 1:1.
2. **Pure functions without I/O** — forbidden: files, network, `SystemTime`, threads, `HashMap` iteration without an ordered wrapper, `f32/f64` in the simulation (the C++ port's only float spots are moved out to build-time tables, see risk 1).
3. **Rust idioms where they are free**: `enum` instead of magic numbers (with `#[repr(uN)]` and exact values), `Option<UnitId>` instead of null pointers/`NO_ID`, newtype ids (`UnitId(u16)`, `TeamId(u8)`, `ComplexId(i16)`), iterators over ordered collections, ownership instead of `SmartPointer`-refcount.
4. **Zero new runtime dependencies**: `serde` (as in the scaffold) — at most; own RNG; no `rand`, no `float`, no `hashbrown`.
5. **One global game**: the state is `GameState` (an analogue of the `UnitsManager_*`/`GameManager_*` globals), mutated through `&mut GameState`; no global mutation.

---

## 2. Module tree

Proposed structure of `game-client/crates/max_core/src/` (flat modules for the core, `ai/tasks/` — nested):

```
lib.rs            — root: modules, re-exports, documentation
enums.rs          — all enums and bit flags (see §3)
geo.rs            — Point, Rect, ScreenLocation, Direction, DIRECTION_OFFSETS, integer geometry
rng.rs            — Randomizer: SplitMix64 + Xoshiro128** + Generate<T>
collections.rs    — SmartList<T> (insertion order), SmartObjectArray<T>, FixedArray helpers
map.rs            — Map, Surface (bitmask), ResourceMapEntry, visibility, tiles
setup.rs          — map/resources/continents/alien-buildings generation, landing-site selection
unit_values.rs    — UnitValues, ATTRIB_* indexing, attribute tables (const data)
team.rs           — TeamId, TeamKind, TeamClan, ResearchTopic, TeamInfo, TeamUnits
complex.rs        — Complex, Cargo, connections, power/workers
unit.rs           — UnitId, UnitType, UnitFlags, UnitInfo (the simulation subset), Path/PathStep
hash.rs           — UnitHash, MapHash (ordered hash tables as in C++)
units_manager.rs  — spawn/destroy/move, SetNewOrder, ProcessOrders (fixed list order)
unit_order.rs     — the order machine: UnitOrder(32)×UnitOrderState(47), ORDER_* processors
combat.rs         — damage, reactive fire, stealth, AreaAttack, PendingAttacks, LiveAttacks
pathfinding.rs    — GroundPath/AirPath/BuilderPath, PathFill, TerrainDistanceField, CircumferenceWalker
access.rs         — passability (Access/AccessMap), free-cell search
game.rs           — GameState, the tick loop, end of turn (ManageEconomy/ScoreGraph), phases
victory.rs        — WinLoss_EvaluateStatus, generic + mission conditions, ranking
events.rs         — the event/command queue, UnitEvents, delayed reactions (network sync)
input.rs          — the input-command model (packets 08/38/41/43/50/20/10/11/12/14/06/45/53…)
save.rs           — V70: GameState ⇄ bytes (pure serialization, for tests/replays)
crc.rs            — packet-45 CRC16 + the canonical state digest
ai/mod.rs         — Ai_CheckReactions, reactions, processing flags
ai/strategy.rs    — AiPlayer: strategy choice, purchases, upgrades, clans
ai/weight.rs      — WeightTable (RNG weighted choice)
ai/threat.rs      — ThreatMap / HeatMap / damage maps (integer)
ai/defense.rs     — defense_manager
ai/task.rs        — the base Task, flags, Reminder
ai/task_manager.rs— TaskManager: reminder queues (priority→normal→deferred), FindTaskForUnit
ai/tasks/*.rs     — one file per task class (49 classes, see §2.2; plus the `task.rs` base)
```

### 2.1 C++ file coverage by module

| Module (Rust) | C++ port (oracle) | Original (dasm catalog) | Comment |
|---|---|---|---|
| `enums.rs` | `enums.hpp` (all enums), `resourcetable.hpp` (`ResourceID`) | `enums.hpp`, `resourcetable.cpp/.hpp` | `#[repr]` values strictly as in C++ |
| `geo.rs` | `point.hpp`, `path.hpp` (`Direction`, `DIRECTION_OFFSETS`) | `path.hpp` | 8 clockwise directions: N, NE, E, SE, S, SW, W, NW |
| `rng.rs` | `randomizer.cpp/.hpp` + `XoshiroCpp.hpp` (FetchContent) | `randomizer.cpp` | see §4 |
| `collections.rs` | `smartlist.hpp`, `smartobjectarray.hpp`, `sortedarray.hpp` | `smartlist.*`, `smartobjectarray.*`, `sortedarray.*` | SmartList = a doubly-linked list with insertion order |
| `map.rs` | `resource_manager.hpp` (map), `heatmap.hpp` (visibility), `maphashlist.hpp` | `resource_manager.*`, `heatmap.*` | `Surface` → bitmask (§3.2) |
| `setup.rs` | `resource_allocator.cpp/.hpp`, `continent.cpp/.hpp`, `continentfiller.*`, `game_manager.cpp` (alien buildings, landing zones) | `resource_allocator.*`, `continent.*`, `continentfiller.*` | an RNG-heavy module; the call order is canonical |
| `unit_values.rs` | `unitvalues.cpp/.hpp`, `resourcetable.cpp` (tables), `clans.cpp/.hpp` (clan bonuses), `upgradecontrol.cpp` | `unitvalues.*`, `clans.*`, `upgradecontrol.*` | the 93×14 table — const data; upgrade costs — see risk 1 |
| `team.rs` | `ctinfo.hpp`, `teamunits.cpp/.hpp`, `researchmenu.cpp` (progress) | `ctinfo.hpp`, `teamunits.*` | `gold` — u32 (port semantics) |
| `complex.rs` | `complex.cpp/.hpp`, `cargo.cpp/.hpp` | `complex.*`, `cargo.*` | |
| `unit.rs` | `unitinfo.cpp/.hpp`, `paths.hpp` (UnitPath), `unit.hpp/.cpp` (the Unit table) | `unitinfo.*`, `unitpath.*`, `unit.*` | only the `S` fields of state-model §3.9 |
| `hash.rs` | `hash.cpp/.hpp`, `maphashlist.cpp/.hpp` | `hash.*`, `maphashlist.*` | hash tables with ordered buckets |
| `units_manager.rs` | `units_manager.cpp/.hpp` (lists, spawn, move, destroy, connectors) | `units_manager.*`, `unitevents.*` | |
| `unit_order.rs` | `units_manager.cpp` (`UnitsManager_ProcessOrder*`, 32 functions) | `unitinfo.cpp` (orders) | dispatch strictly in enum-value order |
| `combat.rs` | `units_manager.cpp` (damage), `unitinfo.cpp` (`AttackUnit`, `Attack`, area), `aiattack.cpp/.hpp` | `taskattack.cpp`, `attack_census.*` | |
| `pathfinding.rs` | `groundpath.*`, `airpath.*`, `builderpath.*`, `pathfill.*`, `paths_manager.*` (logic only, no threads), `pathrequest.*`, `path_worker.hpp` (collapsed to sync) | `groundpath.*`, `airpath.*`, `builderpath.*`, `pathfill.*`, `paths_manager.*`, `terraindistancefield.*`, `circumferencewalker.*` | **synchronous**, order = request order |
| `access.rs` | `access.cpp/.hpp`, `accessmap.cpp/.hpp` | `access.*`, `accessmap.*` | |
| `game.rs` | `game_manager.cpp/.hpp` (the simulation part), `order_log.cpp` (as a test tool) | `game_manager.*` | tick/end-turn order — §5 |
| `victory.rs` | `winloss.cpp/.hpp`, `gameruleshandler.cpp/.hpp`, `mission.cpp/.hpp` (data) | `winloss.cpp` | |
| `events.rs` | `unitevents.cpp/.hpp`, `remote.cpp` (packet application) | `unitevents.*`, `remote.*` | |
| `input.rs` | `remote.cpp` (handlers 08/38/41/…), `protocol.md` §8.4 | `transportorder.*`, `remote.*` | the P0–P5 structures for packet 08 |
| `save.rs` | `saveload.cpp/.hpp`, `smartfile.*` (format) | `saveload.*`, `smartfile.*` | V70, no I/O |
| `crc.rs` | `crc16.c/.h` | — | packet-45 parity |
| `ai/mod.rs` | `ai.cpp/.hpp` | `ai.*` | |
| `ai/strategy.rs` | `aiplayer.cpp/.hpp`, `clans.cpp` (clan choice) | `aiplayer.*` | |
| `ai/weight.rs` | `weighttable.cpp/.hpp` | `weighttable.*` | |
| `ai/threat.rs` | `heatmap.cpp/.hpp`, `threatmap.hpp` (port: `heatmap.hpp` covers both) | `heatmap.*`, `threatmap.*` | |
| `ai/defense.rs` | `defense_manager.cpp/.hpp` | `defense_manager.*` | |
| `ai/task.rs`, `ai/task_manager.rs` | `task.cpp/.hpp`, `task_manager.cpp/.hpp`, `reminders.*` | `task.*`, `task_manager.*`, `reminders.*` | |
| `ai/tasks/*` | 51 `task*.cpp` files of the port (49 classes + `task.cpp` + `task_manager.cpp`) | the same-named `task*.cpp` of the original | see §2.2 |

### 2.2 The AI task module table (`ai/tasks/`)

One file per class (all names match the original — proven by
`functions-named.csv`):

| Rust file | C++ | Rust file | C++ |
|---|---|---|---|
| `task_move.rs` | `taskmove.cpp` | `task_kill_unit.rs` | `taskkillunit.cpp` |
| `task_attack.rs` | `taskattack.cpp` | `task_create_building.rs` | `taskcreatebuilding.cpp` |
| `task_attack_reserve.rs` | `taskattackreserve.cpp` | `task_create_unit.rs` | `taskcreateunit.cpp` |
| `task_support_attack.rs` | `tasksupportattack.cpp` | `task_manage_buildings.rs` | `taskmanagebuildings.cpp` |
| `task_frontal_attack.rs` | `taskfrontalattack.cpp` | `task_obtain_units.rs` | `taskobtainunits.cpp` |
| `task_wait_to_attack.rs` | `taskwaittoattack.cpp` | `task_repair.rs` | `taskrepair.cpp` |
| `task_check_assaults.rs` | `taskcheckassaults.cpp` | `task_reload.rs` | `taskreload.cpp` |
| `task_escort.rs` | `taskescort.cpp` | `task_transport.rs` | `tasktransport.cpp` |
| `task_rendezvous.rs` | `taskrendezvous.cpp` | `task_upgrade.rs` | `taskupgrade.cpp` |
| `task_retreat.rs` | `taskretreat.cpp` | `task_scavenge.rs` | `taskscavenge.cpp` |
| `task_clear_zone.rs` | `taskclearzone.cpp` | `task_place_mines.rs` | `taskplacemines.cpp` |
| `task_find_path.rs` | `taskfindpath.cpp` | `task_remove_mines.rs` | `taskremovemines.cpp` |
| `task_find_mines.rs` | `taskfindmines.cpp` | `task_remove_rubble.rs` | `taskremoverubble.cpp` |
| `task_get_materials.rs` | `taskgetmaterials.cpp` | `task_activate.rs` | `taskactivate.cpp` |
| `task_get_resource.rs` | `taskgetresource.cpp` | `task_move_home.rs` | `taskmovehome.cpp` |
| `task_search_destination.rs` | `tasksearchdestination.cpp` | `task_mine_assistant.rs` | `taskmineassistant.cpp` |
| `task_defense_reserve.rs` | `taskdefensereserve.cpp` | `task_power_assistant.rs` | `taskpowerassistant.cpp` |
| `task_assist_move.rs` | `taskassistmove.cpp` | `task_radar_assistant.rs` | `taskradarassistant.cpp` |
| `task_auto_survey.rs` | `taskautosurvey.cpp` | `task_habitat_assistant.rs` | `taskhabitatassistant.cpp` |
| `task_survey.rs` | `tasksurvey.cpp` | `task_connection_assistant.rs` | `taskconnectionassistant.cpp` |
| `task_abstract_search.rs` | `taskabstractsearch.cpp` | `task_defense_assistant.rs` | `taskdefenseassistant.cpp` |
| `task_explore.rs` | `taskexplore.cpp` | `task_frontier_assistant.rs` | `taskfrontierassistant.cpp` |
| `task_dump.rs` | `taskdump.cpp` | `task_create.rs` | `taskcreate.cpp` |
| `task_path_request.rs` | `taskpathrequest.cpp` | `task_update_terrain.rs` | `taskupdateterrain.cpp` |
| `task_debugger.rs` | `taskdebugger.cpp` | | |

The full list is verified against `glob(origins/max-cpp-port/src/task*.cpp)` at
implementation time (51 files: the 49 table classes + the `task.cpp` base +
the `task_manager.cpp` manager).

### 2.3 Decisions about the existing scaffold

| Scaffold element | Decision |
|---|---|
| `team::TeamId(pub u8)` | **keep**; constants `RED=0..GRAY=3`, `ALIEN=4`, `MAX=5` |
| `team::TeamKind` | **keep the name**; values = `PlayerType` (`None/Player/Computer/Remote/Eliminated`); pin the mapping `Player` = save.md `TEAM_TYPE_HUMAN` |
| `unit::UnitId(pub u16)` | **keep**; add `NO_ID = UnitId(0xFFFF)`, the `team()/object_index()` methods per the §4 bitfield |
| `unit::UnitKind` (a short list + `Other(u8)`) | **replace** with the full `UnitType` (93 variants, `#[repr(u16)]`, state-model §2.11) |
| `map::Surface` (exclusive enum) | **replace** with a bitmask (§3.2): a cell can be `LAND\|COAST` etc. |
| `map::Map { surface, resources: Vec<Option<ResourceKind>> }` | **replace** with `[Surface; MAP_TILES]` + `[ResourceMapEntry; MAP_TILES]` (state-model §3.10) |
| `map::MapSize { width: i16, height: i16 }` | **keep**; the constant `MAP_SIZE: MapSize = {112, 112}`, `MAP_TILES = 12544` |
| `unit::Unit` (the reduced snapshot unit) | **replace** with the full `UnitInfo` (§3.6); delete the old type |
| `order::Order` (client commands Move/Attack/…) | the module stays as the **input API**, but the variants are rebuilt from protocol packets (§2.4); the internal order machine is the separate `unit_order.rs` module (`UnitOrder`/`UnitOrderState`) |
| `SessionId` (uuid_like) | remove from the crate (the network is not our concern) |
| `#[derive(Serialize, Deserialize)]` on state types | keep (snapshot/debug), but the **canonical byte digest** for CRC is a separate explicit serialization (`save.rs`/`crc.rs`) |

### 2.4 The input command model (`input.rs`)

`max_core` knows nothing about ENet, but it knows the **events** the network
feeds into it (protocol.md §8.4). One `Command` enum with packet variants:

| Variant | Packet | Fields (briefly) |
|---|---|---|
| `OrderUnit { unit_id, payload }` | 08 | `payload` — one of the 6 processors P0–P5 (table below) |
| `MoveWithPath { unit_id, order, state, grid, move_to, group_speed, steps/air-data }` | 38 | ground `PathStep{i8,i8}[]` or air (1 step + `euclidean_distance i16`) |
| `MoveFinished { unit_id, mode, grid, speed, group_speed, shots, move_fraction }` | 41 | |
| `StopUnit { unit_id }` | 50 | |
| `Rename { unit_id, name }` | 43 | |
| `UpgradeUnitType { team, unit_type, 13×u16 }` | 10 | fixed order: `turns, hits, armor, attack, speed, range, rounds, move_and_fire, scan, storage, ammo, attack_radius, agent_adjust` |
| `UpgradeUnit { unit_id, 13×u16 }` | 20 | |
| `ComplexOrder { team, complex_id, 6×i16 }` | 11 | |
| `MissionSupply { team, round, … }` | 12 | landing-point choice |
| `DeployUnit { team, unit_type, grid }` | 14 | |
| `FinishedTurn { team }` | 06 | |
| `TurnBarrier / CrcBarrier { team, counter/crc }` | 00/52/45 | the network passes them as facts to advance phases |
| `ComplexSummary { team, turn, … }` | 53 | base summaries at turn start |
| `Seed { seed: u32 }` | 13 | RNG initialization |

Packet-08 processors (payload):

| Processor | Orders | Extra fields |
|---|---|---|
| P1 | POWER_ON/OFF, EXPLODE, SENTRY, LAND, TAKE_OFF, LOAD, IDLE, HALT_BUILDING(_2), AWAIT_SCALING, AWAIT_TAPE_POSITIONING, LAY_MINE | `order, state, prior_order, prior_state, disabled_reaction_fire` |
| P2 (+P1) | UNLOAD, REPAIR, RELOAD, UPGRADE | `parent_unit_id u16 (0=none), experience i16` |
| P3 (+P2) | AWAIT, MOVE, FIRE, ACTIVATE, TRANSFER, AWAIT_STEAL/DISABLE_UNIT, MOVE_TO_UNIT, MOVE_TO_ATTACK | `move_to x/y, fire_on x/y, enemy_unit_id, transfer_cargo, stealth_dice_roll` |
| P4 (+P3) | TRANSFORM, BUILD, CLEAR, DISABLE | `repeat_build, build_time, build_rate, build_count, unit_type[]` |
| P5 (+P3) | NEW_ALLOCATE | `total/raw/fuel/gold_mining` |
| P0 | ORDER_17 | empty |

Commands are applied **only at the deterministic point of the loop** (instead
of `Remote_ProcessNetPackets()` in C++ — §5.1): all commands accumulated
between ticks are applied in arrival order from the queue (`events.rs`).

---

## 3. C++ → Rust type mapping table

### 3.1 Scalars and arithmetic rules

| C++ | Rust | Arithmetic notes |
|---|---|---|
| `uint8_t` | `u8` | counter increments (`moved`, `shots`, `recoil`) — `wrapping_add` where C++ wraps; **audit every site** |
| `int8_t` | `i8` | `ScreenLocation`, `turret_offset_*` (UI — not in the sim), `PathStep` |
| `uint16_t` | `u16` | `hits/speed` (u16 in the port, u8 in V70 — the sim canon: u16), `movement_wait_count` (limit 512 — no overflow), `hash_size` |
| `int16_t` | `i16` | `grid_x/y`, `storage`, `transfer_cargo`, `experience`, `Complex.*` (6 fields), `score_graph[50]`, `Point.x/y`. **C++ `i16+i16` addition goes through `int`** (promotion!), then narrows on write — in Rust: compute in `i32`, narrow with `as i16` (wrapping) |
| `uint32_t` | `u32` | `flags`, `team_points`, `gold`, `unit_counters[93]`, `casualties[93]`, `stats_gold_spent_on_upgrades`, `live_attack`, `ai_state_bits`, `id` (internal `UnitId` u16 + `NO_ID=UINT32_MAX` — see §3.3) |
| `int32_t` | `i32` | `turn_counter`, `research_level/turns_to_complete/allocation`, coordinate computations. C++ signed division truncates toward zero; Rust `/` does the same. `>>` on negatives — arithmetic in both |
| `int64_t` | `i64` | only inside `Randomizer_Generate` (§4.2) |
| `size_t` | `usize`/`u64` | **only** in `Randomizer_Generate(sizeof(...))` — a separate generation branch (§4.2) |
| `bool` | `bool` | serialization 1 byte |
| `char[30]`, `char[4][30]` | `String` / `[String;4]` | ≤30 bytes, UTF-8 |
| pointers/`SmartPointer<T>` | `Option<UnitId>` / `Option<ComplexId>` / ownership | see §3.3 |

### 3.2 Enums (all with `#[repr]`, `Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize`)

| C++ (enums.hpp / save.md) | Rust | Repr/values | Notes |
|---|---|---|---|
| `PlayerType` / `TeamType` | `TeamKind` (scaffold) | `#[repr(u8)]`: None=0, Player=1, Computer=2, Remote=3, Eliminated=4 | the name from the scaffold, the C++ values |
| `TeamClanType` | `TeamClan` | `#[repr(u8)]`: Random=0, TheChosen=1, …, AxisInc=8 | |
| `PlayerTeamType` | `TeamId(u8)` newtype + constants | RED..GRAY=0..3, ALIEN=4, MAX=5 | newtype, not enum (state-model §2.3) |
| `OpponentType` | `Opponent` | `#[repr(u8)]` 0..5 | |
| `PlayMode` (anon) | `PlayMode` | `#[repr(u8)]`: TurnBased=0, SimultaneousMoves=1, Unknown=2 | |
| `VictoryType` (anon) | `VictoryType` | `#[repr(u8)]`: Duration=0, Score=1 | |
| `PlanetType` | `Planet` | `#[repr(u8)]` 0..23 (24 planets) | |
| `ResearchTopicType` | `ResearchTopic` | `#[repr(u8)]` 0..7 + COUNT=8 | |
| `SurfaceType` (bits) | `struct Surface(u8)` | const: NONE=0, LAND=0x1, WATER=0x2, COAST=0x4, AIR=0x8 | **bitmask**, not enum |
| `ResourceID` (unit type) | `UnitType` | `#[repr(u16)]`, 93 variants `GoldRefinery=0 … DeadWaldo=92`; the resource token — `UnitType::tag()` | order = state-model §2.11; `from_u16` → `Option` |
| `UnitOrderType` | `UnitOrder` | `#[repr(u8)]`, 32 values 0x00–0x1F | `Order17 = 0x12` (the C++ name is not recovered) |
| `UnitOrderStateType` | `UnitOrderState` | `#[repr(u8)]`, 47 values 0x00–0x2E | |
| `GameStateType` | `GameStateType` | `#[repr(u8)]` 0x0–0xF | non-game phases — only for parsing saves |
| `WinLossState` | `WinLossState` | `#[repr(u8)]`: Generic=0, Pending=1, Won=2, Lost=3 | |
| `AiStrategyType` | `AiStrategy` | `#[repr(u8)]` 0..9 + MAX | |
| `CautionLevelType` | `CautionLevel` | `#[repr(u8)]` 0..3 | |
| `ConnectorDirectionType` | consts in `complex.rs` | 8 bits + `CONNECTION_BEING_TESTED=0x400` | |
| `AccessModifierType` | consts in `access.rs` | 6 bits | |
| `InfoMapType` | consts in `ai/threat.rs` | `NO_INFO/EXPLORED/MINE_FIELD/FRONTIER/CLEAR_OUT_ZONE` | |
| `UnitAngleType` / `Direction` | `Direction` (8 values) | N..NW = 0..7 | `UnitsManager_GetTargetAngle/GetFiringAngle` compute in i32, the result is masked `& 7` — `as u8 & 7` |
| unit flags (anon 0x1…0x10000000) | `UnitFlags` (const u32 + helpers) | `GROUND_COVER=0x1 … REGENERATING_UNIT=0x10000000` | no bitflags crate — consts, as in C++ |
| `CARGO_*` | consts in `map.rs`/`complex.rs` | `FUEL=0x20, GOLD=0x40, MATERIALS=0x80, MASK=0x1F` | |
| `AI_STATE_*` (UnitInfo) | consts | `NO_RETREAT=1, TARGET_COOLDOWN_MASK=0xFE, MOVE_FINISHED_REMINDER=0x100, RETREAT_REMINDER=0x200` | |
| `CheatCodeType` | not in the sim | — | cheats are server/client logic outside max_core (or an optional flag) |

### 3.3 Identifiers, references, Option

| C++ | Rust | Decision |
|---|---|---|
| `UnitInfo::id` (u32; 0xFFFF… no id; bitfield team<<13\|index) | `UnitId(u16)`; `NO_ID = UnitId(0xFFFF)` | u16 is stored in V70; the internal constant `NO_ID` = 0xFFFF; the bitfield: `team() = id>>13`, `object_index() = id & 0x1FFF` |
| `UnitsManager_UnitIdCounter` (global u32) | `GameState.unit_id_counter: u32` | start after a V70 load: `PLAYER_TEAM_MAX << 13` (open question 7.8 state-model) |
| `parent_unit`, `enemy_unit`, `selected_unit` (`SmartPointer`, null) | `Option<UnitId>` | |
| `complex` (`SmartPointer<Complex>`) | `Option<ComplexId>` (in the team scope) + access `state.complex(team, id)` | |
| `base_values` (`SmartPointer<UnitValues>`) | `Option<Box<UnitValues>>` or `Box<UnitValues>` (always present for game units) | |
| `path` (`SmartPointer<UnitPath>`) | `Option<UnitPath>` | |
| `unit_list` (pointer to one of the 5 lists) | enum `UnitListKind { GroundCover, MobileLandSea, Stationary, MobileAir, Particle }` in `UnitInfo` | |
| `TeamUnits* team_units` (CTInfo) | not needed in `TeamUnits`: `GameState.teams[team].team_units` by index | |

### 3.4 Structs

| C++ (port) | Rust | Key fields and types | Option/wrapping |
|---|---|---|---|
| `Point` (`point.hpp`) | `Point { x: i16, y: i16 }` | | |
| `Rect` | `Rect { ulx: i32, uly: i32, lrx: i32, lry: i32 }` | UI (not in the sim) | |
| `ScreenLocation` | `ScreenLocation { x: i8, y: i8 }` | UI | |
| `UnitValues` (`unitvalues.hpp`) | `UnitValues` | `turns,hits,armor,attack,speed,fuel,range,rounds: u16; move_and_fire: u8; scan,storage,ammo,attack_radius,agent_adjust,version: u16; in_use: bool` | `fuel` is a runtime field, not serialized; `GetAttribute/AddAttribute` — via ATTRIB_* indices |
| `ResearchTopic` (`ctinfo.hpp`) | `ResearchTopic { research_level: u32, turns_to_complete: u32, allocation: u32 }` | | actual turns: `ceil(turns_to_complete / allocation)` |
| `CTInfo`/`TeamInfo` | `TeamInfo` | `team_type: TeamKind; finished_turn: bool; unit_counters: [u32;93]; team_clan: TeamClan; research_topics: [ResearchTopic;8]; team_points: u32; stats_*: i16×4; score_graph: [i16;50]; casualties: [u32;93]; stats_gold_spent_on_upgrades: u32` | UI fields (`camera_*`, `display_*`, `selected_unit`, `zoom`) — excluded from the sim (state-model §6.3); `number_of_objects_created` — in `GameState` |
| `TeamUnits` | `TeamUnits` | `gold: u32; base_values: [UnitValues;93]; current_values: [UnitValues;93]; complexes: SmartList<Complex>` | V70: gold i16, sim canon: u32 |
| `Complex` | `Complex` | `material,fuel,gold,power,workers,buildings: i16; id: i16` | narrowing from i32 — `as i16` |
| `UnitInfo` | `UnitInfo` | the full set of `S` fields of state-model §3.9: `unit_type, flags: u32, grid_x/y: i16, team: TeamId, unit_id: u8, orders: UnitOrder, state: UnitOrderState, prior_orders/state, laying_state, target_grid: Point, build_time: u8, *_mining: u8×7, hits/speed: u16, shots: u8, move_and_fire: u8, storage: i16, experience: i16 (from V70 storage), ammo: u8, targeting_mode, enter_mode, recoil→(firing_recoil_frames, disabled_turns_remaining): u8×2, delayed_reaction: u8, damaged_this_turn: bool, research_topic: ResearchTopic, moved: u8, repeat_build: bool, build_rate: u16, disabled_reaction_fire: bool, auto_survey: bool, ai_state_bits: u32, path: Option<UnitPath>, connectors: u16, build_list: Vec<UnitType>, visible_to_team/spotted_by_team: [bool;5], complex: Option<ComplexId>, parent_unit/enemy_unit: Option<UnitId>, movement_wait_count: u16, group_speed: u16, transfer_cargo: i16, stealth_dice_roll: u8, pin_count: i16, in_transit: bool, tasks_enabled: bool` + `tasks: SmartList<Task>` (AI) | UI fields (`pixel x/y`, sprites, `angle`, `velocity`, `cursor`, …) excluded; `comm/fuel_distance/energized` are not restored by the port — excluded |
| `TeamMissionSupplies` | `TeamMissionSupplies` | `units: Vec<UnitType>; cargos: Vec<u16>; starting_position: Point; team_gold/start_gold: u16; unit_count: u16; loadout_cargos: Vec<u16>; proximity_alert_ack: u8` | |
| `GameManager_*` globals | `GameState` fields | `turn_counter: i32, turn_timer: u16, play_mode: PlayMode, active_turn_team/player_team: TeamId, game_state: GameStateType` | |
| `WinLoss_Status` | `WinLossStatus` | `mission_type: i32; team_type: [i32;4]; team_status: [WinLossState;4]; team_rank: [i32;4]; teams_*: i32` | |
| `UnitPath`/`PathStep` | `UnitPath { steps: Vec<PathStep> }`, `PathStep { x: i8, y: i8 }` | an air path — 1 step + `distance_x/y: i32, euclidean_distance: i16` | |
| `HeatMap` | `HeatMap { complete: [u8;112×112]? , stealth_land/sea }` | types to be confirmed against `heatmap.hpp` at P6 | |
| `WeightTable` | `WeightTable` | integer weights + `Roll()` through RNG | |
| `Task` / `Reminder` | `Task` (trait + enum) / `Reminder` | fields — at P6 | |
| `Cargo` (`cargo.hpp`) | `Cargo { raw: i32, fuel: i32, gold: i32, life: i32 }` | confirm against the header at P3 | |

### 3.5 Where wrapping operations are needed (summary)

| Place | C++ behavior | Rust |
|---|---|---|
| `Randomizer_Generate` | i64 multiplication + arithmetic `>> 32` | `((next as i64).wrapping_mul(v as i64) >> 32)`; for `T=size_t`: `((next as u64).wrapping_mul(v) >> 32)` |
| Xoshiro128** / SplitMix64 | unsigned wrapping | `wrapping_mul/wrapping_add/wrapping_shl/rotl` |
| `moved`/`shots`/`ammo` increments (u8) | `x++` = mod 256 | `wrapping_add(1)` (after auditing every site) |
| `movement_wait_count` (u16) | increment with limit 512 (`MOVEMENT_WAIT_LIMIT`) | no overflow, but `wrapping_add` for uniformity |
| `i16` fields (`Complex`, `storage`, `transfer_cargo`, `score_graph`) | `short` narrowing from `int` | compute in i32 → `as i16` |
| `angle` (`GetTargetAngle/GetFiringAngle`) | i32 → u8 | `as u8 & 7` (after the C++ cross-check) |
| `hash_id` bitfield | `(team<<13)|index`, `NO_ID=0xFFFF` | u16 operations |
| damage/armor | i32 math, signed divisions | i32, `/` (truncation toward zero — matches C++) |
| `team_points`, `gold`, `casualties` | u32 | `wrapping_add` (practically never overflow) |
| CRC16 | table/bitwise | 1:1 port of `crc16.c` |

---

## 4. RNG: algorithm, state, call sites

### 4.1 Generating functions (1:1 port)

`origins/max-cpp-port/src/randomizer.cpp` uses **Xoshiro128\*\*** from `XoshiroCpp.hpp`
with **SplitMix64** seeding:

```
SplitMix64 (u64 state s):
    s += 0x9E3779B97F4A7C15          (wrapping)
    z = s
    z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9
    z = (z ^ (z >> 27)) * 0x94D049BB133111EB
    return z ^ (z >> 31)

set_seed(seed: u32):
    splitmix = SplitMix64(seed)
    state[0..4] = low32(splitmix()), low32(splitmix()), low32(splitmix()), low32(splitmix())

next_u32() — Xoshiro128StarStar:
    result = rotl(state[1] * 5, 7) * 9        (u32, wrapping)
    t      = state[1] << 9
    state[2] ^= state[0]; state[3] ^= state[1]; state[1] ^= state[2]; state[0] ^= state[3]
    state[2] ^= t; state[3] = rotl(state[3], 11)
    return result
```

Rust: `struct Randomizer { s: [u32; 4] }` with `set_seed(u32)`, `next_u32()`,
`generate_i32/generate_u32/generate_u64` (two semantics branches — §3.5).
Crate dependencies: **none** (no `rand`).

### 4.2 `Randomizer_Generate<T>` semantics

C++: `static_cast<T>((static_cast<int64_t>(next) * value) >> 32)`.

- `T` = int/u32/u16/u8/counters (`101`, `2`, `GetCount()`, …): the product in int64, arithmetic shift (for a non-negative product = logical). Rust: `generate_i64(value)`.
- `T` = `size_t` (`Randomizer_Generate(sizeof(ExpResearchTopics))` — `unitinfo.cpp:1485/1495/1518`): `int64_t * uint64_t` → **unsigned** u64 multiplication, logical `>> 32`. Rust: `generate_u64(value)`.
- All sites with a constant argument are pinned in the site table (P1).

### 4.3 RNG call sites in the simulation (full audit — phase P1/P6)

From `grep Randomizer_*` over `origins/max-cpp-port/src` (sim-relevant sites; menus/sound/rendering excluded):

| File | Sites | What is randomized |
|---|---|---|
| `ai.cpp:109-110` | AI base position | starting point |
| `aiattack.cpp:421,732` | stealth roll (101), branching | AI attack |
| `aiplayer.cpp` (~30 sites: 1114–1244, 1351–1632, 2808, 3944, 4061) | strategy, clan, supply, mine fields, upgrades, scoring | AI settings |
| `continent.cpp:139-140` | continent position | map generation |
| `game_manager.cpp:723, 4818–5010` | alien buildings/units placement, tiles, starting positions | setup |
| `resource_allocator.cpp:30, 227–271` | resource concentrations, offsets | resource generation |
| `resource_manager.cpp:1286` | clan choice | setup |
| `taskattack.cpp:282` | attack branching | AI |
| `unitinfo.cpp:1485–1518, 4139` | upgrade topic (via `sizeof` → the u64 branch), tile | upgrades |
| `units_manager.cpp:3495, 3783` | tiles, frames | units |
| `weighttable.cpp:92` | weighted choice | AI |

Rules: `Randomizer_SetSeed(Remote_RngSeed)` (packet 13) is the only sim seeding
point; `Randomizer_Init/SetSeed(time(...))` — only menu/local modes, not ported
into max_core. The call order is determined by code execution order; the audit
is pinned by a call-counter test (§6.2).

---

## 5. Game state and canonical execution order

### 5.1 The tick loop (`game.rs::tick`)

Reproduces `GameManager_ProcessTick` → the simulation part, with the network
replaced by queues:

1. apply the accumulated input commands (`events.rs`) — the analogue of `Remote_Synchronize`/`Remote_ProcessNetPackets` in **arrival order**;
2. if the phase ≠ `TURN_ACTIVE`: `units_manager::process_orders(&mut state)` — the full run of §5.2;
3. `Ai_CheckReactions` **through the alternation flag** `update_flag` (in C++ reactions are called only on even ticks — `GameManager_UpdateFlag = !GameManager_UpdateFlag`);
4. `pathfinding::poll_and_dispatch` — path results are applied in **request order** (see risk 2);
5. end-of-turn check (`Ai_CheckEndTurn`, `finished_turn`, barrier facts from `input.rs`).

**Forbidden**: time budgets (`TickTimer_HaveTimeToThink`, `ExecuteReminders`
limits) — in C++ they are governed by wall-clock; in max_core the AI reminder
queue is processed **fully and deterministically** per tick (risk 16).

### 5.2 `UnitsManager_ProcessOrders` — fixed order

Verbatim port of `units_manager.cpp:1860-1943`:

1. `bob_effect_quota = 5`; reset the AI task flags (`Ai_ClearTasksPendingFlags`);
2. walk the **five lists strictly in order**: `GroundCoverUnits` → `MobileLandSeaUnits` → `StationaryUnits` → `MobileAirUnits` → `ParticleUnits`; within a list — **SmartList insertion order** (including `MoveToFrontInUnitList` etc. — the operations are ported as is);
3. `pending_attacks`: process the list head (check `hits == 0` / `state == DESTROY` / `order != FIRE` / `shots > 0`), otherwise `AssessAttacks()`;
4. `pending_air_group_leader` → `Access_ProcessNewGroupOrder`;
5. the `UnitEvents` queue (`Process()` each, then `Clear()`);
6. `reset_bob_state = bob_effect_quota`.

The order processor (`unit_order.rs`) — dispatch by `UnitOrder` value in
0x00→0x1F order (like the `switch` in `UnitsManager_ProcessOrder`,
`units_manager.cpp:3257-3396`), including the «weird» mappings:
`ORDER_MOVE_TO_UNIT` → `ProcessOrderMove`, `ORDER_HALT_BUILDING_2` →
`ProcessOrderHaltBuilding` etc. — **ported as is, with comments**.

### 5.3 End of turn (`game.rs::end_turn`)

Port of `GameManager_ManageEconomy` + surroundings (`game_manager.cpp:2042-2087`):

1. `team_units.optimize_complexes(team)` (`TeamUnits::OptimizeComplexes`);
2. `UpdateProduction` over the lists: `MobileLandSeaUnits` → `StationaryUnits` → `MobileAirUnits` (insertion order inside);
3. `ResupplyUnits` over the same three lists in the same order (skipping `ORDER_DISABLE`);
4. research: loop `i in 0..RESEARCH_TOPIC_COUNT` — if `allocation && turns_to_complete == 0` → recompute progress (risk 1: the `std::pow` formula);
5. `UpdateScoreGraph`: shift `score_graph` left by 1 (`memmove`), the last element = `team_points`;
6. victory/defeat check (`victory.rs`, §5.4);
7. the turn counter, `active_turn_team` switch, barriers — as facts from `input.rs`.

### 5.4 Victory/defeat (`victory.rs`)

Verbatim port of `winloss.cpp`:

- team filter: `team_type != NONE`, status through `TestWinLossConditions` → `WinLossState`;
- sort `teams_in_play` (bubble sort by `team_points` descending; on ties — by `WinLoss_GetTotalWorthOfAssets` (the sum of `GetNormalRateBuildCost` over `MobileLandSea + MobileAir + Stationary`); the stability of the C++ `i<j` loop is preserved);
- ranks `team_rank = i+1`;
- generic conditions (state-model §5.1): SCORE/DURATION limits, «all opponents lost», draws;
- mission predicates (state-model §5.2) — the «mission_index → predicate list» table, data (risk 8).

---

## 6. Determinism checklist

### 6.1 RNG

- [ ] the Xoshiro128** + SplitMix64 algorithm — 1:1 port (§4.1), unit tests on reference vectors (§7.1);
- [ ] the state: `[u32;4]`, serializable, part of the CRC digest;
- [ ] the only sim seeding point — `Command::Seed`;
- [ ] **all** call sites (the §4.3 table) are ported in the same order; the «RNG calls per tick» counter test is cross-checked against the C++ reference;
- [ ] `Generate` for `T≤u32` — the i64 branch; `T=u64` — the u64 branch (§4.2).

### 6.2 Traversal orders

- [ ] the 5 unit lists in a fixed sequence (§5.2), insertion order inside;
- [ ] hash buckets (`UnitHash`/`MapHash`) — ordered lists with the same hash function and size as in `hash.cpp`; bucket iteration = insertion order;
- [ ] teams — always `0..4` (not via `HashMap`);
- [ ] `research_topics` — `0..8`, `unit_counters/casualties` — `0..93`, `UnitValues` attributes — fixed field order;
- [ ] `SmartList` operations (`PushBack/PushFront/InsertAfter/MoveToFrontInUnitList/Remove`) are ported with the same resulting sequence;
- [ ] AI queues: priority-reminders → normal → deferred, insertion order inside; `SmartList<Task>` — registration order;
- [ ] `UnitEvents`, `PendingAttacks`, `DelayedAttackTargets[5]`, `UnitsManager_LiveAttacks` — processing order as in C++;
- [ ] pathfinding results are applied in request order (risk 2).

### 6.3 Arithmetic

- [ ] all u8/u16/u32 increments — `wrapping_*` after the audit (the §3.5 table);
- [ ] i16 fields: compute in i32, narrow with `as i16`;
- [ ] signed division — truncation toward zero (Rust `/` = C++ `/`);
- [ ] shifts: `>>` on i64 in `Generate` — arithmetic; on unsigned — logical;
- [ ] not a single `f32/f64` in the runtime simulation (clippy `float_arithmetic` under `#![deny]` for sim modules); C++ float formulas (`std::pow`) — build-time tables (risk 1);
- [ ] no `as` casts with floating point;
- [ ] `abs`/`labs` — `abs_diff`/`wrapping_abs` with MIN-value checks (in C++ `labs(INT_MIN)` is UB; search for such sites).

### 6.4 Forbidden in the crate

| Prohibition | Rationale/replacement |
|---|---|
| `f32`/`f64` in the simulation | platform instability of `std::pow`/libm; replacement — integer formulas + build-time tables |
| `HashMap`/`HashSet` **iteration** | unstable order; only lookup is allowed; iteration — over `Vec`/`SmartList`/ordered buckets |
| `SystemTime`/`Instant`/`thread_rng`/`rand` | nondeterminism; time — input ticks |
| threads (`std::thread`/rayon) in the simulation | pathfinding is synchronous |
| reading env/files | crate purity |
| iteration over pointers/addresses | Rust has no addresses — only explicit collections |
| `serde_json`/float serialization for CRC | the canonical digest — a manual byte writer (`crc.rs`) |

### 6.5 OS time and randomness

- [ ] turn/end-turn timers — state fields, decremented only by external tick events (the server is the time authority);
- [ ] pauses (`39/40/46`) — facts from `input.rs`, they affect the sim state only through tick delays;
- [ ] `Randomizer_Init(time(nullptr))` — not ported;
- [ ] the `NetNode` id (31991) — outside the sim (the network crate).

---

## 7. Porting order (phases with criteria)

General rule: a phase is closed only when **all** of its criteria are green; the
C++ port is not touched, except for the `test/` folder and the new generator
target.

### P0 — Foundation: types and constants

| Step | Contents |
|---|---|
| 1 | Rewrite the scaffold: `lib.rs` (modules), `enums.rs`, `geo.rs`, `collections.rs`; remove `uuid_like`, the old `Unit` |
| 2 | `UnitType` (93), `UnitOrder` (32), `UnitOrderState` (47), `TeamClan`, `PlayMode`, `VictoryType`, `Planet`, `Opponent`, `ResearchTopic`, `GameStateType`, `WinLossState`, the `Surface` bitmask, `UnitFlags`, `CARGO_*`, `CONNECTOR_*` |
| 3 | `UnitId/TeamId/ComplexId`, `Point`, `SmartList` with insertion order |

**Criteria**: `cargo test`; constant tests: the `#[repr]` values == C++
(`#[repr(u16)] UnitType::Tank as u16 == 51` etc. — the table is generated from
`enums.hpp`), `MAP_TILES == 12544`, struct sizes, `UnitId::NO_ID == 0xFFFF`;
`#![deny(clippy::float_arithmetic)]` compiles.

### P1 — RNG + reference vectors

| Step | Contents |
|---|---|
| 1 | `rng.rs` — SplitMix64 + Xoshiro128** + `generate_i64/generate_u64` |
| 2 | **The reference generator** `origins/max-cpp-port/test/rng_vector_generator.cpp`: compiles only `randomizer.cpp` + `XoshiroCpp.hpp` (no dependencies), prints CSV: for seeds {0, 1, 2, 0xDEADBEEF, 1234567890, 3 random ones} — 100k `next()` and `Generate(x)` for `x ∈ {1,2,5,7,21,24,100,101,31991, size_t(8)}` |
| 3 | CSV fixtures in `game-client/crates/max_core/testdata/rng/` + the cross-check test; the generator target in `test/CMakeLists.txt` |
| 4 | The RNG call-site table (§4.3) with the «ported/not» marks — a living audit in DESIGN/the issue tracker |

**Criteria**: all vectors match; the «call counter» test is ready for use by the next phases.

### P2 — Map, terrain, generation

| Step | Contents |
|---|---|
| 1 | `map.rs`: `Map`, `ResourceMapEntry { amount: u8, kind: ResourceKind, visibility: u8 }`, team visibility (mask `0x3C00` — see risk 5) |
| 2 | `access.rs` + `maxfloodfill` (fill, free-cell search) |
| 3 | `setup.rs`: `resource_allocator` (normal/concentrated deposits, separation, diffusion), continents, alien buildings/units, starting positions — **with the exact RNG call order** |

**Criteria**: for a fixed seed the map (surface+resources+continents) is byte-equal to the dump of the C++ map generator (the same `test/` target, extended with the `--dump-map` flag); property tests: resource counts/types within limits.

### P3 — Units, teams, complexes, economy

| Step | Contents |
|---|---|
| 1 | `unit_values.rs` + the 93×14 const attribute tables (from `resourcetable.cpp`/unit data) + clan modifiers (`clans.cpp`) |
| 2 | `team.rs`, `complex.rs`, `unit.rs`, `hash.rs` |
| 3 | `units_manager.rs` (spawn/deploy/destroy/move/connectors) — without combat |
| 4 | `save.rs` (V70 read/write) — minimal, for fixtures |

**Criteria**: constant unit tests (the attributes of each of the 93 types == the C++ tables); loading a `.dta` fixture (V70) and dumping it back gives a byte-identical file (round-trip); spawning a unit changes the state the same way as C++ (Packet23Data dump comparison).

### P4 — Orders and the turn

| Step | Contents |
|---|---|
| 1 | `unit_order.rs`: 32 processors + `SetNewOrder(Int)` with all branches (AWAKEN_SCALING, NEW_ORDER, FIRE holding) |
| 2 | `game.rs`: the §5.1 tick loop, §5.2 `process_orders`, §5.3 end of turn |
| 3 | `events.rs` + `input.rs` (commands P0–P5, 38/41/50/06/53) |

**Criteria**: a script replay (a script format shared with the C++ reference, §8.2): a single unit gets `ORDER_MOVE` and reaches the target; the step-by-step state dump (tick/turn) matches the C++ reference for all basic orders; the list traversal order is pinned by a test with «canaries».

### P5 — Combat, movement, paths

| Step | Contents |
|---|---|
| 1 | `combat.rs`: `CalculateAttackDamage`, `GetAttackDamage`, reactive fire, stealth, area-attack, `PendingAttacks` |
| 2 | movement: `StepMoveUnit`, `MoveFinished`, `AttemptSideStep`, delays (`movement_wait_count`) |
| 3 | `pathfinding.rs`: GroundPath/AirPath/BuilderPath, PathFill, TerrainDistanceField, CircumferenceWalker — synchronous, order = request queue |

**Criteria**: the «tank attacks tank», «artillery area», «submarine stealth» scenarios — damage/position dumps == the C++ reference; paths match step by step (including disputed nodes, the choice among equal candidates — full-path comparison); unit tests of damage formulas at extreme values (0 hp, attack < armor, division by 0 — parity with C++).

### P6 — AI tasks

| Step | Contents |
|---|---|
| 1 | `ai/task.rs`, `ai/task_manager.rs` (reminder queues, `FindTaskForUnit`, `RemoveDestroyedUnit`) |
| 2 | `ai/strategy.rs` (AiPlayer), `ai/weight.rs`, `ai/threat.rs`, `ai/defense.rs` |
| 3 | the 51 task classes `ai/tasks/*` — in dependency order (`taskmove/taskattack/taskcreatebuilding/taskcreateunit` first, then the rest) |

**Criteria**: a 30-turn AI-vs-AI game with a fixed seed: the state hash after every turn matches the C++ reference; the «RNG call counter» matches; the building/unit/loss counters are identical.

### P7 — Victory/defeat and end-to-end tests

| Step | Contents |
|---|---|
| 1 | `victory.rs` (§5.4): generic conditions + mission predicates (data) |
| 2 | `crc.rs`: CRC16 as in `crc16.c` + the canonical state digest |
| 3 | End-to-end tests on `.dta` fixtures: load → N scripted turns → compare the full state against the C++ reference (and/or save → compare) |

**Criteria**: the «save at turn 10 of a real game» fixture is replayed in Rust and C++ and yields an identical state + an identical CRC; victory conditions fire on the same turns.

---

## 8. Testing strategy

### 8.1 Constant and type unit tests

- the `#[repr]` values of all enums against the `enums.hpp`/state-model.md tables (generated by a script; the tests are literal and readable);
- sizes/layouts: `size_of::<UnitValues>()`, the 93/8/50 counters, `MAP_TILES`;
- `SmartList` semantics: order on push/pop/insert/move-to-front, `Remove` by value, copying (order-preserving);
- the `UnitId` bitfield: `(team, index) ⇄ u16`, `NO_ID`;
- research: `turns = ceil(turns_to_complete / allocation)` — edge cases (0 allocation, 0 turns).

### 8.2 Reference vectors and C++ headless comparison

1. **RNG vectors** (P1) — CSV from `test/rng_vector_generator.cpp` (§7, P1).
2. **Map** (P2) — the same target with `--dump-map <seed>`: a raw dump of `SurfaceMap`+`ResourceMap`+continents.
3. **Script replay** (P4+) — the new target `test/reference_runner` in `origins/max-cpp-port/test/`:
   - input: a `.dta` fixture or a clean game (seed/rules) + a text command script (`deploy`, `order 08 <unit> <payload>`, `path 38 …`, `end_turn`, `tick N`);
   - operation: a headless run (the port's `--server` flags, no rendering), line-by-line output: tick/turn number, state CRC16, RNG call counter, the `(unit_id, Packet23Data)` list of changed units, `TeamInfo`, `WinLoss_Status`;
   - the Rust side: the same script through `max_core` → an identical text dump → `diff`. Scripts and reference dumps are committed to `game-client/crates/max_core/testdata/replay/`.
4. **Order-log** — the port already has `order_log.cpp` (the orders/transitions log): add a canonical-log dump mode → compare with the max_core log (a debug `order_log` module in Rust, `#[cfg(feature)]`).
5. **Save parity** (P7) — load `.dta`, N turns, dump: byte comparison with the reference C++ save (within the fields the port really writes).

### 8.3 Fixtures from `.dta` saves

- format V70 (state-model.md + `origins/max-cpp-port-docs/save.md`); `save.rs` — a pure `&[u8]` parser/writer;
- fixtures: real saves (from the game resources) + synthetic ones (generated by the headless port at the N-th scripted turn);
- directory: `testdata/saves/{name}.dta` + metadata `{name}.json` (seed, rules, scenario description);
- committing saves obtained nondeterministically is forbidden.

### 8.4 Property tests (dev-dependency `proptest`, fixed seeds)

- RNG: `generate(v) ∈ [0, v)`, rough uniformity (χ² over 10k samples), seed-difference monotonicity;
- pathfinding: the path is valid (each step is a neighbor, surfaces are allowed), deterministic (a double run = one path), `PathFill` — area connectivity;
- `SmartList`: invariants after random operation sequences (comparison against a reference `Vec` model);
- damage: `0 ≤ damage`, monotonicity in attack/armor (where C++ is monotone);
- economy: complexes never go into negative stocks.

### 8.5 Differential fuzzing (P5+, optional)

- small random scripts (2–4 units, 1–3 turns) → compare the Rust/C++ dumps (as §8.2.3); on a mismatch — script minimization (ddmin);
- the C++ runner is built in CI (Linux x64 — the reference platform).

### 8.6 CI and lints

- `cargo test` of all phases; nightly + `miri` on the simulation subset (absence of UB);
- `#![forbid(unsafe_code)]` in max_core (until a need is proven);
- `#![deny(clippy::float_arithmetic)]` in the sim modules;
- the `std::collections::HashMap`-iteration ban — a custom clippy lint or a code-review rule + grep in CI.

---

## 9. Risks and open questions

| # | Risk/question | Impact | Plan/mitigation |
|---|---|---|---|
| 1 | **Float in the C++ port**: `researchmenu.cpp:113-122` (`std::pow(base+0.1, 7.5) * 256.0 / factor`) and `upgradecontrol.cpp:219-222` (`std::pow(...,7.5) * Factors[id]`) — sim state (research turns, upgrade costs) | high: without exact reproduction — desync | **build-time table**: `build.rs` compiles a micro C++ program from the port's formulas and generates `research_table.rs`/`upgrade_table.rs` (integer results for the reachable `research_level × factor` area); if there is no C++ toolchain — a committed table; spot verification against live C++. Extra risk: `std::pow` is not bit-stable across libm — pin the reference = the Linux x64 build of the port |
| 2 | **Pathfinding is multithreaded** in the port (`path_worker.hpp`, `DispatchJobs`, `std::unordered_map m_dispatched_requests`): the result application order = worker completion order | medium: path application order can affect the state | max_core applies results **in request order**; at P5 prove (with tests on C++ in single-threaded mode/with a `#if !defined(NDEBUG)` timer-model) that the application order of independent paths does not affect the state; otherwise — document the divergence as conscious (our lockstep is fully Rust) |
| 3 | `UnitsManager_LiveAttacks` — `std::unordered_map<uint32_t, SmartList<UnitInfo>>` (`units_manager.cpp:197`) | medium: if C++ iterates it anywhere, the order is unstable even in the oracle | P5: usage audit (only lookup by `live_attack` is expected); Rust — a lookup map + an ordered Vec for traversal |
| 4 | **AI time budgets**: `ExecuteReminders` «until the frame budget is exhausted», `TickTimer_HaveTimeToThink` | medium: different peers process different numbers of reminders per tick | max_core processes the queue fully per tick (deterministically); divergence from C++ is possible only in «loaded» frames — checked at P6 with a mass-AI scenario; if needed — an «N reminders per tick» mode with N from the configuration, synchronized through the barrier |
| 5 | The resource visibility mask: save.md `0x1C00` does not cover `RED=0x2000` (state-model §7.3) | low | accept the actual `0x3C00`; cross-check against the original (RE); pin in tests |
| 6 | `ORDER_17` (0x12) and the unrecovered V70 fields `comm/fuel_distance/energized` (state-model §7.6) | low | the port keeps a stub — Rust keeps a stub; for save compatibility — the bytes are kept as is |
| 7 | V70 types ≠ port types (`hits/speed` u8 vs u16, `gold` i16 vs u32, `recoil_delay` i8 → an u8 pair) | medium | the sim canon = port semantics; V70 conversion — in `save.rs` with round-trip tests (state-model §7.7) |
| 8 | **Lua mission scripts** (`scripter.cpp`, `gameruleshandler.cpp`) | high for campaigns | max_core does not embed Lua. Generic rules and hard-coded missions — as data tables; scripted missions — «precompiled» rule bytecode or an external engine (max_app/Horizon) calling max_core's pure predicates. The P7 scope for campaigns is to be refined |
| 9 | The unit id scheme: the global `UnitIdCounter` (port) vs per-team `number_of_objects_created` (V70) (state-model §7.8) | low | reproduce the port: a global counter; on a V70 load — start at `PLAYER_TEAM_MAX << 13`; a round-trip test |
| 10 | Turn/end-turn timers — wall-clock in the original (`Remote_SyncTurnTimer`, `timer_get`) | medium | in max_core — explicit time ticks from the network (the server is the authority); pause/timeout behavior — on the network layer |
| 11 | `Randomizer_Init/SetSeed(time)` in local modes | low | not ported; the seed always comes in |
| 12 | `SmartList::Get(index)` order: C++ walks from the list head or from the tail | none (the logical result is the same) | porting the equivalent for an O(1)-tail is optional; only the value matters |
| 13 | `score_graph` — the `memmove` shift by 1 | low | a `VecDeque` equivalent or `copy_within`; a layout test |
| 14 | The `GameManager_UpdateFlag` alternation for `Ai_CheckReactions` | low | ported as the `update_flag: bool` field in `GameState` |
| 15 | Division/remainder by 0 in combat formulas | low | C++ UB/special cases; every site is audited and ported with the same branches (P5) |
| 16 | The `UnitInfo::storage` = «experience» semantics for COMMANDO/REGENERATING (state-model §3.9) | low | separate accessors `experience()/storage()` as in C++ |
| 17 | Performance: a full 5-list walk every tick + AI tasks | medium | benchmark on a 4×AI×1000 units scenario; only order-preserving optimizations (indices, caches) |
| 18 | Reproducibility of `std::sort` equivalents: C++ `SmartList::Sort` — a quicksort with a specific partitioning scheme | medium | port exactly this quicksort (Lomuto, pivot = last), not `sort_unstable` from std |
| 19 | `Ai_CheckReactions` limits/flags (`tasks_pending`, `end_turn_retry_counter` with steps 10/20/30/60/120) | low | port the constants as is (`aiplayer.cpp:2839-2883`) |
| 20 | Menus/scripts set `ini_setting_*` (victory_type/limit etc.) | low | `GameState.setup: Setup` — an immutable settings block (state-model §3.1/3.2) |

---

## 10. Final key decisions (summary)

1. **Oracle = origins/max-cpp-port** (not the original binary): where the port diverged from V70 (`hits/speed u16`, `gold u32`, `recoil → a field pair`), the sim canon is the port; V70 is only the `save.rs` layer.
2. **RNG**: Xoshiro128** + SplitMix64, state `[u32;4]`, 1:1 port; `Generate` with two branches (i64 / u64 for `sizeof` sites); the seed only from the network.
3. **Collections**: a `SmartList` equivalent (insertion order) — the only iterated collection of units/tasks; `HashMap` — lookup only; the unit hash tables — ordered buckets as in `hash.cpp`.
4. **No float at runtime**: the `std::pow` research/upgrade formulas — build-time tables generated from C++ (risk 1).
5. **No time and no threads**: time ticks are input; pathfinding is synchronous, order = the request queue; AI budgets — deterministic full processing.
6. **Scaffold compatibility**: the `TeamId/UnitId/TeamKind/MapSize/Point` idioms are kept; `UnitKind`→`UnitType`, `Surface`→bitmask, `Map.resources`→`ResourceMapEntry`, `Unit`→full `UnitInfo` are replaced; `order::Order` remains the input API, the order machine — `unit_order.rs`.
7. **Porting layers**: P0 types → P1 RNG+vectors → P2 map → P3 units/economy → P4 orders/turn → P5 combat/paths → P6 AI → P7 victory/end-to-end save tests; each phase is closed by comparison against references generated from C++ (the vector/map generator + `reference_runner` for script replays).
