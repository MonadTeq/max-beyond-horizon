//! Game state and the tick loop — C++ `GameManager_*` / `UnitsManager_*`.
//!
//! Oracle: `origins/max-cpp-port/src/units_manager.cpp` (`UnitsManager_ProcessOrders`,
//! `UnitsManager_DeployUnit`, `UnitsManager_RemoveUnitFromUnitLists`,
//! `UnitsManager_EndAttack`), `game_manager.cpp` (`GameManager_ProcessTick`,
//! `GameManager_ManageEconomy`, `GameManager_UpdateScoreGraph`,
//! `GameManager_TeamTurnFinish`, `GameManager_AreTeamsFinishedTurn`),
//! `unitinfo.cpp` (`UnitInfo::AddToDrawList`, `UpdateProduction`).
//! Phase order — DESIGN.md §5.1-§5.3, `docs/state-model.md` §3.
//!
//! # What is here and what is not
//!
//! P4 covers the **order machine and the turn loop**: five unit lists,
//! `ProcessOrders` in fixed order, end of turn (economy, score
//! graph, team switching), barriers as network facts and the canonical state
//! digest for determinism tests.
//!
//! P5 connects combat (`combat`), passability (`access`) and paths
//! (`pathfinding`): `ProcessOrders` calls `AssessAttacks` for delayed
//! reactions, `PendingAirGroupLeader` — `Access_ProcessNewGroupOrder`, the tick —
//! synchronous `PollResults`; `MapHash` and `DelayedAttackTargets` enter the
//! state.
//!
//! P6 connects the AI (`crate::ai`): `Ai_ClearTasksPendingFlags` in
//! `ProcessOrders`, `Ai_CheckReactions`/`Ai_CheckEndTurn` in the tick, scan
//! coverage (`Access_UpdateMapStatus`) and `Ai_RemoveUnit` on
//! unit spawn/movement/destruction. The AI state — `GameState.ai` —
//! enters the canonical state digest.
//!
//! # Map and unit creation
//!
//! * `GameManager_InitMap`/map generation (`CreateMap`) — in `setup.rs` (P2,
//!   `generate_map`/`derive_surface_map`); the result goes into [`GameState::map`].
//! * `GameManager_InitUnitsAndGameState`/`CreateUnits` — the starting unit
//!   layout; in P4 it is performed by the caller layer via [`GameState::spawn_unit`]
//!   (a port of `UnitsManager_DeployUnit` in the P4 scope). Automatic placement by
//!   `TeamMissionSupplies` requires the flag table of the 93 unit types
//!   (`units.json`, `ResourceManager_InitUnits` — P3 data) and mission
//!   rules (P7), so it is not ported yet.
//!
//! # Divergences from the C++ port (intentional)
//!
//! 1. Commands are applied at the start of the tick from the [`CommandQueue`] (DESIGN
//!    §5.1, step 1) — in C++ this is done by `Remote_Synchronize()` /
//!    `Remote_ProcessNetPackets()` at the same points of the loop; the network itself is moved to
//!    `max_net`.
//! 2. Time budgets (`TickTimer_*`, `ExecuteReminders` limits) are not ported
//!    (DESIGN §5.1, risk 4): the queue is processed fully.
//! 3. In C++ `UnitsManager_ProcessOrder` may move a unit through several cells in
//!    one tick (loop `while (state == IN_TRANSITION && !visible)`); in the port the
//!    movement budget walks a fixed number of **pixels** per tick
//!    (`MOVEMENT_CELLS_PER_SECOND` cells per second), so a pass never crosses more
//!    than one cell. `velocity` (the oracle's acceleration to `max_velocity`) is
//!    replaced by that constant pace; the pixels themselves and `moved`/`grid` keep
//!    the C++ meaning (`unit_order::unit_move`, `unit_order::air_path_execute`).
//! 4. `UnitInfo::x/y` are pixel coordinates. They are simulation fields: `AirPath`
//!    steps pixel by pixel, `Access_IsWithinAttackRange` checks the line of fire, and
//!    spawn/movement derive them from the cell (`x = grid*64 + 32`, +31 for buildings).
//!
//! # Unit presentation (F5.3/B)
//!
//! C++ `UnitInfo` fields not participating in the simulation (shadow, sprite bounds,
//! brightness, sound, turret offsets/frames, cursor, bobbing) are moved to
//! [`UnitPresentation`] and stored in `GameState` as a parallel table
//! `presentations` next to the `units` slots. The V70 bytes did not change:
//! `save.rs` writes both objects in the original order.

