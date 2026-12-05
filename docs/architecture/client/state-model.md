# M.A.X. match state model — specification for `max_core`

> Status: **working specification** (replaces the previous draft skeleton).
> Sources: the author's specification of the v1.04 (V70) save format —
> [`origins/max-cpp-port-docs/save.md`](../origins/max-cpp-port-docs/save.md); the headers and code of the C++ port —
> [`origins/max-cpp-port/src/`](../origins/max-cpp-port/src/) (`enums.hpp`, `unitinfo.hpp`,
> `unitvalues.hpp`, `complex.hpp`, `teamunits.hpp`, `ctinfo.hpp`,
> `units_manager.hpp`, `game_manager.hpp`, `resourcetable.hpp`, `hash.hpp`,
> `saveload.cpp`, `unitinfo.cpp`); the Rust crate skeleton —
> [`game-client/crates/max_core/src/`](../game-client/crates/max_core/src/).

## 0. Notation

| Notation | Meaning |
|---|---|
| **save.md** | `origins/max-cpp-port-docs/save.md` — the specification of the V70 binary format (the main source of the byte layout). |
| **C++** | `origins/max-cpp-port/src/` — the headers/code of the port; the source of names, semantics and type refinements. |
| **Rust type** | The proposed type for `max_core` (a pure model, serde `Serialize/Deserialize`, no I/O). |
| **Projection** | `S` — game state, included in the server snapshot; `UI` — client screen state, **not** included in the snapshot; `T` — a technical field of save serialization; `—` — excluded from the model/a server-internal detail. |
| `[T; N]` | A fixed-size array (as in the source format). |

The client↔server network contract is not defined here (see «Open questions», item 7.1);
this document defines only the **shape of the state** from which the snapshot will be assembled.

---

## 1. Overview

### 1.1 What the match state is

The M.A.X. match state is the body of data that fully determines the game:

1. **Match setup** — immutable after the start: the planet, the mission,
   team composition (type/clan/name), the RNG seed, timers, the game mode, the
   victory type/limit, resource levels. Source: `SaveFormatHeader` + `IniOptions`.
2. **Game state** — changes every turn: the map
   (surface/resources), teams (points, research, counters, statistics),
   technologies and team complexes (`TeamUnits`), units (`UnitInfo`), turn/phase
   (`GameManagerState`).
3. **Screen state (UI)** — camera position, zoom, the selected
   unit, display toggles. In the original it is stored in `TeamInfo`
   (and therefore ends up in the save file), but **it is not game state**:
   it does not affect the simulation, and in a network game each client has its own.

The server (`max-port` in headless mode, see [`src/server.cpp`](../src/server.cpp))
holds layers 1–2 authoritatively; the client receives them through the snapshot and
keeps layer 3 locally. The `max_core` crate describes layers 1–2 + the minimal UI
fields (see section 6 «Projection»).

### 1.2 Agreed numeric parameters

- The map is always **112 × 112** tiles (the size is set by the world WRL file; in V70 practice — 112).
- Unit types: **93** (`UNIT_END` = 93 = 0x5D in C++).
- Teams: **4** playable (red/green/blue/gray) + **1** pseudo-team
  «aliens» (alien/derelict) for neutral units; the order: red, green, blue, gray.
- The original format is little-endian, without alignment (packed).

### 1.3 C++ port names vs save.md names

The C++ port has renamed structures and fields in places (often more accurately
in meaning). The canonical **values** and **field order** come from save.md (V70);
the **semantics and names** come from C++. The main discrepancies are listed in the
tables and collected in section 7 «Open questions».

---

## 2. Enumerations

All enumerations in `max_core` are proposed as Rust `enum` with
`#[repr(uN)]` and the derives `Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize`
(the style of the `max_core` skeleton).

### 2.1 TeamType (team type)

save.md: `enum TeamType : unsigned char`; C++: `enum PlayerType : uint8_t` (`enums.hpp`).
Rust: `TeamKind` — the skeleton already has `team::TeamKind` with the same values
(`Player` in C++ = `HUMAN` in save.md).

| Val. | save.md (`TeamType`) | C++ (`PlayerType`) | Rust (`TeamKind`, skeleton) | Meaning |
|--:|--|--|--|---|
| 0 | `TEAM_TYPE_NONE` | `TEAM_TYPE_NONE` | `None` | empty slot |
| 1 | `TEAM_TYPE_HUMAN` | `TEAM_TYPE_PLAYER` | `Player` | a human at this computer |
| 2 | `TEAM_TYPE_COMPUTER` | `TEAM_TYPE_COMPUTER` | `Computer` | AI |
| 3 | `TEAM_TYPE_REMOTE` | `TEAM_TYPE_REMOTE` | `Remote` | a human over the network |
| 4 | `TEAM_TYPE_ELIMINATED` | `TEAM_TYPE_ELIMINATED` | `Eliminated` | eliminated |

### 2.2 TeamClan (clan)

save.md: `enum TeamClan : unsigned char` (1–8); C++: `enum TeamClanType : uint8_t`
adds `TEAM_CLAN_RANDOM = 0` (`enums.hpp`). Rust: `#[repr(u8)] enum TeamClan`.

| Val. | save.md | C++ | Val. | save.md | C++ |
|--:|--|--|--:|--|--|
| 0 | — | `TEAM_CLAN_RANDOM` | 5 | `TEAM_CLAN_MUSASHI` | `TEAM_CLAN_MUSASHI` |
| 1 | `TEAM_CLAN_THE_CHOSEN` | `TEAM_CLAN_THE_CHOSEN` | 6 | `TEAM_CLAN_SACRED_EIGHTS` | `TEAM_CLAN_SACRED_EIGHTS` |
| 2 | `TEAM_CLAN_CRIMSON_PATH` | `TEAM_CLAN_CRIMSON_PATH` | 7 | `TEAM_CLAN_7_KNIGHTS` | `TEAM_CLAN_7_KNIGHTS` |
| 3 | `TEAM_CLAN_VON_GRIFFIN` | `TEAM_CLAN_VON_GRIFFIN` | 8 | `TEAM_CLAN_AXIS_INC` | `TEAM_CLAN_AXIS_INC` |
| 4 | `TEAM_CLAN_AYERS_HAND` | `TEAM_CLAN_AYERS_HAND` | | | |

### 2.3 TeamIndex (team index)

save.md: `enum TeamIndex : unsigned char` (0–3); C++: `enum PlayerTeamType : uint8_t`
adds `PLAYER_TEAM_ALIEN = 4` and `PLAYER_TEAM_MAX = 5` (`enums.hpp`).
Rust: `team::TeamId(pub u8)` is already in the skeleton; the values:

| Val. | save.md | C++ | Color/role |
|--:|--|--|---|
| 0 | `TEAM_INDEX_RED` | `PLAYER_TEAM_RED` | red |
| 1 | `TEAM_INDEX_GREEN` | `PLAYER_TEAM_GREEN` | green |
| 2 | `TEAM_INDEX_BLUE` | `PLAYER_TEAM_BLUE` | blue |
| 3 | `TEAM_INDEX_GRAY` | `PLAYER_TEAM_GRAY` | gray |
| 4 | — | `PLAYER_TEAM_ALIEN` | neutral «alien» units (not a team in the `TeamInfo` list) |

In AI objects save.md uses the 16-bit variant `TeamIndex16 : unsigned short` (the same values).

### 2.4 OpponentType (AI difficulty)

save.md: `enum OpponentType : unsigned char`; C++: `enum OpponentType : uint8_t`
(`OPPONENT_TYPE_*`). Rust: `#[repr(u8)] enum Opponent { Clueless=0, Apprentice, Average, Expert, Master, God }`.

| 0 `CLUELESS` | 1 `APPRENTICE` | 2 `AVERAGE` | 3 `EXPERT` | 4 `MASTER` | 5 `GOD` |

### 2.5 PlayMode (game mode)

save.md: `enum PlayMode : unsigned char`; C++ adds `PLAY_MODE_UNKNOWN = 2` (`enums.hpp`).

| Val. | save.md | C++ | Rust variant |
|--:|--|--|---|
| 0 | `PLAY_MODE_TURN_BASED` | `PLAY_MODE_TURN_BASED` | `TurnBased` |
| 1 | `PLAY_MODE_SIMULTANEOUS_MOVES` | `PLAY_MODE_SIMULTANEOUS_MOVES` | `SimultaneousMoves` |
| 2 | — | `PLAY_MODE_UNKNOWN` | `Unknown` (C++ port only) |

### 2.6 VictoryType (victory type)

save.md: `enum VictoryType : char { VICTORY_TYPE_DURATION = 0, VICTORY_TYPE_SCORE = 1 }`;
C++: an anonymous enum `VICTORY_TYPE_DURATION / VICTORY_TYPE_SCORE`.
Rust: `#[repr(u8)] enum VictoryType { Duration = 0, Score = 1 }`.

- `DURATION`: a game for a number of turns (the limit = `victory_limit` turns; the leader by points wins).
- `SCORE`: a game for points (the first to reach `victory_limit` points wins).

### 2.7 FileType (save-file type) — context

