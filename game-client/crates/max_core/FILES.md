# max_core — module map

> Convention: [`conventions.md` §2.7](../../../docs/conventions.md). Every
> non-test module under `src/` is listed below with its path, module path and
> one line of purpose; the test modules are listed separately. A new module or
> a change of a module's responsibility updates this file in the same commit.

A module that was split under HR-2.2 keeps its public path: the parent module
declares the child modules and re-exports the moved public items, so
`crate::<module>::<item>` did not change. The source of truth for the split
policy is [`hard-requirements.md` §2 and §8](../../../docs/development/hard-requirements.md).

## Library modules

| File | Module | Purpose |
|---|---|---|
| `src/access/attack_targets.rs` | `crate::access::attack_targets` | Attack target eligibility and the target searches of `Access_*`. |
| `src/access/groups.rs` | `crate::access::groups` | Rectangle selection, group membership and group orders. |
| `src/access/helpers.rs` | `crate::access::helpers` | C++ helper values of `Access_*`: site geometry, casualties and turning. |
| `src/access/movement_transport.rs` | `crate::access::movement_transport` | Boarding and transport queries, side steps and unit destinations. |
| `src/access/passability.rs` | `crate::access::passability` | Surface lookup, cell accessibility and attack-range geometry. |
| `src/access/unit_types.rs` | `crate::access::unit_types` | C++ access constants, the SC_UNITS property table and scan-range geometry. |
| `src/access.rs` | `crate::access` | Passability, cell occupancy and group orders. |
| `src/ai/attack/attack_capability.rs` | `crate::ai::attack::attack_capability` | Attack capability checks and target selection (`AiAttack_CanAttack`, `SelectTargetToAttack`). |
| `src/ai/attack/attack_evaluation.rs` | `crate::ai::attack::attack_evaluation` | Attack evaluation and the desperation decision (`AiAttack_EvaluateAttack`). |
| `src/ai/attack/attack_order.rs` | `crate::ai::attack::attack_order` | Issuing attack orders and attack-site selection (`AiAttack_ProcessAttack`, `FindAttackSupport`, `ChooseSiteForAttacker`… |
| `src/ai/attack/target_value.rs` | `crate::ai::attack::target_value` | Target value, reach, worth and profitability (`AiAttack_GetTargetValue` family). |
| `src/ai/attack.rs` | `crate::ai::attack` | Attack decisions — a port of `aiattack.cpp`. |
| `src/ai/build_orders/strategic.rs` | `crate::ai::build_orders::strategic` | Strategic and generic build-order selection (`aiplayer.cpp`). |
| `src/ai/build_orders/weights.rs` | `crate::ai::build_orders::weights` | Weight-table construction and adaptation (`aiplayer.cpp`). |
| `src/ai/build_orders.rs` | `crate::ai::build_orders` | Build orders and weight-table consumers. |
| `src/ai/mod.rs` | `crate::ai` | AI: `AiPlayer`, `TaskManager`, tasks, threat maps — a port of `ai.cpp`. |
| `src/ai/reminders.rs` | `crate::ai::reminders` | AI reminders — C++ `class Reminder` and its subclasses (`reminders.cpp/.hpp`). |
| `src/ai/research.rs` | `crate::ai::research` | AI research topics and purchased unit upgrades. |
| `src/ai/setup.rs` | `crate::ai::setup` | AI initialization, file load, strategy setup and starting-position selection (`ai.cpp`). |
| `src/ai/strategy/strategy_attack.rs` | `crate::ai::strategy::strategy_attack` | Military value, attack task slots and projected damage. |
| `src/ai/strategy/strategy_choice.rs` | `crate::ai::strategy::strategy_choice` | Strategy selection, clan, greenhouse and minefield rolls. |
| `src/ai/strategy/strategy_continents.rs` | `crate::ai::strategy::strategy_continents` | Continents, landing-site viability and the strategy access map. |
| `src/ai/strategy/strategy_management.rs` | `crate::ai::strategy::strategy_management` | Building management, upgrades and build-cost helpers. |
| `src/ai/strategy/strategy_observations.rs` | `crate::ai::strategy::strategy_observations` | Spotted units, information and mine maps, military rosters. |
| `src/ai/strategy/strategy_threat.rs` | `crate::ai::strategy::strategy_threat` | Threat maps: damage potential, defenses and threats. |
| `src/ai/strategy/strategy_turn.rs` | `crate::ai::strategy::strategy_turn` | Turn loop: begin and end turn, task initialization, cluster centres. |
| `src/ai/strategy.rs` | `crate::ai::strategy` | The AI player — C++ `class AiPlayer` (`aiplayer.cpp/.hpp`). |
| `src/ai/supplies.rs` | `crate::ai::supplies` | The AI's pre-deployment purchases — `AiPlayer::RollTeamMissionSupplies`. |
| `src/ai/task/combat.rs` | `crate::ai::task::combat` | Combat recruitment, shot reservation and retreat decisions (`task.cpp`). |
| `src/ai/task/readiness.rs` | `crate::ai::task::readiness` | Readiness, unit-list and caution-level queries of the task layer (`task.cpp`). |
| `src/ai/task.rs` | `crate::ai::task` | AI task base class — C++ `class Task` (`task.cpp`/`task.hpp`). |
| `src/ai/task_manager/attach.rs` | `crate::ai::task_manager::attach` | Attaching and detaching tasks to units. |
| `src/ai/task_manager/creation.rs` | `crate::ai::task_manager::creation` | Task creation and lookup for units and buildings. |
| `src/ai/task_manager/digest.rs` | `crate::ai::task_manager::digest` | Task queries and the canonical digest of the task manager. |
| `src/ai/task_manager/dispatch.rs` | `crate::ai::task_manager::dispatch` | Task handler dispatch by kind. |
| `src/ai/task_manager/lookup.rs` | `crate::ai::task_manager::lookup` | Task, reminder and unit-slot lookups of the task manager. |
| `src/ai/task_manager/reactions.rs` | `crate::ai::task_manager::reactions` | Reaction checks of computer teams and units. |
| `src/ai/task_manager/reminders.rs` | `crate::ai::task_manager::reminders` | The priority, normal and deferred reminder queues. |
| `src/ai/task_manager/turn.rs` | `crate::ai::task_manager::turn` | Turn begin/end and task processing flags. |
| `src/ai/task_manager.rs` | `crate::ai::task_manager` | AI task manager — C++ `class TaskManager` (`task_manager.cpp`). |
| `src/ai/tasks/build/assistants.rs` | `crate::ai::tasks::build::assistants` | Power, habitat, radar, connection, defense, frontier and mine assistants with their manager checks. |
| `src/ai/tasks/build/census.rs` | `crate::ai::tasks::build::census` | Manager state accessors, unit census and construction orders. |
| `src/ai/tasks/build/demand.rs` | `crate::ai::tasks::build::demand` | Cargo demand (`UpdateMiningNeeds`) and factory unit production decisions. |
| `src/ai/tasks/build/lifecycle.rs` | `crate::ai::tasks::build::lifecycle` | `TaskManageBuildings` lifecycle: begin/end turn, unit registration and usability. |
| `src/ai/tasks/build/plan.rs` | `crate::ai::tasks::build::plan` | `PlanNextBuildJob` and the team-rank helpers of the build plan. |
| `src/ai/tasks/build.rs` | `crate::ai::tasks::build` | Construction management: `TaskManageBuildings` and helpers |
| `src/ai/tasks/combat/attack_assessment.rs` | `crate::ai::tasks::combat::attack_assessment` | `TaskAttack`: readiness evaluation and enemy assessment. |
| `src/ai/tasks/combat/attack_leadership.rs` | `crate::ai::tasks::combat::attack_leadership` | `TaskAttack`: attack control, leader selection and group movement. |
| `src/ai/tasks/combat/attack_lifecycle.rs` | `crate::ai::tasks::combat::attack_lifecycle` | `TaskAttack`: task life cycle, recon requests and unit usability. |
| `src/ai/tasks/combat/attack_reserve.rs` | `crate::ai::tasks::combat::attack_reserve` | `TaskAttackReserve` and the reserve usability hooks. |
| `src/ai/tasks/combat/attack_targets.rs` | `crate::ai::tasks::combat::attack_targets` | `TaskAttack`: target selection, attack ranges and recon visibility. |
| `src/ai/tasks/combat/common.rs` | `crate::ai::tasks::combat::common` | Shared damage, target and attack-share helpers. |
| `src/ai/tasks/combat/dispatch.rs` | `crate::ai::tasks::combat::dispatch` | Task dispatch: init, turn, unit and child processing. |
| `src/ai/tasks/combat/dispatch_events.rs` | `crate::ai::tasks::combat::dispatch_events` | Task dispatch: movement results, reactions and events. |
| `src/ai/tasks/combat/kill_unit.rs` | `crate::ai::tasks::combat::kill_unit` | `TaskKillUnit`: target acquisition, unit recruitment and damage bookkeeping. |
| `src/ai/tasks/combat/minor_tasks.rs` | `crate::ai::tasks::combat::minor_tasks` | Frontal attack, wait-to-attack, escort and retreat life cycles. |
| `src/ai/tasks/combat.rs` | `crate::ai::tasks::combat` | Combat: `TaskAttack`, `TaskKillUnit`, `TaskFrontalAttack`, `TaskWaitToAttack`, |
| `src/ai/tasks/constructors.rs` | `crate::ai::tasks::constructors` | TaskKind constructors for the task classes. |
| `src/ai/tasks/create/activate.rs` | `crate::ai::tasks::create::activate` | `TaskActivate`: `ORDER_ACTIVATE` to the container and the completion check. |
| `src/ai/tasks/create/create_building_plan.rs` | `crate::ai::tasks::create::create_building_plan` | `TaskCreateBuilding` planning: builder request, material checks, site search and the execute step. |
| `src/ai/tasks/create/create_building_work.rs` | `crate::ai::tasks::create::create_building_work` | `TaskCreateBuilding` on-site work: begin, materials, finish, abort and builder handover. |
| `src/ai/tasks/create/create_unit.rs` | `crate::ai::tasks::create::create_unit` | `TaskCreateUnit`: per-turn production flow, material wait and unit handover. |
| `src/ai/tasks/create/obtain_units.rs` | `crate::ai::tasks::create::obtain_units` | `TaskObtainUnits`: unit search, candidate filter and end-of-turn ordering. |
| `src/ai/tasks/create/production.rs` | `crate::ai::tasks::create::production` | Production data and material checks for unit and building creation. |
| `src/ai/tasks/create.rs` | `crate::ai::tasks::create` | Unit and building creation: `TaskCreate*`, `TaskObtainUnits`, `TaskActivate`. |
| `src/ai/tasks/ctx.rs` | `crate::ai::tasks::ctx` | Task context over the task manager and the game state. |
| `src/ai/tasks/helpers.rs` | `crate::ai::tasks::helpers` | Free task helpers and the retreat state. |
| `src/ai/tasks/kind.rs` | `crate::ai::tasks::kind` | The task kind enum and its class payloads. |
| `src/ai/tasks/lifecycle.rs` | `crate::ai::tasks::lifecycle` | Task lifecycle handlers routed to the task classes. |
| `src/ai/tasks/misc/clearance.rs` | `crate::ai::tasks::misc::clearance` | Rubble and mine clearing, scavenging, mine laying and zone clearing. |
| `src/ai/tasks/misc/common.rs` | `crate::ai::tasks::misc::common` | Shared unit lookups: the nearest team unit, the repair shop type and the material source/truck. |
| `src/ai/tasks/misc/dispatch.rs` | `crate::ai::tasks::misc::dispatch` | Lifecycle dispatch of the misc task classes, assault monitoring and priorities. |
| `src/ai/tasks/misc/supply.rs` | `crate::ai::tasks::misc::supply` | `TaskGetMaterials`/`TaskGetResource` material hauling and the `TaskRepair`/`TaskReload`/`TaskUpgrade` shop delivery. |
| `src/ai/tasks/misc.rs` | `crate::ai::tasks::misc` | Economy, repair and clearing: `TaskGetResource`/`TaskGetMaterials`, |
| `src/ai/tasks/mod.rs` | `crate::ai::tasks` | AI task classes (`ai/tasks/*`) — a port of `task*.cpp` / `task*.hpp`. |
| `src/ai/tasks/move_tasks/lifecycle.rs` | `crate::ai::tasks::move_tasks::lifecycle` | Move task lifecycle and event handlers. |
| `src/ai/tasks/move_tasks/move_orders.rs` | `crate::ai::tasks::move_tasks::move_orders` | Move task search and execution. |
| `src/ai/tasks/move_tasks/move_turn.rs` | `crate::ai::tasks::move_tasks::move_turn` | Move task turn entry and path search. |
| `src/ai/tasks/move_tasks/queries.rs` | `crate::ai::tasks::move_tasks::queries` | Move result constants and usability query. |
| `src/ai/tasks/move_tasks/transport_base.rs` | `crate::ai::tasks::move_tasks::transport_base` | Transport route selection and requests. |
| `src/ai/tasks/move_tasks/transport_cargo.rs` | `crate::ai::tasks::move_tasks::transport_cargo` | Transport loading, unloading and lifecycle. |
| `src/ai/tasks/move_tasks/transport_clients.rs` | `crate::ai::tasks::move_tasks::transport_clients` | Transport client plans, drop-off and cleanup. |
| `src/ai/tasks/move_tasks.rs` | `crate::ai::tasks::move_tasks` | Movement: `TaskMove`, `TaskMoveHome`, `TaskFindPath`, |
| `src/ai/tasks/queries.rs` | `crate::ai::tasks::queries` | Priority, caution, bounds and unit-usage queries of a task kind. |
| `src/ai/tasks/search/abstract_search.rs` | `crate::ai::tasks::search::abstract_search` | `TaskAbstractSearch` lifecycle and its `TaskSurvey`/`TaskExplore`/`TaskFindMines` subclass hooks. |
| `src/ai/tasks/search/auto_survey.rs` | `crate::ai::tasks::search::auto_survey` | `TaskAutoSurvey`: the known-deposit pass and the outward spiral. |
| `src/ai/tasks/search/dispatch.rs` | `crate::ai::tasks::search::dispatch` | Lifecycle dispatch of the search task classes and their priorities. |
| `src/ai/tasks/search/search_destination.rs` | `crate::ai::tasks::search::search_destination` | Shared `FindDestination` search: the search class, the `IsVisited` predicates and the ring scan. |
| `src/ai/tasks/search.rs` | `crate::ai::tasks::search` | Map search: `TaskAbstractSearch`, `TaskSurvey`, `TaskExplore`, |
| `src/ai/threat/heat_map.rs` | `crate::ai::threat::heat_map` | Scanning heat map layers — C++ `struct HeatMapCell` and `class HeatMap` (`heatmap.cpp`). |
| `src/ai/threat/heat_map_access.rs` | `crate::ai::threat::heat_map_access` | Heat-map accessors and the scan geometry of `GameState`. |
| `src/ai/threat/map_status.rs` | `crate::ai::threat::map_status` | Scanning coverage updates (`Access_UpdateMapStatus` family and `Survey_SurveyArea`). |
| `src/ai/threat/threat_map.rs` | `crate::ai::threat::threat_map` | Threat maps — C++ `class ThreatMap` (`threatmap.cpp`). |
| `src/ai/threat/visibility.rs` | `crate::ai::threat::visibility` | Unit visibility by scanning and stealth coverage (`Access_DrawUnit`, `UnitInfo::DrawStealth`). |
| `src/ai/threat/zone_walker.rs` | `crate::ai::threat::zone_walker` | Walking a distance square — C++ `class ZoneWalker` (`zonewalker.cpp`). |
| `src/ai/threat.rs` | `crate::ai::threat` | Scanning heat maps, threat maps and zone walking. |
| `src/ai/turn.rs` | `crate::ai::turn` | The AI bridge into `GameState`: task-manager access, turn begin/end and reaction scheduling (`ai.cpp`). |
| `src/ai/units.rs` | `crate::ai::units` | Unit spotting, mines, danger estimates and reaction state (`ai.cpp`). |
| `src/ai/weight.rs` | `crate::ai::weight` | `WeightTable` — weighted AI unit-type selection. |
| `src/ai/weight_tables.rs` | `crate::ai::weight_tables` | The 18 AI weight tables — filling and adjustment. |
| `src/alloc.rs` | `crate::alloc` | Mine mining allocation — C++ `allocmenu.cpp` (`AllocMenu`) and complex |
| `src/classification/classify.rs` | `crate::classification::classify` | The sealed `UnitType` extension trait and the per-instance `UnitInfo` helpers. |
| `src/classification/kinds.rs` | `crate::classification::kinds` | Classification kinds and the exception lists they are derived from. |
| `src/classification.rs` | `crate::classification` | Type-safe unit classification layer — "kind" over bit flags (F2). |
| `src/combat/angles.rs` | `crate::combat::angles` | Firing angles and the area attack. |
| `src/combat/damage.rs` | `crate::combat::damage` | Attack damage, experience and spotting. |
| `src/combat/fire.rs` | `crate::combat::fire` | Preparing, progressing and aiming a shot. |
| `src/combat/reactions.rs` | `crate::combat::reactions` | Reaction fire and delayed attack assessment. |
| `src/combat/stealth.rs` | `crate::combat::stealth` | Saboteur stealth actions and attack range. |
| `src/combat.rs` | `crate::combat` | Combat: damage, shots, area attack, reaction fire, stealth. |
| `src/complex.rs` | `crate::complex` | Building complexes and connectors — a port of `complex.cpp` + the connector part |
| `src/crc.rs` | `crate::crc` | Packet 45 CRC16 and canonical state digests (P7). |
| `src/deploy.rs` | `crate::deploy` | Deployment of starting team loadouts — `GameManager_ProcessTeamMissionSupplyUnits`. |
| `src/events/packets_barriers.rs` | `crate::events::packets_barriers` | Turn, barrier, chat and complex packets plus the test and network command builders. |
| `src/events/packets_order.rs` | `crate::events::packets_order` | Order, movement and stop packets (08/38/41/50). |
| `src/events/packets_state.rs` | `crate::events::packets_state` | Authoritative state, upgrade, rename, supply and team-state packets (54/10/20/43/12/57/09). |
| `src/events.rs` | `crate::events` | Command queue, unit events and application of packets to [`GameState`]. |
| `src/frames.rs` | `crate::frames` | Unit-type frame data — a port of `Unit::GetFrameInfo()`. |
| `src/game/construct.rs` | `crate::game::construct` | Construction of the game state and V70 save loading. |
| `src/game/digest.rs` | `crate::game::digest` | Canonical state digest and the team complex table. |
| `src/game/economy.rs` | `crate::game::economy` | Economy: production, research and score graph of a team turn. |
| `src/game/groups.rs` | `crate::game::groups` | Unit group lists and the five unit lists of the oracle. |
| `src/game/movement.rs` | `crate::game::movement` | Closing-turn movement and the per-tick movement budget. |
| `src/game/orders.rs` | `crate::game::orders` | Order assignment, attacks and the order pass. |
| `src/game/spawn.rs` | `crate::game::spawn` | Unit spawn, ids and destruction. |
| `src/game/turn.rs` | `crate::game::turn` | Team-turn machine, barriers and the simulation tick loop. |
| `src/game/turn_orders.rs` | `crate::game::turn_orders` | Order refresh for the active team and the start of its turn. |
| `src/game/types.rs` | `crate::game::types` | Public event and order data types of the game state. |
| `src/game/units.rs` | `crate::game::units` | Unit access: slots, presentations, order data and map hashes. |
| `src/game.rs` | `crate::game` | Game state and the tick loop — C++ `GameManager_*` / `UnitsManager_*`. |
| `src/hash.rs` | `crate::hash` | Ordered hash tables: `UnitHash` (id → unit) and `MapHash` |
| `src/lib.rs` | `crate::lib` | max_core — a pure deterministic M.A.X. model without I/O. |
| `src/observer/events/event_model.rs` | `crate::observer::events::event_model` | The AI-visible event vocabulary and its derivability checks (N12). |
| `src/observer/events/event_stream.rs` | `crate::observer::events::event_stream` | The per-slot event extractor `AiEventStream` and its diff helpers. |
| `src/observer/events.rs` | `crate::observer::events` | `AiVisibleEvent` — the per-slot **event delta** of the observation. |
| `src/observer.rs` | `crate::observer` | Observation: the `PlayerView` projection a driver (or any external order |
| `src/order.rs` | `crate::order` | Orders — client input that is sent to the server. |
| `src/order_build.rs` | `crate::order_build` | `Command` constructors — the single source of packet-08/38 payload assembly. |
| `src/pathfinding/air.rs` | `crate::pathfinding::air` | Integer distance arithmetic, air paths and missile paths. |
| `src/pathfinding/costs.rs` | `crate::pathfinding::costs` | The access cost map (`AccessMap::Init`) and the cells it blocks. |
| `src/pathfinding/fill.rs` | `crate::pathfinding::fill` | `PathFill` flood fill, processed cells and the builder path step. |
| `src/pathfinding/request.rs` | `crate::pathfinding::request` | Path requests: the queue, request submission and the `PathRequest::Finish` state machine. |
| `src/pathfinding/search.rs` | `crate::pathfinding::search` | The deterministic A* ground path search and ground path metrics. |
| `src/pathfinding.rs` | `crate::pathfinding` | Pathfinding: ground/air/builder paths, the request queue, PathFill. |
| `src/power/industry.rs` | `crate::power::industry` | Complex optimization: construction pauses, consumer shutdown and the shortage message. |
| `src/power/producers.rs` | `crate::power::producers` | Power producers and workers: planning, fuel settlement and orders. |
| `src/power/totals.rs` | `crate::power::totals` | Complex balance types, the resource tables and the member predicates. |
| `src/power.rs` | `crate::power` | Complex power system — a port of the power part of `production_manager.cpp`. |
| `src/production/build_rules.rs` | `crate::production::build_rules` | Buildable sets, builder lookup, build cost/turn tables, errors and events. |
| `src/production/construction_site.rs` | `crate::production::construction_site` | Construction-site units, exit cells and complex material accounting. |
| `src/production/manager_production.rs` | `crate::production::manager_production` | Per-turn charging, spawning, clearing and the GameState production entry points. |
| `src/production/manager_queue.rs` | `crate::production::manager_queue` | ProductionManager construction, queue and build-rate control. |
| `src/production/site_geometry.rs` | `crate::production::site_geometry` | Build-site search, footprint and spawn-cell geometry. |
| `src/production.rs` | `crate::production` | Production and construction — factory and builder queues (P2). |
| `src/research.rs` | `crate::research` | Research and purchased upgrades — C++ `researchmenu.cpp`, |
| `src/rng.rs` | `crate::rng` | Deterministic core RNG — an exact port of `origins/max-cpp-port/src/randomizer.cpp`. |
| `src/save/reader_objects.rs` | `crate::save::reader_objects` | V70 object references and the saved object bodies. |
| `src/save/reader_primitives.rs` | `crate::save::reader_primitives` | V70 byte reader primitives and fixed strings. |
| `src/save/reader_state.rs` | `crate::save::reader_state` | V70 hash, heat map, log, AI and full file parsing. |
| `src/save/reader_units.rs` | `crate::save::reader_units` | V70 unit, team and unit-list parsing. |
| `src/save/writer_objects.rs` | `crate::save::writer_objects` | V70 object references and saved object bodies. |
| `src/save/writer_primitives.rs` | `crate::save::writer_primitives` | V70 byte writer primitives. |
| `src/save/writer_state.rs` | `crate::save::writer_state` | V70 full file writing. |
| `src/save/writer_units.rs` | `crate::save::writer_units` | V70 unit, unit-list and hash writing. |
| `src/save.rs` | `crate::save` | V70 save format: `&[u8]` ⇄ [`SaveFile`]. |
| `src/save_write/layout.rs` | `crate::save_write::layout` | V70 object numbering and the unit bodies written from live state. |
| `src/save_write/meta.rs` | `crate::save_write::meta` | Save metadata, team name fields and the default hash-table size. |
| `src/save_write/write.rs` | `crate::save_write::write` | Assembling a `SaveFile` from live state. |
| `src/save_write.rs` | `crate::save_write` | Writing V70 from live state — `GameState -> SaveFile` (P3). |
| `src/setup/aliens.rs` | `crate::setup::aliens` | Alien derelicts and their units. |
| `src/setup/bridges.rs` | `crate::setup::bridges` | Bridge cells and spot selection of the generator. |
| `src/setup/generation.rs` | `crate::setup::generation` | The top-level deterministic map generation. |
| `src/setup/placement.rs` | `crate::setup::placement` | Starting positions and the initial resource population. |
| `src/setup/resources.rs` | `crate::setup::resources` | The resource allocator of the map generator. |
| `src/setup.rs` | `crate::setup` | Deterministic map generation at game start (phase P2). |
| `src/team.rs` | `crate::team` | Teams: types, team state (`TeamInfo`), economy and technologies |
| `src/tracy.rs` | `crate::tracy` | Optional Tracy profiler instrumentation (feature `profile-tracy`). |
| `src/transfer.rs` | `crate::transfer` | Cargo transfer: `TransferMenu` and `UnitInfo::ProcessTransfer`/`TransferRaw`. |
| `src/unit.rs` | `crate::unit` | Units: identifiers, paths, `UnitInfo` (simulation fields). |
| `src/unit_order/build.rs` | `crate::unit_order::build` | Building start and cancel, build site and build list. |
| `src/unit_order/context.rs` | `crate::unit_order::context` | Order processing context shared by the processors. |
| `src/unit_order/movement.rs` | `crate::unit_order::movement` | Movement execution: moves, ground, air and path finishing. |
| `src/unit_order/movement_units.rs` | `crate::unit_order::movement_units` | Unit-specific movement: loading, builder and missile paths, unit move. |
| `src/unit_order/orders.rs` | `crate::unit_order::orders` | Pure order transitions on a unit: set, restore, scale, stop and move finished. |
| `src/unit_order/orders_build.rs` | `crate::unit_order::orders_build` | Build and activate order processors. |
| `src/unit_order/orders_cargo.rs` | `crate::unit_order::orders_cargo` | Cargo order processors: unload, loading and landing. |
| `src/unit_order/orders_effects.rs` | `crate::unit_order::orders_effects` | Allocation, power, explosion and destruction order processors. |
| `src/unit_order/orders_misc.rs` | `crate::unit_order::orders_misc` | Remaining order processors: idle, repair, reload, transfer and stealth. |
| `src/unit_order/orders_move.rs` | `crate::unit_order::orders_move` | Move and fire order processors. |
| `src/unit_order/paths.rs` | `crate::unit_order::paths` | Path angles, path markers and the deterministic path steps. |
| `src/unit_order/tape.rs` | `crate::unit_order::tape` | Tape positioning against a target cell and angles. |
| `src/unit_order/terrain.rs` | `crate::unit_order::terrain` | Terrain-aware sprite frames and bridge elevation. |
| `src/unit_order/unit_state.rs` | `crate::unit_order::unit_state` | Unit state transitions: grid update, death, landing and air shadow. |
| `src/unit_order.rs` | `crate::unit_order` | Order machine: `UnitOrder` (32) × `UnitOrderState` (47). |
| `src/unit_values.rs` | `crate::unit_values` | Unit-type attributes (`UnitValues`) and base-value tables for 93 types. |
| `src/universe/state_ref_access.rs` | `crate::universe::state_ref_access` | Read-only passability, combat and economy queries of the play view. |
| `src/universe/state_ref_data.rs` | `crate::universe::state_ref_data` | Read-only access to the game data tables and digests. |
| `src/universe/state_ref_view.rs` | `crate::universe::state_ref_view` | Read-only state queries of the play view. |
| `src/universe/universe_commands.rs` | `crate::universe::universe_commands` | Command queue, event drains and barrier steppers. |
| `src/universe/universe_economy.rs` | `crate::universe::universe_economy` | Research, build and production API of the universe. |
| `src/universe/universe_lifecycle.rs` | `crate::universe::universe_lifecycle` | Construction, dispatcher plumbing, submission and the tick. |
| `src/universe/universe_local.rs` | `crate::universe::universe_local` | Local-dispatcher construction and round entry points. |
| `src/universe/universe_mutators.rs` | `crate::universe::universe_mutators` | Unit, team and state mutators used by the host and the tests. |
| `src/universe/universe_turn.rs` | `crate::universe::universe_turn` | Team-turn steps, research, AI hooks, combat and production orders. |
| `src/universe/universe_turn_machine.rs` | `crate::universe::universe_turn_machine` | The local turn machine and barrier facts. |
| `src/universe.rs` | `crate::universe` | `GameUniverse` — the facade over [`GameState`] (stage A). |
| `src/victory/consumption.rs` | `crate::victory::consumption` | Per-cargo consumption rates of the economy rules. |
| `src/victory/end_game.rs` | `crate::victory::end_game` | End-of-game evaluation and condition checks. |
| `src/victory/infrastructure.rs` | `crate::victory::infrastructure` | Cargo classification and infrastructure predicates of win/loss rules. |
| `src/victory/levels.rs` | `crate::victory::levels` | Unit level, experience, casualty and research-level counters. |
| `src/victory/mission.rs` | `crate::victory::mission` | Mission win/loss rules ported from the mission scripts. |
| `src/victory/production.rs` | `crate::victory::production` | Net production, build rate and build cost of a team. |
| `src/victory/status.rs` | `crate::victory::status` | Generic win/loss status predicates. |
| `src/victory/worth.rs` | `crate::victory::worth` | Total worth of a team's assets. |
| `src/victory.rs` | `crate::victory` | Victory/defeat — `winloss.cpp`, `winlosshandler.cpp`, `scripter.cpp` (P7). |

## Test modules

Test-only modules are exempt from the 800-line limit (HR-2.2). They are
kept next to the code they test and are not part of the public API.

| File | Purpose |
|---|---|
| `src/access_tests.rs` | Unit tests for the `access` module. |
| `src/ai/ai_tests.rs` | Unit tests for the `ai` module. |
| `src/ai/build_orders_tests.rs` | Unit tests for the `build_orders` module. |
| `src/ai/research_tests.rs` | Unit tests for the `research` module. |
| `src/ai/strategy_tests.rs` | Unit tests for the `strategy` module. |
| `src/ai/supplies_tests.rs` | Unit tests for the `supplies` module. |
| `src/ai/task_manager_tests.rs` | Unit tests for the `task_manager` module. |
| `src/ai/task_tests.rs` | Unit tests for the `task` module. |
| `src/ai/tasks/build_tests.rs` | Unit tests for the `build` module. |
| `src/ai/tasks/combat_tests.rs` | Unit tests for the `combat` module. |
| `src/ai/weight_tables_tests.rs` | Unit tests for the `weight_tables` module. |
| `src/ai/weight_tests.rs` | Unit tests for the `weight` module. |
| `src/alloc_tests.rs` | Unit tests for the `alloc` module. |
| `src/classification_tests.rs` | Unit tests for the `classification` module. |
| `src/combat_tests.rs` | Unit tests for the `combat` module. |
| `src/complex_tests.rs` | Unit tests for the `complex` module. |
| `src/crc_tests.rs` | Unit tests for the `crc` module. |
| `src/deploy_tests.rs` | Unit tests for the `deploy` module. |
| `src/events_tests.rs` | Unit tests for the `events` module. |
| `src/frames_tests.rs` | Unit tests for the `frames` module. |
| `src/game_tests.rs` | Unit tests for the `game` module. |
| `src/hash_tests.rs` | Unit tests for the `hash` module. |
| `src/lib_tests.rs` | Unit tests for the `lib` module. |
| `src/observer/events_tests.rs` | Unit tests for the `events` module. |
| `src/observer_tests.rs` | Unit tests for the `observer` module. |
| `src/order_build_tests.rs` | Unit tests for the `order_build` module. |
| `src/order_tests.rs` | Unit tests for the `order` module. |
| `src/pathfinding_tests.rs` | Unit tests for the `pathfinding` module. |
| `src/power_tests.rs` | Unit tests for the `power` module. |
| `src/production_tests.rs` | Unit tests for the `production` module. |
| `src/research_tests.rs` | Unit tests for the `research` module. |
| `src/rng_tests.rs` | Unit tests for the `rng` module. |
| `src/save_tests.rs` | Unit tests for the `save` module. |
| `src/save_write_tests.rs` | Unit tests for the `save_write` module. |
| `src/setup_tests.rs` | Unit tests for the `setup` module. |
| `src/team_tests.rs` | Unit tests for the `team` module. |
| `src/tracy_tests.rs` | Unit tests for the `tracy` module. |
| `src/transfer_tests.rs` | Unit tests for the `transfer` module. |
| `src/unit_order_tests.rs` | Unit tests for the `unit_order` module. |
| `src/unit_tests.rs` | Unit tests for the `unit` module. |
| `src/unit_values_tests.rs` | Unit tests for the `unit_values` module. |
| `src/universe/scenario_tests/gate3.rs` | Scenario test group `gate3`. |
| `src/universe/scenario_tests/load_resume.rs` | Scenario test group `load_resume`. |
| `src/universe/scenario_tests/mod.rs` | Scenario test group `mod`. |
| `src/universe/scenario_tests/turn.rs` | Scenario test group `turn`. |
| `src/universe/scenario_tests/universe.rs` | Scenario test group `universe`. |
| `src/victory_tests.rs` | Unit tests for the `victory` module. |