use crate::classification::Footprint;
use crate::enums::{
    unit_flags, GameStateType, PlayMode, ResearchTopic, Surface, UnitOrder, UnitOrderState,
    UnitType, VictoryType, RESEARCH_TOPIC_COUNT,
};
use crate::events::CommandQueue;
use crate::geo::Point;
use crate::hash::{MapHash, UnitHash, HASH_UNIT_HASH_SIZE};
use crate::input::Command;
use crate::map::Map;
use crate::pathfinding::PathRequest;
use crate::rng::Randomizer;
use crate::team::{Complex, TeamId, TeamInfo, TeamKind, TeamUnits, SCORE_GRAPH_LEN};
use crate::tracy_zone;
use crate::unit::{UnitId, UnitInfo, UnitListKind, UnitPath, UnitPresentation};
use crate::unit_order;
use crate::unit_values::{
    ATTRIB_AGENT_ADJUST, ATTRIB_AMMO, ATTRIB_ATTACK, ATTRIB_HITS, ATTRIB_MOVE_AND_FIRE,
    ATTRIB_RANGE, ATTRIB_ROUNDS, ATTRIB_SPEED, ATTRIB_STORAGE, ATTRIB_TURNS,
};
use crate::victory::{
    cargo_gold_consumption_rate, cargo_raw_consumption_rate, cargo_type_of, CargoType,
};
mod construct;
mod digest;
mod economy;
mod groups;
mod movement;
mod orders;
mod spawn;
mod turn;
mod turn_orders;
mod types;
mod units;

pub(crate) use self::digest::state_complex_pull;
pub use self::groups::ground_draw_layer;
pub use self::types::CombatNotice;
pub use self::types::CombatNoticeKind;
pub use self::types::LiveAttack;
pub use self::types::OrderData;
pub use self::types::SabotageFailureReport;
pub use self::types::SabotageReport;
pub use self::types::UnitSound;
pub use self::types::UnitSoundKind;

/// `PLAYER_TEAM_MAX`: four playing teams (`RED..GRAY`) + `ALIEN`.
pub const PLAYER_TEAM_MAX: u8 = 5;
/// Number of playing teams without `ALIEN` (`PLAYER_TEAM_MAX - 1`).
pub const PLAYER_TEAM_COUNT: usize = PLAYER_TEAM_MAX as usize - 1;
/// Array size of `TeamInfo`/`TeamUnits` (including `ALIEN`).
pub const TEAM_SLOTS: usize = PLAYER_TEAM_MAX as usize;
/// `GFX_MAP_TILE_SIZE` — the cell side in pixels.
pub const GFX_MAP_TILE_SIZE: i32 = 64;
/// Initial `UnitsManager_UnitIdCounter` value (state-model §7.8, DESIGN risk 9).
pub const INITIAL_UNIT_ID_COUNTER: u32 = (PLAYER_TEAM_MAX as u32) << 13;

/// Visual pace of the simulation's unit movement, in cells per second.
///
/// The oracle moves `UnitInfo::x/y` only a few pixels per tick (`UnitInfo::Move`,
/// `unitinfo.cpp:1742`: `velocity` pixels, up to `max_velocity` 8) and the drawing
/// reads the same state, so a shot, an intercept or a death always happens on the
/// pixel the sprite is drawn on. The port therefore walks **pixels**, too: every
/// order pass advances a routed unit by the whole pixels of this per-tick movement
/// budget (ground: along `DIRECTION_OFFSETS[angle]`; air: along the straight
/// segment of `AirPath`), at four cells per second of a 60 Hz step.
pub const MOVEMENT_CELLS_PER_SECOND: u32 = 4;

/// Ticks per second of the fixed simulation step (the original's 60 Hz frame,
/// `GameManager_ProcessTick`, `game_manager.cpp:5144`).
pub const SIMULATION_TICKS_PER_SECOND: u32 = 60;

/// Fixed point of the movement budget: one fifteenth of a pixel.
///
/// [`MOVEMENT_CELLS_PER_SECOND`] cells/s at [`SIMULATION_TICKS_PER_SECOND`] is
/// `GFX_MAP_TILE_SIZE * 4 / 60` pixels per tick — not an integer. The factor 15
/// keeps the whole budget in integers (`64 * 4 * 15 / 60 = 64` units per tick,
/// `64 * 15 = 960` units per cell), so the pace is deterministic and does not
/// depend on `dt` or on the frame rate; the sub-pixel remainder of the tick
/// carries over to the next tick in [`MovementCredit::credit`].
pub const DRAIN_UNITS_PER_PIXEL: i64 = 15;

/// Movement budget granted to one routed unit per tick, in
/// [`DRAIN_UNITS_PER_PIXEL`] units: four cells per second of a 60 Hz step is
/// `4.27` pixels.
pub const DRAIN_UNITS_PER_TICK: i64 =
    GFX_MAP_TILE_SIZE as i64 * MOVEMENT_CELLS_PER_SECOND as i64 * DRAIN_UNITS_PER_PIXEL
        / SIMULATION_TICKS_PER_SECOND as i64;

/// Largest credit a routed unit may bank, in [`DRAIN_UNITS_PER_PIXEL`] units.
///
/// Two ticks' worth of budget: the sub-pixel remainder of the pace and the whole
/// pixels a cell boundary cuts off carry over to the next tick instead of being
/// lost, so the pace stays at [`MOVEMENT_CELLS_PER_SECOND`] across the cell
/// borders. The per-pass pixel allowance is capped separately
/// ([`GameState::movement_pixel_cap`]), so a unit blocked for a long time cannot
/// bank a visible sprint: it moves at most one budget window per tick when the
/// blocker leaves.
pub const DRAIN_CREDIT_CAP: i64 = DRAIN_UNITS_PER_TICK * 2;