save.md: `enum FileType : unsigned char` (0–9: Custom, Tutorial, Campaign, Hot_seat,
Multiplayer, Demo, Debug, Text, Scenario, Multi_scenario; extensions dta/tra/cam/hot/
mlt/dmo/dbg/txt/sce/mps). In `max_core` it is not needed as a model; keep it only if
the server reports the match category to the client.

### 2.8 PlanetType (planet)

save.md: `enum PlanetType : unsigned char`, 24 planets; Rust: `#[repr(u8)] enum Planet`.

| 0 Snowcrab (snow) | 1 Frigia (snow) | 2 Ice Berg (snow) | 3 The Cooler (snow) | 4 Ultima Thule (snow) | 5 Long Floes (snow) |
|---|---|---|---|---|---|
| 6 Iron Cross (crater) | 7 Splatterscape | 8 Peak-a-boo | 9 Valentine's Planet | 10 Three Rings | 11 Great divide |
| 12 New Luzon (green) | 13 Middle Sea | 14 High Impact | 15 Sanctuary | 16 Islandia | 17 Hammerhead |
| 18 Freckles (desert) | 19 Sandspit | 20 Great Circle | 21 Long Passage | 22 Flash Point | 23 Bottleneck |

### 2.9 ResearchTopic (research topic)

save.md: `enum ResearchTopic : unsigned char`; C++: `enum ResearchTopicType : uint8_t`
(+ `RESEARCH_TOPIC_COUNT = 8`). Rust: `#[repr(u8)] enum ResearchTopic`.
The order of the values matches the unit attributes (`ATTRIB_*` in `unitvalues.hpp`).

| 0 `ATTACK` (attack) | 1 `SHOTS` (shots) | 2 `RANGE` (range) | 3 `ARMOR` (armor) |
|---|---|---|---|
| 4 `HITS` (hit points) | 5 `SPEED` (speed) | 6 `SCAN` (scan) | 7 `COST` (cost) |

### 2.10 SurfaceType (tile passability)

save.md: `enum SurfaceType : unsigned char` — a **bitmask** (not mutually exclusive values);
C++: an anonymous enum + `SURFACE_TYPE_NONE = 0x0` (`enums.hpp`).
Rust: `#[repr(u8)] struct Surface(u8)` (bitflags) or an `enum` with the values 1/2/4/8.

| Bit | Value | Rust variant (the `map.rs` skeleton already has `Surface`) |
|--:|--|---|
| 0x0 | `SURFACE_TYPE_NONE` (C++ only) | — |
| 0x1 | `SURFACE_TYPE_LAND` | `Surface::Land` |
| 0x2 | `SURFACE_TYPE_WATER` | `Surface::Water` |
| 0x4 | `SURFACE_TYPE_COAST` | `Surface::Coast` |
| 0x8 | `SURFACE_TYPE_AIR` | `Surface::Air` |

The map stores one byte per tile (`SurfaceMap[112][112]`).

### 2.11 UnitType — the full list of 93 types

save.md: `enum UnitType : unsigned short`; C++: `enum ResourceID : uint16_t`,
the game types — the range `UNIT_START (0x00) … UNIT_END (0x5D = 93)` in
`resourcetable.hpp`; the string name table — `resourcetable.cpp`.
Rust: `#[repr(u16)] enum UnitType { ... }` with 93 variants.

> Skeleton replacement: `unit::UnitKind` (a short list + `Other(u8)`) is replaced by
> this full `UnitType`. The values and the order are strictly per C++/save.md.

| No. | C++ token | save.md (`UNIT_TYPE_*`) | Token decoding (not the official name) |
|--:|--|--|---|
| 0 | `COMMTWR` | `GOLD_REFINERY` | Command Tower (in save.md named by function — gold refining) |
| 1 | `POWERSTN` | `POWER_STATION` | Power Station |
| 2 | `POWGEN` | `POWER_GENERATOR` | Power Generator |
| 3 | `BARRACKS` | `BARRACKS` | Barracks |
| 4 | `SHIELDGN` | `ALIEN_BUILDING_1` | Monopole Mine (alien derelict) |
| 5 | `RADAR` | `RADAR` | Radar |
| 6 | `ADUMP` | `STORAGE_UNIT` | materials storage (raw dump) |
| 7 | `FDUMP` | `FUEL_TANK` | fuel tank (fuel dump) |
| 8 | `GOLDSM` | `GOLD_VAULT` | gold storage (gold smelter) |
| 9 | `DEPOT` | `DEPOT` | Depot |
| 10 | `HANGAR` | `HANGAR` | Hangar |
| 11 | `DOCK` | `DOCK` | Dock |
| 12 | `CNCT_4W` | `CONNECTOR` | Connector (4-way) |
| 13 | `LRGRUBLE` | `LARGE_RUBBLE_1` | Large rubble |
| 14 | `SMLRUBLE` | `SMALL_RUBBLE_1` | Small rubble |
| 15 | `LRGTAPE` | `LARGE_TAPE` | Large tape |
| 16 | `SMLTAPE` | `SMALL_TAPE` | Small tape |
| 17 | `LRGSLAB` | `LARGE_SLAB` | Large slab |
| 18 | `SMLSLAB` | `SMALL_SLAB` | Small slab |
| 19 | `LRGCONES` | `LARGE_CONES` | Large cones |
| 20 | `SMLCONES` | `SMALL_CONES` | Small cones |
| 21 | `ROAD` | `ROAD` | Road |
| 22 | `LANDPAD` | `LANDING_PAD` | Landing pad |
| 23 | `SHIPYARD` | `SHIPYARD` | Shipyard |
| 24 | `LIGHTPLT` | `LIGHT_VEHICLE_PLANT` | Light vehicle plant |
| 25 | `LANDPLT` | `HEAVY_VEHICLE_PLANT` | Heavy vehicle plant («land plant») |
| 26 | `SUPRTPLT` | `ALIEN_BUILDING_2` | Support plant |
| 27 | `AIRPLT` | `AIR_UNITS_PLANT` | Air units plant |
| 28 | `HABITAT` | `HABITAT` | Habitat |
| 29 | `RESEARCH` | `RESEARCH_CENTER` | Research center |
| 30 | `GREENHSE` | `ECOSPHERE` | Ecosphere («greenhouse») |
| 31 | `RECCENTR` | `ALIEN_BUILDING_3` | Recreation center |
| 32 | `TRAINHAL` | `TRAINING_HALL` | Training hall |
| 33 | `WTRPLTFM` | `WATER_PLATFORM` | Water platform |
| 34 | `GUNTURRT` | `GUN_TURRET` | Gun turret |
| 35 | `ANTIAIR` | `ANTI_AIRCRAFT` | Anti-aircraft |
| 36 | `ARTYTRRT` | `ARTILLERY` | Artillery turret (stationary artillery) |
| 37 | `ANTIMSSL` | `MISSILE_LAUNCHER` | Missile launcher |
| 38 | `BLOCK` | `CONCRETE_BLOCK` | Concrete block |
| 39 | `BRIDGE` | `BRIDGE` | Bridge |
| 40 | `MININGST` | `MINING_STATION` | Mining station |
| 41 | `LANDMINE` | `LAND_MINE` | Land mine |
| 42 | `SEAMINE` | `SEA_MINE` | Sea mine |
| 43 | `LNDEXPLD` | `LAND_EXPLOSION` | Land explosion |
| 44 | `AIREXPLD` | `AIR_EXPLOSION` | Air explosion |
| 45 | `SEAEXPLD` | `SEA_EXPLOSION` | Sea explosion |
| 46 | `BLDEXPLD` | `BUILDING_EXPLOSION` | Building explosion |
| 47 | `HITEXPLD` | `HIT_EXPLOSION` | Hit explosion |
| 48 | `MASTER` | `MASTER_BUILDER` | Master builder |
| 49 | `CONSTRCT` | `CONSTRUCTOR` | Constructor |
| 50 | `SCOUT` | `SCOUT` | Scout |
| 51 | `TANK` | `TANK` | Tank |
| 52 | `ARTILLRY` | `ASSAULT_GUN` | Assault gun (in C++ the token «artillery» — mobile artillery) |
| 53 | `ROCKTLCH` | `ROCKET_LAUNCHER` | Rocket launcher |
| 54 | `MISSLLCH` | `MISSILE_CRAWLER` | Missile crawler |
| 55 | `SP_FLAK` | `MOBILE_ANTI_AIRCRAFT` | Mobile anti-aircraft (self-propelled flak) |
| 56 | `MINELAYR` | `MINE_LAYER` | Mine layer |
| 57 | `SURVEYOR` | `SURVEYOR` | Surveyor |
| 58 | `SCANNER` | `SCANNER` | Scanner |
| 59 | `SPLYTRCK` | `SUPPLY_TRUCK` | Supply truck |
| 60 | `GOLDTRCK` | `GOLD_TRUCK` | Gold truck |
| 61 | `ENGINEER` | `ENGINEER` | Engineer |
| 62 | `BULLDOZR` | `BULLDOZER` | Bulldozer |
| 63 | `REPAIR` | `REPAIR_UNIT` | Repair unit |
| 64 | `FUELTRCK` | `FUEL_TRUCK` | Fuel truck |
| 65 | `CLNTRANS` | `PERSONNEL_CARRIER` | Personnel carrier («colonist transport») |
| 66 | `COMMANDO` | `INFILTRATOR` | Infiltrator (commando) |
| 67 | `INFANTRY` | `INFANTRY` | Infantry |
| 68 | `FASTBOAT` | `ESCORT` | Escort (fast boat) |
| 69 | `CORVETTE` | `CORVETTE` | Corvette |
| 70 | `BATTLSHP` | `GUNBOAT` | Gunboat (internal «battleship») |
| 71 | `SUBMARNE` | `SUBMARINE` | Submarine |
| 72 | `SEATRANS` | `SEA_TRANSPORT` | Sea transport |
| 73 | `MSSLBOAT` | `MISSILE_CRUISER` | Missile cruiser |
| 74 | `SEAMNLYR` | `SEA_MINE_LAYER` | Sea mine layer |
| 75 | `CARGOSHP` | `CARGO_SHIP` | Cargo ship |
| 76 | `FIGHTER` | `FIGHTER` | Fighter |
| 77 | `BOMBER` | `GROUND_ATTACK_PLANE` | Ground attack plane (bomber) |
| 78 | `AIRTRANS` | `AIR_TRANSPORT` | Air transport |
| 79 | `AWAC` | `AWAC` | AWAC |
| 80 | `JUGGRNT` | `ALIEN_GUNBOAT` | Alien gunboat (juggernaut) |
| 81 | `ALNTANK` | `ALIEN_TANK` | Alien tank |
| 82 | `ALNASGUN` | `ALIEN_ASSAULT_GUN` | Alien assault gun |
| 83 | `ALNPLANE` | `ALIEN_ATTACK_PLANE` | Alien attack plane |
| 84 | `ROCKET` | `MISSILE` | Missile (rocket) |
| 85 | `TORPEDO` | `TORPEDO` | Torpedo |
| 86 | `ALNMISSL` | `ALIEN_MISSILE` | Alien missile |
| 87 | `ALNTBALL` | `TANK_PLASMA_BALL` | Alien tank plasma ball |
| 88 | `ALNABALL` | `ARTILLERY_PLASMA_BALL` | Alien artillery plasma ball |
| 89 | `RKTSMOKE` | `SMOKE_TRAIL` | Smoke trail (rocket smoke) |
| 90 | `TRPBUBLE` | `BUBBLE_TRAIL` | Bubble trail (torpedo bubble) |
| 91 | `HARVSTER` | `HARVESTER` | Harvester |
| 92 | `WALDO` | `DEAD_WALDO` | Dead Waldo (a hidden reference) |

