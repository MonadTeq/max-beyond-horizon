//! max_core — a pure deterministic M.A.X. model without I/O.
//!
//! The crate reproduces the C++ port (`origins/max-cpp-port/src`) bit for bit: types and
//! original constants (P0), deterministic RNG (P1), map and generation
//! (P2), then units, teams, complexes, economy (P3), orders, combat and AI
//! (DESIGN.md §7).
//!
//! Current state:
//! * [`enums`] — all C++ enums/bit masks with exact `#[repr]` and
//!   `TryFrom` conversions;
//! * [`geo`] — `Point`, `PathStep`, `Direction`, `DIRECTION_OFFSETS`, map
//!   dimensions;
//! * [`rng`] — `Randomizer` (SplitMix64 + Xoshiro128\*\*) with reference
//!   vectors from C++ (P1);
//! * [`map`] — `SurfaceMap` (112×112 `Surface` bitmask), `ResourceMapEntry`
//!   (u16 bitfield of amount/type/visibility) and `Map` (state-model §3.10);
//! * [`setup`] — deterministic map generation at game start: deriving
//!   `SurfaceMap` from `.wrl` tile data, resources (`ResourceAllocator`), starting
//!   positions and alien debris, with RNG order 1:1 to C++;
//! * [`deploy`] — deployment of starting armies when a game is created
//!   (`GameManager_ProcessTeamMissionSupplyUnits`): mine/generator/slabs and
//!   loading from `SC_L0001` (`CONSTRCT`/`ENGINEER`/`SURVEYOR`), with two
//!   RNG calls per team;
//! * [`unit_values`] — `UnitValues`, `ATTRIB_*` indices, base value table
//!   of 93 types (`SC_ATTRI`) and clan modifiers (`SC_CLANS`);
//! * [`team`] — `TeamInfo`/`ResearchTopicInfo`/`TeamUnits`, `Complex`, `Cargo`;
//! * [`unit`] — `UnitId`, `UnitInfo` (simulation `S` fields), unit paths;
//! * [`hash`] — `UnitHash`/`MapHash` with ordered buckets;
//! * [`save`] — V70 `&[u8]` ⇄ [`save::SaveFile`] (full parse and write);
//! * [`order`] — client command skeleton (input API, DESIGN §2.4);
//! * [`unit_order`] — order machine `UnitOrder`×`UnitOrderState` (32×47):
//!   `SetNewOrderInt`, `RestoreOrders`, `BlockedOnPathRequest`, movement
//!   (`ExecuteMove`/`Move`), 32 `ProcessOrder*` processors (P4);
//! * [`game`] — `GameState`: five unit lists, `ProcessOrders`, tick loop,
//!   end of turn, the team-turn machine ([`game::TurnEvent`]:
//!   `begin_round`/`next_team`/`end_round`), barriers and their steppers,
//!   canonical state digest (P4);
//! * [`access`] — cell passability (`Access_IsAccessible` with flags and
//!   `land_type` of 93 types from `SC_UNITS`), `MapHash` occupancy, attack targets,
//!   transport boarding, `IsEngaged`, group lists (P5);
//! * [`classification`] — type-safe "kind" over flags (F2): classifying
//!   enums (`CombatRole`, `Mobility`, `Footprint`, `Environment`,
//!   `CargoKind`, `ObjectKind`) for `UnitType` and `UnitInfo` (decision C: marker
//!   traits are not used). `ObjectKind` separates non-units (effects,
//!   decorations, plot objects) without changing `UnitType` (F4). `UnitInfo` (F3
//!   moves logic onto this layer);
//! * [`combat`] — `GetAttackDamage`/`AttackUnit`, `Attack` (area attack),
//!   `PrepareFire`/`ProgressFire`/`AimAtTarget`, reaction fire
//!   (`AssessAttacks`), saboteur stealth actions (P5);
//! * [`pathfinding`] — `Paths_RequestPath` (queue in submission order),
//!   deterministic search over `AccessMap`, `Paths_GetAirPath`, missiles,
//!   `PathFill`, `BuilderPath` (P5, synchronous);
//! * [`input`] — incoming packet structs (08 with P0–P5 processors, 38, 41,
//!   50, 06, 52, 45, 00/01, 10/20, 11/12/13/14/18/43/53) as pure data;
//! * [`events`] — command queue, unit events and application of packets to
//!   `GameState` in receive order (P4/P5);
//! * [`frames`] — per-type frame data (`Unit::GetFrameInfo` from `D_*`):
//!   `image_index_max` of explosions/turrets/infantry for `ProgressExplosion`,
//!   `ProcessOrderSentry` and `ORDER_STATE_ELEVATE`;
//! * [`ai`] — AI: `AiPlayer` (strategy, threat maps, attack priorities),
//!   `TaskManager` (`priority→normal→deferred` reminder queues),
//!   49 task classes `task*.cpp`, `HeatMap`/`ThreatMap`, `WeightTable`,
//!   decisions of `aiattack.cpp` (P6);
//! * [`observer`] — `PlayerView`: the serde projection of one slot's visible
//!   state (fog of war by default, `Full` only under `dev-unfair-observer`) that
//!   external drivers observe (`ai-plugin-design.md` §4.2), and its event delta
//!   [`observer::events`]: `AiVisibleEvent` (the per-slot stream of §4.6.2), the
//!   visibility filter (N12) and the aggregated `ViewHistory` of a resync;
//! * [`order_build`] — the single implementation of `Command` payload assembly
//!   (packets 08 P1–P5 and 38) shared by the menus, the HUD and the drivers
//!   (`ai-plugin-design.md` §5.2, hybrid light);
//! * [`victory`] — victory/defeat (P7): generic rules (`winloss.cpp`,
//!   `menu_check_end_game_conditions`), Lua-API predicates `max_*`
//!   (`scripter.cpp`), mission rules 1:1 from `assets/PATCHES.RES`
//!   (`SC_T*`/`SC_S*`/`SC_C*`), team sorting and ranks;
//! * [`crc`] — packet 45 CRC16 (`crc16.c`, `GameManager_CheckDesync`) and
//!   canonical state digests for end-to-end parity tests (P7);
//! * [`tracy`] — optional Tracy profiler zones (feature `profile-tracy`): the
//!   wrappers and the `tracy_zone!`/`tracy_frame!` macros are a compile-time
//!   no-op without the feature, and the client starts only on `--tracy`
//!   (`docs/development/profiling.md`).
//!
//! Forbidden (DESIGN.md §1.4, §6.4): file I/O, network, time, threads,
//! `f32`/`f64` in simulation, iteration over `HashMap`.