/// Sub-step phase of one air segment ([`MovementCredit::air`]).
///
/// The oracle flies an aircraft by whole `AirPath` steps (`AirPath::Execute`,
/// `airpath.cpp:219-244`): one step adds `m_delta_*` to `m_step_*`, i.e. advances
/// `1/max_velocity` of the segment (16 pixels of a straight cell, 8 per axis of a
/// diagonal one). Applying four steps per pass — the port's old model — is a
/// 16-pixel jump every few ticks; the budget now spreads **one step over several
/// ticks**, pixel by pixel, so the sprite moves smoothly.
///
/// The slow-motion position is the same fixed-point accumulation as the oracle's
/// `m_step_*`: [`Self::offset_x`]/[`Self::offset_y`] are the pixel displacement from
/// the segment start in 1/65536 px, advanced by a fraction of `m_delta_*` per tick.
/// The authoritative position stays `UnitInfo::x/y` (a snapshot field); a save/load
/// recovers the phase from it ([`AirCredit::new`]), so nothing of this needs to be
/// saved.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AirCredit {
    /// Segment identity — `AirPath::m_start_x/m_start_y/m_delta_x/m_delta_y`. A
    /// different one is a new segment (the speed clamp of `Paths_GetAirPath`
    /// re-requests the rest of the route) and resets the phase.
    start_x: i16,
    start_y: i16,
    delta_x: i32,
    delta_y: i32,
    /// Segment start pixel (`AirPath::m_start_*`).
    origin_x: i32,
    origin_y: i32,
    /// Pixel displacement from the origin, 1/65536 px — the port's `m_step_*`.
    offset_x: i64,
    offset_y: i64,
    /// Pixels advanced into the current path step, 1/65536 px on the dominant axis.
    progress: i64,
    /// Dominant-axis advance of one path step, 1/65536 px (`max(|m_delta_x|,
    /// |m_delta_y|)`).
    step_axis: i64,
    /// Whether the x axis advances more than y (`step_axis` is measured on it).
    dominant_x: bool,
}

impl AirCredit {
    /// Starts the phase of `path` from the current pixel of `unit`.
    pub(crate) fn new(path: &crate::unit::AirPath, unit: &UnitInfo) -> Self {
        let delta_x = i64::from(path.delta_x);
        let delta_y = i64::from(path.delta_y);
        let dominant_x = delta_x.abs() >= delta_y.abs();
        let step_axis = delta_x.abs().max(delta_y.abs()).max(1);
        let origin_x = i32::from(path.start_x);
        let origin_y = i32::from(path.start_y);
        let offset_x = (i64::from(unit.x) - i64::from(origin_x)) << 16;
        let offset_y = (i64::from(unit.y) - i64::from(origin_y)) << 16;
        // A segment picked up mid-step (a save/load): the integer pixel position is
        // authoritative, so the phase is the displacement along the dominant axis.
        let progress = {
            let offset = if dominant_x { offset_x } else { offset_y };
            let direction = if dominant_x {
                delta_x.signum()
            } else {
                delta_y.signum()
            };

            (offset * direction).rem_euclid(step_axis)
        };

        Self {
            start_x: path.start_x,
            start_y: path.start_y,
            delta_x: path.delta_x,
            delta_y: path.delta_y,
            origin_x,
            origin_y,
            offset_x,
            offset_y,
            progress,
            step_axis,
            dominant_x,
        }
    }

    /// Whether this phase belongs to `path` (the same segment).
    pub(crate) fn matches(&self, path: &crate::unit::AirPath) -> bool {
        self.start_x == path.start_x
            && self.start_y == path.start_y
            && self.delta_x == path.delta_x
            && self.delta_y == path.delta_y
    }

    /// Current sprite pixel — the oracle's `(m_step >> 16) + m_start`.
    pub(crate) fn position(&self) -> (i32, i32) {
        (
            self.origin_x + (self.offset_x >> 16) as i32,
            self.origin_y + (self.offset_y >> 16) as i32,
        )
    }

    /// Whole pixels left to the end of the segment on the dominant axis (rounded
    /// up, so a sub-pixel remainder still takes one step and lands on the end).
    pub(crate) fn remaining_pixels(&self, path: &crate::unit::AirPath) -> i32 {
        let delta = if self.dominant_x {
            i64::from(path.delta_x)
        } else {
            i64::from(path.delta_y)
        };
        let step = if self.dominant_x {
            i64::from(path.step_x)
        } else {
            i64::from(path.step_y)
        };
        let offset = if self.dominant_x {
            self.offset_x
        } else {
            self.offset_y
        };
        let remaining = (step + i64::from(path.length) * delta - offset) * delta.signum();
        let pixels = (remaining + 0xFFFF).div_euclid(0x1_0000);

        pixels.clamp(0, i64::from(i32::MAX)) as i32
    }

    /// Advances `pixels` (the clipped tick budget) and returns the new pixel and the
    /// number of whole `AirPath` steps completed by the advance.
    pub(crate) fn advance(&mut self, pixels: i32) -> (i32, i32, i32) {
        let step = i64::from(pixels) << 16;

        // `m_step_x += m_delta_x` scaled by the moved part of the step: the dominant
        // axis advances exactly `pixels`, the other one keeps the segment slope.
        self.offset_x += i64::from(self.delta_x) * step / self.step_axis;
        self.offset_y += i64::from(self.delta_y) * step / self.step_axis;
        self.progress += step;

        let mut steps = 0;
        while self.progress >= self.step_axis {
            self.progress -= self.step_axis;
            steps += 1;
        }

        let (x, y) = self.position();

        (x, y, steps)
    }