### 2.12 GameStateType — 16 game states

save.md: `game_state` (u16) in `GameManagerState`, «16 states, many transient».
C++: `enum GameStateType : uint8_t` (`enums.hpp`) — the full decoding.
Rust: `#[repr(u8)] enum GameStateType`.

| Val. | C++ | Meaning (from usage in `game_manager.cpp`/`remote.cpp`) |
|--:|--|---|
| 0x0 | `GAME_STATE_0_UNUSED` | not used |
| 0x1 | `GAME_STATE_1_UNUSED` | not used |
| 0x2 | `GAME_STATE_2_UNUSED` | not used |
| 0x3 | `GAME_STATE_3_MAIN_MENU` | main menu |
| 0x4 | `GAME_STATE_4_UNUSED` | not used |
| 0x5 | `GAME_STATE_5_UNUSED` | not used |
| 0x6 | `GAME_STATE_6_GAME_SETUP` | game setup |
| 0x7 | `GAME_STATE_7_SITE_SELECT` | landing site selection |
| 0x8 | `GAME_STATE_8_IN_GAME` | the game loop (in turn) |
| 0x9 | `GAME_STATE_9_END_TURN` | end of turn (orders being played out) |
| 0xA | `GAME_STATE_10_LOAD_GAME` | loading a save |
| 0xB | `GAME_STATE_11_TURN_ACTIVE` | turn active (issuing orders) |
| 0xC | `GAME_STATE_12_DEPLOYING_UNITS` | unit deployment |
| 0xD | `GAME_STATE_13_SITE_SELECTED` | the landing site has been selected |
| 0xE | `GAME_STATE_14_EXIT_SITE_SELECT` | exit from site selection |
| 0xF | `GAME_STATE_15_FATAL_ERROR` | fatal error |

### 2.13 OrderType (the unit's current order)

save.md: `enum OrderType : unsigned char`, 32 values 0x00–0x1F; C++: `enum
UnitOrderType : uint8_t` (`ORDER_*`, `ORDER_COUNT_MAX`). Rust: `#[repr(u8)] enum UnitOrder`.

> Not to be confused with `order::Order` from the `max_core` skeleton — that is a **client command
> to the server** (Move/Attack/Build/...). Here `OrderType` is the **unit's internal order**
> in the simulation model. Recommendation: `OrderType` → `UnitOrder`,
> `OrderStateType` → `UnitOrderState`, so that the names do not overlap.

| 0x00 `ORDER_AWAIT` | 0x01 `ORDER_TRANSFORM` | 0x02 `ORDER_MOVE` | 0x03 `ORDER_FIRE` |
|---|---|---|---|
| 0x04 `ORDER_BUILD` | 0x05 `ORDER_ACTIVATE` | 0x06 `ORDER_NEW_ALLOCATE` | 0x07 `ORDER_POWER_ON` |
| 0x08 `ORDER_POWER_OFF` | 0x09 `ORDER_EXPLODE` | 0x0A `ORDER_UNLOAD` | 0x0B `ORDER_CLEAR` |
| 0x0C `ORDER_SENTRY` | 0x0D `ORDER_LAND` | 0x0E `ORDER_TAKE_OFF` | 0x0F `ORDER_LOAD` |
| 0x10 `ORDER_IDLE` | 0x11 `ORDER_REPAIR` | 0x12 `ORDER_17` (save.md: `ORDER_TYPE_REFUEL`; in C++ the name has not been restored) | 0x13 `ORDER_RELOAD` |
| 0x14 `ORDER_TRANSFER` | 0x15 `ORDER_HALT_BUILDING` | 0x16 `ORDER_AWAIT_SCALING` | 0x17 `ORDER_AWAIT_TAPE_POSITIONING` |
| 0x18 `ORDER_AWAIT_STEAL_UNIT` | 0x19 `ORDER_AWAIT_DISABLE_UNIT` | 0x1A `ORDER_DISABLE` | 0x1B `ORDER_MOVE_TO_UNIT` |
| 0x1C `ORDER_UPGRADE` | 0x1D `ORDER_LAY_MINE` | 0x1E `ORDER_MOVE_TO_ATTACK` | 0x1F `ORDER_HALT_BUILDING_2` |

### 2.14 OrderStateType (order execution state)

save.md: `enum OrderStateType : unsigned char`, 47 values 0x00–0x2E; C++:
`enum UnitOrderStateType : uint8_t` (`ORDER_STATE_*`). Rust: `#[repr(u8)] enum UnitOrderState`.

| 0x00 `ORDER_STATE_INIT` | 0x01 `ORDER_STATE_EXECUTING_ORDER` | 0x02 `ORDER_STATE_READY_TO_EXECUTE_ORDER` | 0x03 `ORDER_STATE_STORE` |
|---|---|---|---|
| 0x04 `ORDER_STATE_PREPARE_STORE` | 0x05 `ORDER_STATE_IN_PROGRESS` | 0x06 `ORDER_STATE_IN_TRANSITION` | 0x07 `ORDER_STATE_ISSUING_PATH` |
| 0x08 `ORDER_STATE_READY_TO_FIRE` | 0x09 `ORDER_STATE_FIRE_IN_PROGRESS` | 0x0A `ORDER_STATE_10` | 0x0B `ORDER_STATE_BUILD_IN_PROGRESS` |
| 0x0C `ORDER_STATE_PATH_REQUEST_CANCEL` | 0x0D `ORDER_STATE_BUILD_CANCEL` | 0x0E `ORDER_STATE_DESTROY` | 0x0F `ORDER_STATE_LOADING_IN_PROGRESS` |
| 0x10 `ORDER_STATE_FINISH_LOADING` | 0x11 `ORDER_STATE_UNLOADING_IN_PROGRESS` | 0x12 `ORDER_STATE_FINISH_UNLOADING` | 0x13 `ORDER_STATE_FINISH_LANDING` |
| 0x14 `ORDER_STATE_FINISH_TAKE_OFF` | 0x15 `ORDER_STATE_21` | 0x16 `ORDER_STATE_PROGRESS_TRANSFORMING` | 0x17 `ORDER_STATE_FINISH_TRANSFORMING` |
| 0x18 `ORDER_STATE_CLEAR_PATH` | 0x19 `ORDER_STATE_SELECT_SITE` | 0x1A `ORDER_STATE_BUILD_CLEARING` | 0x1B `ORDER_STATE_EXPLODE` |
| 0x1C `ORDER_STATE_MOVE_INIT` | 0x1D `ORDER_STATE_MOVE_GETTING_PATH` | 0x1E `ORDER_STATE_BUILDING_READY` | 0x1F `ORDER_STATE_UNIT_READY` |
| 0x20 `ORDER_STATE_EXPAND` | 0x21 `ORDER_STATE_SHRINK` | 0x22 `ORDER_STATE_TAPE_POSITIONING_INIT` | 0x23 `ORDER_STATE_TAPE_POSITIONING_ENTER` |
| 0x24 `ORDER_STATE_TAPE_POSITIONING_DEINIT` | 0x25 `ORDER_STATE_TAPE_POSITIONING_LEAVE` | 0x26 `ORDER_STATE_ELEVATE` | 0x27 `ORDER_STATE_LOWER` |
| 0x28 `ORDER_STATE_ATTACK_PENDING` | 0x29 `ORDER_STATE_ATTACK_BEGINNING` | 0x2A `ORDER_STATE_NEW_ORDER` | 0x2B `ORDER_STATE_INACTIVE` |
| 0x2C `ORDER_STATE_PLACING_MINES` | 0x2D `ORDER_STATE_REMOVING_MINES` | 0x2E `ORDER_STATE_BUILD_ABORT` | |

