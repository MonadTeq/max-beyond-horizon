//! Phase 5 — determinism of the AI integration scenarios (D layer).
//!
//! Every scenario of the AI port is run **twice from scratch** and the two
//! states must be bit-identical: `snapshot_bytes` (the full simulation + AI
//! state), packet 45 `state_checksum`, `replay_digest_crc` and `state_digest`.
//! Each scenario also pins its three digests — the regression lock documented in
//! `docs/analysis/ai-port-status.md` ("AI CRC сценариев"): a change in
//! the AI port (tasks, decisions, RNG path) or in the digest layout fails here.
//!
//! A single seed must be bit-for-bit (`engine-coverage-plan.md` §1 level D); a
//! different seed is not required to take the same decision path.
//!
//! The scenarios are the same base + enemy + N-round setups as the behavioural
//! `phase5_ai_*.rs` files, compressed to the round counts the CRC table uses.

mod support;

use max_core::enums::{AiStrategy, Opponent, TeamClan, UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::team::TeamId;
use max_core::universe::GameUniverse;
use support::phase5::{
    add_research_lab, add_vehicle_plant, ai_state, count_units, crcs, factory_unit_requests,
    green_base, land_map, play_rounds, red_base, refresh_visibility, sentry, spawn, strategy_state,
    ROUND_TICKS,
};

/// Pinned `(state_checksum, replay_digest_crc, state_digest)` of the strategy
/// scenario (A.2: clan selection + weight tables, 6 rounds).
///
/// Repinned (2026-11-27, movement tempo): the simulation itself walks every routed
/// unit at `max_core::MOVEMENT_CELLS_PER_SECOND` (the per-tick movement budget, one
/// cell per budget window) instead of a cell per tick, so the AI units are on
/// different cells after the fixed round count. The snapshot layout is unchanged;
/// only the values of the moved units (grid/speed/path/order state) differ.
///
/// Repinned (2026-12-08, connected build sites): the build-site search now scores
/// a candidate's connection to the team's main complex
/// (`docs/ai/connected-sites-oracle.md` §2.3 records the oracle verdict
/// "connectivity is not a site factor"; the bonus is a deliberate, owner-approved
/// port deviation) and the shortcut that returned the search origin before the
/// scan is skipped for a mining station. The mine therefore follows the richer
/// deposit instead of the cluster centre: the mine plan and building move
/// (8,10) → (9,10) — a 4×4 survey of 40 instead of 20 — with the constructor and
/// the build site on the same cell, and the Radar/PowerGenerator plans follow.
/// `0x782A/0x7E20/0xCFAC` → `0xAD96/0xE9CA/0x82B9`; the snapshot length is
/// unchanged (746878 bytes).
///
/// Repinned (2026-12-08, the defense reserve by strategy and threat —
/// `taskdefensereserve.cpp:184-264,301-418`): `TaskDefenseReserve::BeginTurn` now
/// schedules its turn-end pass like the oracle (`:295-299`), so `EndTurn` —
/// `MaintainDefences` and the eight `PlanDefenses` calls — runs every AI turn and
/// creates the short-lived `TaskObtainUnits` of the planned reserve units. **No unit
/// changed** (`state_checksum` and `replay_digest_crc` stay, snapshot length
/// 746878); the AI state digest does — `0x82B9` → `0x29F1`.
///
/// Repinned (2026-12-16, radar need marking — `EvaluateNeedForRadar`/
/// `FindSiteForRadar`, `taskmanagebuildings.cpp:1664-1725,2627-2668`): the old
/// simplification built a RADAR whenever the team had none and enough mission time
/// (`ai/tasks/build/assistants.rs`); the oracle creates it only when an armed
/// building is not covered by a radar. This scenario has no armed stationary
/// building, so the `TaskCreateBuilding(RADAR)` plan leaves the task list.
/// `state_checksum` and `replay_digest_crc` are unchanged (no unit moved or
/// changed its orders); only the AI state digest moves — `0x29F1` → `0x9ED7`.
/// Repinned (2026-12-16, construction-map spacing — `MarkMiningAreas`/
/// `MarkBuildingAreas`, `taskmanagebuildings.cpp:162-259`): the site search now
/// accepts only a cell the marking left below `AREA_FREE` (`EvaluateSite`, `:850`).
/// The first mine anchor moves from the free cell (9,10) to the reserved cell (9,9)
/// (the deposits at (10,9)/(11,9) reserve their 2×2 cells); the PowerGenerator plan
/// follows the mine's blocked cross to (8,10). `0xAD96/0xE9CA/0x9ED7` →
/// `0x5D62/0x9A54/0xA229`.
///
/// Repinned (2026-12-17, site access reservation — `ClearPathways`,
/// `LimitBlockSize`/`ClearBlocks`, the `IsSafeSite` ring walk and the mine 2×2
/// gate): the completed `FindSite` contract rejects enclosed sites and reserves
/// `AREA_PATHWAY` exits, and the scenario base now carries the fuel cell a real
/// starting area has (the mine gate requires the most-demanded resource). The
/// mine plan moves (9,9) → (10,9) (its 2×2 footprint includes the fuel cell at
/// (10,10)) and the PowerGenerator follows to (9,10); the constructor's route and
/// the AI state digest change with it. `0x5D62/0x9A54/0xA229` →
/// `0x3A4C/0x6E4A/0xFF91`.
///
/// Repinned (2026-12-19, acceleration thresholds raised — owner decision,
/// `docs/analysis/construction-acceleration.md` §5): the AI starts at 1× unless
/// the complex holds a real surplus (stock `> 200` / profit `>= 20`), and the
/// oracle's unconditional 2× triggers (a mining station, a factory complex above
/// `100` raw) are removed. The 500-raw scenario base no longer accelerates its
/// mine/plant construction, so the builder route, the factory timeline, the
/// packet 45 checksum, the replay digest and the AI state digest all move:
/// `0x3A4C/0x6E4A/0xFF91` → `0xA52F/0x9A38/0xB2F6`. The scenario remains
/// deterministic (the two-run check stays green).
///
/// Repinned (2026-12-19, builder assignment — `obtain_units.rs` one-shot search,
/// `TaskCreateBuilding` non-transferable builder slot; `docs/analysis/
/// defense-order-pipeline.md` §2): the builder no longer re-steals a committed
/// builder on every end turn, so the construction order changes and the replay
/// digest moves with the simulation. Triage: packet 45 `state_checksum` stays
/// `0xA52F` (same units at the pin round); `0x6DF9/0x39FC` is the replay/snapshot
/// of the corrected builder schedule.
const STRATEGY_CRCS: (u16, u16, u16) = (0xA52F, 0x6DF9, 0x39FC);
/// Pinned digests of the production scenario (A.3: base + first buildings, 12
/// rounds).
///
/// Repinned after the AI construction fix (2026-11-24): a finished building now
/// reaches `TaskManageBuildings::units` (`TaskCreateBuilding::Finish` →
/// `AddUnit`, `taskcreatebuilding.cpp:326`) and the manager registers the
/// started base, so `PlanNextBuildJob` plans the light plant in this scenario.
/// The packet 45 `state_checksum` and the replay digest do not change (the units
/// themselves are the same); only the snapshot digest differs — it carries the
/// AI task list.
///
/// Repinned again (2026-11-27, movement tempo): the AI builders/data walk at the
/// visual pace, so their positions in the snapshot differ; `state_checksum` and the
/// replay digest are still unchanged (no unit was destroyed or gained a shot).
///
/// Repinned (2026-12-08, connected build sites — see [`STRATEGY_CRCS`]): the
/// mining station moves (8,10) → (9,10) — the richer 4×4 survey — and the
/// constructor (7,11) → (8,11); the Radar/PowerGenerator/LightVehiclePlant plans
/// follow it ((8,9)/(7,10)/(10,10) → (8,10)/(8,9)/(9,8)). `0x7682/0x0404/0xDE5E`
/// → `0x4918/0x5536/0x1271` (snapshot length 746689 unchanged).
///
/// Repinned (2026-12-08, the defense reserve by strategy and threat — see
/// [`STRATEGY_CRCS`]): the AI state digest only — `0x1271` → `0xF59A`. The base,
/// the buildings and the builders do not move (`state_checksum` and
/// `replay_digest_crc` stay, snapshot length 746689).
///
/// Repinned (2026-12-16, radar need marking — see [`STRATEGY_CRCS`]): the
/// uncovered armed building condition is empty here too, so the old RADAR plan
/// leaves the task list; `state_checksum`/`replay_digest_crc` stay and the AI
/// state digest moves `0xF59A` → `0x8B7E`.
/// Repinned (2026-12-16, construction-map spacing — see [`STRATEGY_CRCS`]): the first
/// mine plan moves (9,10) → (9,9), PowerGenerator (8,9) → (8,10), LightVehiclePlant
/// (9,8) → (8,11), and the HeavyVehiclePlant appears at (7,8); every site is an anchor
/// on the oracle's reserved deposit cells or blocked cross (`marker < AREA_FREE`).
/// `0x4918/0x5536/0x8B7E` → `0x8F04/0xF473/0xE386`.
///
/// Repinned (2026-12-17, site access reservation — see [`STRATEGY_CRCS`]): the
/// mine is built at (10,9) with the multi-resource footprint (raw/fuel), the
/// PowerGenerator plan is (9,10) and the LightVehiclePlant plan (9,11); the
/// 12-round snapshot therefore completes the mine on the new anchor and the
/// constructor route moves. `0x8F04/0xF473/0xE386` →
/// `0xE04B/0x4E66/0xEBA4`.
///
/// Repinned (2026-12-19, construction acceleration — the fetch at the chosen
/// rate, `docs/analysis/construction-acceleration.md` §3.3): the unit
/// simulation is unchanged (`state_checksum` `0xE04B` and `replay_digest_crc`
/// `0x4E66` stay; the mine completes on the same turn). The AI state digest
/// moves `0xEBA4` → `0x302A`: at the pin round the LightVehiclePlant plan
/// (task 47) has the constructor on 12 raw from the finished mine, while its
/// 1× demand is 20. The old request passed the **missing** amount (8) to
/// `TaskGetMaterials`, whose completion test is `storage >= materials_needed`,
/// so the task dropped itself immediately; the port now passes the whole
/// demand of the chosen rate as the oracle does
/// (`TaskGetMaterials(this, *builder, resource_demand)`), so the fetch task
/// (task 50, `materials_needed = 20`) is live in the snapshot. No unit moved
/// or changed its orders.
///
/// Repinned (2026-12-19, acceleration thresholds raised — see [`STRATEGY_CRCS`]):
/// the TankHorde base's 500-raw stock no longer triggers the removed oracle
/// `> 100` factory/mine 2× cuts, so the mine and the plant/factory timeline stay
/// at 1× and the 12-round state differs:
/// `0xE04B/0x4E66/0x302A` → `0x1093/0x3C01/0xA995`.
///
/// Repinned (2026-12-19, builder assignment — see [`STRATEGY_CRCS`]): the one-shot
/// builder search changes which plan receives the constructor and when, so the
/// simulation at the pin round differs (the replay digest moves). Triage: packet 45
/// `state_checksum` stays `0x1093`; the changed construction timeline explains
/// `0x6102/0xDC56`.
const PRODUCTION_CRCS: (u16, u16, u16) = (0x1093, 0x6102, 0xDC56);
/// Pinned digests of the factory scenario (A.1/A.3: spotted enemy tank → heavy
/// plant orders a tank, 4 rounds).
///
/// Repinned after the fog-of-war fix (2026-11-25): `Access_UpdateMapStatus`
/// now runs its per-unit visibility pass (`Access_DrawUnit`, `access.cpp:691`),
/// so the enemy tank deployed at (11,13) is spotted on deployment instead of
/// only by the later `Access_UpdateVisibilityStatus`. The enemy reaches
/// `Ai_UnitSpotted` one step earlier; `state_checksum` and the replay digest are
/// unchanged, the snapshot digest (AI lists/ordering) differs.
///
/// Repinned again (2026-11-26, explosion tempo): `unit_order::EXPLOSION_FRAME_STEPS`
/// — one blast frame per five 60 Hz simulation steps instead of two (the oracle's
/// two 42 ms order ticks, `units_manager.cpp:4030`). `HITEXPLD` therefore stays
/// alive 21 steps, and `ORDER_STATE_ATTACK_PENDING` waits for it, so the shot
/// cadence (and the `moved`/`image_index` counters in the snapshot) shifts.
///
/// Repinned again (2026-11-27, movement tempo): the tanks/plant walk at the visual
/// pace, so the attacking unit and its orders are on different cells at the end of
/// the fixed round count.
///
/// Repinned (2026-12-06, owner decision): the third digest only
/// (`0xF037` → `0x43F6`). The requested cause — "builder cancel now drives back
/// per `unitinfo.cpp:4280-4286`" — was checked and does not hold here: the factory
/// constructor never builds in this scenario (it only walks), and the bisect puts
/// the change at `8c36a015` (owner item 2), not at `52688960` (3.1). Item 2 ports
/// the in-core `>120` AI turn close (`aiplayer.cpp:2845-2849`) and the
/// `TickTimer_HaveTimeToThink` reminder budget (`task_manager.cpp:290-322`,
/// `REMINDER_TICK_BUDGET`), so at the pin round the deferred `TurnEnd` queue holds
/// the same 19 tasks in a different order (`TaskObtainUnits` #20 moves from the
/// tail to the head). The queue is snapshot state; the unit state is untouched —
/// `state_checksum` and `replay_digest_crc` stay. The AI task list at the pin round
/// is the oracle composition (48 tasks: `TaskManageBuildings` with the
/// LightVehiclePlant/PowerGenerator/Depot/MiningStation plans, `TaskCreateUnit(Tank)`
/// ×4 with `TaskObtainUnits`, `TaskExplore`, `TaskSurvey`, the assistants) — see
/// `ai-port-status.md`, "2026-12-06".
///
/// Repinned (2026-12-08, connected build sites — see [`STRATEGY_CRCS`]): the
/// connected-site preference moves the *non-first* plans — the PowerGenerator plan
/// (13,13) → (15,15) and the Depot plan (11,14) → (16,14), both onto cells that
/// touch the plant complex. **The pins do not change**: the AI task digest covers
/// the task id/type/team/priority/parent/flags, not the `CreateBuilding` kind
/// fields (`ai/task_manager/digest.rs:30-41`), and in 4 rounds no planned building
/// is completed, so no unit state moves either. The scenario is a control for the
/// mining-station moves that do re-pin the others; `0x0A68/0xC68B/0x43F6` stay
/// (snapshot length 747344).
///
/// Repinned (2026-12-08, the defense reserve by strategy and threat — see
/// [`STRATEGY_CRCS`]): the AI state digest only — `0x43F6` → `0x36C8`; the task list
/// at the pin round keeps its 48 tasks and 19 deferred reminders, only the ids of the
/// reserve's short-lived requests moved. `state_checksum`/`replay_digest_crc` stay
/// (snapshot length 747344).
///
/// Unchanged (2026-12-16, radar need marking): the 4-round scenario of this
/// control never reaches the radar mission-time threshold, so its task list does
/// not carry a RADAR plan before or after the need marking.
/// Repinned (2026-12-16, construction-map spacing — see [`STRATEGY_CRCS`]): the
/// scenario's plans now sit on the marked anchors — MiningStation (11,9) (the deposit
/// reserve), LightVehiclePlant (14,15), PowerGenerator (16,15), Depot (14,17) (the
/// plant's blocked cross). The constructor's route changes with the mine anchor, so
/// the replay digest moves as well: `0x0A68/0xC68B/0x36C8` → `0x0A68/0x008D/0xDFC0`
/// (no unit completed, the packet 45 checksum is unchanged).
/// Repinned (2026-12-17, mine gate — see [`STRATEGY_CRCS`]): the base's stockpile
/// makes the mine's demanded resource gold while the scenario has no gold deposit,
/// so `IsFavorableMiningSite` refuses every mine site and the MiningStation plan
/// leaves the task list; the remaining plans stay at (14,15)/(16,15)/(14,17) and
/// the constructor's route changes. No unit completes, so the packet 45 checksum
/// stays `0x0A68`; `0x008D/0xDFC0` → `0x47C1/0x5C3E`.
/// Repinned (2026-12-18, owner builder floor — rule 5 of
/// `docs/analysis/economy-placement-rules.md`): the TankHorde base now queues the
/// owner's minimum builder pool first — one Constructor task (the base owns one)
/// and one Engineer task (the base owns none). The AI task lists and the factory's
/// production timeline move; the packet 45 checksum stays `0x0A68`:
/// `0x47C1/0x5C3E` → `0x1919/0x6CD2`.
/// Repinned (2026-12-19, builder assignment — see [`STRATEGY_CRCS`]): the AI task
/// list (obtain requests, one-shot builder search) changes the snapshot digest;
/// the unit simulation does not move (`state_checksum`/`replay_digest_crc` stay
/// `0x0A68/0x1919`): `0x6CD2` → `0x339C`.
const FACTORY_CRCS: (u16, u16, u16) = (0x0A68, 0x1919, 0x339C);
/// Pinned digests of the combat scenario (A.4: spotted facility attacked, 6
/// rounds).
///
/// Repinned after the same fix (2026-11-25): the `TRAINHAL` deployed at (11,12)
/// lies inside the base tank's scan and is spotted on deployment
/// (`Access_DrawUnit`) instead of by the explicit visibility refresh. The packet
/// 45 checksum and the replay digest are unchanged; only the snapshot digest
/// (AI task/spotted lists) differs.
///
/// Repinned again (2026-11-26) for the explosion tempo — see [`FACTORY_CRCS`]:
/// every shot's hit explosion now runs 21 steps, so the attack sequence (and the
/// effect counters in the snapshot) differ.
///
/// Unchanged by the movement tempo (2026-11-27): the scenario's attacker does not
/// reach its target within the fixed rounds, so no routed position is in the
/// digest.
///
/// Repinned (2026-11-29, Reports `Casualties`): `UnitsManager_DestroyUnit`
/// (`units_manager.cpp:2233-2272`) now counts the destroyed units in
/// `CTInfo::casualties` — the loss table of `ReportMenu::DrawCasualties`
/// (`reportmenu.cpp:732-785`). The counters are a `TeamInfo` snapshot field, so the
/// replay and state digests change once a unit dies in the scenario; the packet 45
/// checksum (`GameManager_GetUnitListChecksum`) does not cover them and stays.
///
/// Repinned (2026-12-08, connected build sites — see [`STRATEGY_CRCS`]): the delta
/// is the base construction, not the combat — the mining station moves
/// (8,10) → (9,10) with the constructor and the build site, and the Radar plan
/// follows. `0x9970/0xF074/0xA3DE` → `0x4CCC/0xC20A/0x87DC` (snapshot length
/// 747032 unchanged).
///
/// Repinned (2026-12-08, the defense reserve by strategy and threat — see
/// [`STRATEGY_CRCS`]): the AI state digest `0x87DC` → `0xDCD3`, and the snapshot grew
/// by five bytes (747032 → 747037): at this pin round the reserve's `TurnEnd`
/// reminder is still queued, and `digest_into` writes a reminder as one type byte
/// plus the four id bytes. The combat itself is unchanged (`state_checksum` and
/// `replay_digest_crc` stay).
///
/// Repinned (2026-12-16, radar need marking — see [`STRATEGY_CRCS`]): the old
/// RADAR plan leaves the task list (no armed stationary building covers/needs
/// it); the assault sequence and the unit digests do not move. The AI state
/// digest is `0xDCD3` → `0xB383`.
///
/// Repinned (2026-12-16, the attack land/sea domain switch —
/// `ai-combat-domains-oracle.md` A1/A2, `taskattack.cpp:281-289,811-937`):
/// `TaskAttack::BeginTurn` now runs `EvaluateLandAttack` and narrows
/// `access_flags` to `AIR | LAND` for the spotted land facility (its
/// `TRAINHAL` has no surviving sea composition after the surface-reach
/// filter), so `UpdateReconUnit` requests the land spotter `Scout` instead of
/// the sea `Escort` and the AI task list changes. The unit simulation does not:
/// `state_checksum` (packet 45) and `replay_digest_crc` (including the RNG
/// state) stay. Only the AI state digest moves — `0xB383` → `0x4B43`.
/// Repinned (2026-12-16, construction-map spacing — see [`STRATEGY_CRCS`]): the
/// mine plan moves (9,10) → (9,9) (the deposit reserve) and the PowerGenerator
/// follows the blocked cross to (8,10); the constructor's changed route moves the
/// packet 45 checksum and the replay digest too — `0x4CCC/0xC20A/0x4B43` →
/// `0xAFAE/0xA790/0x91D6`. The attack sequence and the spotted target are unchanged.
/// Repinned (2026-12-17, site access reservation — see [`STRATEGY_CRCS`]): the mine
/// plan moves (9,9) → (10,9) and the PowerGenerator to (9,10); the constructor's
/// route moves the packet 45 checksum and the replay digest, and the AI state
/// digest follows the plan. `0xAFAE/0xA790/0x91D6` → `0xC14B/0x61A2/0xD690`.
/// Repinned (2026-12-19, acceleration thresholds raised — see [`STRATEGY_CRCS`]):
/// the base's 500-raw stock no longer gets the removed oracle 2× factory/mine
/// triggers, so the construction timeline the combat scenario embeds moves all
/// three digests: `0xC14B/0x61A2/0xD690` → `0x5E28/0x607F/0x9FA5`.
/// Repinned (2026-12-19, builder assignment — see [`STRATEGY_CRCS`]): only the AI
/// state digest moves again (`state_checksum`/`replay_digest_crc` stay
/// `0x5E28/0x607F`): `0x9FA5` → `0x0DA6`.
const COMBAT_CRCS: (u16, u16, u16) = (0x5E28, 0x607F, 0x0DA6);
/// Pinned digests of the research scenario (A.5: upgrades + powered centre, 4
/// rounds).
///
/// Repinned after the `UnitsManager_SetInitialMining` port (`spawn_unit` now
/// pre-allocates every mine, so the scenario's mine contributes its fuel
/// production from the first turn); the `state_checksum` is unchanged because
/// packet 45 does not carry the mining counters.
///
/// Repinned again (2026-11-27, movement tempo): a routed unit is on a different
/// cell after the fixed rounds; the replay and snapshot digests carry the position.
///
/// Not repinned (2026-12-08, connected build sites): the scenario's mine is
/// pre-placed by `add_research_lab`, so the build-site search does not run and the
/// scenario is a **control** for the re-pin of the strategy/production/combat/recon
/// rows.
///
/// Repinned (2026-12-08, the defense reserve by strategy and threat — see
/// [`STRATEGY_CRCS`]): the AI state digest only — `0x718D` → `0x9E7F`; the research
/// counters, the gold and the units do not move (`state_checksum` and
/// `replay_digest_crc` stay, snapshot length 747256).
///
/// Repinned (2026-12-16, radar need marking — see [`STRATEGY_CRCS`]): the old
/// RADAR plan leaves the task list; `state_checksum`/`replay_digest_crc` stay and
/// the AI state digest moves `0x9E7F` → `0x0E9A`.
/// Repinned (2026-12-17, site access reservation — see [`STRATEGY_CRCS`]): the
/// base's fuel cell and the completed `FindSite` contract change the planned
/// LVP/Habitat/HeavyVehiclePlant sites to (13,12)/(15,12)/(17,16); the pre-placed
/// research mine stays at (14,14). The packet 45 checksum stays `0x3936`;
/// `0xE7DE/0x0E9A` → `0xCC98/0x652C`.
/// Repinned (2026-12-19, builder assignment — see [`STRATEGY_CRCS`]): only the AI
/// state digest moves (`state_checksum`/`replay_digest_crc` stay
/// `0x3936/0xCC98`): `0x652C` → `0x4A09`.
const RESEARCH_CRCS: (u16, u16, u16) = (0x3936, 0xCC98, 0x4A09);
/// Pinned digests of the reconnaissance scenario (A.6: scout exploring, 8
/// rounds).
///
/// Repinned (2026-11-27, movement tempo): the scout walks at the visual pace, so
/// it covers fewer cells in the fixed rounds and its position/path (and the AI
/// task state that follows it) are part of the digest.
///
/// Repinned again (2026-11-27, pixel movement): `UnitInfo::Move` advances `x/y` by
/// 4-5 pixels per pass and recomputes `grid` when the pixel crosses the cell
/// border, so at the fixed round boundaries the scout has a different `grid`
/// (half a cell earlier), `moved` and `in_transit` — all snapshot fields carried by
/// the packet-45 checksum and the state digest. The replay digest follows the same
/// position.
///
/// Repinned (2026-12-08, connected build sites — see [`STRATEGY_CRCS`]): the mining
/// station moves (10,12) → (11,9) with the constructor and the build site, and the
/// Radar/PowerGenerator plans follow. The scout is one budget window behind at the
/// round edge ((4,4) → (5,5)): the changed base plan shifts when the computer
/// closes its turn. The builder's route is one step shorter, so the snapshot is
/// 746926 → 746924 bytes. `0xC4CB/0xBC19/0x0784` → `0x3806/0x28CD/0xE20F`.
///
/// Repinned (2026-12-08, the defense reserve by strategy and threat — see
/// [`STRATEGY_CRCS`]): the AI state digest only — `0xE20F` → `0x9F54`; the scout's
/// route, its cells and the explorer task do not move (`state_checksum` and
/// `replay_digest_crc` stay, snapshot length 746924).
///
/// Repinned (2026-12-16, radar need marking — see [`STRATEGY_CRCS`]): the old
/// RADAR plan leaves the task list; the scout's route and cells do not move
/// (`state_checksum`/`replay_digest_crc` stay), the AI state digest moves
/// `0x9F54` → `0x0B78`.
/// Repinned (2026-12-16, construction-map spacing — see [`STRATEGY_CRCS`]): the first
/// mine plan moves (11,9) → (12,10) (the deposit reserve) and the PowerGenerator to
/// the blocked cross (11,11); the constructor's shorter route moves the scout's
/// budget edge, the packet 45 checksum and the replay digest —
/// `0x3806/0x28CD/0x0B78` → `0x2301/0x1088/0xF498`.
/// Repinned (2026-12-17, site access reservation — see [`STRATEGY_CRCS`]): the mine
/// plan moves to (11,12) (the fuel reserve shared with the raw deposits; the
/// scout's route crosses the (11,11) footprint) and the PowerGenerator to (10,12);
/// the scout's budget edge moves the packet 45 checksum and the replay digest too —
/// `0x2301/0x1088/0xF498` → `0xC61F/0xFE71/0x9B35`.
/// Repinned (2026-12-19, acceleration thresholds raised — see [`STRATEGY_CRCS`]):
/// the 500-raw base no longer accelerates its mine/plant construction, which
/// shifts the scout's budget edge and the embedded AI task state:
/// `0xC61F/0xFE71/0x9B35` → `0x1BE3/0x6CC1/0x7096`.
/// Repinned (2026-12-19, builder assignment — see [`STRATEGY_CRCS`]): only the AI
/// state digest moves (`state_checksum`/`replay_digest_crc` stay
/// `0x1BE3/0x6CC1`): `0x7096` → `0x8061`.
const RECON_CRCS: (u16, u16, u16) = (0x1BE3, 0x6CC1, 0x8061);

/// A.2: clan `AyersHand` resolves to `Missiles`; the base plays six rounds.
fn strategy_scenario() -> GameUniverse {
    let mut state = ai_state(land_map(40), TeamClan::AyersHand, Opponent::Average);
    red_base(&mut state, Point::new(8, 8), 500);
    green_base(&mut state, Point::new(32, 32));

    let (_, _over) = play_rounds(&mut state, 6, ROUND_TICKS);
    state
}

/// A.3: a bare TankHorde base builds its first buildings; 12 rounds.
fn production_scenario() -> GameUniverse {
    let mut state = strategy_state(AiStrategy::TankHorde, Opponent::Average);
    red_base(&mut state, Point::new(8, 8), 500);
    green_base(&mut state, Point::new(32, 32));

    let (_, _over) = play_rounds(&mut state, 12, ROUND_TICKS);
    state
}

/// A.1/A.3: a heavy plant with a stockpile builds a tank because an enemy tank
/// is spotted; 4 rounds.
fn factory_scenario() -> GameUniverse {
    let mut state = strategy_state(AiStrategy::TankHorde, Opponent::Average);
    let red = red_base(&mut state, Point::new(8, 8), 500);
    green_base(&mut state, Point::new(32, 32));

    spawn(
        &mut state,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(11, 13),
    );
    add_vehicle_plant(&mut state, Point::new(16, 16));

    sentry(&mut state, red.tank);
    refresh_visibility(&mut state);

    let (_, _over) = play_rounds(&mut state, 4, ROUND_TICKS);
    state
}

/// A.4: the base tank spots a key facility and the attack runs; 6 rounds.
fn combat_scenario() -> GameUniverse {
    let mut state = strategy_state(AiStrategy::TankHorde, Opponent::Average);
    let red = red_base(&mut state, Point::new(8, 8), 500);

    spawn(
        &mut state,
        UnitType::TrainingHall,
        TeamId::GREEN,
        Point::new(11, 12),
    );
    spawn(
        &mut state,
        UnitType::Tank,
        TeamId::GREEN,
        Point::new(36, 36),
    );

    sentry(&mut state, red.tank);
    refresh_visibility(&mut state);

    let (_, _over) = play_rounds(&mut state, 6, ROUND_TICKS);
    state
}

/// A.5: the base buys tank upgrades and the powered centre gets the fastest
/// topic; 4 rounds.
fn research_scenario() -> GameUniverse {
    let mut state = strategy_state(AiStrategy::TankHorde, Opponent::Average);
    let red = red_base(&mut state, Point::new(8, 8), 800);
    green_base(&mut state, Point::new(32, 32));

    {
        let unit = state.unit_mut(red.constructor).expect("constructor");
        unit.orders = UnitOrder::Build;
        unit.state = UnitOrderState::BuildInProgress;
        unit.build_list = vec![UnitType::Tank];
    }

    add_research_lab(&mut state, Point::new(14, 14));

    let (_, _over) = play_rounds(&mut state, 4, ROUND_TICKS);
    state
}

/// A.6: the scout explores the map; 8 rounds.
fn recon_scenario() -> GameUniverse {
    let mut state = strategy_state(AiStrategy::CombinedArms, Opponent::Average);
    red_base(&mut state, Point::new(10, 10), 500);
    green_base(&mut state, Point::new(30, 30));
    spawn(&mut state, UnitType::Scout, TeamId::RED, Point::new(12, 12));

    let (_, _over) = play_rounds(&mut state, 8, ROUND_TICKS);
    state
}

/// Runs the scenario twice and asserts the bit-identical state plus the pinned
/// digests.
fn assert_deterministic(
    name: &str,
    run: fn() -> GameUniverse,
    pinned: (u16, u16, u16),
) -> GameUniverse {
    let first = run();
    let second = run();

    assert_eq!(
        first.snapshot().snapshot_bytes(),
        second.snapshot().snapshot_bytes(),
        "{name}: two identical runs must produce the same snapshot"
    );
    assert_eq!(
        crcs(&first),
        crcs(&second),
        "{name}: packet 45 / replay digest / state digest must match"
    );
    let actual = crcs(&first);
    assert_eq!(
        actual, pinned,
        "{name}: pinned CRC changed; update the table in ai-port-status.md (actual {actual:?})"
    );

    first
}

#[test]
fn strategy_scenario_is_deterministic_and_pinned() {
    let state = assert_deterministic("strategy", strategy_scenario, STRATEGY_CRCS);
    assert_eq!(
        state.snapshot().ai().players[TeamId::RED.0 as usize].strategy,
        AiStrategy::Missiles
    );
}

#[test]
fn production_scenario_is_deterministic_and_pinned() {
    let state = assert_deterministic("production", production_scenario, PRODUCTION_CRCS);
    let snapshot = state.snapshot();
    let building = snapshot.unit_ids_in_order().into_iter().find_map(|id| {
        let unit = snapshot.unit(id)?;

        (unit.team == TeamId::RED
            && unit.unit_type == UnitType::Constructor
            && unit.orders == UnitOrder::Build
            && unit.build_list.contains(&UnitType::MiningStation))
        .then_some(unit.build_rate)
    });
    assert_eq!(
        building,
        Some(1),
        "the first mine is under construction at the normal 1x rate after the raised thresholds"
    );
}

#[test]
fn factory_scenario_is_deterministic_and_pinned() {
    let state = assert_deterministic("factory", factory_scenario, FACTORY_CRCS);
    let requested = factory_unit_requests(&state, TeamId::RED, UnitType::HeavyVehiclePlant);
    assert!(
        requested.contains(&UnitType::Tank),
        "the factory scenario must keep its tank order, requests: {requested:?}"
    );
}

#[test]
fn combat_scenario_is_deterministic_and_pinned() {
    let state = assert_deterministic("combat", combat_scenario, COMBAT_CRCS);
    assert!(
        state.snapshot().ai().players[TeamId::RED.0 as usize]
            .spotted_units
            .len()
            <= 2
    );
}

#[test]
fn research_scenario_is_deterministic_and_pinned() {
    let state = assert_deterministic("research", research_scenario, RESEARCH_CRCS);
    assert!(
        state.snapshot().teams()[TeamId::RED.0 as usize].stats_gold_spent_on_upgrades > 0,
        "the research scenario must have bought upgrades"
    );
}

#[test]
fn recon_scenario_is_deterministic_and_pinned() {
    let state = assert_deterministic("recon", recon_scenario, RECON_CRCS);
    assert!(count_units(&state, TeamId::RED, UnitType::Scout) == 1);
}

/// The scenarios cover different mechanics and must not collapse to the same
/// digest (a sanity check on the CRC table: six distinct rows).
#[test]
fn the_six_scenarios_have_distinct_digests() {
    // One scenario at a time: a `GameUniverse` is large, six on one test-thread
    // stack overflow it.
    let scenarios: [(&str, fn() -> GameUniverse); 6] = [
        ("strategy", strategy_scenario),
        ("production", production_scenario),
        ("factory", factory_scenario),
        ("combat", combat_scenario),
        ("research", research_scenario),
        ("recon", recon_scenario),
    ];

    let mut seen: Vec<(&str, u16)> = Vec::new();
    for (name, run) in scenarios {
        let state = run();
        let (_, replay, _) = crcs(&state);
        drop(state);

        for (other_name, other_replay) in seen.iter() {
            assert_ne!(
                replay, *other_replay,
                "{name} and {other_name} produced the same replay digest"
            );
        }
        seen.push((name, replay));
    }
}

/// A run resumed from a clone continues bit-identically to an uninterrupted
/// run: no AI state lives outside `GameUniverse`.
#[test]
fn a_cloned_run_continues_bit_identically() {
    let mut interrupted = production_scenario_setup();
    let (_, over) = play_rounds(&mut interrupted, 4, ROUND_TICKS);
    assert!(!over);

    let mut resumed = interrupted.clone();

    let (_, over) = play_rounds(&mut interrupted, 8, ROUND_TICKS);
    assert!(!over);
    let (_, over) = play_rounds(&mut resumed, 8, ROUND_TICKS);
    assert!(!over);

    assert_eq!(
        interrupted.snapshot().snapshot_bytes(),
        resumed.snapshot().snapshot_bytes()
    );
    assert_eq!(crcs(&interrupted), crcs(&resumed));
}

/// The production scenario's opening position (shared by the resume test).
fn production_scenario_setup() -> GameUniverse {
    let mut state = strategy_state(AiStrategy::TankHorde, Opponent::Average);
    red_base(&mut state, Point::new(8, 8), 500);
    green_base(&mut state, Point::new(32, 32));
    state
}