    /// Snaps the phase to the segment end (`path.step_*`) — the last pixel of the
    /// route lands exactly on the segment endpoint.
    pub(crate) fn complete_segment(&mut self, path: &crate::unit::AirPath) {
        self.offset_x = i64::from(path.step_x);
        self.offset_y = i64::from(path.step_y);
        self.progress = 0;
    }
}

/// Movement credit of one routed unit ([`GameState::movement_budget`]).
#[derive(Debug, Clone, Copy)]
pub(crate) struct MovementCredit {
    /// Movement credit in [`DRAIN_UNITS_PER_PIXEL`] units. Every pixel the order
    /// pass actually advances costs [`DRAIN_UNITS_PER_PIXEL`]; the credit is granted
    /// per tick and capped at [`DRAIN_CREDIT_CAP`]. A blocked pass advances nothing
    /// and therefore costs nothing.
    credit: i64,
    /// End cell of the route the credit belongs to. A new route (a different end)
    /// starts with a fresh credit: the movement must not inherit the debt of the
    /// previous route.
    end: (i16, i16),
    /// Sub-step phase of the air segment the unit is flying, if any.
    air: Option<AirCredit>,
}

/// The turn close of a team whose units still move — the port of the oracle's
/// `while (Access_AreTaskEventsPending()) GameManager_ProgressTurn();`
/// (`game_manager.cpp:488-490`; `:549-558` for the concurrent close).
///
/// # Why the move is paced
///
/// The port used to walk the whole remaining route inside one `end_local_turn`
/// call: fourteen cells or more between two frames. Reaction fire is resolved in
/// simulation cells, so an intercept, the shot and the death all happened where
/// the *simulation* was — several cells ahead of a sprite that walks at
/// [`MOVEMENT_CELLS_PER_SECOND`]. The movement budget ([`GameState::movement_budget`])
/// now paces the route on **every** tick — during the team's active turn as well,
/// not only while the turn closes — and the frame draws every routed unit at the
/// simulation pixel: a shot started on a cell is a shot the player sees on that
/// cell, and the next team starts only after the movement has finished.
///
/// This struct is only the turn-close marker: the team whose routes the close waits
/// for and the pass diagnostics. The credit itself belongs to the simulation-wide
/// [`GameState::movement_budget`].
///
/// # Determinism
///
/// The budget is granted per tick ([`DRAIN_UNITS_PER_TICK`], doubled by
/// `fast_movement`) and charged by the pixels a pass actually advanced — integer
/// arithmetic only. The pace is a function of the tick count, never of `dt` or of
/// the frame rate. The pixel position and the route counters (`moved`,
/// `grid`, `AirPath`) are snapshot fields; only the credit, its sub-pixel remainder
/// and the air sub-step phase are kept here.
///
/// The budget is **not** part of the snapshot/CRC: it only spaces the order passes
/// the oracle would run back to back, and a lockstep peer computes it from the same
/// tick count. Only the local team-turn machine drains
/// ([`crate::universe::GameUniverse::end_local_turn`]); a network match closes turns
/// through the barrier FSM.
#[derive(Debug, Clone)]
pub(crate) struct ClosingTurn {
    /// Team whose turn is being closed.
    pub(crate) team: TeamId,
    /// Passes the drain has run (diagnostics and tests).
    pub(crate) passes: u32,
    /// `GameManager_TurnTimerValue == 0` at the close — the local turn timer is
    /// **off** (`settings["timer"] == 0`) or has run out.
    ///
    /// One order rule reads it: `GroundPath::Execute` stops a route at a blocked
    /// cell instead of asking for a new path when the turn clock is zero
    /// (`groundpath.cpp:415-423`). The turn timer is an application fact
    /// (`LocalSetup::timer`, `LocalGame::timer_left`), not a simulation field, so
    /// the close carries it into the core. Not part of the snapshot/CRC — like the
    /// drain itself, it only shapes the movement the close performs.
    pub(crate) timer_zero: bool,
}

// ---------------------------------------------------------------------------
// Team-turn machine
// ---------------------------------------------------------------------------

/// One step of the team-turn machine — the body of the C++
/// `GameManager_TeamTurnTurnBased` (`game_manager.cpp:451`) /
/// `GameManager_TeamTurnConcurrent` (`game_manager.cpp:500`) loop.
///
/// The event says what the deterministic core did and what the application has
/// to do next (wait for input, show the hot-seat «Begin turn» window, autosave).
/// The transition itself — the round cursor, the economy, the active team, the
/// phase and the AI start — belongs to [`GameState::next_team`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnEvent {
    /// A human team's turn started (`GameManager_UpdateGui`, `TEAM_TYPE_PLAYER`):
    /// the application waits for input.
    Human(TeamId),
    /// A computer team's turn started (`Ai_BeginTurn`).
    Computer(TeamId),
    /// A computer team's turn started **without** `Ai_BeginTurn`: the slot is led by
    /// an external order source (`SlotDriver::External`), which produces the commands
    /// and closes the turn (`ai-plugin-design.md` §3.3).
    Driver(TeamId),
    /// The round is closed (`GameManager_TeamTurnFinish`); [`GameState::end_round`]
    /// has already entered the next round, so the caller asks [`GameState::next_team`]
    /// again for its first team.
    RoundClosed,
    /// The match is over: `menu_check_end_game_conditions` returned `true`, the
    /// turn counter was **not** advanced (as in C++).
    GameOver,
}