### 2.15 WinLossState (outcome for a team)

C++: `enum WinLossState` (`enums.hpp`); Rust: `#[repr(u8)] enum WinLossState`.

| Val. | C++ | Meaning |
|--:|--|---|
| 0 | `VICTORY_STATE_GENERIC` | the match runs under the general rules |
| 1 | `VICTORY_STATE_PENDING` | the condition is close to triggering (checked at the end of the turn) |
| 2 | `VICTORY_STATE_WON` | victory |
| 3 | `VICTORY_STATE_LOST` | defeat |

---

## 3. Structures

Support types common to all structures:

| Structure | C types (save.md) | Rust type | Purpose |
|---|---|---|---|
| `Point` | `{ signed short x, y }` | `struct Point { x: i16, y: i16 }` | grid/pixel coordinates |
| `ScreenLocation` | `{ signed char x, y }` | `struct ScreenLocation { x: i8, y: i8 }` | the saved screen position (UI) |
| `Rect` | `{ signed int ulx, uly, lrx, lry }` | `struct Rect { ulx: i32, uly: i32, lrx: i32, lry: i32 }` | sprite bounds (UI) |

### 3.1 SaveFormatHeader (header / match setup)

save.md: `struct __attribute__((packed)) SaveFormatHeader`. Immutable match
setup; sent to the client once (on join/the first snapshot).

| Field | C type | Rust type | Purpose | Source | Projection |
|---|---|---|---|---|---|
| `version` | `unsigned short` | `u16` | format version (V70) | save.md | `T` |
| `save_game_type` | `FileType` (u8) | `Option<FileType>` | match category | save.md | `S` |
| `save_game_name` | `char[30]` | `String` (≤30 bytes) | match name | save.md | `S` |
| `planet` | `PlanetType` (u8) | `Planet` | planet index | save.md | `S` |
| `mission_index` | `unsigned short` | `u16` | mission (0 = generic; otherwise hard-coded conditions) | save.md | `S` |
| `team_name[4]` | `char[4][30]` | `[String; 4]` (red, green, blue, gray) | team names | save.md | `S` |
| `team_type[5]` | `TeamType[5]` | `[TeamKind; 5]` | the types of the 4 teams + the «aliens» slot | save.md | `S` |
| `team_clan[5]` | `TeamClan[5]` | `[TeamClan; 5]` | team clans | save.md | `S` |
| `rng_seed` | `unsigned int` | `u32` | RNG seed (a network game is deterministic) | save.md | `S` |
| `opponent` | `OpponentType` (u8) | `Opponent` | AI difficulty | save.md | `S` |
| `turn_timer_time` | `unsigned short` | `u16` | turn timer, s (0 = no limit) | save.md | `S` |
| `endturn_time` | `unsigned short` | `u16` | end-of-turn timer, s (0 = no limit) | save.md | `S` |
| `play_mode` | `PlayMode` (u8) | `PlayMode` | turn-based/simultaneous | save.md | `S` |

### 3.2 IniOptions (match setup from the INI)

save.md: `struct __attribute__((packed)) IniOptions` — 12 `signed int` values.
It partially duplicates the header (in campaigns/scenarios the header **overrides**
`opponent/timer/endturn/play_mode` from the INI).

| Field | C type | Rust type | Purpose | Projection |
|---|---|---|---|---|
| `world` | `signed int` | `u32` | planet (= `planet`) | `S` (duplicates the header) |
| `turn_timer` | `signed int` | `u32` | turn timer, s | `S` |
| `endturn` | `signed int` | `u32` | end-of-turn timer, s | `S` |
| `start_gold` | `signed int` | `u32` | starting credits 0–250 | `S` |
| `play_mode` | `signed int` | `PlayMode` | game mode | `S` |
| `victory_type` | `signed int` | `VictoryType` | victory type | `S` |
| `victory_limit` | `signed int` | `u32` | victory limit (turns or points) | `S` |
| `opponent` | `signed int` | `Opponent` | AI difficulty | `S` |
| `raw_resource` | `signed int` | `u32` | materials level 0–2 (Poor/Medium/Rich) | `S` |
| `fuel_resource` | `signed int` | `u32` | fuel level 0–2 | `S` |
| `gold_resource` | `signed int` | `u32` | gold level 0–2 | `S` |
| `alien_derelicts` | `signed int` | `u32` | alien derelicts 0–2 (None/Rare/Common) | `S` |

### 3.3 IniPreferences (UI settings — outside the model)

save.md: `IniPreferences` — 7 × `signed int` (`effects`, `click_scroll`, `quick_scroll`,
`fast_movement`, `follow_unit`, `auto_select`, `enemy_halt`). These are the client's
**user preferences**; they do not affect the simulation and are not part of the snapshot (`—`).
In `max_core` they do not need to be stored (client configuration, not the model).
Since P8 (`docs/analysis/visual-1to1-status.md` §27) the client keeps the full set of
settings (`max_app::preferences::Preferences`): `IniPreferences` are written to
`SaveMeta::ini_preferences` on save and read on load
(`SaveLoad_Load`, `saveload.cpp:920-934`); `effects` controls only frame
animations (`App::update_unit_animations`), sound — `AudioPlayer`. Neither `effects`
nor sound is part of the CRC/snapshot: two clients with different settings remain
deterministic.

### 3.4 TeamInfo (team state)

save.md: `struct __attribute__((packed)) TeamInfo`; C++: `struct CTInfo`
(`ctinfo.hpp`), the global array `UnitsManager_TeamInfo[5]`
(`units_manager.hpp`). Four instances (red, green, blue, gray).

| Field | C type (V70) | Rust type | Purpose | Source | Projection |
|---|---|---|---|---|---|
| `markers[10]` | `Point[10]` | — | markers on the map; the feature was removed from the game, the value is always {-1,-1} | save.md | `—` |
| `team_type` | `TeamType` (u8) | `TeamKind` | team type | save.md | `S` |
| `finished_turn` | `bool` (1 byte) | `bool` | the team has finished its turn | save.md | `S` |
| `team_clan` | `TeamClan` (u8) | `TeamClan` | team clan | save.md | `S` |
| `research_topics[8]` | `ResearchTopicInfo[8]` | `[ResearchTopicInfo; 8]` | research progress (see below) | save.md | `S` |
| `team_points` | `unsigned int` | `u32` | victory points (ecospheres) | save.md | `S` |
| `number_of_objects_created` | `unsigned short` | `u16` | the counter of created objects 1–8191 (the base for the hash id) | save.md | `S` (needed by the server; not by the client) |
| `unit_counters[93]` | `unsigned char[93]` | `[u8; 93]` (C++: `uint32_t[UNIT_END]`) | per-type unit name counters | save.md / ctinfo.hpp | `S` (needed by the server for names; the client receives names in `UnitInfo.name`) |
| `camera_positions[6]` | `ScreenLocation[6]` | `[ScreenLocation; 4]` (C++) | the saved camera positions F5–F8 | save.md / ctinfo.hpp | `UI` |
| `score_graph[50]` | `signed short[50]` | `[i16; 50]` | the team's points over the last 50 turns (the report graph) | save.md | `S` (derivable on the client from history, see 6.3) |
| `selected_unit` | `unsigned short` | `Option<UnitId>` | the hash id of the selected unit (0xFFFF = none) | save.md | `UI` |
| `zoom_level` | `unsigned short` | `u16` | map zoom 4–64 | save.md | `UI` |
| `camera_position` | `Point` | `Point` | screen center (0–111) | save.md | `UI` |
| `display_button_range` | `signed char` | `bool` | show the attack radius | save.md | `UI` |
| `display_button_scan` | `signed char` | `bool` | show the scan range | save.md | `UI` |
| `display_button_status` | `signed char` | `bool` | show unit statuses | save.md | `UI` |
| `display_button_colors` | `signed char` | `bool` | team colors | save.md | `UI` |
| `display_button_hits` | `signed char` | `bool` | hit-point bars | save.md | `UI` |
| `display_button_ammo` | `signed char` | `bool` | ammo indication | save.md | `UI` |
| `display_button_minimap_2x` | `signed char` | `bool` | minimap ×2 | save.md | `UI` |
| `display_button_minimap_tnt` | `signed char` | `bool` | minimap in «explosives» mode | save.md | `UI` |
| `display_button_grid` | `signed char` | `bool` | grid | save.md | `UI` |
| `display_button_names` | `signed char` | `bool` | unit names | save.md | `UI` |
| `display_button_survey` | `signed char` | `bool` | resource survey map | save.md | `UI` |
| `stats_factories_built` | `signed short` | `i16` | factories built (statistics) | save.md | `S` |
| `stats_mines_built` | `signed short` | `i16` | mines built | save.md | `S` |
| `stats_buildings_built` | `signed short` | `i16` | buildings built | save.md | `S` |
| `stats_units_built` | `signed short` | `i16` | mobile units built | save.md | `S` |
| `casualties[93]` | `unsigned short[93]` | `[u16; 93]` (C++: `uint32_t[UNIT_END]`) | losses by type; **used in the victory/loss conditions** | save.md / ctinfo.hpp | `S` |
| `stats_gold_spent_on_upgrades` | `signed short` | `i16` (C++: `u32`) | the gold spent on upgrades | save.md / ctinfo.hpp | `S` |

