# Property Registry — economy, units, layer mocks (A2, A4, A5, A6)

Author: Analyst (DeepSeek v4 Pro). Status: the inventory of the existing
coverage (A2) is complete at the cluster level; the economy (A4) and unit (A5)
properties are canon-cited; the layer registries (A6) list the seams and mocks.
Rows are added through the template of
[`test-catalog.md`](test-catalog.md#L52); no property → no test.

## 1. Row format

| Property | Category | Where | Tool | Status | Acceptance / Oracle |

- **Property** — the testable statement (field 1 of the template). Every row
  starts with its id `PR-<area>-NNN` (owner decision 2026-12-06,
  [`test-infrastructure-design.md`](test-infrastructure-design.md#L430)); the
  area letters are `C` core/CRC, `E` economy, `A` AI, `N` network, `U` units,
  `I` UI, `T` telemetry, `G` golden/CRC roster. `cicd/scripts/check_property_ids.py`
  keeps the ids in sync with the test code.
- **Category / Where / Tool** — fields 2–4 of the template.
- **Status** — `covered` / `partial` / `planned` / `exempt`
  ([`test-catalog.md`](test-catalog.md#L99)); a `planned` row has no test yet,
  every other row must be referenced from the test code.
- **Acceptance / Oracle** — the criterion and the canon reference (Interplay
  Oracle first, then the Klei Oracle).

## 2. Inventory of existing coverage (A2)

The grep pass over every `.rs` file under `game-client/crates/*/src` and
`game-client/crates/*/tests` counts **`#[test]` attributes**, not test files (a
file can carry many). Re-counted 2026-12-06: the wave-3 audit found the table
stale by +20 (`max_app` +17, `max_net` +3); the telemetry work adds +6
integration tests (two export-endpoint checks, `PR-T-004`, `PR-T-007`–
`PR-T-009`, and the local-receiver row) with the source count unchanged.

| Crate | src | tests/ | Total | Cluster (representative suites) |
|---|---|---|---|---|
| `max_app` | 731 | 631 | 1362 | UI/presentation (`menus`, `panels`, `animation`, `sounds`), network (`net/dispatcher_tests.rs`, `net/p2p_tests.rs`), missions/campaign, save/load, turn-based/hot-seat, soak, telemetry gates |
| `max_core` | 580 | 478 | 1058 | simulation: `phase1_*`–`phase5_*`, `ai_*`, `p7.rs` (CRC/replay), `invariants_*`, `power_economy`, `construction_economy`, `resource_timing`, `production`, `transfer`, `observer`, `fog_of_war`, `coast_movement` |
| `max_render` | 295 | 61 | 356 | hd/terrain/text/sprites, `viewport`, `palette`, presentation, GPU adapter |
| `max_assets` | 100 | 37 | 137 | `flic_*`, `wrl_*`, `res_*`, `mve_*`, `sprite`, mission/inventory registries |
| `max_drivers` | 34 | 86 | 120 | BT driver (`bt_driver.rs`, `bt_training.rs`), `event_adapter_gates.rs`, `event_stream.rs`, `ai_vs_ai.rs`, `scripted_driver.rs` |
| `max_ai_llm` | 98 | 19 | 117 | `prompt`, `tools`, `config`, `http`/`client`, `replay`, `llm_fallback` |
| `max_net` | 100 | 0 | 100 | wire codec (`wire/*`), `session`, `host`/`takeover`/`heartbeat`, `handshake`, `horizon` |
| `max_types` | 32 | 0 | 32 | `enums`, `geo`, `input`, `map`, `team`, `unit` |
| **Total** | **1970** | **1312** | **3282** | |

Cluster summaries (what the existing tests already claim, per area):

- **max_core simulation**: turn machine and determinism
  (`phase1_deploy.rs#L122` — bit-identical setup/turns; `phase4_crc.rs`,
  `phase4_rng.rs`), economy (`phase3_power.rs`, `phase3_production.rs`,
  `phase3_alloc.rs`, `power_economy.rs`, `construction_economy.rs`),
  combat/movement/pathfinding (`phase2_*`, `pixel_movement.rs`,
  `diagonal_movement.rs`, `coast_movement.rs`), AI (`phase5_ai_*`,
  `ai_build_chain.rs`, `ai_a5.rs`, `ai_a6.rs`), save/load V70 (`phase4_save*`,
  `v70_save.rs`, `ai_load.rs`), observation (`observer.rs`,
  `observer_events.rs`), visibility (`fog_of_war.rs`, `enemy_halt.rs`).
- **max_app UI**: menus/panels/cursors/animation against the real asset
  pipeline, missions and campaign, sound timing, network dispatcher and p2p,
  hot-seat, save/load through the facade; the quarantined soak
  (`tests/soak.rs#L44`).
- **max_net**: codec round-trips (`wire/*`), the barrier tracker
  (`session_tests.rs`), the host mode and takeover (`host_tests.rs`,
  `host/takeover.rs`), handshake and horizon.
- **max_render / max_assets**: HD/1× render paths, sprite atlases, palettes,
  FLC/WRL/RES/MVE decoders against synthetic vectors (the real-data tests are
  `#[ignore]`d by the build scripts, `max_assets/build.rs#L5`).
- **max_drivers / max_ai_llm**: the BT/LLM driver contract on
  `PlayerView`/`AiVisibleEvent` mocks (`bt_driver.rs`, `ai_vs_ai.rs`,
  `event_adapter_gates.rs`), prompt/tool budgets (`prompt_budget.rs`,
  `tool_validation.rs`).

**Growth rule**: every new A-series property gets a registry row with canon
references first; the inventory §2 is re-counted when a whole cluster lands.

## 3. Economy properties (A4)

Canon: [`../domain-map.md`](../domain-map.md#L200) (Resources), the port model
headers of [`../../game-client/crates/max_core/src/production.rs`](../../game-client/crates/max_core/src/production.rs#L44)
and [`../../game-client/crates/max_core/src/power.rs`](../../game-client/crates/max_core/src/power.rs#L38),
the rate tables of
[`../../game-client/crates/max_core/src/victory/consumption.rs`](../../game-client/crates/max_core/src/victory/consumption.rs#L6).

### 3.1 Exchange rates

| Property | Input | Expected | Oracle | Status |
|---|---|---|---|---|
| `PR-E-001` Gold ore → credits | an active `GoldRefinery` in a complex with ≥ 5 gold | 5 gold consumed per turn, the value credited to `TeamUnits::gold` | `cargo_gold_consumption_rate` ([`consumption.rs`](../../game-client/crates/max_core/src/victory/consumption.rs#L62), `cargo.cpp:257`) | planned |
| `PR-E-002` Starting deposit is burned at landing | `start_gold` + clan credits, purchases pre-landing | the remainder does not join the match economy: `TeamUnits::gold` starts at 0, upgrades afterwards are bought with earned gold only | [`../../game-client/crates/max_core/src/deploy.rs`](../../game-client/crates/max_core/src/deploy.rs#L459), owner decision 2026-12-02 | covered (`ai_a5.rs#L174`, `supplies_tests.rs`) |
| `PR-E-003` Production never spends team gold | a factory order with credits > 0, no materials | the order pays with complex materials only; credits are untouched | [`production.rs`](../../game-client/crates/max_core/src/production.rs#L79) | covered (`phase3_production.rs`) |

### 3.2 Storage limits

| Property | Input | Expected | Oracle | Status |
|---|---|---|---|---|
| `PR-E-004` Building storage cap | `ADUMP`/`FDUMP`/`GOLDSM` | capacity = `ATTRIB_STORAGE` = 50 per building; transfers stop at the cap | [`../../game-client/crates/max_core/src/transfer.rs`](../../game-client/crates/max_core/src/transfer.rs#L35) | covered (`transfer.rs`, `transfer_tests.rs`) |
| `PR-E-005` Complex pool = sum of connected storages | a connected group (storages + connectors + mines) | complex stock/capacity is the **sum** of member `ATTRIB_STORAGE`; the charge order follows `UnitsManager_StationaryUnits` | [`production.rs`](../../game-client/crates/max_core/src/production.rs#L62), `complex.cpp:136-147/178-203` | covered (`complex_tests.rs`, `construction_economy.rs`) |
| `PR-E-006` Mining station buffer | a `MININGST` | contributes its `ATTRIB_STORAGE` buffer (25 raw) to the complex | [`../../game-client/crates/max_core/src/alloc.rs`](../../game-client/crates/max_core/src/alloc.rs#L613) | partial |
| `PR-E-007` Unit cargo cap | any cargo carrier (`SupplyTruck`, transports, builders) | `storage` never exceeds `ATTRIB_STORAGE`; a full unit is rejected by `Access_CanReceiveUnits` | [`../../game-client/crates/max_core/src/alloc.rs`](../../game-client/crates/max_core/src/alloc.rs#L234), [`../../game-client/crates/max_core/src/unit_order/orders.rs`](../../game-client/crates/max_core/src/unit_order/orders.rs#L102) | covered (`transfer_tests.rs`, `ship_occupancy.rs`) |

### 3.3 Taxes and per-turn charges (construction economy)

| Property | Input | Expected | Oracle | Status |
|---|---|---|---|---|
| `PR-E-008` Charge first, progress second | a running factory order | the turn cost is charged **before** `build_time` advances/spawns (`ManageEconomy` → `ProgressBuildState`) | [`production.rs`](../../game-client/crates/max_core/src/production.rs#L27) | covered (`construction_economy.rs`, `production_tests.rs`) |
| `PR-E-009` Mobile builder pays from its own storage | `ENGINEER`/`CONSTRCT` with `storage >= rate` | `storage -= rate`; with `storage < rate` → no charge, `build_paused` (`PausedNoResources`), the turn does not advance, the order is not lost | [`production.rs`](../../game-client/crates/max_core/src/production.rs#L49), `unitinfo.cpp:2904-2915` | covered (`construction_economy.rs`) |
| `PR-E-010` Factory pays from the complex | a stationary factory | raw charged from member storages; shortage → `PausedNoMaterials`, order preserved | [`production.rs`](../../game-client/crates/max_core/src/production.rs#L56), `production_manager.cpp:673-707` | covered (`construction_economy.rs`) |
| `PR-E-011` First turn must be payable | an order with a deficit on turn 1 | the order **does not start** (`NotEnoughPower`/`NotEnoughWorkers`/`NotEnoughMaterials`) | [`power.rs`](../../game-client/crates/max_core/src/power.rs#L45), `production_manager.cpp:308-330` | covered (`phase3_production.rs`, `power_tests.rs`) |
| `PR-E-012` Shortage pauses, never goes negative | a running construction, resources run out | `build_paused` + the queue is preserved; the port's QA rule diverges from C++ `BUILD_ABORT` | [`power.rs`](../../game-client/crates/max_core/src/power.rs#L47) | covered (`invariants_economy_property.rs`) |

### 3.4 Production / consumption (balances)

| Property | Input | Expected | Oracle | Status |
|---|---|---|---|---|
| `PR-E-013` Raw consumption | factories at rate 1/2/4 | plants 3, mobile builder 2, `TRAINHAL` 1 — each × the rate multiplier | [`consumption.rs`](../../game-client/crates/max_core/src/victory/consumption.rs#L7), `cargo.cpp:140` | covered (`phase3_production.rs`, `production_tests.rs`) |
| `PR-E-014` Fuel consumption | `POWERSTN` / `POWGEN` | 6 / 2 per turn | [`consumption.rs`](../../game-client/crates/max_core/src/victory/consumption.rs#L26), `cargo.cpp:183` | covered (`power_tests.rs`) |
| `PR-E-015` Power balance | producers/consumers of a complex | `POWERSTN` +6, `POWGEN` +1; enabled `RESEARCH`/`GREENHSE`/`COMMTWR`/`MININGST` and a factory under construction consume 1 each; power is not stored | [`power.rs`](../../game-client/crates/max_core/src/power.rs#L40), `cargo.cpp:203` | covered (`phase3_power.rs`, `power_economy.rs`) |
| `PR-E-016` Workers balance | `HABITAT` vs consumers | `HABITAT` +3; `TRAINHAL`/`GREENHSE`/`RESEARCH` 1 each; on a shortage `HABITAT` is turned on (`life = -3`) | [`consumption.rs`](../../game-client/crates/max_core/src/victory/consumption.rs#L53), `production_manager.cpp:366-380` | covered (`power_economy.rs`) |
| `PR-E-017` Deficit shutdown order | a power deficit | off in C++ order: `RESEARCH` → `GREENHSE` → `COMMTWR` → constructions → `MININGST`; consumers are **not** turned back on by the system | [`power.rs`](../../game-client/crates/max_core/src/power.rs#L51), `production_manager.cpp:729-790` | covered (`power_tests.rs`) |
| `PR-E-018` Producer auto on/off | surplus/deficit + fuel reserve | producers are turned on/off by balance and fuel (`stations → generators`); fuel re-allocation via [`settle_producers`] | [`power.rs`](../../game-client/crates/max_core/src/power.rs#L53), `production_manager.cpp:481-562` | covered (`power_tests.rs`) |
| `PR-E-024` Sacrifice order on a fuel shortfall | a saturated mine complex with gold and raw mining; the planned producers overdraw the fuel | the swap path sacrifices **gold mining first, then raw**, then fuel (`SwapProduction` order, `production_manager.cpp:603-611`); the low-level free-capacity conversion keeps raw → fuel → gold and is not the sacrifice priority | [`alloc_swap.rs`](../../game-client/crates/max_core/src/alloc_swap.rs), [`../analysis/energy-reallocation-oracle.md`](../analysis/energy-reallocation-oracle.md) (RE confirmation: DOS `fcn.00040d25` is gold-first) | covered (`alloc_tests.rs`, `phase3_power.rs`) |

### 3.5 Mining

| Property | Input | Expected | Oracle | Status |
|---|---|---|---|---|
| `PR-E-019` Mining capacity | an active `MININGST` | total mining = `MINING_CAPACITY` = 16, split by the raw/fuel/gold allocation | [`../../game-client/crates/max_core/src/alloc.rs`](../../game-client/crates/max_core/src/alloc.rs#L60) | covered (`phase3_alloc.rs`, `alloc_tests.rs`) |
| `PR-E-020` Survey limits | `SURVEYOR` survey | per-type limits `MINING_SURVEY_LIMIT` = 16, radius 1 | [`alloc.rs`](../../game-client/crates/max_core/src/alloc.rs#L63), `survey.cpp` | covered (`phase1_deploy.rs#L260`, `survey.rs`) |

## 4. Unit properties (A5)

### 4.1 The common roster properties (parameterized)

The roster template applies to the **mobile combat/support units** (see the
type list in §4.2); every parameterized test runs the same scenario over a
`(UnitType, TeamClan)` grid.

| Property | Input | Expected | Oracle | Status |
|---|---|---|---|---|
| `PR-U-001` Initialization | `spawn_unit(type)` after setup/deploy | created from the team's `current_values` (clan-adjusted), `storage` = `ATTRIB_STORAGE`, team/type/name fields set | [`../../game-client/crates/max_core/src/game/spawn.rs`](../../game-client/crates/max_core/src/game/spawn.rs#L112), [`../../game-client/crates/max_core/src/team.rs`](../../game-client/crates/max_core/src/team.rs#L214) | covered (`phase2_unit.rs`, `unit_tests.rs`) |
| `PR-U-002` Attributes | any roster type | the 14 `ATTRIB_*` values (attack/rounds/range/armor/hits/speed/scan/turns/ammo/move_and_fire/fuel/storage/attack_radius/agent_adjust) read from `SC_ATTRI` + clan deltas | [`../../game-client/crates/max_core/src/unit_values.rs`](../../game-client/crates/max_core/src/unit_values.rs#L37), `unit_values_tables.in` | covered (`phase4_unit_values.rs`, `unit_values_tests.rs`) |
| `PR-U-003` Movement budget | a move order | exactly `speed` cells per turn (`moved` counter), pixel-stepping along the path, `MOVEMENT_WAIT_LIMIT` = 512 | [`../../game-client/crates/max_core/src/unit.rs`](../../game-client/crates/max_core/src/unit.rs#L273), `groundpath.cpp:486-492` | covered (`pixel_movement.rs`, `diagonal_movement.rs`, `end_turn_movement.rs`) |
| `PR-U-004` Damage | an attack within range | `attack`/`armor`/`hits`/`rounds` resolve combat; `damaged_this_turn`, return fire, reaction rules | [`unit.rs`](../../game-client/crates/max_core/src/unit.rs#L224), `attack.cpp` | covered (`phase2_combat.rs`, `combat_tests.rs`, `turn_based_combat.rs`) |
| `PR-U-005` Death | hits → 0 | the unit is destroyed, the casualty counter grows, rubble/explosion is placed, the win/loss check re-runs | [`../../game-client/crates/max_core/src/victory/levels.rs`](../../game-client/crates/max_core/src/victory/levels.rs#L40), `winloss.cpp` | covered (`rubble.rs`, `phase1_victory.rs`, `turn_close_attack.rs`) |

### 4.2 The type list

93 `UnitType` values (`UNIT_END` = 0x5D):
[`../../game-client/crates/max_types/src/enums/unit_type.rs`](../../game-client/crates/max_types/src/enums/unit_type.rs#L18),
tokens and per-type asset rows —
[`../../game-assets/units/manifest.csv`](../../game-assets/units/manifest.csv#L1).

| Range | Classes | Count | Roster relevance |
|---|---|---|---|
| 0x00–0x2A | buildings, storages, turrets, mines, roads, bridges | 43 | economy/defense rows (§3, §4.3) |
| 0x2B–0x2F | explosions (effects) | 5 | exempt — no game logic |
| 0x30–0x53 | builder, combat, transports, alien units | 36 | the parameterized roster core |
| 0x54–0x5A | projectiles and trails (effects) | 7 | exempt — no game logic |
| 0x5B–0x5C | `HARVSTER` / `WALDO` | 2 | exempt — cut content (§4.3) |

### 4.3 Exceptions — units with unique logic (separate cases)

| Unit type | Unique logic | Justification for a separate case | Where |
|---|---|---|---|
| `Infiltrator` (0x42) | steal/disable orders | `AwaitStealUnit`/`AwaitDisableUnit`/`Disable` states have no analogue in the roster | [`../domain-map.md`](../domain-map.md#L139), `commando` tests |
| `Submarine` (0x47) | stealth (`laying_state`, spotted rules) | hidden outside scan, spotted by `AWAC`/`Scanner` — its own visibility tests | [`../../game-client/crates/max_core/tests/submarine_stealth.rs`](../../game-client/crates/max_core/tests/submarine_stealth.rs#L1), [`unit.rs`](../../game-client/crates/max_core/src/unit.rs#L201) |
| `LandMine`/`SeaMine` (0x29/0x2A) | `Transform` order (deployment), no move | mines are placed, not built; minefield rules + removal | `phase2_order.rs`, `minefield` tests |
| `MineLayer`/`SeaMineLayer` | `LayMine` order, laying state | the only producers of mines | `unit_order` tests |
| Transports (`SeaTransport`, `AirTransport`, `APC`) and carriers | load/unload occupancy | `ship_occupancy.rs`; container capacity and passenger visibility rules | [`../../game-client/crates/max_core/tests/ship_occupancy.rs`](../../game-client/crates/max_core/tests/ship_occupancy.rs#L1) |
| Aircraft (`Fighter`, `Bomber`, `AirTransport`, `AWAC`, `AlienPlane`) | air path, takeoff/landing, hover shadow | air movement spends speed per cell and does not collide with ground path rules | [`../../game-client/crates/max_core/tests/air.rs`](../../game-client/crates/max_core/tests/air.rs#L1) |
| `Engineer`/`Constructor`/`MasterBuilder` | construction sites, builder exit | the builder stays on the site until `Activate`; slab/tape lifecycle | [`production.rs`](../../game-client/crates/max_core/src/production.rs#L31), `builder_cancel.rs` |
| `Bridge` (0x27) | `Elevate`/`Lower` states | a transform without mine semantics | `domain-map` States |
| `GoldRefinery` (0x00) | refining (the only ore→credits consumer) | the exchange-rate row §3.1 | [`consumption.rs`](../../game-client/crates/max_core/src/victory/consumption.rs#L62) |
| `Surveyor`/`Scanner` | survey / scan and spot | reconnaissance rules differ from combat | `survey.rs`, `scanner` tests |
| `Juggernaut` (0x50) and the alien trio (0x51–0x53) | alien-only values, no production | roster rows must use alien costs, not clan tables | [`../../game-client/crates/max_core/tests/phase1_deploy.rs`](../../game-client/crates/max_core/tests/phase1_deploy.rs#L27) |
| `Harvester` (0x5B), `DeadWaldo` (0x5C) | cut content (no animation/values) | exempt with the manifest's notes | [`../../game-assets/units/manifest.csv`](../../game-assets/units/manifest.csv#L73) |

## 5. Layer registries — seams and mocks (A6)

### 5.1 AI

| Seam | Type | Where | Properties to test | Status |
|---|---|---|---|---|
| `PR-A-001` `PlayerView` | read-only fog-of-war projection | [`../../game-client/crates/max_core/src/observer.rs`](../../game-client/crates/max_core/src/observer.rs#L408) | G3/G5 gates: no hidden units, `Full` only under the dev flag, observation costs no CRC | covered (`observer.rs` tests) |
| `PR-A-002` `AiVisibleEvent` | per-slot event delta | [`../../game-client/crates/max_core/src/observer/events/event_model.rs`](../../game-client/crates/max_core/src/observer/events/event_model.rs#L13) | the 15 variants (the 14 of §4.6.2 plus the CG-2 `EnemyCompositionAggregate`), aggregates derivable from the view (N12), no leaks between slots | covered (`observer_events.rs`, `events_tests.rs`) |
| `PR-A-003` `AiEventStream`/`filter_for_ai` | projection of consecutive views | [`../../game-client/crates/max_core/src/observer/events/event_stream.rs`](../../game-client/crates/max_core/src/observer/events/event_stream.rs#L12) | windowing, diffing, `with_history`, the CG-2 census accumulation | covered (`events_tests.rs`: `the_enemy_census_counts_units_once_and_ignores_mines`) |
| `PR-A-004` `EventDriverHost` | adapter: view → stream → blackboard | [`../../game-client/crates/max_drivers/src/event/host.rs`](../../game-client/crates/max_drivers/src/event/host.rs#L27), [`../../game-client/crates/max_drivers/tests/ai_vs_ai.rs`](../../game-client/crates/max_drivers/tests/ai_vs_ai.rs#L379) | one adapter per slot, own stream/journal, deterministic feed, the strategy log drained through `DriverPoll` | covered (`event_adapter_gates.rs`) |
| `PR-A-005` `AiBlackboard` | driver state + journal | [`../../game-client/crates/max_drivers/src/bt/blackboard.rs`](../../game-client/crates/max_drivers/src/bt/blackboard.rs#L213) | `push_event`/`has_event`/`count_events` queries, the CG-2 enemy census, the directive/decision state | covered |
| `PR-A-006` Strategies | in-sim `AiStrategy` selection and the driver strategic layer | [`../../game-client/crates/max_core/src/ai/strategy/strategy_choice.rs`](../../game-client/crates/max_core/src/ai/strategy/strategy_choice.rs#L29), [`../../game-client/crates/max_drivers/src/strategy/mod.rs`](../../game-client/crates/max_drivers/src/strategy/mod.rs#L1), canon [`../ai/strategies-oracle.md`](../ai/strategies-oracle.md#L35), contract [`../ai/strategic-layer-design.md`](../ai/strategic-layer-design.md#L206) | the 10 strategies, selection/trigger rules, `evaluate_strategy` purity | covered: in-sim (`phase5_ai_strategy.rs`), driver layer (`tests/ai/`, `PR-A-007`–`PR-A-017`) |
| `PR-A-007` Utility scores | the ten strategies scored from the visible map (A1 §2, CG-5) | [`../../game-client/crates/max_drivers/src/strategy/rules.rs`](../../game-client/crates/max_drivers/src/strategy/rules.rs#L1), [`../../game-client/crates/max_drivers/src/strategy/geography.rs`](../../game-client/crates/max_drivers/src/strategy/geography.rs#L1) | `Missiles = count`, `Air = 2 × close`, `Sea = 2 × isolated`, `FastAttack = count − close`, `CombinedArms = 2 × (count − close)`, the own-composition proxies and the CG-2 census nudge; a barren map leaves `Random` | covered (`tests/ai/strategy_layer.rs`, `pr_a_007_*`) |
| `PR-A-008` Configured baseline | the configured strategy has priority until the first due(N) (design §4.2) | [`../../game-client/crates/max_drivers/src/strategy/rules.rs`](../../game-client/crates/max_drivers/src/strategy/rules.rs#L1) | `MatchStart` writes the settings/clan token, scores are `ZERO`, the first re-evaluation is score-driven | covered (`pr_a_008_*`) |
| `PR-A-009` Cadence | `TurnStart` every `N = 10` turns inside the 10…40 window | [`../../game-client/crates/max_drivers/src/strategy/triggers.rs`](../../game-client/crates/max_drivers/src/strategy/triggers.rs#L1) | due at 10/20/30/40, not due off-cadence and after the window | covered (`pr_a_009_*`) |
| `PR-A-010` Hysteresis | X = +2, Y = 3, cooldown 10, the initial pick exempt, `strategy_age_ticks` | [`../../game-client/crates/max_drivers/src/strategy/triggers.rs`](../../game-client/crates/max_drivers/src/strategy/triggers.rs#L1) | a 2-point lead keeps the incumbent; a 3-point lead switches; the cooldown blocks a second switch | covered (`pr_a_010_*`) |
| `PR-A-011` Event queue | one coalesced pass at the nearest `TurnStart` (design §4.3) | [`../../game-client/crates/max_drivers/src/strategy/triggers.rs`](../../game-client/crates/max_drivers/src/strategy/triggers.rs#L1) | no mid-turn evaluation, one pass per turn, the latest significant kind recorded | covered (`pr_a_011_*`) |
| `PR-A-012` R3 override | S1 divergence forces a re-evaluation, never for `Defensive`, inside the cooldown, rate-limited to one window | [`../../game-client/crates/max_drivers/src/strategy/triggers.rs`](../../game-client/crates/max_drivers/src/strategy/triggers.rs#L1) | the override only on S1 divergence, the canonical line logged, no per-turn storm | covered (`pr_a_012_*`, the live run) |
| `PR-A-013` Fair Play | the layer reads only `&AiBlackboard` | [`../../game-client/crates/max_drivers/src/strategy/`](../../game-client/crates/max_drivers/src/strategy/) | the pure signatures + no `GameState`/`StateRef`/clock/RNG token in the module source (gate 1 of the design §5) | covered (`pr_a_013_*`) |
| `PR-A-014` Determinism | same seed + same events → the same decisions and log | [`../../game-client/crates/max_drivers/src/strategy/`](../../game-client/crates/max_drivers/src/strategy/) | the two-run gate of §6 item 4, the weighted roll included | covered (`pr_a_014_*`) |
| `PR-A-015` CRC neutrality | evaluating the layer writes nothing into the simulation | [`../../game-client/crates/max_drivers/src/strategy/`](../../game-client/crates/max_drivers/src/strategy/) | `snapshot_bytes`, `state_checksum`, `replay_digest_crc`, `state_digest` unchanged across four windows | covered (`pr_a_015_*`) |
| `PR-A-016` HUD log | the canonical switch/override lines | [`../../game-client/crates/max_drivers/src/strategy/triggers.rs`](../../game-client/crates/max_drivers/src/strategy/triggers.rs#L1), [`../../game-client/crates/max_app/src/hud/state.rs`](../../game-client/crates/max_app/src/hud/state.rs) | `Strategy changed: <from> -> <to> (score <a> vs <b>, age <t>)`, `Strategy override: S1 divergence, forcing re-evaluation`, the app log carries them as `LogKind::Strategy` | covered (`pr_a_016_*`) |
| `PR-A-017` Live match | the layer inside `plugin.bt-tree` over the real turn machine | [`../../tests/ai/strategy_live.rs`](../../tests/ai/strategy_live.rs) | a 45-round match with `{"strategy":"auto"}` switches at least once, the HUD log carries the canonical lines | covered (`pr_a_017_*`) |

### 5.2 Network

| Seam | Type | Where | Properties to test | Status |
|---|---|---|---|---|
| `PR-N-001` `NetworkDispatcher` | max_app dispatcher of network commands | [`../../game-client/crates/max_app/src/net/dispatcher.rs`](../../game-client/crates/max_app/src/net/dispatcher.rs#L351) | packet → `Command` mapping, ordering, rejections | covered (`dispatcher_tests.rs`, `channel_equivalence.rs`) |
| `PR-N-002` Barrier FSM (00/52/45/54) | turn/end/CRC/state-sync barriers | canon [`../architecture/client/barrier-flow.md`](../architecture/client/barrier-flow.md#L123), tracker [`../../game-client/crates/max_net/src/session/barrier.rs`](../../game-client/crates/max_net/src/session/barrier.rs#L50) | counters start at 1, repeat 3 s / timeout 30 s, per-barrier counters, no double tracking | covered (`session_tests.rs`, `max_net` barrier tests); the known deviations 1–11 — [`barrier-flow.md`](../architecture/client/barrier-flow.md#L225) — are the planned rows |
| `PR-N-003` Host migration | host mode + takeover negotiation | [`../../game-client/crates/max_net/src/host/takeover.rs`](../../game-client/crates/max_net/src/host/takeover.rs#L8), [`../../game-client/crates/max_net/src/host.rs`](../../game-client/crates/max_net/src/host.rs#L90) | `TakeoverKind` round-trips, `TakeoverCounters`, heartbeat timeout bounds (5–300 s), roster cap 4 | covered (`host_tests.rs`, `takeover` tests); pause/migration behavior — `PLAN-host-mode.md` §6.2 |
| `PR-N-006` Host world team typing | common `human_teams` → world `team_kinds` (no local-slot input) | [`../../game-client/crates/max_app/src/boot.rs`](../../game-client/crates/max_app/src/boot.rs#L66), canon [`../development/PLAN-host-mode.md`](../development/PLAN-host-mode.md#L94), oracle [`remote.cpp`](../../origins/max-cpp-port/src/remote.cpp#L544) | the same lobby settings with `player_team` RED and BLUE give one packet-45 `state_checksum`; only the complement of `human_teams` runs `Ai_SetupStrategy`/the AI loadout | covered (`tests/net/main.rs`, QA-CRC45-HOST-1) |

### 5.3 Economy

| Seam | Type | Where | Properties to test | Status |
|---|---|---|---|---|
| `PR-E-021` `TeamUnits` mock | team economy fixture | [`../../game-client/crates/max_core/src/team.rs`](../../game-client/crates/max_core/src/team.rs#L206) | `with_clan`/`init_clan_unit_values` idempotence, complex id order, `base_values` vs `current_values` | covered (`team_tests.rs`) |
| `PR-E-022` `Complex` pool mock | connected storage pool | `max_types/src/team.rs` `Complex`/`Cargo`, `max_core/src/complex.rs` | grow/shrink, sum of member storage, transfer order | covered (`complex_tests.rs`) |
| `PR-E-023` Turn economy scenario | full turn machine | `max_core/tests/{power_economy,construction_economy,resource_timing}.rs` | §3 rows end-to-end | covered |

### 5.4 UI

| Seam | Type | Where | Properties to test | Status |
|---|---|---|---|---|
| `PR-I-001` `StateRef` | borrowed read snapshot | [`../../game-client/crates/max_core/src/universe.rs`](../../game-client/crates/max_core/src/universe.rs#L471) | read-only surface for `max_app`; the borrow ends before the next `tick` | covered (`universe/scenario_tests`) |
| `PR-I-002` `EventStream` | append-only buffer + N cursors | [`../../game-client/crates/max_core/src/universe.rs`](../../game-client/crates/max_core/src/universe.rs#L384) | independent cursors, trimming never affects determinism | covered (`universe/scenario_tests/universe.rs#L287`) |
| `PR-I-003` Facade scenario harness | `GameUniverse` + `LocalDispatcher` | [`../../game-client/crates/max_core/src/universe/scenario_tests/universe.rs`](../../game-client/crates/max_core/src/universe/scenario_tests/universe.rs#L37) | the shared fixture for A-series scenario tests | covered |
| `PR-I-004` `#[ignore]` policy | real-data and quarantined tests | build scripts (`max_app/build.rs#L9`), [`../../game-client/crates/max_app/tests/soak.rs`](../../game-client/crates/max_app/tests/soak.rs#L44) | a clean checkout skips real-data tests visibly; quarantined tests carry the ticket reason | covered by the build gate |

## 6. Open decisions (for the Architect/owner)

1. **Roster grid size**: the parameterized unit roster × 8 clans × the 5 common
   properties is a large matrix; confirm the subset (one clan per archetype +
   `AxisInc`) or a nightly-only full grid. **Resolved 2026-12-06 (owner):** one
   clan in CI, all clans in the nightly lane (`PR-G-001`,
   [`../../qa/plans/golden-triage.md`](../../qa/plans/golden-triage.md);
   [`test-infrastructure-design.md`](test-infrastructure-design.md#L261) §5).
2. **Barrier deviations**: rows for the known deviations 1–11 of
   [`barrier-flow.md`](../architecture/client/barrier-flow.md#L225) are
   `planned`; decide whether they belong to the A-series registry or to the
   network plan (P5) before I fill the acceptance criteria.
3. **Exceptions list** (§4.3) is the Analyst's cut; the Architect confirms the
   layer placement of each exception case (sim vs driver vs presentation).

## 7. Core, telemetry and golden/CRC roster rows (PR-C, PR-T, PR-G)

The integrator (`tests/`, Ar1) and the Ar9 telemetry stack own rows that do not
belong to the economy/units/layer tables above:

- **PR-C** — the cross-crate `GameUniverse` scenarios of the `core` category
  ([`test-infrastructure-design.md`](test-infrastructure-design.md#L175)).
- **PR-T** — the Ar9 gates of [`telemetry-catalog.md`](telemetry-catalog.md) §6/§7
  and [`test-infrastructure-design.md`](test-infrastructure-design.md#L649) §11.7.
  The gates live in `game-client/crates/max_app/tests/telemetry.rs` (wave 2a);
  the `tests/telemetry` category is the navigational pointer to them.
- **PR-G** — the golden/CRC roster policy: which clan grid the lanes run
  ([`test-infrastructure-design.md`](test-infrastructure-design.md#L261) §5 and
  [`../../qa/plans/golden-triage.md`](../../qa/plans/golden-triage.md)).

| Property | Category | Where | Tool | Status |
|---|---|---|---|---|
| `PR-C-001` Registry-built scenario equals the direct scenario on `snapshot_bytes` | integration (`core`) | `tests/core/main.rs` | `cargo nextest` (`binary(core)`) | covered |
| `PR-T-001` An `INFO` run builds no spans | integration (`telemetry`) | `game-client/crates/max_app/tests/telemetry.rs` | `cargo nextest --profile telemetry` | covered |
| `PR-T-002` A `DEBUG` run builds exactly the cataloged public-facade spans | integration (`telemetry`) | `game-client/crates/max_app/tests/telemetry.rs` | `cargo nextest --profile telemetry` | covered |
| `PR-T-003` Tracing is neutral to `snapshot_bytes`/`state_digest` | integration (`telemetry`) | `game-client/crates/max_app/tests/telemetry.rs` | `cargo nextest --profile telemetry` | covered |
| `PR-T-004` OTLP export reaches a local receiver at `/v1/metrics` and `/v1/traces` | integration (`telemetry`) | `game-client/crates/max_app/tests/telemetry.rs` | `cargo nextest --profile telemetry --features telemetry` | covered |
| `PR-T-005` `init` without the flag starts nothing | integration (`telemetry`) | `game-client/crates/max_app/tests/telemetry.rs` | `cargo nextest --profile telemetry` | covered |
| `PR-T-006` `commands_processed_total` grows by exactly the submitted count and carries `type`/`accepted` | integration (`telemetry`) | `game-client/crates/max_app/tests/telemetry.rs` | `cargo nextest --profile telemetry --features telemetry` | covered |
| `PR-T-007` `units_active` tracks a spawn and returns to the baseline | integration (`telemetry`) | `game-client/crates/max_app/tests/telemetry.rs` | `cargo nextest --profile telemetry --features telemetry` | covered |
| `PR-T-008` `game_tick_duration_seconds` records the `begin` and `orders` phases | integration (`telemetry`) | `game-client/crates/max_app/tests/telemetry.rs` | `cargo nextest --profile telemetry --features telemetry` | covered |
| `PR-T-009` `ai_strategy_switches_total` records one strategy transition | integration (`telemetry`) | `game-client/crates/max_app/tests/telemetry.rs` | `cargo nextest --profile telemetry --features telemetry` | covered |
| `PR-T-010` The exported resource carries `service.name = maxgame` with the `service.namespace` of the project | integration (`telemetry`) | `game-client/crates/max_app/tests/telemetry.rs` | `cargo nextest --profile telemetry --features telemetry` | covered |
| `PR-T-011` The immediate channel (`apply_now`/`apply_state_sync`) and the local turn close (`end_local_turn`) feed `commands_processed_total` with `type`/`accepted` (`seed`, `state_sync`, `finished_turn`) | integration (`telemetry`) | `game-client/crates/max_app/tests/support/telemetry_immediate.rs` | `cargo nextest --profile telemetry --features telemetry` | covered |
| `PR-T-012` The median resource sample cost stays under the 1 ms budget and `resource_sample_duration_seconds` uses the catalog's microsecond buckets | integration (`telemetry`) | `game-client/crates/max_app/tests/support/telemetry_resources.rs` | `cargo nextest --profile telemetry --features telemetry` | covered |
| `PR-T-013` One sample records `process_cpu_seconds_total` (`mode=user`/`system`/`self`), non-zero RSS/virtual memory and the system total RAM | integration (`telemetry`) | `game-client/crates/max_app/tests/support/telemetry_resources.rs` | `cargo nextest --profile telemetry --features telemetry` | covered |
| `PR-T-014` The ENet choke points count wire bytes/packets in both directions of a guest↔host exchange, and the flush exports `net_bytes_total`/`net_packets_total` with `direction` | integration (`telemetry`), unit (`max_net`) | `game-client/crates/max_app/tests/support/telemetry_resources.rs`, `game-client/crates/max_net/src/net_stats_tests.rs` | `cargo nextest --profile telemetry --features telemetry` | covered |
| `PR-T-015` The running resource sampler is neutral to `snapshot_bytes`/`state_digest` | integration (`telemetry`) | `game-client/crates/max_app/tests/support/telemetry_resources.rs` | `cargo nextest --profile telemetry --features telemetry` | covered |
| `PR-T-016` The resource sampler starts only under `--debug-trace` (`init(None)` starts no thread) | integration (`telemetry`), unit (`max_app`) | `game-client/crates/max_app/tests/support/telemetry_resources.rs`, `game-client/crates/max_app/src/resource_metrics_tests.rs` | `cargo nextest --profile telemetry --features telemetry` | covered |
| `PR-T-017` The OTLP `/v1/metrics` body carries the process and network resource series | integration (`telemetry`) | `game-client/crates/max_app/tests/telemetry.rs` | `cargo nextest --profile telemetry --features telemetry` | covered |
| `PR-T-018` The NVML feature is graceful without the driver (no `nvml.dll`: unavailable, no export, the run continues) | integration (`telemetry`) | `game-client/crates/max_app/tests/telemetry.rs` | `cargo nextest --profile telemetry --features telemetry` | planned (NVML deferred by the owner) |
| `PR-T-019` `gpu_vram_used_bytes`/`gpu_vram_budget_bytes` equal the public `HdStats`/`vram_quota` values, and a pixel-perfect frame reports no resident value | integration (`telemetry`) | `game-client/crates/max_app/tests/support/telemetry_resources.rs` | `cargo nextest --profile telemetry --features telemetry` | covered |
| `PR-T-020` The `max_render` frame hook records one `gpu_frame_duration_seconds` point per stage with `timing=cpu`/`fence` and the catalog buckets | integration (`telemetry`) | `game-client/crates/max_app/tests/support/telemetry_resources.rs` | `cargo nextest --profile telemetry --features telemetry` | covered |
| `PR-T-021` The resource sampler does not block the tick (no multi-millisecond stall while it samples on its own thread) | integration (`telemetry`) | `game-client/crates/max_app/tests/support/telemetry_resources.rs` | `cargo nextest --profile telemetry --features telemetry` | covered |
| `PR-T-022` The strategic layer's `ai.evaluate_strategy` span carries the evaluated team (`red`) and the chosen posture (`chosen_strategy` = the returned strategy) | integration (`telemetry`) | `game-client/crates/max_app/tests/telemetry.rs` | `cargo nextest --profile telemetry --features telemetry` | covered |
| `PR-G-001` The roster grid runs one clan in CI and all clans in the nightly lane | property (`golden/CRC roster`) | `game-client/.config/nextest.toml` (`ci`/`nightly`), `qa/plans/golden-triage.md` | `cargo nextest` | covered |