/// Who leads a team slot — the engine seam of `ai-plugin-design.md` §3.3.
///
/// The engine itself knows nothing about drivers: it only distinguishes "the port's
/// own AI runs this slot" from "the slot is led from outside through the command
/// channel", exactly as it already does for a `TeamKind::Remote` slot in a network
/// match. The runtime map lives in [`GameState::slot_drivers`].
///
/// Default for every slot is [`SlotDriver::Builtin`], so a match that never touches
/// the map is byte-for-byte the match of the previous port (gate G1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SlotDriver {
    /// The port's own AI: `Ai_BeginTurn(team)` + [`TurnEvent::Computer`].
    #[default]
    Builtin,
    /// An external order source: no `Ai_BeginTurn`, no `Ai_CheckEndTurn`; the slot
    /// reports [`TurnEvent::Driver`] and its orders arrive as `Command`s.
    External,
}

/// How the team-turn machine enters the team it starts
/// (`GameManager_TeamTurnTurnBased`, `game_manager.cpp:451-498`).
///
/// The body of the loop is the same in both cases; only the start-of-turn work
/// differs, exactly as the C++ `GAME_STATE_10_LOAD_GAME` checks do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeamTurnEntry {
    /// A round started by the game loop: `GameManager_ManageEconomy(team)` runs
    /// before `GameManager_UpdateGui` (`game_manager.cpp:462-464`), and the phase
    /// becomes `GAME_STATE_11_TURN_ACTIVE` (`:2423`, `InGame` in the port).
    RoundStart,
    /// A match resumed from a V70 save (`GAME_STATE_10_LOAD_GAME`): the economy and
    /// the build progress of this team were applied **before** the save, so they
    /// are not repeated (`game_manager.cpp:458-464`, `:2450/2468/2484`), and the
    /// loaded phase is kept (`GameManager_GameState = SaveLoadMenu_GameState`,
    /// `:2417`).
    Resumed,
}

// ---------------------------------------------------------------------------
// GameState
// ---------------------------------------------------------------------------

/// Game state — the analog of the C++ globals (`UnitsManager_*`, `GameManager_*`,
/// `UnitEvent_UnitEvents`) in one object (DESIGN §1.4 item 5).
#[derive(Debug, Clone)]
pub(crate) struct GameState {
    // --- map and teams ---
    /// The game map.
    pub(crate) map: Map,
    /// `UnitsManager_TeamInfo[PLAYER_TEAM_MAX]`.
    pub(crate) teams: [TeamInfo; TEAM_SLOTS],
    /// `CTInfo::team_units` (economy/technologies, including `ALIEN`).
    pub(crate) team_units: [TeamUnits; TEAM_SLOTS],
    /// The simulation `Randomizer` (the seed comes only from packet 13).
    pub(crate) rng: Randomizer,

    // --- units ---
    units: Vec<Option<UnitInfo>>,
    /// Unit presentation fields (F5.3/B) — parallel to the `units` slots.
    /// They do not enter the simulation/snapshot/CRC; needed by `save.rs` (byte-exact V70) and
    /// by the `max_app` renderer.
    presentations: Vec<Option<UnitPresentation>>,
    free_slots: Vec<u16>,
    unit_hash: UnitHash<u16>,
    order_data: Vec<OrderData>,
    /// Five unit lists in `UnitListKind` order (insertion order).
    lists: [Vec<UnitId>; 5],
    /// `Hash_MapHash` — cell → units (`P5`; `access.rs`/`pathfinding.rs`).
    pub(crate) map_hash: MapHash,
    /// The unit's group list (`UnitInfo::unit_list` in C++ — `UnitInfoGroup`).
    /// Parallel to the `units`/`order_data` slots.
    unit_group: Vec<Option<u32>>,
    /// Group lists (C++ `SmartList<UnitInfo> UnitInfoGroup`).
    pub(crate) groups: Vec<Option<Vec<UnitId>>>,
    /// The leader a just applied group-selection command focused — the HUD report of
    /// `Access_MultiSelect` → `GameManager_MenuUnitSelect(parent)`
    /// (`access.cpp:2249-2251`) and of the Shift+click branch
    /// (`game_manager.cpp:6323`).
    ///
    /// Not part of the snapshot/CRC (like `production_events`): the group list is
    /// the simulation state, this field only tells the owner's HUD which unit to
    /// select ([`Self::take_group_selection`]).
    pub(crate) last_group_leader: Option<UnitId>,
    /// Path request queue (`PathsManager::m_pending_requests`).
    pub(crate) path_requests: std::collections::VecDeque<PathRequest>,
    /// `UnitsManager_DelayedAttackTargets[team]` — reaction fire targets.
    pub(crate) delayed_attack_targets: [Vec<UnitId>; TEAM_SLOTS],
    /// `UnitsManager_DelayedReactionsTeam` — the team whose turn it is to check
    /// delayed reactions.
    pub(crate) delayed_reactions_team: TeamId,