`ResearchTopicInfo` (save.md; C++: `struct ResearchTopic` in `ctinfo.hpp`):

| Field | C type | Rust type | Purpose |
|---|---|---|---|
| `research_level` | `unsigned int` | `u32` | completed research cycles |
| `turns_to_complete` | `unsigned int` | `u32` | turns per cycle with 1 center (0 = not started) |
| `allocation` | `unsigned int` | `u32` | how many research centers are allocated |

The actual turns: `turns = ceil(turns_to_complete / allocation)`.

### 3.5 UnitValues (unit type attributes)

save.md: `struct __attribute__((packed)) UnitValues`; C++: `class UnitValues : FileObject`
(`unitvalues.hpp`, `unitvalues.cpp`). In the file each instance begins with
`object_index` (u16) and `class_type` (u16) — this is the class-serializer mechanics,
**not state** (`T`). The table below shows the meaningful fields.

| Field | C type | Rust type | Purpose | Source | Projection |
|---|---|---|---|---|---|
| `turns` | `unsigned short` | `u16` | turns to build | save.md / unitvalues.hpp | `S` |
| `hits` | `unsigned short` | `u16` | hit points | save.md | `S` |
| `armor` | `unsigned short` | `u16` | armor | save.md | `S` |
| `attack` | `unsigned short` | `u16` | attack | save.md | `S` |
| `speed` | `unsigned short` | `u16` | speed | save.md | `S` |
| `range` | `unsigned short` | `u16` | range | save.md | `S` |
| `rounds` | `unsigned short` | `u16` | shots per attack | save.md | `S` |
| `move_and_fire` | `unsigned char` | `u8` | can fire while moving | save.md | `S` |
| `scan` | `unsigned short` | `u16` | scan radius | save.md | `S` |
| `storage` | `unsigned short` | `u16` | cargo capacity; for `COMMANDO`/`REGENERATING_UNIT` it stores **experience** | save.md / unitinfo.cpp | `S` |
| `ammo` | `unsigned short` | `u16` | ammo | save.md | `S` |
| `attack_radius` | `unsigned short` | `u16` | area-of-effect radius | save.md | `S` |
| `agent_adjust` | `unsigned short` | `u16` | the agent (infiltrator) bonus | save.md | `S` |
| `version` | `unsigned short` | `u16` | the «mark» (the upgrade level), start = 1 | save.md | `S` |
| `units_built` | `unsigned char` (V70) | `bool` (C++: `m_is_in_use`) | whether the value slot is occupied (in V70 — the counter of built units) | save.md / unitvalues.cpp | `S` (server) |

C++ notes: the `fuel` field is declared in `unitvalues.hpp` but is **not serialized**
(runtime only); in V70 the last byte is read as `legacy_units_built` →
`m_is_in_use = (units_built != 0)` (`unitvalues.cpp`).

### 3.6 Complex (building complex)

save.md: `struct __attribute__((packed)) Complex`; C++: `class Complex : FileObject`
(`complex.hpp`). A complex is a connected group of buildings that share power/cargo.

| Field | C type | Rust type | Purpose | Source | Projection |
|---|---|---|---|---|---|
| `material` | `short` | `i16` | materials (stock + production) | save.md / complex.hpp | `S` |
| `fuel` | `short` | `i16` | fuel | save.md | `S` |
| `gold` | `short` | `i16` | gold | save.md | `S` |
| `power` | `short` | `i16` | power surplus | save.md | `S` |
| `workers` | `short` | `i16` | free workforce | save.md | `S` |
| `buildings` | `short` | `i16` | buildings in the complex | save.md | `S` |
| `id` | `short` | `i16` | the unique complex index (monotonic within the team) | save.md | `S` |
| `object_index`/`class_type` | `unsigned short` ×2 | — | serializer mechanics | save.md | `T` |

`power`/`workers` are not warehouses but the **balance** of the complex's members:
every turn `Access_UpdateResourcesTotal` (`access.cpp:912-934`) puts
`Cargo_GetNetProduction` (`cargo.cpp:70-130`) here, and
[`crate::power::optimize_complex`](../game-client/crates/max_core/src/power.rs)
switches on the producers (`POWERSTN`/`POWGEN`) and shuts down consumers when
there is a deficit (`production_manager.cpp:481-790`). The cache is part of the
snapshot/CRC; the `PowerOn/PowerOff` orders are part of `UnitInfo::orders`. The shortage
message (`ProductionManager::DrawResourceMessage`) is the `GameState::industry_message`
report and is not part of the digest.

### 3.7 TeamUnits (team economy and technology)

save.md: `struct __attribute__((packed)) TeamUnits`; C++: `class TeamUnits`
(`teamunits.hpp`), the instances `ResourceManager_TeamUnitsRed/Green/Blue/Gray`.

| Field | C type | Rust type | Purpose | Projection |
|---|---|---|---|---|
| `gold` | `signed short` (V70) | `i32` (C++: `uint32_t`) | team credits | `S` |
| `base_unit_values[93]` | `UnitValues[93]` | `[UnitValues; 93]` | base attributes (taking the clan into account) | `S` |
| `current_unit_values[93]` | `UnitValues[93]` | `[UnitValues; 93]` | current attributes (after research) — new units are created with them | `S` |
| `complex_count` | `unsigned short` | `u16` (→ `Vec` length) | the number of complexes | `T` |
| `complexes[]` | `Complex[complex_count]` | `Vec<Complex>` | the team's complexes | `S` |

### 3.8 GameManagerState (global match state)

save.md: `struct __attribute__((packed)) GameManagerState`; in C++ this is not a structure
but globals (`GameManager_ActiveTurnTeam`, `GameManager_PlayerTeam`,
`GameManager_TurnCounter`, `GameManager_GameState`, `GameManager_TurnTimerValue` —
`game_manager.hpp`).

| Field | C type (V70) | Rust type | Purpose | Projection |
|---|---|---|---|---|
| `active_turn_team` | `TeamIndex` (u8) | `TeamId` | whose turn it is (who controls the UI; relevant in simultaneous too) | `S` |
| `player_team` | `TeamIndex` (u8) | `TeamId` | the player's team (hot-seat: the active human) | `S` |
| `turn_counter` | `signed int` | `i32` | the number of the current turn | `S` |
| `game_state` | `unsigned short` (C++: `uint8_t`) | `GameStateType` | the game state (16 values, §2.12) | `S` |
| `turn_timer` | `unsigned short` | `u16` | the remaining turn timer, s | `S` |

### 3.9 UnitInfo (unit — full structure)

V70 layout: save.md `struct __attribute__((packed)) UnitInfo`; the C++ runtime model:
`class UnitInfo` (`unitinfo.hpp`), the semantics of the V70 fields is refined in `unitinfo.cpp`
(`UnitInfo::FileLoad`, the `SmartFileFormat::V70` branch). Units are stored in 5 lists
(see §3.11); for the client — a flat list.

The «Projection» column: `S` — in the snapshot; `UI` — visual/client-side (the client
predicts it or does not store it); `—` — a server-internal detail/do not send.