#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic)]

pub mod access;
pub mod ai;
pub mod alloc;
mod alloc_swap;
pub mod classification;
pub mod combat;
pub mod complex;
pub mod crc;
pub mod deploy;
pub mod events;
pub mod frames;
pub mod game;
pub mod hash;
pub mod observer;
pub mod order;
pub mod order_build;
pub mod pathfinding;
pub mod power;
pub mod production;
pub mod research;
pub mod rng;
pub mod save;
pub mod save_write;
pub mod setup;
pub mod team;
pub mod telemetry;
pub mod tracy;
pub mod transfer;
pub mod unit;
pub mod unit_order;
pub mod unit_values;
pub mod universe;
pub mod victory;

/// Observation-only `shots` writer trace (owner item 2.1). Private: not a service,
/// only a `tracing` line with a sequence number.
mod shots_trace;

// Lower-layer types (Infrastructure, F5.2) live in `max_types`; here they are
// re-exported so that existing paths `max_core::enums::…`, `max_core::geo::…`,
// `max_core::map::…` do not change.
pub use max_types::{enums, geo, input, map};

pub use access::{
    is_within_scan_range_at, unit_type_flags, unit_type_land_type, unit_type_properties,
    UnitTypeProperties, ACCESS_MODIFIER_NONE, ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
    UNIT_TYPE_PROPERTIES,
};
pub use ai::HeatMap as AiHeatMap;
pub use ai::{
    AiPlayer, AiReactionState, AiSettings, AiState, BuildOrder, Reminder, Task, TaskHeader,
    TaskKind, TaskManager, ThreatMap, WeightTable,
};
pub use alloc::{
    cargo_get_cargo_capacity, cargo_get_inventory, is_active_mine, unit_complex, MiningKind,
    MINING_CAPACITY, MINING_SURVEY_LIMIT, MINING_SURVEY_RADIUS,
};
pub use classification::{
    is_turret, CargoKind, CombatRole, Environment, Footprint, Mobility, ObjectKind,
    UnitTypeClassify, DECORATION_UNIT_TYPES, EFFECT_UNIT_TYPES, PLOT_PROP_UNIT_TYPES,
    PRODUCING_UNIT_TYPES, TURRET_UNIT_TYPES,
};
pub use combat::{get_attack_damage, ATTACK_DAMAGE_MIN};
pub use complex::{unit_size as complex_unit_size, CONNECTOR_ORDER};
pub use crc::{
    crc16, crc16_update_byte, get_crc16_word, CRC16_INITIAL, CRC16_POLYNOMIAL, REPLAY_DIGEST_MAGIC,
};
pub use deploy::{
    TeamDeployment, TeamSupply, DEFAULT_MISSION_LOADOUT, DEFAULT_START_GOLD, DEPLOY_SEARCH_RANGE,
    LARGE_SLAB_IMAGE_COUNT, SMALL_SLAB_IMAGE_COUNT,
};
pub use events::{ApplyOutcome, CommandQueue, UnitEvent};
pub use max_types::enums::{
    AiStrategy, CautionLevel, FileType, GameStateType, InvalidEnumValue, Opponent, OpponentType,
    Planet, PlanetType, PlayMode, ResearchTopic, ResearchTopicType, Surface, SurfaceType, TeamClan,
    TeamClanType, TeamIndex, TeamType, UnitOrder, UnitOrderState, UnitOrderStateType,
    UnitOrderType, UnitType, VictoryType, WinLossState,
};
// Stage B §7: `GameState` is **not** re-exported any more — the public entry is
// `crate::universe::GameUniverse` plus the read-only `StateRef`. The type itself
// stays `pub(crate)`-visible to the facade and the inline `#[cfg(test)]` modules.
pub use game::{
    LiveAttack, OrderData, SlotDriver, TeamTurnEntry, TurnEvent, UnitSound, UnitSoundKind,
    GFX_MAP_TILE_SIZE as GAME_GFX_MAP_TILE_SIZE, INITIAL_UNIT_ID_COUNTER,
    MOVEMENT_CELLS_PER_SECOND, PLAYER_TEAM_COUNT, PLAYER_TEAM_MAX, SIMULATION_TICKS_PER_SECOND,
    TEAM_SLOTS,
};
pub use hash::{MapHash, MapHashObject, UnitHash};
pub use max_types::geo::{
    Direction, PathStep, Point, DIRECTION_OFFSETS, MAP_HEIGHT, MAP_SIZE, MAP_TILES, MAP_WIDTH,
};
pub use max_types::input::{
    Command, ComplexSummaryEntry, MovePathData, OrderPayload, Packet00TurnBarrier,
    Packet01FrameBarrier, Packet06FinishedTurn, Packet08Order, Packet09TeamState,
    Packet10UpgradeUnitType, Packet11ComplexOrder, Packet12MissionSupply, Packet13Seed,
    Packet14DeployUnit, Packet18Chat, Packet20UpgradeUnit, Packet38Move, Packet41MoveFinished,
    Packet43Rename, Packet45CrcBarrier, Packet50StopUnit, Packet52EndTurnBarrier,
    Packet53ComplexSummary, PacketKind, PayloadLevel, PayloadP1, PayloadP2, PayloadP3, PayloadP4,
    PayloadP5, UPGRADE_VALUE_COUNT,
};
pub use max_types::map::{Map, MapSize, ResourceKind, ResourceMap, ResourceMapEntry, SurfaceMap};
pub use observer::{
    filter_for_ai, full_visibility_available, ticks_for_millis, AiEventFilterReport, AiEventStream,
    AiVisibleEvent, AiVisibleEventKind, DroppedAiEvent, ObserveError, OrderRejectReason,
    PlayerView, ViewAttackHistory, ViewEconomy, ViewEnemyUnit, ViewHistory, ViewMap, ViewPhase,
    ViewPhaseKind, ViewResource, ViewResourceHistory, ViewUnit, Visibility,
    AI_EVENT_SCHEMA_VERSION, DEFAULT_HISTORY_WINDOW_TICKS, DEFAULT_WATCHDOG_MILLIS,
    DEV_UNFAIR_OBSERVER_FEATURE, PLAYER_VIEW_VERSION,
};
pub use order::Order;
pub use order_build::{
    move_order, move_order_from_source, order_for_unit, order_from_source,
    order_with_reaction_fire, p1_order, p1_order_from_source, p2_order, p3_order, OrderSource,
    MAX_PATH_STEPS,
};
pub use pathfinding::{get_missile_path, PathRequest};
pub use power::{
    industry_unit_name, is_power_producer, is_switchable_consumer, shortage_build_error,
    EnergyTotals, IndustryOutcome, Shortage, CONSUMER_OFF_ORDER,
};
pub use production::{
    buildable_units, builder_type, can_build, cost_per_turn, is_builder, is_factory,
    is_mobile_builder, max_possible_build_rate, site_anchor_for_cursor, site_covers, total_cost,
    BuildError, BuildReport, ProductionEvent, ProductionEventKind, ProductionManager, BUILDABLE,
    FACTORIES, MOBILE_BUILDERS,
};
pub use research::{
    apply_research_upgrades, research_attribute_values, research_factor, research_new_turn,
    research_turns_to_complete, team_upgrade_cost, team_upgrade_cost_step,
    update_research_progress, upgrade_amount, upgrade_amount_for_base, upgrade_control_cost,
    upgrade_cost_step, upgrade_packet_values, ResearchEvent, UpgradeQuote, RESEARCH_TOPIC_FACTORS,
    UPGRADE_CONTROL_COUNT, UPGRADE_CONTROL_FACTORS, UPGRADE_COST_LIMIT, UPGRADE_PACKET_ATTRIBUTES,
};
pub use rng::{GenerateValue, Randomizer};
pub use save::{
    AiPlayerState, GameManagerState, HeatMap, IniOptions, IniPreferences, MessageLogEntry,
    SaveError, SaveFile, SaveFormatHeader, SaveTeamUnits, SaveUnit, SavedComplex, SavedUnitValues,
    SpottedUnit, SAVE_VERSION_V70,
};
pub use save_write::{SaveMeta, SAVE_UNIT_HASH_SIZE};
pub use setup::{
    ai_choose_starting_position, ai_is_safe_starting_position, derive_surface_map, generate_map,
    AlienPlacement, AlienUnitCosts, GameSetup, GenerationSettings, ResourceLevel, SetupOutput,
    TeamStart,
};
pub use team::{
    Cargo, Complex, ComplexId, ResearchTopicInfo, ScreenLocation, Team, TeamId, TeamInfo,
    TeamInfoUi, TeamKind, TeamUnits,
};
pub use transfer::unit_cargo;
pub use unit::{
    AirPath, BuilderPath, GroundPath, Rect, UnitId, UnitInfo, UnitListKind, UnitPath,
    UnitPresentation,
};
pub use unit_order::{
    blocked_on_path_request, move_finished, restore_orders, set_new_order_int, OrderContext,
    MOVEMENT_WAIT_LIMIT,
};
pub use unit_values::{
    apply_clan_tradeoffs, base_unit_values, base_unit_values_by_index, clan_tradeoff,
    team_base_values, upgrade_offset_factor, UnitValues, ATTRIB_AGENT_ADJUST, ATTRIB_AMMO,
    ATTRIB_ARMOR, ATTRIB_ATTACK, ATTRIB_ATTACK_RADIUS, ATTRIB_COUNT, ATTRIB_FUEL, ATTRIB_HITS,
    ATTRIB_MOVE_AND_FIRE, ATTRIB_RANGE, ATTRIB_ROUNDS, ATTRIB_SCAN, ATTRIB_SPEED, ATTRIB_STORAGE,
    ATTRIB_TURNS, BASE_UNIT_VALUES, CLAN_TRADEOFFS, UNIT_COUNT,
};
pub use universe::{
    BarrierFacts, Dispatcher, EventStream, GameEvent, GameUniverse, LocalDispatcher,
    NetworkCommand, RejectSource, RemoteCommand, RemoteHandling, RoutedCommand, StateDelta,
    StateRef, SubmitOutcome, TurnNotice,
};
pub use victory::{
    cargo_fuel_consumption_rate, cargo_gold_consumption_rate, cargo_life_consumption_rate,
    cargo_power_consumption_rate, cargo_raw_consumption_rate, cargo_type_of,
    get_normal_rate_build_cost, get_upgrade_cost, relevant_list, CargoType, MissionCategory,
    NetProduction, UnitClass, WinLossStatus, PLAYING_TEAMS,
};

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;

/// Landing-site guards of the AI mine/generator (owner item 1), split out of
/// `deploy` under HR-2.2.
mod deploy_site_guard;