    // --- phase and turn ---
    /// `GameManager_GameState`.
    pub(crate) game_state: GameStateType,
    /// `GameManager_PlayMode`.
    pub(crate) play_mode: PlayMode,
    /// `GameManager_TurnCounter`.
    pub(crate) turn_counter: i32,
    /// Deterministic round cursor: the slot of the next team to play in the
    /// current round (the `for` loop variable of
    /// `GameManager_TeamTurnTurnBased`, `game_manager.cpp:458`).
    ///
    /// It is the position of the turn machine, not a game fact: C++ keeps it in
    /// the loop variable, so it is **not** part of the snapshot/CRC.
    /// [`Self::begin_round`] resets it to `PLAYER_TEAM_RED`; [`Self::next_team`]
    /// advances it past the started team.
    pub(crate) round_team: usize,
    /// `GameManager_ActiveTurnTeam`.
    pub(crate) active_turn_team: TeamId,
    /// `GameManager_PlayerTeam` (the local player).
    pub(crate) player_team: TeamId,
    /// `GameManager_UpdateFlag` — alternation of `Ai_CheckReactions` (DESIGN risk 14).
    pub(crate) update_flag: bool,
    /// `UnitsManager_UnitIdCounter`.
    pub(crate) unit_id_counter: u32,
    /// `UnitsManager_LiveAttackCounter`.
    pub(crate) live_attack_counter: u32,
    /// `UnitsManager_OrdersPending` — someone is still moving/fighting this tick.
    pub(crate) orders_pending: bool,
    /// `UnitsManager_CombatEffectsActive`.
    pub(crate) combat_effects_active: bool,
    /// `UnitsManager_BobEffectQuota`.
    pub(crate) bob_effect_quota: i8,
    /// `UnitsManager_ResetBobState`.
    pub(crate) reset_bob_state: bool,
    /// `UnitsManager_PendingAttacks` — insertion order.
    pub(crate) pending_attacks: Vec<UnitId>,
    /// `UnitsManager_PendingAirGroupLeader`.
    pub(crate) pending_air_group_leader: Option<UnitId>,
    /// `UnitEvent_UnitEvents` (`unitevents.cpp`).
    pub(crate) unit_events: Vec<crate::events::UnitEvent>,
    /// `UnitsManager_LiveAttacks` (`live_attack` → targets).
    pub(crate) live_attacks: Vec<LiveAttack>,
    /// `UnitsManager_DelayedReactionsPending` (a flag for the network/AI).
    pub(crate) delayed_reactions_pending: bool,
    /// Events of the last production turn (`GameManager_ProgressBuildState`):
    /// what was spawned/interrupted. Not part of the digest — it is a UI/QA report.
    pub(crate) production_events: Vec<crate::production::ProductionEvent>,
    /// Events of the last research turn (`ResearchMenu_NewTurn`):
    /// completed topic levels. Not part of the digest — a UI/QA report.
    pub(crate) research_events: Vec<crate::research::ResearchEvent>,
    /// Complex power message for the top map line — C++
    /// `ProductionManager::DrawResourceMessage`/`ComposeIndustryMessage`
    /// (`production_manager.cpp:308-330/792-804`), `MESSAGE_BOX_NOTICE`.
    ///
    /// A UI/QA report, not part of the snapshot/CRC (like `production_events`).
    /// Accumulated during the production turn and taken
    /// [`Self::take_industry_message`].
    pub(crate) industry_message: Option<String>,
    /// Combat sounds per tick — `SoundManager::PlaySfx(unit, SfxType)`
    /// (`unitinfo.cpp:4725` — shot, `units_manager.cpp:3922/3929` — hit
    /// and explosion). The simulation only accumulates events; the resource/volume is chosen by
    /// the client (`max_app::sfx`, `SC_UNITS` table). Not part of the digest/CRC.
    pub(crate) unit_sounds: Vec<UnitSound>,
    /// Enemies newly spotted **by the local player's team** — the UI report of
    /// `UnitInfo::SpotByTeam` (`unitinfo.cpp:2810-2839`): when the spotting team
    /// is `GameManager_PlayerTeam`, C++ calls `RadarPing()` — the `RADRPING`
    /// sound and `GameManager_NotifyEvent(this, 0)` (`game_manager.cpp:3458`),
    /// the `MESSAGE_BOX_NOTICE` «Enemy %s in radar range.»
    ///
    /// A UI/QA report (like `unit_sounds`), **not** part of the snapshot/CRC:
    /// the client drains it into [`crate::universe::GameEvent::EnemySpotted`].
    pub(crate) spotted_reports: Vec<UnitId>,
    /// Successful captures/disables for the UI report — `UnitsManager_CaptureUnit`/
    /// `UnitsManager_DisableUnit` (`units_manager.cpp:4339-4488`), reported by
    /// `GameManager_NotifyEvent` (`game_manager.cpp:3489-3501`).
    ///
    /// A UI/QA report (like `spotted_reports`), **not** part of the snapshot/CRC:
    /// the client drains it into [`crate::universe::GameEvent::Sabotage`].
    pub(crate) sabotage_reports: Vec<SabotageReport>,
    /// Failed capture/disable attempts for the UI report — the failure branches of
    /// `UnitsManager_AttemptStealthAction` (`units_manager.cpp:4287-4332`).
    ///
    /// A UI/QA report (like `sabotage_reports`), **not** part of the snapshot/CRC:
    /// the client drains it into [`crate::universe::GameEvent::SabotageFailed`].
    pub(crate) sabotage_failures: Vec<crate::game::SabotageFailureReport>,
    /// Combat notices for the local client — `UnitInfo::AttackUnit`
    /// (`unitinfo.cpp:1594-1610`) → `GameManager_NotifyEvent(unit, 1)`
    /// (`game_manager.cpp:3473-3487`): «%s under attack!» / «%s has been
    /// destroyed!» to the victim and «Enemy %s at [x,y] destroyed.» to a client
    /// that sees the destroyed enemy.
    ///
    /// A UI/QA report (like `sabotage_reports`), **not** part of the snapshot/CRC:
    /// the client drains it into [`crate::universe::GameEvent::Combat`].
    pub(crate) combat_notices: Vec<crate::game::CombatNotice>,
    /// Reaction-fire reports for the UI voice — `UnitsManager_ReactionsToEnemy`
    /// (`units_manager.cpp:4737`/`:4914`, `V_M250`).
    ///
    /// A UI/QA report (like `combat_notices`), **not** part of the snapshot/CRC:
    /// the client drains it into [`crate::universe::GameEvent::ReactionFire`].
    pub(crate) reaction_fire_reports: Vec<UnitId>,
    /// Own submarines surfaced by an enemy `SpotByTeam` (`unitinfo.cpp:2836-2837`,
    /// `V_M201`) — a UI report, never simulation state.
    pub(crate) submarine_spotted_reports: Vec<UnitId>,
    /// The first gold income of a powered gold refinery (`unitinfo.cpp:2924-2925`,
    /// `V_M276`) — a UI report, never simulation state.
    pub(crate) gold_earned_reports: Vec<TeamId>,
    /// Own units whose ammo fell below `ATTRIB_ROUNDS` (`unitinfo.cpp:2943-2944`,
    /// `V_M270` when selected) — a UI report, never simulation state.
    pub(crate) ammo_low_reports: Vec<UnitId>,
    /// The first ecosphere point of an enemy team (`unitinfo.cpp:2933-2935`,
    /// `V_M098 + team * 2`) — a UI report, never simulation state.
    pub(crate) enemy_ecosphere_reports: Vec<TeamId>,
    /// The turn close in progress ([`ClosingTurn`]) — the incremental, drawing-paced
    /// walk of the closing team's routes. `None` when no turn is closing.
    ///
    /// Not part of the snapshot/CRC (like the presentation reports): it spaces
    /// passes of the same simulation, and a lockstep peer never starts one.
    pub(crate) closing_turn: Option<ClosingTurn>,
    /// Per-unit movement credit, in [`DRAIN_UNITS_PER_PIXEL`] units — the tick
    /// budget that paces **every** routed unit at [`MOVEMENT_CELLS_PER_SECOND`],
    /// plus the sub-step phase of an air segment.
    ///
    /// Not part of the snapshot/CRC: the pixel position (`UnitInfo::x/y`) and the
    /// route counters (`moved`, `grid`, `AirPath`) are the simulation state; this
    /// map only decides how many pixels of them one pass may advance, and both
    /// lockstep peers compute it from the same tick count in integer arithmetic.
    pub(crate) movement_budget: std::collections::BTreeMap<UnitId, MovementCredit>,
    /// `GameManager_FastMovement` ("Double Unit Steps", `game_manager.cpp:224`) —
    /// the movement budget doubles, so every routed unit walks twice as fast. The
    /// simulation result is unchanged, so the setting is not part of the
    /// snapshot/CRC.
    pub(crate) fast_movement: bool,
    /// `UnitsManager_TeamInfo[*].finished_turn` is duplicated in `teams`; here —
    /// barrier counters so that the state is self-contained.
    pub(crate) turn_indices: [u8; TEAM_SLOTS],
    /// `Remote_NextTurnIndices` (packet 45).
    pub(crate) next_turn_indices: [u8; TEAM_SLOTS],
    /// `Remote_TeamDataCrc16` (packet 45).
    pub(crate) team_data_crc16: [u16; TEAM_SLOTS],
    /// `Remote_FrameSyncCounter` (packet 00).
    pub(crate) frame_sync_counter: [u8; TEAM_SLOTS],
    /// `Remote_FrameSyncCounter2values` (packet 01).
    pub(crate) frame_sync_counter2: [u8; TEAM_SLOTS],
    /// `Remote_StateSyncIndices` (packet 54) — the index of the last **full**
    /// (`is_last`) team state, which completes the 54 barrier.
    pub(crate) state_sync_indices: [u8; TEAM_SLOTS],
    /// `Remote_StateSyncReceivingIndices` (packet 54) — the index of the chunk
    /// currently being received (resets `state_sync_unit_ids` on index change).
    pub(crate) state_sync_receiving_indices: [u8; TEAM_SLOTS],
    /// `Remote_StateSyncUnitIds` (packet 54) — ids of units sent by the owner
    /// in the current round; `Remote_RemoveExtraUnits` removes extras by them.
    pub(crate) state_sync_unit_ids: [Vec<UnitId>; TEAM_SLOTS],
    /// In-game chat (packet 18) — pure data for the UI/logs, does not affect the sim.
    pub(crate) chat_log: Vec<(TeamId, String)>,
    /// Mission supplies per team (packet 12) — setup input data.
    pub(crate) mission_supplies: [Option<crate::input::Packet12MissionSupply>; TEAM_SLOTS],
    /// `UnitsManager_Units[team]` cache — the unit for which a delayed reaction
    /// fired in this pass (`UnitsManager_PursueEnemy`).
    pub(crate) units_active: [Option<UnitId>; TEAM_SLOTS],
    /// Network mode flag (`Remote_IsNetworkGame`).
    ///
    /// `max_core` runs a **lockstep simulation** (DESIGN §1.1/§5.1), so
    /// by default `true`: this enables the network branches of the C++ code (one path
    /// step per tick, `finished_turn` checks, packet application at the start of
    /// the tick).
    pub(crate) network_game: bool,
    /// The `effects` setting (`ResourceManager_GetSettings()->"effects"`).
    ///
    /// In the simulation it affects only the `moved` counter in `ORDER_BUILD`
    /// (`UnitsManager_ProcessOrderBuild`); UI animations are not ported.
    pub(crate) settings_effects: bool,
    /// The `disable_fire` setting — disable reaction fire (DESIGN §6.5).
    pub(crate) disable_fire: bool,
    /// The `GameManager_RealTime` setting (`paths.cpp:Paths_CalculateStep`):
    /// when true, a path step does not spend `speed`.
    pub(crate) real_time: bool,
    /// The `enemy_halt` setting ("Halt movement when enemy is detected").
    ///
    /// `Access_UpdateMapStatus` (`access.cpp:827-868`), on detecting an enemy in
    /// the scan radius, queues `UnitEventEmergencyStop` for the unit (or its
    /// group) if it has an active order. The setting is read from
    /// `settings` on every step, so in C++ it is not part of the game
    /// state; here it is a `GameState` field so that the simulation is self-contained.
    /// `App` writes it from `Preferences` at game start/load.
    ///
    /// Defaults to `false`: the pure core (unit tests) keeps the previous
    /// behavior; the application sets the value from settings (`settings.cpp`:
    /// `enemy_halt = 1`).
    pub(crate) enemy_halt: bool,
    /// Input command queue (DESIGN §5.1 step 1).
    pub(crate) commands: CommandQueue,
    /// Who leads each slot (`ai-plugin-design.md` §3.3, `SlotDriver`) — the only
    /// engine seam of the modular-AI architecture.
    ///
    /// **Not part of the snapshot/CRC**, like [`Self::commands`]: it is the entry
    /// configuration of the match, not simulation state. Every slot defaults to
    /// [`SlotDriver::Builtin`], so a match that never sets a driver is the match of
    /// the previous port bit for bit; a match that does set one is reproducible
    /// because the assignment is part of the session configuration (the replay
    /// header), exactly as the seed is.
    pub(crate) slot_drivers: [SlotDriver; TEAM_SLOTS],
    /// Slots whose **current turn** was handed to the built-in AI by the driver
    /// fallback ladder (`BuiltinForTurn`, `ai-plugin-design.md` §4.5).
    ///
    /// The port's own AI then runs for the rest of that turn and must be allowed to
    /// close it (`Ai_CheckEndTurn`) even though the slot is `SlotDriver::External`.
    /// Reset at every turn start, so the next turn belongs to the driver again.
    /// **Not part of the snapshot/CRC** (like [`Self::slot_drivers`]).
    pub(crate) builtin_fallback: [bool; TEAM_SLOTS],