| Field (V70) | C type | Rust type | Purpose / note | Projection |
|---|---|---|---|---|
| `object_index`, `class_type` | `unsigned short` ×2 | — | serializer mechanics | `T` |
| `unit_type` | `UnitType` (u16) | `UnitType` | unit type (§2.11) | `S` |
| `hash_id` | `unsigned short` | `UnitId(u16)` (skeleton) | the unique unit id (0xFFFF = no id; see §4) | `S` |
| `flags` | `unsigned int` | `u32` (bitflags: `GROUND_COVER`…`REGENERATING_UNIT`, `enums.hpp`) | the unit class, behavior, and the owning team in the hash | `S` |
| `pixel_position` | `Point` | `Point` | pixel position (animation) | `UI` |
| `grid_position` | `Point` | `Point` | map tile (C++: `grid_x/grid_y : int16_t`) | `S` |
| `name_length` + `name` | `u16` + `char[]` | `String` | unit name (variable length, no terminator in V70) | `S` |
| `shadow_offset` | `Point` | `Point` | shadow offset | `UI` |
| `team` | `TeamIndex` (u8) | `TeamId` | the owning team (including «aliens» = 4) | `S` |
| `unit_id` | `unsigned char` | `u8` | the ordinal number of the type within the team (for names) | `S` (optional for the client) |
| `brightness` | `unsigned char` | `u8` | brightness (damage visual) | `UI` |
| `angle` | `unsigned char` | `u8` | the hull angle 0..7 — the **step direction** (`UnitInfo::Move`: `DIRECTION_OFFSETS[angle]`); changed by `Paths_UpdateAngle`/`GroundPath::UpdateUnitAngle` | `S` (snapshot; not part of the network CRC — like the C++ `GameManager_GetUnitListChecksum`) |
| `visible_to_team[5]` | `unsigned char[5]` | `[bool; 5]` | visibility for each team (fog of war) | `S` (see 7.5) |
| `spotted_by_team[5]` | `unsigned char[5]` | `[bool; 5]` | spotted by teams (not merely visible) | `S` (see 7.5) |
| `max_velocity` | `unsigned char` | `u8` | maximum animation speed | `UI` |
| `velocity` | `unsigned char` | `u8` | current animation speed | `UI` |
| `sound` | `unsigned char` | `u8` | the unit's sound effect | `UI` |
| `scaler_adjust` | `unsigned char` | `u8` | sprite scale | `UI` |
| `sprite_bounds`, `shadow_bounds` | `Rect` ×2 | `Rect` ×2 | the sprite bounds cache | `UI` |
| `turret_angle`, `turret_offset_x/y` | `u8` + `i8`×2 | `u8` + `i8`×2 | turret animation | `UI` |
| `total_images`, `image_base`, `turret_image_base`, `firing_image_base`, `connector_image_base` | `signed short` ×5 | `i16` ×5 | sprite indices | `UI` |
| `image_index`, `turret_image_index`, `image_index_max` | `signed short` ×3 | `i16` ×3 | the current animation frame | `UI` |
| `orders` | `OrderType` (u8) | `UnitOrder` | current order | `S` |
| `state` | `OrderStateType` (u8) | `UnitOrderState` | order execution state | `S` |
| `prior_orders`, `prior_state` | `u8` ×2 | `UnitOrder`, `UnitOrderState` | deferred order (restored after completion) | `S` |
| `laying_state` | `unsigned char` | `u8` | cloaking/mine laying (submarine/mine layer) | `S` |
| `target_grid` | `Point` | `Point` | the target tile (C++: `move_to_grid_x/y` = `fire_on_grid_x/y` in V70) | `S` |
| `build_time` | `unsigned char` | `u8` | turns left until the build completes | `S` |
| `total_mining`, `raw_mining`, `fuel_mining`, `gold_mining` | `unsigned char` ×4 | `u8` ×4 | total and per-resource production | `S` |
| `raw_mining_max`, `gold_mining_max`, `fuel_mining_max` | `unsigned char` ×3 | `u8` ×3 | production maxima | `S` |
| `hits` | `unsigned char` (V70) | `u8` (C++: `u16`) | hit points | `S` |
| `speed` | `unsigned char` (V70) | `u8` (C++: `u16`) | speed | `S` |
| `shots` | `unsigned char` | `u8` | shots this turn | `S` |
| `move_and_fire` | `unsigned char` | `u8` | firing while moving | `S` |
| `storage` | `signed short` | `i16` | cargo; for `COMMANDO`/`REGENERATING_UNIT` — **experience** (C++ puts it in `experience`) | `S` |
| `ammo` | `unsigned char` | `u8` | ammo | `S` |
| `targeting_mode` | `unsigned char` | `u8` | targeting mode | `S` |
| `enter_mode` | `unsigned char` | `u8` | embarking/disembarking | `S` |
| `cursor` | `unsigned char` | `u8` | the cursor over the unit | `UI` |
| `recoil_delay` | `signed char` | `u8` ×2 (C++ split) | firing recoil **or** the remaining disable turns (if `ORDER_DISABLE`) → C++: `firing_recoil_frames` + `disabled_turns_remaining` | `S` |
| `delayed_reaction` | `unsigned char` | `u8` | delayed reaction (network synchronization) | `S` |
| `damaged_this_turn` | `bool` | `bool` | damaged this turn | `S` |
| `research_topic` | `unsigned char` | `ResearchTopic` | research topic (for buildings) | `S` |
| `moved` | `unsigned char` | `u8` | movement counter (the per-turn limit) | `S` |
| `bobbed` | `bool` | `bool` | bobbing on water (visual) | `UI` |
| `shake_effect_state` | `unsigned char` | `u8` | shake effect (visual) | `UI` |
| `engine`, `weapon` | `unsigned char` ×2 | `u8` ×2 | engine/weapon animation state | `UI` |
| `comm` | `unsigned char` | — | not used by C++ when loading V70 | `—` (see 7.6) |
| `fuel_distance` | `unsigned char` | — | not used by C++ when loading V70 | `—` (see 7.6) |
| `move_fraction` | `unsigned char` | `u8` | the fraction of movement between tiles (animation) | `UI` |
| `energized` | `bool` | — | not used by C++ when loading V70 | `—` (see 7.6) |
| `repeat_build` | `unsigned char` | `bool` | repeat build (factory) | `S` |
| `build_rate` | `unsigned short` | `u16` | build speed (a multiplier) | `S` |
| `disabled_reaction_fire` | `bool` | `bool` | return fire disabled | `S` |
| `auto_survey` | `bool` | `bool` | auto survey | `S` |
| `field_221` | `unsigned int` | — (C++: `ai_state_bits : u32`) | AI state (`AI_STATE_*` in `unitinfo.hpp`) | `—` (server only) |
| `path` | `Path` (class) | `Vec<PathStep>` (simplified) | movement path | `S` (simplified form) |
| `connectors` | `unsigned short` | `u16` | the complex connection bitfield (`CONNECTOR_*`) | `S` |
| `base_values` | `UnitValues` (object) | `Box<UnitValues>` | this unit's attributes (with upgrades) | `S` |
| `complex` | `Complex` (object) | `i16` (complex id) | complex membership | `S` |
| `parent_unit` | `UnitInfo` (object) | `Option<UnitId>` | the parent (a factory building/transport) | `S` |
| `enemy_unit` | `UnitInfo` (object) | `Option<UnitId>` | the current enemy target | `S` |
| `build_list` | `UnitTypeArray` | `Vec<UnitType>` | the factory build queue | `S` |

C++ runtime fields with no V70 counterpart (not serialized): `group_speed`,
`transfer_cargo` (= `move_to_grid_x` in V70), `stealth_dice_roll`,
`movement_wait_count`, `live_attack`, `in_transit`, `pin_count`, `tasks`,
`ai_state_bits` (in V70 — `field_221`), `experience` (from `storage` in V70).

### 3.10 Map: SurfaceMap and ResourceMap

**SurfaceMap** (passability): `SurfaceType[112][112]`, a byte per tile —
the bitmask from §2.10. Rust: `[Surface; 12544]` (the `map::Map.surface` skeleton
uses `Vec<Surface>`; the proposal is `[Surface; MAP_TILES]`,
`MAP_TILES = 112*112`).

**ResourceMap** (resources and survey): `short GridResourceMapEntry[112][112]`,
a u16 bitfield per tile (save.md; C++: `ResourceManager_CargoMap`, `CARGO_*` in `enums.hpp`):

| Bits | Mask | Field | Value |
|--:|--:|---|---|
| 0–4 | `0x001F` | `RESOURCE_AMOUNT_MASK` | resource amount (the game caps it at 16) |
| 5 | `0x0020` | `CARGO_FUEL` | type = fuel |
| 6 | `0x0040` | `CARGO_GOLD` | type = gold |
| 7 | `0x0080` | `CARGO_MATERIALS` | type = materials (exactly one type bit must be set) |
| 5–7 | `0x00E0` | `RESOURCE_TYPE_MASK` | the type mask |
| 10 | `0x0400` | `TEAM_VISIBILITY_GRAY` | the tile is surveyed by gray |
| 11 | `0x0800` | `TEAM_VISIBILITY_BLUE` | surveyed by blue |
| 12 | `0x1000` | `TEAM_VISIBILITY_GREEN` | surveyed by green |
| 13 | `0x2000` | `TEAM_VISIBILITY_RED` | surveyed by red |
| 10–12 | `0x1C00` | `TEAM_VISIBILITY_MASK` | **note: in save.md it does not cover red (0x2000); the actual mask of all four is `0x3C00`** (see 7.3) |