    /// AI state: players, task manager, heat maps (P6, `ai.cpp`).
    pub(crate) ai: crate::ai::AiState,
    /// V70 data needed only for save writing (P3): game settings,
    /// `TeamInfo` UI fields, message logs, `AiPlayer` V70 fields.
    ///
    /// Not part of the canonical digest (`snapshot_bytes`) — it is not game
    /// state but "what C++ keeps outside `GameState`".
    pub(crate) save_meta: crate::save_write::SaveMeta,

    // --- game rules (setup constants; P7) ---
    /// `SaveFormatHeader::mission_index` (0 — generic custom game).
    pub(crate) mission_index: u16,
    /// `MissionManager::GetMission()->GetCategory()` (`winloss.cpp:57`).
    pub(crate) mission_category: crate::victory::MissionCategory,
    /// `ini_setting_victory_type` (`VICTORY_TYPE_DURATION`/`SCORE`).
    pub(crate) victory_type: VictoryType,
    /// `ini_setting_victory_limit` — the turn or point limit.
    pub(crate) victory_limit: i32,
}

impl Default for GameState {
    fn default() -> Self {
        Self::new()
    }
}

impl GameState {
    // -----------------------------------------------------------------------
    // Group lists — legacy test helpers
    // -----------------------------------------------------------------------
}

// ---------------------------------------------------------------------------
// Helpers: complexes
// ---------------------------------------------------------------------------

impl GameState {}

#[cfg(test)]
#[path = "game_tests.rs"]
mod tests;