Example from save.md: `0x208C` = 12 materials, surveyed by red only.
Rust proposal (instead of the `map::Map.resources: Vec<Option<ResourceKind>>` of the skeleton):

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceMapEntry {
    pub amount: u8,        // bits 0..4
    pub kind: ResourceKind, // Fuel | Gold | Raw (from bits 5..7)
    pub visibility: u8,    // bitmask 0x0F: bit i = team i has surveyed it
}
pub struct Map {
    pub size: MapSize,           // width: i16, height: i16 (skeleton)
    pub surface: [Surface; MAP_TILES],
    pub resources: [ResourceMapEntry; MAP_TILES],
}
```

`ResourceKind` of the skeleton (`Raw/Fuel/Gold`) matches in meaning — keep it.

### 3.11 Auxiliary save structures (outside the core model)

These structures are present in the V70 file but are not carried into the client model 1:1:

| Structure | What it is | Decision for max_core |
|---|---|---|
| 5 `UnitInfoList` lists (ground_cover / mobile_land_sea / stationary / mobile_air / particles) | the organization of units by render and logic layer | for the client — a flat `Vec<UnitInfo>`; the split into layers is derived from `flags` (`GROUND_COVER`, `MOBILE_AIR_UNIT`, …) |
| `Hash_UnitInfo` / `Hash_MapHash` | hash tables id→unit and tile→units | server infrastructure; on the client — `HashMap<UnitId, usize>` / rebuilding by positions |
| `Path` / `PathStep` | the path (air/builder/ground) | `Vec<Point>` in the snapshot |
| `TeamHeatMaps` (×4) | 3 maps 112×112: `heatmap_complete`, `heatmap_stealth_sea`, `heatmap_stealth_land` (the fog of war for the minimap) | see 7.5: either server-side (filter the snapshot by team) or the client recomputes from `visible_to_team` |
| `MessageLogList` (×4) | the message log (`text`, `unit`, `coordinates`, `is_alert_message`, `resource_id`) | not a snapshot; a separate event stream (messages/alerts) |
| `AiPlayer` (×4, `TEAM_TYPE_COMPUTER` only) | AI state: strategy, target/mine maps, `info_map`/`mine_map` 112×112 | `—` server only |

### 3.12 `SaveMeta` — what is carried over for V70 writing (P3)

`GameState` keeps layers 1–2 (see §1.1), but V70 has fields that the
simulation does not have. To write a save 1:1 they are placed in `GameState::save_meta`
(`max_core::save_write::SaveMeta`); they are **not part of** the canonical digest
(`GameState::snapshot_bytes`), because they do not affect the game:

| `SaveMeta` field | Source in V70 | Why it is not derived from the state |
|---|---|---|
| `save_game_type`, `save_name`, `world`, `team_names`, `rng_seed`, `opponent`, `turn_timer_time`, `endturn_time` | `SaveFormatHeader` | match setup; `Randomizer` keeps only the state, not the seed |
| `ini_options`, `ini_preferences` | `IniOptions`/`IniPreferences` | 12 + 7 INI values, some of them duplicate the header |
| `team_ui` (×4) | `markers[10]`, `camera_positions[6]`, `selected_unit`, `zoom_level`, `camera_position`, `display_button_*` | UI state (`CTInfo`), in the project — in `hud`/`Viewport`; written from the snapshot taken at save time |
| `team_gold_spent_raw` (×4) | `stats_gold_spent_on_upgrades` (`int16_t`) | C++ clamps ≥ 0 on load; the raw value is needed for a byte-exact round-trip |
| `alien_team_type`, `alien_team_clan` | `team_type[4]`/`team_clan[4]` of the header | V70 writes the 5th slot, `CTInfo` does not keep it; `GameState.teams[4]` is the service ALIEN |
| `ai_unused_v70`, `ai_target_team_v70` (×4) | `AiPlayer::FileLoad` (V70 fields) | C++ **reads and discards** them; they are needed only for the bytes |
| `ai_has_info_map`, `ai_has_mine_map` (×4) | the presence of the `info_map`/`mine_map` blocks | in the reference V70 saves there are no AI maps (`item_count = 0`), while the runtime always keeps 112×112 |
| `message_logs` (×4) | `MessageLogList` | the log is a UI event stream; `max_core` keeps it as data for writing/reading |
| `turn_timer` | `GameManagerState::turn_timer` | the remaining timer is kept in `LocalGame`, the snapshot is taken at save |
| `unit_hash_size`, `map_hash_size`, `map_hash_x_shift`, `unit_hash_order`, `map_hash_cells` | the headers and the order of `UnitHash`/`MapHash` | C++ inserts units into a bucket on creation, and `MapHash` rehashes on load; the order is not derived from the state — it is carried over from the file |

Writing: `GameState::to_save()` → `SaveFile` → `GameState::to_save_bytes()`.
For `SAVE1.CAM`/`SAVE2.CAM` the cycle «file → `GameState` → file» produces **the same
bytes** (`max_core/tests/save_write.rs`).

---

## 4. Unit hash id (bitfield)

A single 16-bit unit identifier derived from `number_of_objects_created`
and the team index (save.md; C++: `UnitsManager_UnitIdCounter`, the start
`PLAYER_TEAM_MAX << 13` after loading V70 — `saveload.cpp`, `units_manager.cpp`).

| Bits | Content | Range |
|--:|---|---|
| 0–12 | the ordinal object index of the team (from `number_of_objects_created`) | 1–8191 (2^13) |
| 13–15 | the team index (5 teams: red…gray + «aliens») | 0–4 |
| all 0xFFFF | `NO_ID` — «no id» (units outside the hash; `selected_unit` with an empty selection) | — |

- `hash_id = (team << 13) | object_index`.
- In C++ `UnitInfo::NO_ID = UINT32_MAX`; the V70 file stores the 16-bit `0xFFFF` and
  it is converted on load (`unitinfo.cpp`).
- Rust: the skeleton already uses `unit::UnitId(pub u16)` — it matches; the constant
  `UnitId::NO_ID = UnitId(0xFFFF)`.

---

## 5. Victory and loss conditions

### 5.1 Generic (`mission_index == 0`)

**Victory** (by `victory_type` + `victory_limit`, save.md):

1. `VICTORY_TYPE_SCORE`: the first player to reach `victory_limit` points is the winner.
2. `VICTORY_TYPE_DURATION`: when the turn limit is reached, the leader by points wins.
3. Regardless of the type: if all opponents have met the loss conditions —
   the remaining player wins.
4. Ties: first the «base cost» is compared (the sum of the build turns of the surviving
   buildings at speed 1×, taking clan bonuses and the current team attributes into
   account — the lower, the «more valuable»); then — the lower team index (red < green < blue < gray).

**Defeat** (generic loss, the `loss_conditions.svg` diagram in save.md): a team
loses when it simultaneously loses the ability to build, mine and fight
(no builders/producer buildings and no military power); the known corner
cases (a mine with no deposits underneath is not considered «working», stealth units are not
counted as military power, fighters are) are described in save.md.

### 5.2 Unique conditions (`mission_index != 0`)

The rules are **hard-coded** in the original by `mission_index` (tutorials,
scenarios, campaign) and reduce to combinations of predicates over the state:

| Predicate class | Examples (save.md) |
|---|---|
| the number of units of a type for the team (`unit_counters`/lists) | «Gun Turret > 0» (tutorial 2), «Mining Station == 0» (tutorial 5), «Ecosphere == 0» (campaign 1) |
| total losses (`casualties[]`) | «Research Center losses > 0» (campaign 2) |
| resources | «Raw Materials > 0 and Fuel > 0» (tutorial 1), «Gold > 0» (tutorial 8) |
| team points and the forecast | «Team Points > 0» (tutorial 10), «the red points forecast ≥ the green points» (scenario 20; the forecast = points + the number of ecospheres) |
| research/upgrades | «Armor Research Level > 0» (tutorial 15), «Upgraded Tank > 0» (tutorial 9) |
| turns | «Turn Counter == 30» (campaign 2), «Turn Counter == 100» (campaign 8) |
| mining/consumption | «Total Raw Mining > 21» (tutorial 4), «Fuel mining − consumption > 0» (tutorial 7) |
| unit state | «Damaged Tank == 0» (tutorial 13), «Missing Ammo Tank == 0» (tutorial 14), «Infiltrator c Experience > 0» (tutorial 11) |

**Modeling in max_core**: the rules themselves are evaluated by the **server** (in the original
they are hard-coded; in the port — see the victory check branches in `game_manager.cpp`).
The client model only needs to know `mission_index`, `victory_type`,
`victory_limit` and to receive the result: `WinLossState` (§2.15) per team in the
snapshot. The predicates above are the specification for implementing the server-side check.

---

## 6. Projection: what goes into the server snapshot to the client

### 6.1 Principles

1. **The snapshot = the game state (layers 1–2 from §1.1), not the screen state.**
   In the original the UI fields ended up in `TeamInfo` only because a save
   fixes a snapshot of the whole process, including the screen. For a client-server design they must
   not be sent: each client has its own camera, its own zoom and its own display
   toggles; in the original's network game these fields are not synchronized and do not
   participate in the desync check.
2. **The server is the only authority**; the client predicts the visual
   (animation positions, sprites, angle) and receives the game values from the snapshot
   (`docs/protocol.md`, invariants).
3. **Technical format fields** (`object_index`, `class_type`,
   `complex_count`, serializer counters) are not carried into the model.
4. **Object references** in the snapshot are by id (`UnitId`, complex id), not
   nested structures (unlike V70, where objects are nested recursively).

### 6.2 Summary table of the projection by structure

| Structure | Projection | Comment |
|---|---|---|
| `SaveFormatHeader` | `S` (without `version`) | immutable setup; once (join/the first snapshot) |
| `IniOptions` | `S` | match setup; duplicates of the header need not be sent twice |
| `IniPreferences` | `—` | client configuration |
| `TeamInfo` | `S` minus the UI fields | see 6.3 |
| `UnitValues` (base/current) | `S` | technologies/upgrades affect combat and the upgrade purchase UI |
| `Complex` | `S` | resources/power/workers are shown in the UI and needed for the preview |
| `TeamUnits` | `S` | team economy |
| `GameManagerState` | `S` | phase/turn/timer — the basic match state |
| `UnitInfo` | `S` minus the `UI` fields | see 6.4 |
| `SurfaceMap` | `S` | static within a match; can be sent once |
| `ResourceMap` | `S` (type+amount — to everyone; the visibility bits — per item 7.5) | |
| `Hash_UnitInfo`/`Hash_MapHash`, the lists | `—` | the client rebuilds the indices itself |
| `TeamHeatMaps` | open question (7.5) | proposal: do not send it, the client builds the fog from `visible_to_team` |
| `MessageLog` | `—` in the snapshot | events over a separate channel |
| `AiPlayer` | `—` | server only |

### 6.3 The rationale for the `TeamInfo` UI fields

**Not part of the snapshot** (`UI`), because this is the state of a particular screen, not
of the match: `camera_positions` (F5–F8), `selected_unit`, `zoom_level`,
`camera_position`, all 11 `display_button_*`, `markers`.

- `camera_position`/`zoom_level`/`camera_positions`: in the original — the player's view
  position; two clients in one match see different parts of the map. They do not need to be
  sent to the server; each client keeps its own.
- `selected_unit`: selection is a client action; the server does not need the selected unit
  (orders arrive with an explicit `UnitId` in the skeleton's `order::Order`). In a save
  the field is kept only to restore the screen after loading.
- `display_button_*`: the toggles of the display layers (grid/names/scan and
  so on) — purely visual, they do not affect the simulation.
- `markers`: the feature was removed from the game (the value is always {-1,-1}) — excluded entirely.
- Debatable: `score_graph[50]` and `stats_*`/`casualties` — **included** (`S`):
  `casualties` is used directly by the victory/loss conditions; `stats_*` —
  the final match statistics (the server must know them authoritatively); `score_graph`
  — the points history, technically derivable on the client from the deltas, but an array of 50
  values is cheaper to send than to restore after a reconnect.

### 6.4 The `UnitInfo` field projection

The full layout is in the table of §3.9. The essence:

- **`S` (in the snapshot)**: identity (`hash_id`, `unit_type`, `team`, `name`),
  position (`grid_position`), combat/economic attributes (`hits`, `speed`,
  `shots`, `ammo`, `storage`, `move_and_fire`, the mining fields, `build_time`,
  `build_rate`, `repeat_build`), orders (`orders`, `state`, `prior_*`,
  `target_grid`, `research_topic`, `moved`, `targeting_mode`, `enter_mode`,
  `recoil/disable`, `delayed_reaction`, `damaged_this_turn`,
  `disabled_reaction_fire`, `auto_survey`, `laying_state`), structure
  (`flags`, `connectors`, `complex`→id, `parent_unit`→id, `enemy_unit`→id,
  `build_list`), path (`path` → `Vec<Point>`), visibility (`visible_to_team`,
  `spotted_by_team`), unit attributes (`base_values`), hull angle (`angle`:
  the step direction in `UnitInfo::Move` depends on it, not just the frame).
- **`UI` (do not send)**: everything sprite/animation-related (`pixel_position`,
  `velocity`, `max_velocity`, `brightness`, `scaler_adjust`, `sprite_bounds`,
  `shadow_bounds`, `shadow_offset`, `turret_*`, `image_*`, `bobbed`,
  `shake_effect_state`, `engine`, `weapon`, `cursor`, `move_fraction`). All of it
  is derived from `grid_position` + the movement/damage parameters, or is not
  needed without the original's renderer.
- **`—`**: `field_221`/`ai_state_bits` (AI on the server only), `comm`/
  `fuel_distance`/`energized` (the C++ port does not restore them — see 7.6),
  `object_index`/`class_type` (`T`).

### 6.5 What is part of neither the model nor the snapshot

- The class-serializer mechanics (`object_index`, `class_type`,
  `last_object_index`, recursive object nesting).
- The state of menus/screens (the server will not send the non-game `GAME_STATE_3_MAIN_MENU`
  and the like as a «match»; in the snapshot the phases are game phases only).
- `IniPreferences` and any client settings.

---

## 7. Open questions

1. **Snapshot encoding.** The shape of the state is fixed here; the specific
   encoding of the messages (`snapshot`/`delta`/`welcome`) is in
   [`protocol.md`](protocol.md) (still a skeleton table) and in the implementation
   of the headless server [`src/server.cpp`](../src/server.cpp)
   (+ [`dedicated-server-plan.md`](../server/dedicated-server-plan.md)). It must be decided:
   binary vs JSON/MessagePack, full snapshot vs delta, the frequency (turn/frame),
   the format of `Path` and of the unit references.
2. **Reconciliation with the max_core skeleton.** Replace `unit::UnitKind` with the full
   `UnitType` (§2.11); `map::Map.resources: Vec<Option<ResourceKind>>` — with
   `ResourceMapEntry` carrying the amount and visibility (§3.10); add
   `GameStateType`, `UnitOrder(State)`, `ResearchTopicInfo`, `UnitValues`,
   `Complex`, `TeamUnits`, `TeamInfo`, `UnitInfo`; `TeamKind::Player` vs
   `TEAM_TYPE_HUMAN` — choose one name.
3. **The resource visibility mask.** In save.md `TEAM_VISIBILITY_MASK = 0x1C00`
   (bits 10–12) does not cover `TEAM_VISIBILITY_RED = 0x2000` (bit 13);
   the actual mask of all four teams is `0x3C00`. Clarify against the original
   (probably a typo in the specification).
4. **`camera_positions`: 6 in V70 vs 4 in C++.** The original stores 6
   `ScreenLocation`, but the F5–F8 keys give 4 slots; the C++ port keeps 4.
   Clarify the purpose of the 5th/6th element (possibly the second pair is zoom/view).
5. **The fog of war in a client-server design.** In the original each client has the full
   state and filters it itself by `visible_to_team`/`spotted_by_team`/heat maps
   (lockstep). In the client-server model a full snapshot creates the possibility
   of unfair play.
   Options: (a) the server filters the snapshot by team (resource-heavy, but correct);
   (b) send everything + mark the visibility fields (as in the original, trusting the client);
   (c) send the team's `heatmap_complete` + the visible units. Requires a decision in
   `docs/protocol.md`.
6. **The V70 fields that are not restored.** `comm`, `fuel_distance`, `energized` in
   `UnitInfo` are read but not used by the C++ port (`unitinfo.cpp`) — their
   semantics is not confirmed. The `OrderType` 0x12 order: save.md calls it
   `REFUEL`, C++ keeps the `ORDER_17` stub. Clarify by RE of the original
   binary, if full save compatibility is needed.
7. **Types that differ between V70 and C++.** `TeamUnits.gold` (i16 vs u32),
   the unit's `hits`/`speed` (u8 vs u16), `unit_counters`/`casualties` (u8/u16 vs
   u32), `game_state` (u16 vs u8), `stats_gold_spent_on_upgrades` (i16 vs u32),
   `recoil_delay` (i8 → the pair `firing_recoil_frames`/`disabled_turns_remaining`).
   For the save format the canon is V70 (save.md); for the network snapshot —
   the proposed Rust types (extended, as in C++).
8. **`number_of_objects_created`/`unit_counters`.** In the original the counter is per
   team (u16, name overflow beyond >255 units of a type); in the C++ port a single
   global `UnitsManager_UnitIdCounter`. For the server, fix the scheme of
   id assignment (§4) and of the name overflow.
9. **The victory/loss conditions.** The list of predicates (§5.2) is a summary; the full
   list for each `mission_index` and the order of the checks (`WinLossState`
   `PENDING`/`WON`/`LOST`) should be written out as a separate table when implementing
   the server-side check (source: save.md §Victory and Loss Conditions +
   `game_manager.cpp`).
10. **Score graph.** Send it as an array (the proposal of §6.3) or recompute it on
    the client from the points deltas — to be chosen when designing the deltas.
11. **Uniqueness of `name`.** The unit name is of variable length in V70; in the snapshot
    the proposal is to send it with the unit on creation/rename, not in every
    frame (to be clarified in the protocol).
