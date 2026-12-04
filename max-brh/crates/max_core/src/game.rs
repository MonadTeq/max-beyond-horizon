//! Game state and the tick loop — C++ `GameManager_*` / `UnitsManager_*`.
//!
//! Oracle: `max-cpp-port/src/units_manager.cpp` (`UnitsManager_ProcessOrders`,
//! `UnitsManager_DeployUnit`, `UnitsManager_RemoveUnitFromUnitLists`,
//! `UnitsManager_EndAttack`), `game_manager.cpp` (`GameManager_ProcessTick`,
//! `GameManager_ManageEconomy`, `GameManager_UpdateScoreGraph`,
//! `GameManager_TeamTurnFinish`, `GameManager_AreTeamsFinishedTurn`),
//! `unitinfo.cpp` (`UnitInfo::AddToDrawList`, `UpdateProduction`).
//! Phase order — DESIGN.md §5.1-§5.3, `max-brh-docs/state-model.md` §3.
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

// ---------------------------------------------------------------------------
// Order data that is not in `UnitInfo`
// ---------------------------------------------------------------------------

/// Order runtime data that C++ stores in `UnitInfo`, but V70 — as one
/// `target_grid` field (state-model §3.9, §7.6).
///
/// `move_to` and `fire_on` are different fields in C++ (`move_to_grid_x/y`,
/// `fire_on_grid_x/y`), while V70 stores one `Point`. Therefore they live in
/// a parallel [`GameState`] table; `UnitInfo::target_grid` mirrors
/// `move_to` (that is the field's semantics in the save).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OrderData {
    /// `UnitInfo::move_to_grid_*`.
    pub move_to: Point,
    /// `UnitInfo::fire_on_grid_*`.
    pub fire_on: Point,
}

/// A live attack — C++ `UnitsManager_LiveAttacks` (number → target list).
///
/// In C++ this is `std::unordered_map<uint32_t, SmartList<UnitInfo>>`; iteration over
/// the map is not performed (only lookup by number), so determinism does not
/// suffer. In Rust — a `Vec` with linear search: there are few attack numbers, and the
/// insertion order of targets is preserved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveAttack {
    /// Attack number (`live_attack`).
    pub id: u32,
    /// Pinned targets (`pin_count` is already incremented).
    pub targets: Vec<UnitId>,
}

/// Which unit sound to play — C++ `Unit::SfxType`
/// (`unit.hpp:49-68`).
///
/// The movement/work kinds are listed for the client's `SoundManager::PlaySfx(unit, …)`
/// calls that the oracle makes for the **selected** unit only
/// (`UnitInfo::Move`, `units_manager.cpp:2821/2871`); they are chosen by the
/// presentation layer from the unit's state, so the simulation never pushes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitSoundKind {
    /// `SFX_TYPE_IDLE` — the engine at rest (`UnitInfo::MoveFinished`).
    Idle,
    /// `SFX_TYPE_DRIVE` — `UnitInfo::Move` while the route has steps left
    /// (`unitinfo.cpp:1749-1753`; `airpath.cpp:215`).
    Drive,
    /// `SFX_TYPE_STOP` — the last step of a route (`unitinfo.cpp:1755-1756`;
    /// `airpath.cpp:266`).
    Stop,
    /// `SFX_TYPE_BUILDING` — a builder in `ORDER_STATE_BUILD_IN_PROGRESS`
    /// (`units_manager.cpp:2870-2872`).
    Building,
    /// `SFX_TYPE_TURRET` — the turret starts aiming (`ORDER_STATE_ATTACK_BEGINNING`,
    /// `units_manager.cpp:2820-2822`).
    Turret,
    /// `SFX_TYPE_FIRE` — `UnitInfo::PrepareFire` (`unitinfo.cpp:4725`).
    Fire,
    /// `SFX_TYPE_HIT` — a hit on a live target (`units_manager.cpp:3922`).
    Hit,
    /// `SFX_TYPE_EXPLOAD` — the explosion of a destroyed unit (`units_manager.cpp:3929`).
    Explode,
}

/// One combat sound event: who and which `SfxType`.
///
/// The `*.SPW` resource and volume are chosen on the client by the `SC_UNITS` table
/// (`SoundManager::PlaySfx(UnitInfo*, Unit::SfxType)`,
/// `sound_manager.cpp:413-490`): the simulation must remain free of references to
/// resources (DESIGN §6.1), so the event carries only the unit id, its position and
/// the sound type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitSound {
    /// The unit whose sound plays (`PlaySfx(unit, …)`).
    pub unit: UnitId,
    /// Unit type at event time (`unit->GetUnitType()`): the client picks the sound
    /// from `SC_UNITS` by it, even if the unit is already destroyed when read.
    pub unit_type: crate::enums::UnitType,
    /// Unit cell at event time — `job->grid_x/grid_y = unit->grid_x/grid_y`
    /// (`sound_manager.cpp:465-466`), the source of the positional volume
    /// (`GetDistanceAttenuation`, `:483-484`). Captured here because the unit may be
    /// gone by the time the client drains the queue (explosions).
    pub grid: crate::geo::Point,
    /// Sound type.
    pub kind: UnitSoundKind,
}

/// A successful sabotage action — `UnitsManager_CaptureUnit`/`UnitsManager_DisableUnit`
/// (`units_manager.cpp:4339-4488`).
///
/// The oracle reports it with `GameManager_NotifyEvent` (`game_manager.cpp:3489-3501`):
/// the attacker's player sees «%s has been captured!» / «%s has been disabled!», the
/// victim sees «Enemy unit captured.» / «Enemy unit disabled for %i turns.», each with
/// its `V_M*` voice. Both sides are carried in the report, so the client can pick the
/// right message without a team lookup; the report is a UI event and never part of the
/// snapshot/CRC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SabotageReport {
    /// The saboteur's team (`parent->team`).
    pub attacker: crate::team::TeamId,
    /// The victim team (`unit->team`).
    pub team: crate::team::TeamId,
    /// The victim's type at the moment of the action (`GetUnitType`).
    pub unit_type: crate::enums::UnitType,
    /// `true` — captured, `false` — disabled.
    pub captured: bool,
    /// `disabled_turns_remaining` of a disable (`turns_disabled`,
    /// `units_manager.cpp:4401-4413`).
    pub turns: u8,
}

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
    fn new(path: &crate::unit::AirPath, unit: &UnitInfo) -> Self {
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
    fn matches(&self, path: &crate::unit::AirPath) -> bool {
        self.start_x == path.start_x
            && self.start_y == path.start_y
            && self.delta_x == path.delta_x
            && self.delta_y == path.delta_y
    }

    /// Current sprite pixel — the oracle's `(m_step >> 16) + m_start`.
    fn position(&self) -> (i32, i32) {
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

/// Whether the movement budget paces this unit's order pass — the port of the
/// movement part of the oracle's `Access_AreTaskEventsPending` (`access.cpp:2269`):
/// a route is installed and the order is in `ORDER_STATE_IN_PROGRESS`/
/// `ORDER_STATE_IN_TRANSITION` ([`UnitInfo::route_pending`]).
///
/// Projectiles (`MISSILE_UNIT`) and effect units are excluded: the oracle flies a
/// projectile by `max_velocity` pixel steps without spending a turn's movement
/// allowance, and a projectile carries no route sprite whose position the player
/// could compare with the simulation cell. An explosion effect never has a pending
/// route at all. A halted, firing or exploding unit keeps its normal per-tick pass.
fn paced_movement(unit: &UnitInfo) -> bool {
    unit.route_pending() && unit.flags & unit_flags::MISSILE_UNIT == 0
}

impl Default for GameState {
    fn default() -> Self {
        Self::new()
    }
}

impl GameState {
    /// Empty game: default map, `None` teams, tick 0.
    pub fn new() -> Self {
        let mut teams = std::array::from_fn(|_| TeamInfo::new());
        for team in teams.iter_mut() {
            team.team_type = TeamKind::None;
        }
        let team_units = std::array::from_fn(|_| TeamUnits::new());
        // Empty game for unit tests: the surface is `LAND`, otherwise no
        // ground unit could move (the real map comes from
        // `setup::generate_map` and replaces it entirely).
        let mut map = Map::new();
        for y in 0..crate::geo::MAP_HEIGHT {
            for x in 0..crate::geo::MAP_WIDTH {
                map.surface.set(x, y, Surface::LAND);
            }
        }
        Self {
            map,
            teams,
            team_units,
            rng: Randomizer::new(0),
            units: Vec::new(),
            presentations: Vec::new(),
            free_slots: Vec::new(),
            unit_hash: UnitHash::new(HASH_UNIT_HASH_SIZE),
            order_data: Vec::new(),
            lists: std::array::from_fn(|_| Vec::new()),
            map_hash: MapHash::for_standard_map(),
            unit_group: Vec::new(),
            groups: Vec::new(),
            last_group_leader: None,
            path_requests: std::collections::VecDeque::new(),
            delayed_attack_targets: std::array::from_fn(|_| Vec::new()),
            delayed_reactions_team: TeamId::RED,
            game_state: GameStateType::InGame,
            play_mode: PlayMode::TurnBased,
            turn_counter: 0,
            round_team: 0,
            active_turn_team: TeamId::RED,
            player_team: TeamId::RED,
            update_flag: false,
            unit_id_counter: INITIAL_UNIT_ID_COUNTER,
            live_attack_counter: 0,
            orders_pending: false,
            combat_effects_active: false,
            bob_effect_quota: 5,
            reset_bob_state: false,
            pending_attacks: Vec::new(),
            pending_air_group_leader: None,
            unit_events: Vec::new(),
            live_attacks: Vec::new(),
            delayed_reactions_pending: false,
            production_events: Vec::new(),
            research_events: Vec::new(),
            industry_message: None,
            unit_sounds: Vec::new(),
            spotted_reports: Vec::new(),
            sabotage_reports: Vec::new(),
            closing_turn: None,
            movement_budget: std::collections::BTreeMap::new(),
            fast_movement: false,
            turn_indices: [0; TEAM_SLOTS],
            next_turn_indices: [0; TEAM_SLOTS],
            team_data_crc16: [0; TEAM_SLOTS],
            frame_sync_counter: [0; TEAM_SLOTS],
            frame_sync_counter2: [0; TEAM_SLOTS],
            state_sync_indices: [0; TEAM_SLOTS],
            state_sync_receiving_indices: [0; TEAM_SLOTS],
            state_sync_unit_ids: std::array::from_fn(|_| Vec::new()),
            chat_log: Vec::new(),
            mission_supplies: std::array::from_fn(|_| None),
            units_active: [None; TEAM_SLOTS],
            network_game: true,
            settings_effects: false,
            disable_fire: false,
            real_time: false,
            enemy_halt: false,
            commands: CommandQueue::new(),
            slot_drivers: [SlotDriver::Builtin; TEAM_SLOTS],
            builtin_fallback: [false; TEAM_SLOTS],
            ai: crate::ai::AiState::new(),
            save_meta: crate::save_write::SaveMeta::default(),
            // `settings.cpp` defaults: generic custom game, duration, limit 50.
            mission_index: 0,
            mission_category: crate::victory::MissionCategory::Custom,
            victory_type: VictoryType::Duration,
            victory_limit: 50,
        }
    }

    /// A game with a map and a set of teams (`TeamKind` per playing team).
    pub fn with_setup(map: Map, team_kinds: [TeamKind; PLAYER_TEAM_COUNT]) -> Self {
        let mut state = Self::new();
        state.map = map;
        for (index, kind) in team_kinds.iter().enumerate() {
            state.teams[index].team_type = *kind;
            state.team_units[index] = TeamUnits::with_clan(crate::enums::TeamClan::Random);
        }
        state.teams[PLAYER_TEAM_COUNT].team_type = TeamKind::Computer;
        // `ResourceManager_InitClanUnitValues` (`resource_manager.cpp:1275-1277`):
        // the derelict team (`PLAYER_TEAM_ALIEN`) always gets `TEAM_CLAN_THE_CHOSEN`
        // regardless of the menu settings — alien units from the debris use it.
        state.teams[PLAYER_TEAM_COUNT].team_clan = crate::enums::TeamClan::TheChosen;
        state.team_units[PLAYER_TEAM_COUNT] =
            TeamUnits::with_clan(crate::enums::TeamClan::TheChosen);
        state
    }

    // -----------------------------------------------------------------------
    // V70 save loading (P7): normalizations of `saveload.cpp` / `unitinfo.cpp`
    // -----------------------------------------------------------------------

    /// A game from a V70 save: [`Self::new`] + [`Self::load_state`].
    pub fn from_save(save: &crate::save::SaveFile) -> Self {
        let mut state = Self::new();
        state.load_state(save);
        state
    }

    /// Applies a parsed V70 save to the state, **with the C++ normalizations**,
    /// so that the loaded game can be ticked immediately.
    ///
    /// # Port of `SaveLoad_LoadFormatV70` (`saveload.cpp:756`) and
    /// `UnitInfo::FileLoad` (`unitinfo.cpp:2489`)
    ///
    /// 1. `UnitsManager_UnitIdCounter = PLAYER_TEAM_MAX << 13`
    ///    (`saveload.cpp:834`) — new ids do not overlap the V70 range.
    /// 2. `unit.movement_wait_count = 0` (the `FileLoad` V70 branch).
    /// 3. `unit.ai_state_bits &= ~(AI_STATE_MOVE_FINISHED_REMINDER |
    ///    AI_STATE_RETREAT_REMINDER)` (`unitinfo.cpp:2512`) — AI reminders
    ///    live only in the current process and are not carried into the save.
    /// 4. `build_rate == 0 → 1` (`unitinfo.cpp:2514`).
    /// 5. `state ∈ {NEW_ORDER, MOVE_GETTING_PATH, ISSUING_PATH, IN_TRANSITION,
    ///    IN_PROGRESS} → EXECUTING_ORDER` (`unitinfo.cpp:2527`): after loading
    ///    there are no unfinished transitions.
    /// 6. `HeatMap::LoadV70` — negative cell values are clamped to 0
    ///    (`heatmap.cpp:212`) for teams with `team_type != NONE`.
    /// 7. `stats_gold_spent_on_upgrades` — clamped ≥ 0 (`save.rs` does this when
    ///    parsing, `read_team_info`).
    /// 8. `TeamUnits` and `TeamInfo` are transferred as is (`TeamUnits::FileLoad`).
    ///
    /// # Intentional divergences
    ///
    /// * `Randomizer` is not serialized in V70: C++ reads the header's `rng_seed`
    ///   only for the lobby and does **not** touch the RNG state on load
    ///   (`saveload.cpp:776`, `Randomizer_SetSeed` is called only at game
    ///   start). For "load → tick" determinism the stream here
    ///   is re-seeded with `header.rng_seed`.
    /// * `Hash_MapHash`/`Hash_UnitHash` are not copied from the file as objects: they
    ///   are rebuilt from lists and ids (insertion order — file order).
    /// * `MessageLog`, `selected_unit`, camera/zoom and other UI fields are outside
    ///   `max_core` (state-model §6).
    pub(crate) fn load_state(&mut self, save: &crate::save::SaveFile) {
        use crate::enums::{AI_STATE_MOVE_FINISHED_REMINDER, AI_STATE_RETREAT_REMINDER};

        // --- map and game header ---
        self.map = Map::from_parts(save.surface(), save.resource_map());
        self.mission_index = save.header.mission_index;
        self.mission_category =
            crate::victory::MissionCategory::from_file_type(save.header.save_game_type);
        self.play_mode = save.header.play_mode;
        self.victory_type = save.ini_options.victory_type;
        self.victory_limit = save.ini_options.victory_limit;
        // Settings/UI fields/logs and AI V70 fields — for 1:1 save writing (P3).
        self.save_meta = crate::save_write::SaveMeta::from_save(save);

        // --- global game state ---
        self.game_state = save.game.game_state;
        self.turn_counter = save.game.turn_counter;
        self.active_turn_team = save.game.active_turn_team;
        self.player_team = save.game.player_team;
        // The round cursor is not stored in V70: a loaded match resumes at the
        // saved `active_turn_team` ([`Self::resume_round`], the
        // `GAME_STATE_10_LOAD_GAME` entry); a plain round start would begin at
        // `PLAYER_TEAM_RED`.
        self.round_team = 0;
        // V70 does not store the RNG state (see "Intentional divergences").
        self.rng = Randomizer::new(save.header.rng_seed);
        self.unit_id_counter = INITIAL_UNIT_ID_COUNTER;
        self.live_attack_counter = 0;
        self.orders_pending = false;
        self.combat_effects_active = false;
        self.delayed_reactions_pending = false;
        self.pending_attacks.clear();
        self.pending_air_group_leader = None;
        self.unit_events.clear();
        self.live_attacks.clear();
        self.spotted_reports.clear();
        self.sabotage_reports.clear();
        self.path_requests.clear();
        self.chat_log.clear();
        for targets in &mut self.delayed_attack_targets {
            targets.clear();
        }
        self.delayed_reactions_team = TeamId::RED;
        self.units_active = [None; TEAM_SLOTS];
        self.turn_indices = [0; TEAM_SLOTS];
        self.next_turn_indices = [0; TEAM_SLOTS];
        self.team_data_crc16 = [0; TEAM_SLOTS];
        self.frame_sync_counter = [0; TEAM_SLOTS];
        self.frame_sync_counter2 = [0; TEAM_SLOTS];
        self.state_sync_indices = [0; TEAM_SLOTS];
        self.state_sync_receiving_indices = [0; TEAM_SLOTS];
        for ids in &mut self.state_sync_unit_ids {
            ids.clear();
        }
        self.commands = CommandQueue::new();

        // --- teams: TeamInfo × 4 from the file, ALIEN is a service slot ---
        for team in 0..crate::save::SAVE_TEAM_COUNT {
            self.teams[team] = save.teams[team].clone();
        }
        self.teams[PLAYER_TEAM_COUNT].team_type = TeamKind::Computer;
        self.teams[PLAYER_TEAM_COUNT].team_clan = save.header.team_clan[PLAYER_TEAM_COUNT];

        // --- TeamUnits × 4 from the file; ALIEN — the service derelict team ---
        let saved_team_units = save.team_units();
        for team in 0..crate::save::SAVE_TEAM_COUNT {
            self.team_units[team] = saved_team_units[team].clone();
        }
        // The save has no derelict `TeamUnits`: C++ `GameManager_InitUnitsAndGameState`
        // initializes all five teams (`ResourceManager_InitClanUnitValues`, where
        // `PLAYER_TEAM_ALIEN` is `TEAM_CLAN_THE_CHOSEN`) before the file is loaded.
        self.team_units[PLAYER_TEAM_COUNT] =
            TeamUnits::with_clan(crate::enums::TeamClan::TheChosen);

        // --- units ---
        self.units.clear();
        self.presentations.clear();
        self.free_slots.clear();
        self.order_data.clear();
        self.unit_group.clear();
        self.groups.clear();
        self.last_group_leader = None;
        self.lists = std::array::from_fn(|_| Vec::new());
        self.unit_hash = UnitHash::new(HASH_UNIT_HASH_SIZE);

        let mut object_ids: Vec<(u16, UnitId)> = Vec::with_capacity(save.units.len());

        for saved in &save.units {
            let mut unit = saved.info.clone();

            // `UnitInfo::FileLoad` (V70 branch) + normalizations.
            unit.movement_wait_count = 0;
            unit.ai_state_bits &= !(AI_STATE_MOVE_FINISHED_REMINDER | AI_STATE_RETREAT_REMINDER);
            if unit.build_rate == 0 {
                unit.build_rate = 1;
            }
            if matches!(
                unit.state,
                UnitOrderState::NewOrder
                    | UnitOrderState::MoveGettingPath
                    | UnitOrderState::IssuingPath
                    | UnitOrderState::InTransition
                    | UnitOrderState::InProgress
            ) {
                unit.state = UnitOrderState::ExecutingOrder;
            }
            // References are resolved in a second pass by object number.
            unit.parent_unit = None;
            unit.enemy_unit = None;

            let slot = self.units.len();
            object_ids.push((saved.object_index, unit.id));
            self.units.push(Some(unit.clone()));
            // Presentation of the V70 object — parallel to the slot (F5.3/B).
            self.presentations.push(Some(saved.presentation.clone()));
            self.order_data.push(OrderData {
                move_to: saved.info.target_grid,
                fire_on: Point::ZERO,
            });
            self.unit_group.push(None);
            self.unit_hash.push_at(u32::from(unit.id.0), slot as u16);
        }

        object_ids.sort_by_key(|(object_index, _)| *object_index);
        let resolve = |object_index: u16| -> Option<UnitId> {
            object_ids
                .binary_search_by_key(&object_index, |entry| entry.0)
                .ok()
                .map(|index| object_ids[index].1)
        };

        for (index, saved) in save.units.iter().enumerate() {
            let Some(entry) = self.units.get_mut(index) else {
                continue;
            };
            let Some(unit) = entry.as_mut() else { continue };

            unit.parent_unit = if saved.parent_object_index == 0 {
                None
            } else {
                resolve(saved.parent_object_index)
            };
            unit.enemy_unit = if saved.enemy_object_index == 0 {
                None
            } else {
                resolve(saved.enemy_object_index)
            };
        }

        // Five lists — in file order (`SmartList_UnitInfo_FileLoad`).
        for kind in UnitListKind::ALL {
            let mut members = Vec::new();
            for &object_index in save.unit_list(kind) {
                if let Some(id) = resolve(object_index) {
                    members.push(id);
                }
            }
            for &id in &members {
                if let Some(unit) = self.unit_mut(id) {
                    unit.unit_list = kind;
                }
            }
            self.lists[kind.index()] = members;
        }

        // `Hash_MapHash` — from the file (bucket/cell/unit order is preserved).
        self.map_hash = MapHash::for_standard_map();
        for bucket in save.map_hash.buckets() {
            for object in bucket {
                let mut units = Vec::with_capacity(object.units.len());
                for &object_index in &object.units {
                    if let Some(id) = resolve(object_index) {
                        units.push(id);
                    }
                }
                if !units.is_empty() {
                    self.map_hash
                        .bucket_mut(object.x, object.y)
                        .push(crate::hash::MapHashObject {
                            x: object.x,
                            y: object.y,
                            units,
                        });
                }
            }
        }
        // Safety net: a unit absent from the rebuilt hash is added by
        // its cell (otherwise `Access_*` would "not see" it).
        for id in self.snapshot_unit_ids() {
            let Some(unit) = self.unit(id) else { continue };
            let present = self
                .units_at_opt(unit.grid)
                .is_some_and(|ids| ids.contains(&id));
            if !present {
                self.map_hash_add(id, unit.grid, unit.flags);
            }
        }

        // --- heat maps: `HeatMap::LoadV70` with negative clamping ---
        for team in 0..PLAYER_TEAM_COUNT {
            let Some(saved) = save.heat_maps[team].as_deref() else {
                continue;
            };
            self.ai.heat_maps[team].load_v70(
                &saved.complete,
                &saved.stealth_sea,
                &saved.stealth_land,
            );
        }

        // --- AI state: `Ai_FileLoad` (`ai.cpp:164`, `saveload.cpp:1046`) ---
        //
        // `AiPlayer::FileSave` (`aiplayer.cpp:4091`) writes no task lists and no
        // `need_init`; C++ `Ai_FileLoad` therefore calls `Ai_Init` first, and the
        // loaded team gets `need_init = true` (`AiPlayer::Init`, `aiplayer.cpp:2902`)
        // so that its first `Ai_BeginTurn` rebuilds the tasks (`aiplayer.cpp:2242`).
        // The port restores the `AiPlayer` fields here and leaves `need_init` set;
        // the weight tables are rebuilt for the save's opponent here and may be
        // re-targeted to the setup screen's value by `GameUniverse::ai_file_load`
        // (`saveload.cpp:810-821` restores the pre-load settings for missions).
        self.ai.task_manager = crate::ai::TaskManager::new();
        self.ai.reaction_state = crate::ai::AiReactionState::Idle;
        let opponent = save.ini_options.opponent as u8;
        for team in 0..PLAYER_TEAM_COUNT {
            let mut player = crate::ai::AiPlayer::new(TeamId(team as u8));

            if let Some(saved) = save.ai_players[team].as_deref() {
                player.strategy = crate::enums::AiStrategy::try_from(saved.strategy)
                    .unwrap_or(crate::enums::AiStrategy::Random);
                player.greenhouse_ratio = saved.greenhouse_ratio;
                player.minefield_density = saved.minefield_density;
                player.target_location = saved.target_location;
                player.spotted_units = saved
                    .spotted_units
                    .iter()
                    .filter_map(|spotted| {
                        let unit = spotted.unit?;
                        Some(crate::ai::SpottedUnit {
                            unit: Some(unit),
                            task: None,
                            team: TeamId(team as u8),
                            last_position: spotted.last_position,
                            visible_to_team: spotted.visible_to_team,
                        })
                    })
                    .collect();
                if let Some(map) = saved.info_map.as_deref() {
                    player.info_map = map.to_vec();
                }
                if let Some(map) = saved.mine_map.as_deref() {
                    player.mine_map = map.to_vec();
                }
            }

            // `AiPlayer::Init` weight-table block — the opponent is the settings
            // value the file load restores (`saveload.cpp:798`, `:810-821`).
            player.init_weight_tables(opponent);
            player.need_init = true;
            player.tasks_pending = true;

            self.ai.players[team] = player;
        }
    }

    // -----------------------------------------------------------------------
    // Unit access
    // -----------------------------------------------------------------------

    /// Slot lookup by id via the `UnitHash` bucket (`Hash_UnitHash[...]`).
    fn lookup(&self, id: UnitId) -> Option<usize> {
        let size = self.unit_hash.size();
        let bucket = self
            .unit_hash
            .bucket((u32::from(id.0) % u32::from(size)) as u16)?;
        bucket.iter().copied().find_map(|slot| {
            let unit = self.units.get(slot as usize)?.as_ref()?;
            (unit.id == id).then_some(slot as usize)
        })
    }

    /// A unit by id (`Hash_UnitHash[id]`; `None` — no unit).
    #[inline]
    pub fn unit(&self, id: UnitId) -> Option<&UnitInfo> {
        self.lookup(id)
            .and_then(|slot| self.units.get(slot).and_then(Option::as_ref))
    }

    /// Mutable unit by id.
    #[inline]
    pub(crate) fn unit_mut(&mut self, id: UnitId) -> Option<&mut UnitInfo> {
        let slot = self.lookup(id)?;
        self.units.get_mut(slot).and_then(Option::as_mut)
    }

    /// Unit presentation fields (`None` — no unit).
    ///
    /// Read only by `save.rs` (V70) and the `max_app` renderer; not part of the
    /// snapshot/CRC (F5.3/B).
    #[inline]
    pub fn presentation(&self, id: UnitId) -> Option<&UnitPresentation> {
        let slot = self.lookup(id)?;
        self.presentations.get(slot).and_then(Option::as_ref)
    }

    /// Mutable unit presentation.
    #[inline]
    pub(crate) fn presentation_mut(&mut self, id: UnitId) -> Option<&mut UnitPresentation> {
        let slot = self.lookup(id)?;
        self.presentations.get_mut(slot).and_then(Option::as_mut)
    }

    /// Writes the unit presentation (the slot must exist).
    pub(crate) fn write_presentation(&mut self, id: UnitId, presentation: UnitPresentation) {
        if let Some(slot) = self.lookup(id) {
            if let Some(entry) = self.presentations.get_mut(slot) {
                *entry = Some(presentation);
            }
        }
    }

    /// Whether a unit with this id exists.
    #[inline]
    pub fn has_unit(&self, id: UnitId) -> bool {
        self.lookup(id).is_some()
    }

    /// Number of live units.
    pub fn unit_count(&self) -> usize {
        self.units.iter().filter(|slot| slot.is_some()).count()
    }

    /// The unit's order data.
    pub fn order_data(&self, id: UnitId) -> OrderData {
        self.lookup(id)
            .and_then(|slot| self.order_data.get(slot).copied())
            .unwrap_or_default()
    }

    /// Order-data write.
    pub(crate) fn set_order_data(&mut self, id: UnitId, data: OrderData) {
        if let Some(slot) = self.lookup(id) {
            if let Some(entry) = self.order_data.get_mut(slot) {
                *entry = data;
            }
        }
    }

    /// Writes the modified unit copy back (see `unit_order`).
    ///
    /// If the cell changed, `Hash_MapHash` is updated — the analog of
    /// `Hash_MapHash.Remove/Add` in `UnitInfo::Move`/`UpdateGridPosition`.
    pub(crate) fn write_unit(&mut self, id: UnitId, unit: UnitInfo) {
        // The presentation table is parallel to the `units` slots (F5.3/B): when
        // a slot is added outside spawn, we align the length and provide a default.
        if self.presentations.len() < self.units.len() {
            self.presentations.resize(self.units.len(), None);
        }
        if let Some(slot) = self.lookup(id) {
            if self.presentations.get(slot).is_some_and(Option::is_none) {
                self.presentations[slot] = Some(UnitPresentation::new());
            }
            let previous = self
                .units
                .get(slot)
                .and_then(|entry| entry.as_ref())
                .cloned();

            if let Some(previous) = &previous {
                if previous.grid != unit.grid {
                    self.map_hash.remove(
                        id,
                        previous.grid.x as u16,
                        previous.grid.y as u16,
                        previous.footprint(),
                    );
                    self.map_hash.add(
                        id,
                        unit.grid.x as u16,
                        unit.grid.y as u16,
                        unit.footprint(),
                        false,
                    );

                    // `Access_UpdateMapStatus` — scan coverage
                    // moves together with the unit (P6).
                    self.update_map_status_unit(previous, false);
                }
            }

            if let Some(entry) = self.units.get_mut(slot) {
                *entry = Some(unit.clone());
            }

            if let Some(previous) = &previous {
                if previous.grid != unit.grid {
                    self.update_map_status(id, true);

                    // The reaction check from the enemy side (see
                    // [`Self::check_movement_interception`]): a unit entering an
                    // enemy's weapon range while that enemy sees it is stopped.
                    self.check_movement_interception(id);
                }
            }
        }
    }

    /// A moving unit enters an enemy's weapon range while it is visible to that
    /// enemy: the movement is interrupted (the intercept).
    ///
    /// `UnitsManager_CheckReaction` (`units_manager.cpp:4709`) accepts exactly this
    /// situation — `shots > 0`, no delayed reaction, `Access_IsWithinAttackRange`,
    /// `Access_IsValidAttackTarget`, `UnitsManager_ShouldAttack` — but the oracle's
    /// own halt (`Access_UpdateMapStatus`, `access.cpp:827-868`) only fires when the
    /// mover *reveals* an enemy it is worth stopping for. A unit walking into a
    /// turret that the player has already scouted therefore kept its route and was
    /// shot at the destination ("the unit reaches the destination and explodes on
    /// the final point, ignoring the attack" — manual run).
    ///
    /// The port evaluates the same reaction check while the mover changes cells and
    /// queues `UnitEventEmergencyStop`; the stop goes through the oracle path
    /// (`BlockedOnPathRequest(true)` → delayed reaction list), so the enemy opens
    /// fire at the halt cell on the next order pass.
    ///
    /// Gated by the `enemy_halt` preference (the setting that enables movement
    /// halts) and by `disable_fire` (no reaction fire at all). Missiles are
    /// projectiles, not units — their route is never interrupted.
    fn check_movement_interception(&mut self, id: UnitId) {
        if self.disable_fire || !self.enemy_halt {
            return;
        }

        let Some(mover) = self.unit(id).cloned() else {
            return;
        };

        if mover.hits == 0
            || mover.flags & unit_flags::MISSILE_UNIT != 0
            || !mover.has_move_order()
            || !matches!(
                mover.state,
                UnitOrderState::InProgress | UnitOrderState::InTransition
            )
        {
            return;
        }

        // One stop per unit and pass: `UnitEvent_UnitEvents` is drained by
        // `UnitsManager_ProcessOrders`, so a duplicated event would stop the same
        // unit twice.
        if self.unit_events.iter().any(|event| event.unit() == id) {
            return;
        }

        for kind in [
            UnitListKind::MobileLandSea,
            UnitListKind::MobileAir,
            UnitListKind::Stationary,
        ] {
            for enemy_id in self.unit_list(kind) {
                let Some(enemy) = self.unit(*enemy_id) else {
                    continue;
                };

                if enemy.team == mover.team
                    || enemy.hits == 0
                    || enemy.shots == 0
                    || enemy.delayed_reaction != 0
                {
                    continue;
                }

                if !mover.is_visible_to_team(enemy.team)
                    || !crate::access::is_within_attack_range(
                        self,
                        enemy,
                        mover.grid,
                        enemy.base_values.get_attribute(ATTRIB_RANGE),
                    )
                    || !crate::access::is_valid_attack_target(self, enemy, &mover)
                    || !crate::combat::should_attack(self, enemy, &mover)
                {
                    continue;
                }

                self.unit_events
                    .push(crate::events::UnitEvent::EmergencyStop { unit: id });
                return;
            }
        }
    }

    /// `Hash_MapHash[Point]` — the cell's units in insertion order.
    #[inline]
    pub fn units_at(&self, grid: Point) -> &[UnitId] {
        self.units_at_opt(grid).map(Vec::as_slice).unwrap_or(&[])
    }

    /// `Hash_MapHash[Point]`: `None` if the cell is empty or off the map.
    #[inline]
    pub fn units_at_opt(&self, grid: Point) -> Option<&Vec<UnitId>> {
        if grid.x < 0
            || grid.y < 0
            || grid.x >= crate::geo::MAP_WIDTH
            || grid.y >= crate::geo::MAP_HEIGHT
        {
            return None;
        }
        self.map_hash.get(grid.x as u16, grid.y as u16)
    }

    /// `Hash_MapHash.Add` for external modules (`MoveInTransitUnitInMapHash`).
    /// The footprint is computed from flags (the C++ layout API takes flags).
    pub fn map_hash_add(&mut self, id: UnitId, grid: Point, flags: u32) {
        if grid.x >= 0 && grid.y >= 0 {
            self.map_hash.add(
                id,
                grid.x as u16,
                grid.y as u16,
                Footprint::from_flags(flags),
                false,
            );
        }
    }

    /// `Hash_MapHash.Remove` for external modules.
    pub fn map_hash_remove(&mut self, id: UnitId, grid: Point, flags: u32) {
        if grid.x >= 0 && grid.y >= 0 {
            self.map_hash.remove(
                id,
                grid.x as u16,
                grid.y as u16,
                Footprint::from_flags(flags),
            );
        }
    }

    /// `ResourceManager_GetPathsManager().RemoveRequest(unit)`.
    pub fn remove_path_request(&mut self, id: UnitId) {
        self.path_requests.retain(|request| request.unit != id);
    }

    // -----------------------------------------------------------------------
    // Group lists (`UnitInfoGroup`)
    // -----------------------------------------------------------------------

    /// The unit's group list (`UnitInfo::GetUnitList`).
    pub fn group_members(&self, id: UnitId) -> Option<Vec<UnitId>> {
        let slot = self.lookup(id)?;
        let group = self.unit_group.get(slot).copied().flatten()?;
        self.groups.get(group as usize)?.clone()
    }

    /// The head of the unit's group (`UnitInfo::GetFirstFromUnitList`,
    /// `unitinfo.cpp:603`) — the group leader: the renderer draws the full selector
    /// on it and the yellow member frames on the rest (`drawmap.cpp:802-833`).
    pub fn group_leader(&self, id: UnitId) -> Option<UnitId> {
        self.group_members(id)?.first().copied()
    }

    /// Number of units in the unit's group (`SmartList::GetCount`); `0` — no group.
    pub fn group_member_count(&self, id: UnitId) -> usize {
        self.group_members(id).map_or(0, |members| members.len())
    }

    /// Takes the leader a just applied group-selection command focused — the HUD
    /// report of `Access_MultiSelect` → `GameManager_MenuUnitSelect(parent)`
    /// (`access.cpp:2249-2251`) and of the Shift+click branch
    /// (`game_manager.cpp:6323`).
    pub fn take_group_selection(&mut self) -> Option<UnitId> {
        self.last_group_leader.take()
    }

    /// `UnitInfo::AllocateUnitList` (`unitinfo.cpp:1894`): allocates an empty group
    /// list and attaches it to `id`. Returns the group number.
    pub(crate) fn allocate_unit_list(&mut self, id: UnitId) -> Option<u32> {
        let slot = self.lookup(id)?;
        let group_id = self.groups.len() as u32;
        self.groups.push(Some(Vec::new()));
        if let Some(entry) = self.unit_group.get_mut(slot) {
            *entry = Some(group_id);
        }
        Some(group_id)
    }

    /// `UnitInfo::AssignUnitList` (`unitinfo.cpp:1896`): attaches `id` to the group
    /// of `leader` and appends it at the **back**, so the leader stays the head.
    /// When the leader has no group yet, the list is allocated first.
    ///
    /// C++ overwrites the old list pointer without removing the unit from the old
    /// list; every caller clears the unit first (`Access_MultiSelect`,
    /// `GameManager_UpdateSelection`). The port detaches here as well, so a missed
    /// `ClearUnitList` cannot leave a ghost member in another group.
    pub(crate) fn assign_unit_list(&mut self, id: UnitId, leader: UnitId) {
        if !self.has_unit(id) || !self.has_unit(leader) {
            return;
        }

        if id != leader {
            self.clear_group_pointer(id);
        }

        let group_id = match self.unit_group_of(leader) {
            Some(group_id) => group_id,
            None => match self.allocate_unit_list(leader) {
                Some(group_id) => {
                    if let Some(Some(group)) = self.groups.get_mut(group_id as usize) {
                        group.push(leader);
                    }
                    group_id
                }
                None => return,
            },
        };

        if let Some(slot) = self.lookup(id) {
            if let Some(entry) = self.unit_group.get_mut(slot) {
                *entry = Some(group_id);
            }
        }
        if let Some(Some(group)) = self.groups.get_mut(group_id as usize) {
            if !group.contains(&id) {
                group.push(id);
            }
        }
    }

    /// `UnitInfo::MoveToFrontInUnitList` (`unitinfo.cpp:1926`): the selected member
    /// becomes the head — the group leader (`game_manager.cpp:7242`).
    pub(crate) fn move_to_front_in_group_list(&mut self, id: UnitId) {
        let Some(group_id) = self.unit_group_of(id) else {
            return;
        };
        if let Some(Some(group)) = self.groups.get_mut(group_id as usize) {
            group.retain(|member| *member != id);
            group.insert(0, id);
        }
    }

    /// Group number of the unit (`UnitInfo::unit_list`), without cloning the list.
    fn unit_group_of(&self, id: UnitId) -> Option<u32> {
        let slot = self.lookup(id)?;
        self.unit_group.get(slot).copied().flatten()
    }

    /// Drops only the unit → group link (no list bookkeeping).
    fn clear_group_pointer(&mut self, id: UnitId) {
        let Some(slot) = self.lookup(id) else { return };
        let Some(group_id) = self.unit_group.get(slot).copied().flatten() else {
            return;
        };
        if let Some(entry) = self.unit_group.get_mut(slot) {
            *entry = None;
        }
        if let Some(group) = self.groups.get_mut(group_id as usize) {
            if let Some(members) = group {
                members.retain(|member| *member != id);
                if members.is_empty() {
                    *group = None;
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Group lists — legacy test helpers
    // -----------------------------------------------------------------------

    // -----------------------------------------------------------------------
    // Group lists — cascade
    // -----------------------------------------------------------------------

    /// `UnitInfo::ClearUnitList` (`unitinfo.cpp:1908-1923`): removes the unit from
    /// its group list.
    ///
    /// The oracle cascade is kept: a group that shrinks to a single member dissolves
    /// (`(*unit_list->Begin()).ClearUnitList()`), and a group with two or more
    /// survivors runs the group-order barrier (`Access_ProcessNewGroupOrder(this)`),
    /// which may start or block the running group order. The cleared unit's
    /// [group_speed](crate::unit::UnitInfo::group_speed) drops to zero, as in C++.
    pub fn clear_group_member(&mut self, id: UnitId) {
        let Some(slot) = self.lookup(id) else { return };
        let Some(group_id) = self.unit_group.get(slot).copied().flatten() else {
            return;
        };
        if let Some(entry) = self.unit_group.get_mut(slot) {
            *entry = None;
        }

        let mut survivors: Vec<UnitId> = Vec::new();
        if let Some(group) = self.groups.get_mut(group_id as usize) {
            if let Some(members) = group {
                members.retain(|member| *member != id);
                survivors = members.clone();
                if members.is_empty() {
                    *group = None;
                }
            }
        }

        if let Some(unit) = self.unit(id) {
            let mut unit = unit.clone();
            unit.group_speed = 0;
            self.write_unit(id, unit);
        }

        match survivors.len() {
            0 => {}
            1 => self.clear_group_member(survivors[0]),
            _ => {
                crate::access::process_new_group_order(self, survivors[0]);
            }
        }
    }

    /// Dissolves the whole group the unit belongs to — the port counterpart of
    /// [`Self::clear_group_member`] applied to every member.
    ///
    /// Used by the group-reset input (`Packet57GroupSelect` mode `Dissolve`): the
    /// oracle calls `UnitInfo::ClearUnitList` for a single unit
    /// (`unitinfo.cpp:1908-1923`), and its cascade ends the group when one member
    /// is left. Resetting while nobody is selected must not leave a list behind
    /// (it would come back on the next selection of a member and change the
    /// formation of the next group order), so every member is detached at once
    /// and no group-order barrier runs: the group is gone, not merely smaller.
    ///
    /// `group_speed` of every member returns to zero, exactly as `ClearUnitList`
    /// does for the unit it clears.
    ///
    /// Returns `false` when the unit has no group.
    pub(crate) fn dissolve_group(&mut self, id: UnitId) -> bool {
        let Some(slot) = self.lookup(id) else {
            return false;
        };
        let Some(group_id) = self.unit_group.get(slot).copied().flatten() else {
            return false;
        };

        let members = match self.groups.get_mut(group_id as usize) {
            Some(entry) => entry.take().unwrap_or_default(),
            None => Vec::new(),
        };

        for member in &members {
            if let Some(member_slot) = self.lookup(*member) {
                if let Some(entry) = self.unit_group.get_mut(member_slot) {
                    if *entry == Some(group_id) {
                        *entry = None;
                    }
                }
            }

            if let Some(unit) = self.unit(*member).cloned() {
                if unit.group_speed != 0 {
                    let mut unit = unit;
                    unit.group_speed = 0;
                    self.write_unit(*member, unit);
                }
            }
        }

        // The anchor itself may be missing from the list (a broken table): drop its
        // pointer as well.
        if let Some(entry) = self.unit_group.get_mut(slot) {
            if *entry == Some(group_id) {
                *entry = None;
            }
        }

        true
    }

    /// Removes a target from `UnitsManager_DelayedAttackTargets[team]`.
    pub fn remove_delayed_attack_target(&mut self, team: TeamId, id: UnitId) {
        if let Some(targets) = self.delayed_attack_targets.get_mut(team.0 as usize) {
            targets.retain(|unit| *unit != id);
        }
    }

    /// Removes a unit from `UnitsManager_PendingAttacks`.
    pub fn remove_pending_attack(&mut self, id: UnitId) {
        self.pending_attacks.retain(|unit| *unit != id);
    }

    /// Units of one of the five lists in traversal order (`UnitsManager_*Units`).
    #[inline]
    pub fn unit_list(&self, kind: UnitListKind) -> &[UnitId] {
        &self.lists[kind.index()]
    }

    /// All live units in the canonical order of the five lists.
    pub fn unit_ids_in_order(&self) -> Vec<UnitId> {
        let mut result = Vec::with_capacity(self.unit_count());
        for kind in UnitListKind::ALL {
            result.extend_from_slice(self.unit_list(kind));
        }
        result
    }

    /// All live units for the digest: the five lists in canonical order,
    /// then units outside lists (C++ does not process such units, but they
    /// exist in the state) in slot order.
    fn snapshot_unit_ids(&self) -> Vec<UnitId> {
        let mut result = self.unit_ids_in_order();
        let mut seen: Vec<UnitId> = result.clone();

        for slot in &self.units {
            let Some(unit) = slot else { continue };
            if !seen.contains(&unit.id) {
                seen.push(unit.id);
                result.push(unit.id);
            }
        }

        result
    }

    // -----------------------------------------------------------------------
    // Unit lists: C++ `UnitInfo::AddToDrawList` / `RemoveUnitFromUnitLists`
    // -----------------------------------------------------------------------

    /// `UnitInfo::GetDrawLayer` — the ground cover draw layer (`unitinfo.cpp:1191`).
    pub fn draw_layer(unit_type: UnitType) -> i32 {
        use UnitType::*;
        match unit_type {
            Torpedo | TorpedoBubble => 1,
            WaterPlatform => 2,
            Road | Bridge | DeadWaldo | LargeSlab | SmallSlab => 3,
            SmallRubble | LargeRubble => 4,
            LandMine | SeaMine => 5,
            _ => 6,
        }
    }

    /// `UnitInfo::AddToDrawList` (`unitinfo.cpp:1230`) — insertion into one of the five
    /// lists while preserving draw order.
    pub fn add_to_draw_list(&mut self, id: UnitId) {
        self.add_to_draw_list_with(id, 0);
    }

    /// `UnitInfo::AddToDrawList(override_flags)` — the variant with flag
    /// override (C++ uses it when raising a bridge).
    pub fn add_to_draw_list_with(&mut self, id: UnitId, override_flags: u32) {
        let Some(unit) = self.unit(id).cloned() else {
            return;
        };
        let flags = if override_flags != 0 {
            override_flags
        } else {
            unit.flags
        };
        use crate::enums::unit_flags::{
            EXPLODING, GROUND_COVER, HOVERING, MISSILE_UNIT, MOBILE_AIR_UNIT, MOBILE_LAND_UNIT,
            MOBILE_SEA_UNIT, STATIONARY,
        };

        let (kind, position) = if flags & (MOBILE_SEA_UNIT | MOBILE_LAND_UNIT) != 0 {
            // `PushFront`.
            (UnitListKind::MobileLandSea, Some(0))
        } else if flags & STATIONARY != 0 {
            if flags & GROUND_COVER != 0 {
                let layer = Self::draw_layer(unit.unit_type);
                let position = self.lists[UnitListKind::GroundCover.index()]
                    .iter()
                    .position(|other| {
                        self.unit(*other)
                            .map(|other| Self::draw_layer(other.unit_type) >= layer)
                            .unwrap_or(true)
                    })
                    .unwrap_or_else(|| self.lists[UnitListKind::GroundCover.index()].len());
                (UnitListKind::GroundCover, Some(position))
            } else {
                let reference_y = unit.y;
                let position = self.lists[UnitListKind::Stationary.index()]
                    .iter()
                    .position(|other| {
                        self.unit(*other)
                            .map(|other| other.y >= reference_y)
                            .unwrap_or(true)
                    })
                    .unwrap_or_else(|| self.lists[UnitListKind::Stationary.index()].len());
                (UnitListKind::Stationary, Some(position))
            }
        } else if flags & MOBILE_AIR_UNIT != 0 {
            let position = self.lists[UnitListKind::MobileAir.index()]
                .iter()
                .position(|other| {
                    self.unit(*other)
                        .map(|other| other.flags & HOVERING != 0)
                        .unwrap_or(true)
                })
                .unwrap_or_else(|| self.lists[UnitListKind::MobileAir.index()].len());
            (UnitListKind::MobileAir, Some(position))
        } else if flags & MISSILE_UNIT != 0 {
            if flags & GROUND_COVER != 0 {
                (UnitListKind::GroundCover, Some(0))
            } else {
                let position = self.lists[UnitListKind::Particle.index()]
                    .iter()
                    .position(|other| {
                        self.unit(*other)
                            .map(|other| {
                                other.flags & EXPLODING != 0
                                    && other.unit_type != UnitType::RocketSmoke
                            })
                            .unwrap_or(true)
                    })
                    .unwrap_or_else(|| self.lists[UnitListKind::Particle.index()].len());
                (UnitListKind::Particle, Some(position))
            }
        } else {
            // No class matched: in C++ the unit stays without a list.
            (UnitListKind::Particle, None)
        };

        if let Some(position) = position {
            let list = &mut self.lists[kind.index()];
            let position = position.min(list.len());
            list.insert(position, id);
            self.set_unit_list_kind(id, kind);
        }
    }

    /// Removes a unit from a concrete list (`SmartList::Remove`).
    pub fn remove_from_list(&mut self, kind: UnitListKind, id: UnitId) -> bool {
        let list = &mut self.lists[kind.index()];
        match list.iter().position(|item| *item == id) {
            Some(position) => {
                list.remove(position);
                true
            }
            None => false,
        }
    }

    fn set_unit_list_kind(&mut self, id: UnitId, kind: UnitListKind) {
        if let Some(unit) = self.unit_mut(id) {
            unit.unit_list = kind;
        }
    }

    /// `UnitsManager_RemoveUnitFromUnitLists` (`units_manager.cpp:2332`).
    pub fn remove_unit_from_unit_lists(&mut self, id: UnitId) {
        let Some(unit) = self.unit(id).cloned() else {
            return;
        };
        use unit_flags::*;
        let remove = |list: &mut Vec<UnitId>| {
            if let Some(position) = list.iter().position(|item| *item == id) {
                list.remove(position);
                true
            } else {
                false
            }
        };
        if unit.flags & GROUND_COVER != 0 {
            if !remove(&mut self.lists[UnitListKind::GroundCover.index()]) {
                if unit.unit_type == UnitType::Bridge {
                    remove(&mut self.lists[UnitListKind::Stationary.index()]);
                }
            }
        } else if unit.is_sea() || unit.is_ground() || unit.is_amphibious() {
            remove(&mut self.lists[UnitListKind::MobileLandSea.index()]);
        } else if !unit.is_mobile() {
            remove(&mut self.lists[UnitListKind::Stationary.index()]);
        } else if unit.is_air() {
            remove(&mut self.lists[UnitListKind::MobileAir.index()]);
        } else if unit.flags & MISSILE_UNIT != 0 {
            remove(&mut self.lists[UnitListKind::Particle.index()]);
        }
    }

    /// `UnitInfo::MoveToFrontInUnitList` (`unitinfo.cpp:1926`) — moving to
    /// the front of the current list.
    #[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
    pub fn move_to_front_in_unit_list(&mut self, id: UnitId) {
        let Some(kind) = self.unit(id).map(|unit| unit.unit_list) else {
            return;
        };
        let list = &mut self.lists[kind.index()];
        if let Some(position) = list.iter().position(|item| *item == id) {
            list.remove(position);
            list.insert(0, id);
        }
    }

    // -----------------------------------------------------------------------
    // Spawn and destruction (the P3 subset needed by orders)
    // -----------------------------------------------------------------------

    /// Allocates the next `UnitId` (`UnitsManager_DeployUnit`,
    /// `units_manager.cpp:2365`: `id = ++UnitsManager_UnitIdCounter`).
    ///
    /// C++ increments a flat counter that starts at `PLAYER_TEAM_MAX << 13`
    /// after a V70 load ([`Self::load_state`]), so a new id is above every
    /// V70 id (`(team << 13) | object_index`, at most `0x9FFF`). The port
    /// keeps the team encoded in [`UnitId`], so the object index continues
    /// after the highest index already in use. Deriving the index from
    /// `counter & 0x1FFF` is wrong: the loaded counter is `0xA000`, so it
    /// restarts at 1 and collides with the V70 id `(team << 13) | 1`.
    fn allocate_unit_id(&mut self, team: TeamId) -> UnitId {
        let max_index = self
            .units
            .iter()
            .flatten()
            .filter(|unit| !unit.id.is_no_id())
            .map(|unit| unit.id.object_index())
            .max()
            .unwrap_or(0);

        let mut index = max_index.wrapping_add(1) & 0x1FFF;
        // The computed index is free unless the 13-bit space wrapped; then
        // skip live ids instead of reusing one. C++ has the same guard as
        // `SDL_assert(UnitsManager_UnitIdCounter < UnitInfo::NO_ID - 1)`.
        let start = index;
        while self.unit(UnitId::new(team, index)).is_some() {
            index = index.wrapping_add(1) & 0x1FFF;
            assert_ne!(index, start, "unit id object index space is exhausted");
        }

        self.unit_id_counter = self.unit_id_counter.wrapping_add(1);
        UnitId::new(team, index)
    }

    /// Unit spawn — `UnitsManager_DeployUnit` (`units_manager.cpp:2354`) in
    /// the P4 scope: id, name counters, starting orders by type, attributes,
    /// position and list.
    ///
    /// `flags` — extra caller-layer flags; they are merged with the
    /// type flags from `SC_UNITS` ([`crate::access::unit_type_flags`]), as
    /// `UnitsManager_DeployUnit` takes flags from the unit data.
    pub(crate) fn spawn_unit(
        &mut self,
        unit_type: UnitType,
        team: TeamId,
        grid: Point,
        flags: u32,
    ) -> Option<UnitId> {
        let id = self.allocate_unit_id(team);
        let team_index = team.0 as usize;
        let mut unit = UnitInfo::new(unit_type, team, id);
        // C++ `UnitInfo::UnitInfo`: presentation fields (`brightness = 255`,
        // zeros) are created with the unit and live parallel to the slot (F5.3/B).
        let mut presentation = UnitPresentation::new();
        // Type flags — from the `SC_UNITS` table (`Unit::m_flags`); explicit caller
        // flags are merged with them (a P3-compatible input).
        // The C++ code below (`DeployUnit`, `UnitInfo::SetPosition`) reads the already
        // assembled `unit->flags`, so from here on
        // `unit_flags` is used, not just the input `flags`.
        //
        // The team color bits (`HASH_TEAM_*`) are added in C++ by the `UnitInfo`
        // constructor (`unitinfo.cpp:179`). The port does not write them into `flags`: the
        // set of flags enters the canonical state digest, and the reference
        // C++ vector (`tools/sim_vectors`) was built without them. The team color
        // is restored by the same slot→color mapping from `unit.team`
        // (`max_app::overlays::team_color_index`), and if the unit came from a save
        // with the bits already set — they are honoured.
        let merged_flags = flags | crate::access::unit_type_flags(unit_type);
        unit.flags = merged_flags;

        // `UnitInfo::Redraw` (`unitinfo.cpp:1452-1459`) on the first draw: a unit
        // that is born hovering (a V70/`DeployUnit(..., is_existing_unit)` aircraft,
        // or a test/QA spawn with `HOVERING`) gets the air shadow shift, everything
        // else the zero offset. Only the presentation table is touched — the
        // simulation fields (and the snapshot/CRC) do not change.
        presentation.shadow_offset = crate::unit_order::air_shadow_offset(merged_flags);

        // `UnitsManager_DeployUnit` (`units_manager.cpp:2443-2450`): for turrets
        // `UpdateTurretAngle(angle)`, for a spinning turret `image_index_max`
        // is computed from the **turret** frames, not the hull.
        if merged_flags & (unit_flags::TURRET_SPRITE | unit_flags::SPINNING_TURRET) != 0 {
            unit.turret_image_index = unit.turret_image_base.wrapping_add(i16::from(unit.angle));
            if merged_flags & unit_flags::SPINNING_TURRET != 0 {
                let frames = crate::frames::frame_info(unit_type);
                unit.image_index_max = unit.turret_image_base + frames.turret_image_count - 1;
            }
        }

        // `UnitInfo::UnitInfo`: attributes from the team's current values.
        if let Some(values) = self
            .team_units
            .get(team_index)
            .map(|units| *units.current_unit_values(unit_type as u16))
        {
            unit.base_values = values;
        }
        let base = unit.base_values;
        unit.hits = base.get_attribute(ATTRIB_HITS) as u16;
        unit.speed = base.get_attribute(ATTRIB_SPEED) as u16;
        unit.shots = base.get_attribute(ATTRIB_ROUNDS) as u8;
        unit.move_and_fire = base.get_attribute(ATTRIB_MOVE_AND_FIRE) as u8;
        unit.ammo = base.get_attribute(ATTRIB_AMMO) as u8;
        unit.storage = base.get_attribute(ATTRIB_STORAGE) as i16;
        unit.engine = 2;
        unit.weapon = if base.get_attribute(ATTRIB_ATTACK) != 0 {
            2
        } else {
            0
        };

        // `UnitsManager_DeployUnit` (`units_manager.cpp:2382-2384`): a new
        // unit has empty storage — `if (GameManager_GameState != GAME_STATE_12_DEPLOYING_UNITS
        // && !QuickBuild_MenuActive && !is_existing_unit) unit->storage = 0;`.
        // Previously the port kept `ATTRIB_STORAGE`, and a just-built
        // `ADUMP`/`FDUMP`/`GOLDSM` appeared full — "free" raw material
        // entered the complex pool. During landing (`DeployingUnits`) C++
        // does not zero the storage; concrete cargo is set by
        // `GameManager_ProcessTeamMissionSupplyUnits` (`deploy.rs`).
        if self.game_state != GameStateType::DeployingUnits {
            unit.storage = 0;
        }

        // `UnitInfo::InitStealthStatus` (`unitinfo.cpp:2796`): mines, commandos
        // and submarines are invisible to all; the rest are visible only with
        // `GameManager_AllVisible`, and the own team always sees them. Previously here
        // all ordinary units were marked visible to **all** teams — because of
        // this, foreign bases were visible on the map and minimap without reconnaissance.
        crate::combat::init_stealth_status(&mut unit, self.ai.all_visible);

        // `UnitsManager_DeployUnit` (`units_manager.cpp:2377-2379`): the type
        // name counter in the team — `unit->unit_id = unit_counters[type];
        // ++unit_counters[type]`. The returned number is the low byte of the
        // counter (a `u8` in both engines), so the instance numbers cycle
        // through 256 values; the counter itself stays a `u32` (see
        // [`crate::team::TeamInfo::take_team_unit_counter`]).
        if let Some(team_info) = self.teams.get_mut(team_index) {
            unit.unit_id = team_info.take_team_unit_counter(unit_type as u16);
        }

        if unit_type == UnitType::Infiltrator {
            unit.experience = base.get_attribute(ATTRIB_AGENT_ADJUST) as i16;
        }

        if merged_flags & unit_flags::ANIMATED != 0 {
            // `UnitInfo::UnitInfo` (`unitinfo.cpp:288-294`) reads `image_index`
            // from the type's frame data, and `UnitsManager_DeployUnit`
            // (`units_manager.cpp:2390`) translates `ANIMATED` into
            // `ORDER_EXPLODE/ORDER_STATE_DESTROY`. The flag is taken from the **final**
            // flags: the caller layer (`UnitsManager_StartExplosion`) passes
            // only the class (MOBILE_LAND/…), while `ANIMATED` comes from `SC_UNITS`.
            unit.orders = UnitOrder::Explode;
            unit.state = UnitOrderState::Destroy;
        }

        // Starting orders by type (`UnitsManager_DeployUnit`, switch).
        match unit_type {
            UnitType::SeaTransport
            | UnitType::AirTransport
            | UnitType::ArmouredPersonnelCarrier => {
                unit.storage = 0;
            }
            UnitType::GoldRefinery | UnitType::Habitat | UnitType::MiningStation => {
                unit.orders = UnitOrder::PowerOn;
                unit.state = UnitOrderState::Init;
                unit.prior_orders = UnitOrder::PowerOn;
                unit.prior_state = UnitOrderState::Init;
            }
            UnitType::LandMine
            | UnitType::SeaMine
            | UnitType::GunTurret
            | UnitType::AntiAir
            | UnitType::Artillery
            | UnitType::MissileLauncher
            | UnitType::Radar => {
                unit.orders = UnitOrder::Sentry;
                unit.state = UnitOrderState::ExecutingOrder;
            }
            UnitType::PowerStation | UnitType::PowerGenerator | UnitType::ResearchCentre => {
                unit.orders = UnitOrder::PowerOff;
                unit.state = UnitOrderState::ExecutingOrder;
            }
            UnitType::Barracks | UnitType::Depot | UnitType::Hangar | UnitType::Dock => {
                unit.storage = 0;
            }
            _ => {}
        }

        if team == TeamId::ALIEN && merged_flags & unit_flags::REGENERATING_UNIT != 0 {
            unit.orders = UnitOrder::Disable;
        }

        unit.target_grid = grid;
        unit.grid = grid;
        unit.x = (grid.x as i32 * GFX_MAP_TILE_SIZE + GFX_MAP_TILE_SIZE / 2) as u16;
        unit.y = (grid.y as i32 * GFX_MAP_TILE_SIZE + GFX_MAP_TILE_SIZE / 2) as u16;
        if unit.is_quad() {
            unit.x = unit.x.wrapping_add((GFX_MAP_TILE_SIZE / 2 - 1) as u16);
            unit.y = unit.y.wrapping_add((GFX_MAP_TILE_SIZE / 2 - 1) as u16);
        }

        // `UnitInfo::UnitInfo` (`unitinfo.cpp:316`): a building immediately gets
        // **its own** complex — `AttachComplex(CreateComplex(team))`, and
        // `Complex::Grow` sets `buildings = 1`. Without this the mine had no
        // `unit->GetComplex()`, the `allocate` dialog (`AllocMenu`) did not open,
        // and `Access_UpdateResourcesTotal` did not see the complex mining.
        // Merging with connector neighbors is done by
        // [`crate::complex::update_connectors`] below — like
        // `UnitsManager_UpdateConnectors` after the building scaling
        // completes (`units_manager.cpp:3166`).
        if unit.is_complex_member() {
            unit.complex = self.attach_new_complex(team);
        }

        // Footprint — before moving `unit` into the slot (the 2×2 layout goes to `MapHash`).
        let footprint = unit.footprint();

        // Slot: free (LIFO, like `SmartObjectArray` reuse) or new.
        let slot = match self.free_slots.pop() {
            Some(slot) => {
                self.units[slot as usize] = Some(unit);
                self.presentations[slot as usize] = Some(presentation);
                self.order_data[slot as usize] = OrderData {
                    move_to: grid,
                    fire_on: Point::ZERO,
                };
                if let Some(entry) = self.unit_group.get_mut(slot as usize) {
                    *entry = None;
                }
                slot as usize
            }
            None => {
                self.units.push(Some(unit));
                self.presentations.push(Some(presentation));
                self.order_data.push(OrderData {
                    move_to: grid,
                    fire_on: Point::ZERO,
                });
                self.unit_group.push(None);
                self.units.len() - 1
            }
        };
        // `Hash_UnitHash.PushBack(unit)` — bucket by `id % hash_size`.
        self.unit_hash.push_at(u32::from(id.0), slot as u16);

        // `UnitsManager_DeployUnit` (`units_manager.cpp:2452-2454`): a newly
        // deployed `MININGST` gets `UnitsManager_SetInitialMining` before it is
        // placed on the map (`SetPosition`/hash insert). The call is what gives a
        // mine that is built mid-game — or that joins an existing complex through
        // connectors — its default extraction split: the generator's fuel share
        // first, then raw materials up to the cell maximum, then extra fuel, then
        // gold, all within the 16-unit mining capacity (`units_manager.cpp:1484`).
        // Without it a constructed mine was `POWER_ON` but mined 0/0/0 forever.
        // The landing flow (`deploy.rs`) calls it again; the function is idempotent
        // (C++ calls it from `DeployUnit` there too). The unit-id hash is already
        // populated, so `unit_mut(id)` finds the fresh slot.
        if unit_type == UnitType::MiningStation {
            crate::deploy::set_initial_mining(self, id, grid);
        }

        // `Hash_MapHash.Add` (`units_manager.cpp`): the cell (for 2×2 structures —
        // three more cells).
        self.map_hash
            .add(id, grid.x as u16, grid.y as u16, footprint, false);

        self.add_to_draw_list(id);

        // `Access_UpdateMapStatus(unit, true)` — scan coverage (P6).
        self.update_map_status(id, true);

        // `UnitsManager_UpdateConnectors(unit)` (`units_manager.cpp:2051`):
        // the building searches neighbors in eight directions, merges complexes
        // (`AttachToPrimaryComplex`) and recomputes stocks. In C++ the call happens
        // after `ORDER_AWAIT_SCALING`/`EXPAND` completes; in the port the building already stands
        // on the map, so connectors are computed immediately — otherwise the factory would not see
        // the complex materials until the end of the animation. A building in `ORDER_IDLE`
        // (ready but not yet unfolded) does not join the complex: its order
        // is restored by `UnitsManager_BuildingReady`, and then `update_connectors`
        // is called from `process_order_await_scaling`.
        if self
            .unit(id)
            .is_some_and(|unit| unit.is_complex_member() && unit.orders != UnitOrder::Idle)
        {
            crate::complex::update_connectors(self, id);
        }

        Some(id)
    }

    /// `UnitInfo::AttachComplex` (`unitinfo.cpp:1978`) in the model scope:
    /// a new team complex (`TeamUnits::CreateComplex`) + `Complex::Grow`.
    ///
    /// Returns the complex id; `None` if the team has no slot.
    fn attach_new_complex(&mut self, team: TeamId) -> Option<crate::team::ComplexId> {
        let team_units = self.team_units.get_mut(team.0 as usize)?;
        let id = team_units.create_complex();
        let complex = team_units.get_complex_mut(id)?;
        complex.grow();
        Some(id)
    }

    /// `UnitsManager_RemoveConnections` (`units_manager.cpp:1556`) in the
    /// model scope: clearing paired bits on neighbors and splitting the complex
    /// (`UnitInfo::DetachComplex`).
    ///
    /// C++ calls `RemoveConnections` from `UnitsManager_BuildClearing` before
    /// `DestroyUnit`; in the port destruction goes through [`Self::destroy_unit`],
    /// so the complex split is done here too.
    fn remove_connections(&mut self, id: UnitId) {
        crate::complex::remove_connections(self, id);
    }

    /// Unit destruction — a subset of `UnitsManager_DestroyUnit`
    /// (`units_manager.cpp`) sufficient for the P4 loop: removal from lists,
    /// hashes, attacks and events, scan coverage and AI tasks.
    ///
    /// TODO(P3): complexes, cargo, trails/rubble, loss statistics.
    pub(crate) fn destroy_unit(&mut self, id: UnitId) {
        let Some(slot) = self.lookup(id) else {
            return;
        };
        let placement = self.unit(id).map(|unit| (unit.grid, unit.footprint()));
        // End the attack before removing from the hash (`UnitsManager_EndAttack` finds
        // the unit by id).
        self.end_attack(id);

        // `Access_UpdateMapStatus(unit, false)` and `Ai_RemoveUnit` (P6).
        self.update_map_status(id, false);
        crate::ai::ai_remove_unit(self, id);

        // `UnitsManager_RemoveConnections` → `DetachComplex` (`units_manager.cpp:1569`):
        // the building leaves the complex, the remaining connected groups get their
        // own complexes, connector bits are cleared on neighbors.
        if let Some(unit) = self.unit(id) {
            if unit.is_complex_member() {
                self.remove_connections(id);
            }
        }

        self.clear_group_member(id);
        self.remove_unit_from_unit_lists(id);
        self.unit_hash.remove_at(u32::from(id.0), &(slot as u16));
        if let Some((grid, footprint)) = placement {
            self.map_hash
                .remove(id, grid.x as u16, grid.y as u16, footprint);
        }
        if let Some(entry) = self.units.get_mut(slot) {
            *entry = None;
        }
        if let Some(entry) = self.presentations.get_mut(slot) {
            *entry = None;
        }
        if let Some(entry) = self.unit_group.get_mut(slot) {
            *entry = None;
        }
        self.free_slots.push(slot as u16);
        self.pending_attacks.retain(|unit| *unit != id);
        self.pending_air_group_leader = self.pending_air_group_leader.filter(|unit| *unit != id);
        self.unit_events.retain(|event| event.unit() != id);
        self.path_requests.retain(|request| request.unit != id);
        for targets in &mut self.delayed_attack_targets {
            targets.retain(|unit| *unit != id);
        }
        for active in &mut self.units_active {
            if *active == Some(id) {
                *active = None;
            }
        }
    }

    // -----------------------------------------------------------------------
    // Orders: inter-unit operations (C++ `UnitsManager_SetNewOrderInt` etc.)
    // -----------------------------------------------------------------------

    /// `UnitsManager_SetNewOrderInt` for an arbitrary unit
    /// (`units_manager.cpp:1945`); returns `true` if a path request was removed.
    ///
    /// A new order does **not** cancel construction: in C++ the builder cannot be moved
    /// by a click from an unfinished site (`CURSOR_UNIT_NO_GO`,
    /// `game_manager.cpp:5927-5931`), and cancellation goes only through an explicit `stop`
    /// (`ORDER_BUILD`/`BUILD_CANCEL` → `UnitInfo::CancelBuilding`).
    pub(crate) fn set_order(
        &mut self,
        id: UnitId,
        order: UnitOrder,
        state: UnitOrderState,
    ) -> bool {
        let Some(mut unit) = self.unit(id).cloned() else {
            return false;
        };
        // `UnitsManager_NewOrderWhileScaling` (`units_manager.cpp:2529`): if
        // the order changes during `EXPAND`, C++ immediately calls
        // `UnitsManager_UpdateConnectors`, without waiting for the animation to end.
        let connectors_due =
            unit.orders == UnitOrder::AwaitScaling && unit.state == UnitOrderState::Expand;
        let delete_path = unit_order::set_new_order_int(&mut unit, order, state);
        if delete_path {
            self.remove_path_request(id);
        }
        self.write_unit(id, unit);
        if connectors_due {
            crate::complex::update_connectors(self, id);
        }
        delete_path
    }

    /// `UnitsManager_ScaleUnit` (`units_manager.cpp:1847`).
    pub fn scale_unit(&mut self, id: UnitId, state: UnitOrderState) -> bool {
        let Some(mut unit) = self.unit(id).cloned() else {
            return false;
        };
        let result = unit_order::scale_unit(&mut unit, state);
        self.write_unit(id, unit);
        result
    }

    /// `UnitsManager_EndAttack` (`units_manager.cpp:2568`).
    pub fn end_attack(&mut self, id: UnitId) {
        let Some(unit) = self.unit(id) else {
            return;
        };
        let attack = unit.live_attack;
        if attack == 0 {
            return;
        }
        if let Some(position) = self
            .live_attacks
            .iter()
            .position(|entry| entry.id == attack)
        {
            let targets = self.live_attacks.remove(position).targets;
            for target in targets {
                if let Some(target_unit) = self.unit_mut(target) {
                    // C++ `--pin_count` without saturation; a possible "minus" is
                    // the exact oracle behavior (DESIGN §6.3).
                    target_unit.pin_count = target_unit.pin_count.wrapping_sub(1);
                }
            }
        }
        if let Some(unit) = self.unit_mut(id) {
            unit.live_attack = 0;
        }
    }

    /// `UnitsManager_PinAttackTargets` (`units_manager.cpp:2542`).
    ///
    /// Target pinning — `Access_GetAreaAttackTargets` for an area attack,
    /// otherwise `Access_GetAttackTarget` by `fire_on`. Each target gets
    /// `pin_count += 1`; it cannot leave the cell/map until `EndAttack`.
    pub fn pin_attack_targets(&mut self, id: UnitId) {
        self.end_attack(id);
        self.live_attack_counter = self.live_attack_counter.wrapping_add(1);
        let attack = self.live_attack_counter;
        if let Some(unit) = self.unit_mut(id) {
            unit.live_attack = attack;
        }

        let Some(unit) = self.unit(id).cloned() else {
            return;
        };
        let fire_on = self.order_data(id).fire_on;
        let targets = if unit
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_ATTACK_RADIUS)
            != 0
        {
            let targets: Vec<UnitId> = crate::combat::get_area_attack_targets(self, &unit, fire_on)
                .into_iter()
                .map(|(target, _)| target)
                .collect();
            targets
        } else {
            crate::access::get_attack_target(self, &unit, fire_on, false)
                .into_iter()
                .collect()
        };

        for target in &targets {
            if let Some(target_unit) = self.unit_mut(*target) {
                target_unit.pin_count = target_unit.pin_count.wrapping_add(1);
            }
        }

        self.live_attacks.push(LiveAttack {
            id: attack,
            targets,
        });
    }

    /// `UnitsManager_AddToDelayedReactionList` (`units_manager.cpp:3435`).
    pub fn add_to_delayed_reaction_list(&mut self, id: UnitId) {
        // The `disable_fire` setting disables reaction fire entirely.
        if self.disable_fire {
            return;
        }

        let Some(unit) = self.unit(id) else {
            return;
        };
        let team = unit.team;
        if let Some(targets) = self.delayed_attack_targets.get_mut(team.0 as usize) {
            if !targets.contains(&id) {
                targets.push(id);
            }
        }
        self.delayed_reactions_pending = true;
    }

    /// `UnitsManager_ClearDelayedReactions` (`units_manager.cpp:3456`) —
    /// flag reset, `delayed_reaction` of live units and all target lists.
    pub fn clear_delayed_reactions(&mut self) {
        self.delayed_reactions_pending = false;

        for kind in [
            UnitListKind::MobileLandSea,
            UnitListKind::MobileAir,
            UnitListKind::Stationary,
        ] {
            let ids = self.lists[kind.index()].clone();
            for id in ids {
                let Some(unit) = self.unit(id) else { continue };
                if unit.delayed_reaction != 0 && unit.hits > 0 {
                    let mut unit = unit.clone();
                    unit.delayed_reaction = 0;
                    self.write_unit(id, unit);
                }
            }
        }

        for targets in &mut self.delayed_attack_targets {
            targets.clear();
        }
    }

    // -----------------------------------------------------------------------
    // Walk over the five lists (DESIGN §5.2, `units_manager.cpp:1860`)
    // -----------------------------------------------------------------------

    /// `UnitsManager_ProcessOrders` (`units_manager.cpp:1860`) — one pass over
    /// the five lists in fixed order.
    pub(crate) fn process_orders(&mut self) {
        tracy_zone!("process_orders");

        self.bob_effect_quota = 5;

        // `Ai_ClearTasksPendingFlags` (`ai.cpp:273`).
        crate::ai::ai_clear_tasks_pending_flags(self);

        // `for team: UnitsManager_Units[team] = nullptr`.
        self.units_active = [None; TEAM_SLOTS];

        self.orders_pending = false;
        self.combat_effects_active = false;

        for kind in UnitListKind::ALL {
            self.process_unit_orders(kind);
        }

        // In C++ this is `Remote_ProcessNetPackets()`; in max_core the command queue
        // is applied at the start of the tick (see `tick`), hence pass.

        if !self.orders_pending {
            self.process_pending_attacks();
        }

        // `UnitsManager_PendingAirGroupLeader` → `Access_ProcessNewGroupOrder`:
        // the leader stays in the field until the group path is allowed (C++).
        if let Some(leader) = self.pending_air_group_leader {
            if crate::access::process_new_group_order(self, leader) {
                self.pending_air_group_leader = None;
            }
        }

        // `UnitEvent_UnitEvents`: Process() each, then Clear().
        let events = std::mem::take(&mut self.unit_events);
        for event in &events {
            crate::events::process_unit_event(self, event);
        }
        self.unit_events.clear();

        self.reset_bob_state = self.bob_effect_quota > 0;
    }

    /// `UnitsManager_ProcessUnitOrders` — a walk over one list.
    ///
    /// C++ iterates `SmartList` from `Begin()` to a fixed `End()`;
    /// here — a snapshot of the list ids at the start of the walk. Units removed during
    /// the walk are skipped (as in C++: the `SmartList` iterator after
    /// `Remove` of the current node is not continued), ones added to the start/end
    /// of the list are not visited in this pass.
    ///
    /// In Turn Based a foreign team's unit is **frozen** ([`Self::order_pass_frozen`]):
    /// its orders wait for its own turn. The engine-driven combat states (a reaction
    /// shot, a death blast) are the only foreign work executed here.
    pub fn process_unit_orders(&mut self, kind: UnitListKind) {
        let ids = self.lists[kind.index()].clone();
        for id in ids {
            let Some(unit) = self.unit(id) else { continue };
            if self.order_pass_frozen(unit) {
                continue;
            }
            unit_order::process_order(self, id);
        }
    }

    /// The head of `UnitsManager_PendingAttacks` (`units_manager.cpp:1884-1930`).
    fn process_pending_attacks(&mut self) {
        if self.pending_attacks.is_empty() {
            // `UnitsManager_AssessAttacks()` — checking delayed reactions.
            crate::combat::assess_attacks(self);
            return;
        }

        let id = self.pending_attacks[0];
        let Some(unit) = self.unit(id).cloned() else {
            self.pending_attacks.remove(0);
            return;
        };

        if unit.hits == 0 || unit.state == UnitOrderState::Destroy {
            // The attacker dies — `DestroyUnit` ends its attack.
            self.pending_attacks.remove(0);
        } else if unit.orders != UnitOrder::Fire {
            // The hit animation only pauses fire; any other
            // order cancels the attack.
            if unit.orders != UnitOrder::Explode || unit.prior_orders != UnitOrder::Fire {
                self.end_attack(id);
                self.pending_attacks.remove(0);
            }
        } else if unit.shots > 0 {
            if let Some(unit) = self.unit_mut(id) {
                unit.state = UnitOrderState::AttackBeginning;
            }
            self.pending_attacks.remove(0);
        } else {
            self.end_attack(id);
            let mut unit = unit;
            unit_order::restore_orders(&mut unit);
            if unit.orders == UnitOrder::Fire {
                // Failure: the deferred order was fire.
                unit.orders = UnitOrder::Await;
                unit.state = UnitOrderState::ExecutingOrder;
            }
            self.write_unit(id, unit);
            self.pending_attacks.remove(0);
        }
    }

    // -----------------------------------------------------------------------
    // End of turn (DESIGN §5.3, `game_manager.cpp:2042-2087`)
    // -----------------------------------------------------------------------

    /// Opening of the end-of-turn route drain — `GameManager_TeamTurnTurnBased` /
    /// `GameManager_TeamTurnConcurrent` "waiting for units to finish moving":
    ///
    /// ```c
    /// while (Access_AreTaskEventsPending()) {
    ///     GameManager_ProgressTurn();     // one ProcessTick(false)
    /// }
    /// ```
    ///
    /// (`game_manager.cpp:488-490` after `UpdateGui` of the team, and `:549-558`
    /// for the concurrent round close). The team's `06` has already run and the
    /// phase is `GAME_STATE_9_END_TURN`; every following [`Self::tick`] is the
    /// oracle's `GameManager_ProgressTurn` (`game_manager.cpp:2586`) — a full
    /// `GameManager_ProcessTick(false)`: `UnitsManager_ProcessOrders` with the
    /// movement, `UnitsManager_AssessAttacks` (reaction fire) and the
    /// `UnitEvent_UnitEvents` (the emergency stops queued by
    /// `Access_UpdateMapStatus`).
    ///
    /// The movement of the closing team is **not** walked here: as in the oracle it
    /// stays in the tick loop, paced by the simulation-wide movement budget
    /// ([`Self::grant_movement_budget`]), so the simulation walks the route at the
    /// speed the frame draws it — the intercept, the shot and the death then happen
    /// on the cell the player sees.
    ///
    /// The pending set is the oracle's movement predicate, not only the routes being
    /// walked: a move order that was just issued (`ORDER_STATE_INIT`, no path yet —
    /// the map click of the oracle and the port's `ORDER_MOVE`/`INIT` group/air
    /// packet) is requested and walked inside the drain too
    /// ([`Self::task_events_pending`]), so the unit moves **at the turn end** and
    /// not during the next team's turn.
    ///
    /// Returns `true` while a movement order is still pending: the caller has to keep
    /// ticking before the turn may close ([`Self::closing_turn_pending`]).
    pub(crate) fn begin_end_turn_movement(&mut self, team: TeamId, timer_zero: bool) -> bool {
        self.closing_turn = Some(ClosingTurn {
            team,
            passes: 0,
            timer_zero,
        });

        self.task_events_pending(team)
    }

    /// Whether a turn close is in progress ([`ClosingTurn`]).
    pub(crate) fn closing_turn_active(&self) -> bool {
        self.closing_turn.is_some()
    }

    /// Whether the closing team still has a route to walk — the port of the
    /// oracle's `while (Access_AreTaskEventsPending())` predicate
    /// ([`Self::task_events_pending`]). `false` when no turn is closing.
    pub(crate) fn closing_turn_pending(&self) -> bool {
        self.closing_turn
            .as_ref()
            .is_some_and(|closing| self.task_events_pending(closing.team))
    }

    /// The team whose turn is closing, if any.
    pub(crate) fn closing_turn_team(&self) -> Option<TeamId> {
        self.closing_turn.as_ref().map(|closing| closing.team)
    }

    /// `GameManager_TurnTimerValue == 0` for the turn that is closing
    /// ([`ClosingTurn::timer_zero`]).
    ///
    /// `GroundPath::Execute` reads it at a blocked cell: with the turn clock still
    /// running the unit asks for a new path and keeps walking
    /// (`Paths_RequestPath` → `ORDER_STATE_NEW_ORDER`, `groundpath.cpp:419-423`);
    /// with the clock at zero the order stops and the route is dropped
    /// (`UnitInfo::BlockedOnPathRequest`, `:417-418`). The rule applies to the
    /// whole simulation (every unit's order pass), exactly like the oracle's
    /// global `GameManager_GameState`/`GameManager_TurnTimerValue` pair, hence a
    /// state query rather than a parameter of the order pass.
    pub(crate) fn turn_timer_zero(&self) -> bool {
        self.closing_turn
            .as_ref()
            .is_some_and(|closing| closing.timer_zero)
    }

    /// Ends the closing state (the drain is over).
    pub(crate) fn end_closing_turn(&mut self) -> Option<TeamId> {
        self.closing_turn.take().map(|closing| closing.team)
    }

    /// Passes the closing drain has run (diagnostics and tests).
    pub(crate) fn closing_turn_passes(&self) -> u32 {
        self.closing_turn
            .as_ref()
            .map(|closing| closing.passes)
            .unwrap_or(0)
    }

    /// Credit one routed unit gains per tick, in [`DRAIN_UNITS_PER_PIXEL`] units.
    ///
    /// `fast_movement` ("Double Unit Steps") doubles it, as C++
    /// `GameManager_FastMovement` doubles the movement velocity
    /// (`unitinfo.cpp:1742`).
    fn movement_units_per_tick(&self) -> i64 {
        if self.fast_movement {
            DRAIN_UNITS_PER_TICK * 2
        } else {
            DRAIN_UNITS_PER_TICK
        }
    }

    /// Largest number of whole pixels one order pass may advance.
    ///
    /// One tick's budget rounded up: `ceil(64 / 15) = 4`…`5` pixels at the normal
    /// pace, `9` with `fast_movement`. A banked credit (a cell boundary or a blocked
    /// pass) never makes the sprite jump farther than this in one frame.
    fn movement_pixel_cap(&self) -> i64 {
        (self.movement_units_per_tick() + DRAIN_UNITS_PER_PIXEL - 1) / DRAIN_UNITS_PER_PIXEL
    }

    /// End cell of the route the unit is walking (the credit key).
    fn route_end(unit: &UnitInfo) -> (i16, i16) {
        unit.path
            .as_ref()
            .map(UnitPath::end)
            .unwrap_or((unit.grid.x, unit.grid.y))
    }

    /// Whole pixels the order pass of `id` may advance this tick.
    ///
    /// The credit is granted per tick by [`Self::grant_movement_budget`]; a route
    /// that starts **during** a pass (a path request completed, a fresh order) gets
    /// one tick's allowance here, so the first pixel of the route moves on the same
    /// pass — as the oracle's `ExecuteMove` → `Move` does.
    pub(crate) fn movement_pixels(&mut self, id: UnitId) -> i64 {
        let units = self.movement_units_per_tick();
        let cap = self.movement_pixel_cap();
        let end = self.unit(id).map(Self::route_end).unwrap_or((0, 0));

        let entry = self.movement_budget.entry(id).or_insert(MovementCredit {
            credit: units,
            end,
            air: None,
        });

        if entry.end != end {
            entry.credit = units;
            entry.end = end;
            entry.air = None;
        }

        (entry.credit / DRAIN_UNITS_PER_PIXEL).min(cap)
    }

    /// Charges the movement budget of `id` by the `pixels` its order pass advanced.
    ///
    /// A blocked pass advances nothing and costs nothing: the oracle's
    /// `UnitInfo::RegisterMovementWait` retry keeps one attempt per tick, as before.
    /// The credit may go slightly negative on an air step whose rounded pixel
    /// position advanced one pixel more than the axis charge of the same pass; the
    /// next grant covers it, so the pace self-corrects.
    pub(crate) fn spend_movement(&mut self, id: UnitId, pixels: i64) {
        if pixels <= 0 {
            return;
        }

        if let Some(entry) = self.movement_budget.get_mut(&id) {
            entry.credit -= pixels * DRAIN_UNITS_PER_PIXEL;
        }
    }

    /// Sub-step phase of the air segment `path` for `id`, started from the unit's
    /// current pixel ([`AirCredit::new`]) when the segment is new.
    pub(crate) fn air_credit(
        &mut self,
        id: UnitId,
        path: &crate::unit::AirPath,
        unit: &UnitInfo,
    ) -> Option<&mut AirCredit> {
        let entry = self.movement_budget.get_mut(&id)?;

        match entry.air {
            Some(phase) if phase.matches(path) => {}
            _ => entry.air = Some(AirCredit::new(path, unit)),
        }

        entry.air.as_mut()
    }

    /// Grants this tick's movement budget to every routed unit — called before
    /// [`Self::process_orders`].
    ///
    /// The budget is granted to **all** units walking a route, of every team and in
    /// every phase, not only to the closing team: the simulation itself walks the
    /// pixels at [`MOVEMENT_CELLS_PER_SECOND`], so the frame can draw every unit on
    /// its simulation pixel and a shot always lands where the sprite is.
    ///
    /// The credit banks at most [`DRAIN_CREDIT_CAP`] (two ticks), and the pass moves
    /// at most [`Self::movement_pixel_cap`] pixels, so a unit blocked by another one
    /// does not sprint when the blocker leaves. A new route (a different end cell)
    /// starts with a fresh credit: the movement must not inherit the debt of the
    /// previous route.
    fn grant_movement_budget(&mut self) {
        let units = self.movement_units_per_tick();

        if let Some(closing) = self.closing_turn.as_mut() {
            closing.passes = closing.passes.saturating_add(1);
        }

        let mut moving: Vec<(UnitId, (i16, i16))> = Vec::new();
        for kind in UnitListKind::ALL {
            for id in self.unit_list(kind) {
                let Some(unit) = self.unit(*id) else { continue };

                if !paced_movement(unit) {
                    continue;
                }

                // A frozen foreign route banks no credit: it stands still until its
                // own turn ([`Self::order_pass_frozen`]).
                if self.order_pass_frozen(unit) {
                    continue;
                }

                moving.push((*id, Self::route_end(unit)));
            }
        }

        // Units that stopped walking (out of speed, halted, destroyed) drop out —
        // the next route starts with a fresh credit.
        self.movement_budget
            .retain(|id, _| moving.iter().any(|(moving_id, _)| moving_id == id));

        for (id, end) in moving {
            // A fresh entry starts from zero so this tick's grant is the first
            // allowance; an existing route banks it (capped).
            let entry = self.movement_budget.entry(id).or_insert(MovementCredit {
                credit: 0,
                end,
                air: None,
            });

            if entry.end != end {
                entry.credit = units;
                entry.end = end;
                entry.air = None;
            } else {
                entry.credit = (entry.credit + units).min(DRAIN_CREDIT_CAP.max(units));
            }
        }
    }

    /// `Access_AreTaskEventsPending` (`access.cpp:2269-2306`) — the predicate of the
    /// turn-close drain
    /// (`while (Access_AreTaskEventsPending()) GameManager_ProgressTurn();`,
    /// `game_manager.cpp:488-490`, `:549-558`).
    ///
    /// # Scope: the closing team only (owner decision 2026-12-04)
    ///
    /// The oracle walks every team's lists because its `UnitsManager_ProcessOrders`
    /// runs for every unit in `GAME_STATE_8_IN_GAME`; the Turn Based invariant is
    /// nonetheless that a team's orders belong to **its own** turn: they were given
    /// and executed while that team's turn was active and are completed by the drain
    /// of that team's own turn close. A foreign team's unit must therefore be
    /// **frozen** until its own turn starts: it neither holds this boundary nor is
    /// processed by it (see [`Self::order_pass_frozen`]). Reading the oracle's
    /// predicate globally (`68427f6e`) let a foreign route/site work spill into the
    /// closing team's turn — the owner's live defect "a GREEN unit walks during RED's
    /// turn".
    ///
    /// The **movement** part of the oracle predicate is ported here verbatim, for the
    /// closing team:
    ///
    /// ```c
    /// ((*it).GetOrder() == ORDER_MOVE && (*it).GetOrderState() != ORDER_STATE_EXECUTING_ORDER) ||
    /// ((*it).GetOrder() == ORDER_MOVE_TO_UNIT && (*it).GetOrderState() != ORDER_STATE_EXECUTING_ORDER) ||
    /// ((*it).GetOrder() == ORDER_MOVE_TO_ATTACK && (*it).GetOrderState() != ORDER_STATE_EXECUTING_ORDER)
    /// ```
    ///
    /// i.e. **every movement order that has not stopped yet** — not only the route
    /// being walked ([`UnitInfo::route_pending`]: a path plus
    /// `IN_PROGRESS`/`IN_TRANSITION`). A move order that was just given is in
    /// `ORDER_STATE_INIT` and has **no path yet** (the oracle's human map click,
    /// `GameManager_SetUnitOrder`, `game_manager.cpp:4152-4194`; the port's
    /// `ORDER_MOVE`/`INIT` packet 08 for a group leader / an aircraft,
    /// `hud::build_group_move_order`/`build_air_move_order`), and the path request
    /// states (`NEW_ORDER`, `MOVE_GETTING_PATH`, `ISSUING_PATH`) are pending too.
    ///
    /// Without those states the turn closed **before** the unit started: the order
    /// was then executed on a following tick, i.e. during the next team's turn
    /// (manual defect "units with an assigned route do not walk it at the end of the
    /// turn"). This predicate keeps the turn open for them, so the drain
    /// ([`Self::begin_end_turn_movement`]) runs the ordinary order pass
    /// ([`Self::process_orders`] → `UnitsManager_ProcessOrderMove` →
    /// `GroundPath::Execute`) and the unit walks its route with the remaining
    /// `speed` — exactly the rules of a move during the player's own turn.
    ///
    /// The drain is bounded: `GroundPath::Execute` stops at `speed == 0`
    /// (`Paths_CalculateStep` false → `ORDER_STATE_EXECUTING_ORDER`, the rest of the
    /// route kept) and at a blocked step (`BlockedOnPathRequest`), and the
    /// synchronous pathfinding resolves a request on the next tick, so the predicate
    /// turns false within the route length.
    ///
    /// The oracle's tape/scaling/activation clauses (`ORDER_AWAIT_TAPE_POSITIONING`,
    /// `ORDER_AWAIT_SCALING`, `ORDER_ACTIVATE`, `ORDER_AWAIT_DISABLE|STEAL`) are kept
    /// for the closing team: a constructor still preparing its construction site or a
    /// building still scaling finishes that work inside its own turn close instead of
    /// leaving it to the next team. They are **not** read from foreign teams any more:
    /// that work is frozen by [`Self::order_pass_frozen`] and resumes in the foreign
    /// team's own turn.
    ///
    /// Deviation from the oracle: the generic `ORDER_STATE_INIT` clause stays out.
    /// The movement clauses below already cover an `INIT` move order
    /// (`state != EXECUTING_ORDER`), and the scripted driver issues `Sentry`/`INIT`
    /// (its stale-attack release) — the oracle's generic `INIT` clause would hold such
    /// a turn forever (manual defect of the scripted slot). The closing team's own
    /// "would fire next pass" case is kept as the port's addition (`1a17d71d`): a
    /// volley must not be split by the turn boundary, so the close waits for every
    /// round of the closing team's own attack.
    fn task_events_pending(&self, team: TeamId) -> bool {
        for kind in UnitListKind::ALL {
            for id in self.unit_list(kind) {
                let Some(unit) = self.unit(*id) else { continue };

                // The closing team's own orders only (`owner decision 2026-12-04`:
                // a foreign team is frozen until its turn).
                if unit.team != team {
                    continue;
                }

                // `access.cpp:2273-2280` — the order/state pairs the oracle counts as
                // a pending task event.
                if matches!(
                    unit.orders,
                    UnitOrder::Fire
                        | UnitOrder::Explode
                        | UnitOrder::Activate
                        | UnitOrder::AwaitTapePositioning
                        | UnitOrder::AwaitDisableUnit
                        | UnitOrder::AwaitStealUnit
                        | UnitOrder::AwaitScaling
                ) || unit.state == UnitOrderState::Destroy
                    || (unit.has_move_order() && unit.state != UnitOrderState::ExecutingOrder)
                {
                    return true;
                }

                // A unit whose next order pass would fire again
                // (`UnitsManager_PursueEnemy`, `units_manager.cpp:3516`).
                if self.unit_attack_ready_to_fire(unit) {
                    return true;
                }

                // The port's builder route (`ORDER_BUILD` + a path,
                // `UnitInfo::route_pending`, `ORDER_STATE_IN_PROGRESS`): the closing
                // team's own walked route holds its close (the oracle lists no
                // `ORDER_BUILD` route clause).
                if unit.route_pending() {
                    return true;
                }
            }
        }

        // `access.cpp:2308-2313`: `UnitsManager_DelayedAttackTargets[team]` — the
        // closing team's scheduled reactions are still pending.
        if self
            .delayed_attack_targets
            .get(team.0 as usize)
            .is_some_and(|targets| !targets.is_empty())
        {
            return true;
        }

        // `UnitsManager_Units[team]` (`units_manager.cpp:3526`): the unit picked for
        // the delayed reaction has not been converted to `ORDER_FIRE` yet (a weapon
        // that just came into range, or a tick with `OrdersPending`). Waiting here
        // keeps the shot in the closing team's own turn.
        if !self.disable_fire && self.units_active[team.0 as usize].is_some() {
            return true;
        }

        false
    }

    /// The team whose orders the current tick may execute, or `None` when every
    /// team acts.
    ///
    /// * Turn Based: the closing team while its turn close drains, otherwise the
    ///   active team ([`Self::closing_turn`] / [`Self::active_turn_team`]);
    /// * every other mode (`SimultaneousMoves`, the real-time `Unknown` mode and a
    ///   network lockstep match): all teams act — the oracle processes every unit
    ///   list and `GameManager_IsActiveTurn` is true for all of them.
    fn order_pass_team(&self) -> Option<TeamId> {
        if self.play_mode != PlayMode::TurnBased {
            return None;
        }

        Some(
            self.closing_turn
                .as_ref()
                .map_or(self.active_turn_team, |closing| closing.team),
        )
    }

    /// Whether `unit`'s order pass is frozen this tick — the Turn Based law that only
    /// the acting team's orders execute (owner decision 2026-12-04).
    ///
    /// A foreign team's unit waits for its own turn. Two engine-driven combat states
    /// are **not** player orders and stay live: a reaction shot (`ORDER_FIRE`, issued
    /// by `UnitsManager_CheckReaction`/`CheckDelayedReactions`, `units_manager.cpp:4709`,
    /// `:4888`) and the death blast (`ORDER_EXPLODE`/`ORDER_STATE_DESTROY`,
    /// `UnitsManager_StartExplosion`). Without them a sentry could not answer a mover
    /// and a dying unit's animation would freeze on the map until its own turn.
    ///
    /// **Projectiles and their effects** (`MISSILE_UNIT`: the particle list) are the
    /// third such state: they are spawned by the engine (`combat::prepare_fire`,
    /// `unitinfo.cpp:4788-4803`), carry `ORDER_MOVE`, and must always fly — the oracle
    /// has no per-team freeze at all (`UnitsManager_ProcessOrders` walks every list,
    /// `units_manager.cpp:1860-1878`), so a fired projectile lands in the same turn,
    /// whoever's turn it is. Freezing one is not a cosmetic stall: its presence keeps
    /// the global particle gate of `UnitsManager_PursueEnemy`
    /// (`units_manager.cpp:3566-3569`, `unit_order.rs`'s `pursue_enemy`) closed for
    /// **every** attacker, including the closing team's own, while
    /// [`Self::task_events_pending`] waits for exactly that shot through
    /// [`Self::unit_attack_ready_to_fire`] — the turn close then never converges
    /// (owner's "on turn 24 the turns stopped passing"; `QA-SOAK-CLOSE-HANG`).
    fn order_pass_frozen(&self, unit: &UnitInfo) -> bool {
        let Some(acting) = self.order_pass_team() else {
            return false;
        };

        if unit.team == acting
            || unit.orders == UnitOrder::Fire
            || unit.orders == UnitOrder::Explode
            || unit.state == UnitOrderState::Destroy
        {
            return false;
        }

        unit.flags & unit_flags::MISSILE_UNIT == 0
    }

    /// `true` when the next order pass would turn `unit`'s attack order into a shot.
    ///
    /// The same conditions as the firing branch of `UnitsManager_PursueEnemy`
    /// (`units_manager.cpp:3516-3568`): the order is `ORDER_MOVE_TO_ATTACK` in
    /// `ORDER_STATE_EXECUTING_ORDER`, the target is alive and visible (an immobile
    /// target is pursued without visibility), the unit has rounds and ammo, and the
    /// attack position is inside `ATTRIB_RANGE`. A unit waiting on its delayed
    /// reaction (`MoveFinished`) is not counted: the reaction clears before the next
    /// turn, not inside this drain.
    fn unit_attack_ready_to_fire(&self, unit: &UnitInfo) -> bool {
        if self.disable_fire
            || unit.hits == 0
            || unit.orders != UnitOrder::MoveToAttack
            || unit.state != UnitOrderState::ExecutingOrder
            || unit.shots == 0
            || unit.ammo == 0
            || unit.delayed_reaction != 0
        {
            return false;
        }

        let Some(enemy) = unit.enemy_unit.and_then(|enemy| self.unit(enemy)) else {
            return false;
        };

        if enemy.hits == 0
            || enemy.team == unit.team
            || enemy.orders == UnitOrder::Idle
            || (!enemy.is_visible_to_team(unit.team) && enemy.speed != 0)
        {
            return false;
        }

        let range = unit
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_RANGE);
        let position = crate::access::get_attack_position(self, unit, enemy);

        crate::access::is_within_attack_range(self, unit, position, range)
    }

    /// `GameManager_RefreshOrders` (`game_manager.cpp:838-891`), the economy part —
    /// run when a team **ends its turn**, before the `06` packet.
    ///
    /// C++ order (for every complex of the team):
    /// 1. `Access_UpdateResourcesTotal(complex)` — the complex stocks are recomputed
    ///    from its buildings: `Cargo_GetNetProduction + Cargo_GetInventory`
    ///    (`access.cpp:912`), i.e. **the mining of the turn is credited here**;
    /// 2. `GameManager_OptimizeProduction(team, complex, is_player, true)` — the
    ///    shortage is determined **after** the income and resolved by re-allocating
    ///    production / pausing constructions (`production_manager.cpp:830-901`).
    ///
    /// The port runs it in [`crate::events`]' `06` application, so every peer
    /// computes it deterministically at the same lockstep point.
    pub(crate) fn refresh_orders(&mut self, team: TeamId) {
        if self.teams.get(team.0 as usize).is_none() {
            return;
        }

        let complexes: Vec<crate::team::ComplexId> = self
            .team_units
            .get(team.0 as usize)
            .map(|units| {
                units
                    .complexes
                    .iter()
                    .map(|complex| complex.complex_id())
                    .collect()
            })
            .unwrap_or_default();

        // `Access_UpdateResourcesTotal(complex)` for each complex.
        self.update_complex_resources(team);

        let is_player = self
            .teams
            .get(team.0 as usize)
            .is_some_and(|info| info.team_type == TeamKind::Player);

        // `GameManager_OptimizeProduction`: the shortage is checked on the
        // **credited** stocks (the end-of-turn income of point 1), exactly as C++.
        for complex in complexes {
            let _ = crate::power::optimize_complex(self, team, complex, None, None, is_player);
        }

        // `Access_RenewAttackOrders` (`game_manager.cpp:865-866` after the complex
        // loop): a move/attack order that stopped in `EXECUTING_ORDER` while the unit
        // still has movement points is re-entered in `ORDER_STATE_INIT`, so the turn
        // close finishes the approach and the remaining rounds of the attack in the
        // team's **own** turn instead of leaving them to the next turn
        // (`access.cpp:1174-1193`). The drain of the close then walks the remaining
        // `speed`: without the renewal a route stopped at `speed == 0` was never
        // resumed (`process_order_move` handles `EXECUTING_ORDER` without a path
        // continuation), so an approach longer than one turn's movement stalled.
        self.renew_attack_orders(team);
    }

    /// `Access_RenewAttackOrders` (`access.cpp:1174-1193`) - the end-of-turn renewal
    /// of a stopped move/attack order.
    ///
    /// Oracle:
    ///
    /// ```c
    /// if (unit->HasMoveOrder() && unit->GetOrderState() == ORDER_STATE_EXECUTING_ORDER) {
    ///     if (unit->team == team && unit->speed > 0 && unit->engine == 2)
    ///         UnitsManager_SetNewOrder(unit, unit->GetOrder(), ORDER_STATE_INIT);
    /// }
    /// ```
    ///
    /// A group member is handled through `Access_GroupAttackOrder(unit, 0)`
    /// (`access.cpp:1181-1183`, `:1218-1289`) for the group's first unit. The
    /// renewal is what keeps an attack volley and a multi-turn approach inside their
    /// own turn: the turn-close drain re-enters the order, the unit walks the rest of
    /// the approach and `UnitsManager_PursueEnemy` fires every remaining round at the
    /// target (`unit_attack_ready_to_fire` holds the close between the rounds).
    fn renew_attack_orders(&mut self, team: TeamId) {
        for kind in [UnitListKind::MobileLandSea, UnitListKind::MobileAir] {
            let ids = self.lists[kind.index()].clone();
            for id in ids {
                let Some(unit) = self.unit(id).cloned() else {
                    continue;
                };
                if unit.team != team {
                    continue;
                }

                // `(*it).GetFirstFromUnitList()`: the group's leader gets the group
                // order; the other members are expanded from it.
                if let Some(members) = self.group_members(id) {
                    if members.first() == Some(&id) {
                        crate::access::group_attack_order(self, id, false);
                    }
                    continue;
                }

                if unit.has_move_order()
                    && unit.state == UnitOrderState::ExecutingOrder
                    && unit.speed > 0
                    && unit.engine == 2
                {
                    let order = unit.orders;
                    self.set_order(id, order, UnitOrderState::Init);
                }
            }
        }
    }

    /// Full start of a team's turn — C++ `GameManager_ManageEconomy` followed by
    /// `GameManager_ProgressBuildState` (`game_manager.cpp:2058`, `:8183`).
    ///
    /// The order is the oracle's and it is what makes the resource timing correct:
    /// 1. `ManageEconomy` — `OptimizeComplexes` (income credits + shortage), then
    ///    `UpdateProductions` (`UnitInfo::UpdateProduction`: the mobile builder pays
    ///    raw material, the complex stock is distributed over the storages,
    ///    speed/shots are reset), then resupply and research progress;
    /// 2. `ProgressBuildState` — `ResearchMenu_NewTurn`, then `SpawnNewUnits`
    ///    (the factory pays from the **already credited and distributed** complex
    ///    material and advances/complete the construction), then the complexes are
    ///    recomputed and optimized once more.
    ///
    /// The previous port ran `progress_build_state` for every team at the round
    /// close — i.e. **before** the next `manage_economy` — so a factory was charged
    /// and judged shortage-stricken on the previous turn's storages, before this
    /// turn's mining income had been credited (manual defect "resources are not
    /// spent/credited at the end of the turn").
    pub(crate) fn start_team_turn(&mut self, team: TeamId) {
        self.manage_economy(team);

        // `ResearchMenu_NewTurn(team)` is the first step of `ProgressBuildState`.
        let research = self.advance_research(team);
        self.research_events.extend(research);

        let events = crate::production::progress_build_state(self, team);
        self.production_events.extend(events);
    }

    /// `GameManager_ManageEconomy` — updating the team's production, supply and
    /// research at the start of its turn.
    pub(crate) fn manage_economy(&mut self, team: TeamId) {
        // `team_units->OptimizeComplexes(team)` (`teamunits.cpp:170`):
        // `Access_UpdateResourcesTotal(complex)` — the complex stocks (including
        // mine mining by their `raw/fuel/gold_mining`) are recomputed at the start
        // of the turn; then `ProductionManager_OptimizeProduction` — turning
        // power producers on, turning consumers off on a deficit and
        // pausing constructions (`production_manager.cpp:830-901`).
        let complexes: Vec<crate::team::ComplexId> = self
            .team_units
            .get(team.0 as usize)
            .map(|units| {
                units
                    .complexes
                    .iter()
                    .map(|complex| complex.complex_id())
                    .collect()
            })
            .unwrap_or_default();

        self.update_complex_resources(team);

        for complex in &complexes {
            let _ = crate::power::optimize_complex(self, team, *complex, None, None, false);
        }

        for kind in [
            UnitListKind::MobileLandSea,
            UnitListKind::Stationary,
            UnitListKind::MobileAir,
        ] {
            let ids = self.lists[kind.index()].clone();
            for id in ids {
                let Some(unit) = self.unit(id) else { continue };
                if unit.team != team {
                    continue;
                }
                let mut unit = unit.clone();
                self.update_production(&mut unit);
                self.write_unit(id, unit);
            }
        }

        for kind in [
            UnitListKind::MobileLandSea,
            UnitListKind::Stationary,
            UnitListKind::MobileAir,
        ] {
            let ids = self.lists[kind.index()].clone();
            for id in ids {
                let Some(unit) = self.unit(id) else { continue };
                if unit.team != team || unit.orders == UnitOrder::Disable {
                    continue;
                }
                let mut unit = unit.clone();
                self.resupply(&mut unit);
                self.write_unit(id, unit);
            }
        }

        // Repeated optimization is **not** needed here: `update_production` does not
        // reset the pause of stationary factories (its decision was made by
        // `ProductionManager_OptimizeProduction` above), and
        // `Access_UpdateResourcesTotal` after distributing storages would restore the
        // complex cache to "inventory + mining" (C++ `ManageEconomy` does not do this).
        if let Some(team_info) = self.teams.get_mut(team.0 as usize) {
            for index in 0..RESEARCH_TOPIC_COUNT {
                let topic = team_info.research_topics[index];
                if topic.allocation != 0 && topic.turns_to_complete == 0 {
                    // `ResearchMenu_UpdateResearchProgress(team, i, 0)`:
                    // compute turns for the new level (C++ `manage_economy`).
                    crate::research::update_research_progress(
                        &mut team_info.research_topics[index],
                        crate::research::RESEARCH_TOPIC_FACTORS[index],
                        0,
                    );
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Research (P6: `researchmenu.cpp` / `upgradecontrol.cpp`)
    // -----------------------------------------------------------------------

    /// `ResearchMenu_UpdateResearchProgress(team, topic, allocation)` —
    /// change the number of a topic's research centers and recompute progress.
    pub fn update_research_progress(
        &mut self,
        team: TeamId,
        topic: ResearchTopic,
        allocation: i32,
    ) {
        let index = topic as usize;
        if index >= RESEARCH_TOPIC_COUNT {
            return;
        }
        let Some(team_info) = self.teams.get_mut(team.0 as usize) else {
            return;
        };
        crate::research::update_research_progress(
            &mut team_info.research_topics[index],
            crate::research::RESEARCH_TOPIC_FACTORS[index],
            allocation,
        );
    }

    /// The current allocation of research centers by topic (C++
    /// `TeamInfo::research_topics[i].allocation`).
    pub fn research_allocation(&self, team: TeamId) -> [u32; RESEARCH_TOPIC_COUNT] {
        let mut result = [0u32; RESEARCH_TOPIC_COUNT];
        if let Some(info) = self.teams.get(team.0 as usize) {
            for (index, topic) in info.research_topics.iter().enumerate() {
                result[index] = topic.allocation;
            }
        }
        result
    }

    /// `ResearchMenu_OnClick_Done` (`researchmenu.cpp:518`): apply the new
    /// allocation of centers by topic.
    ///
    /// For each enabled `RESEARCH` center: if the target allocation
    /// has room for its topic — keep it; otherwise move it to the first topic with
    /// room (updating allocation `-1/+1`), and if there is no room — turn it off
    /// (`ORDER_POWER_OFF`/`INIT`, as in C++).
    ///
    /// Returns the actual allocation (C++ does not guarantee the sum equals the number
    /// of centers if the target exceeds the number of centers).
    ///
    /// This is the port of the whole `Done` handler; packet 09 carries the same
    /// `target` array, so [`crate::events::apply_packet_09`] delegates here and the
    /// owner and the peers run identical code.
    pub fn set_research_allocation(
        &mut self,
        team: TeamId,
        target: [u32; RESEARCH_TOPIC_COUNT],
    ) -> [u32; RESEARCH_TOPIC_COUNT] {
        let mut remaining = target;
        let ids = self.lists[UnitListKind::Stationary.index()].clone();

        for id in ids {
            let Some(unit) = self.unit(id).cloned() else {
                continue;
            };
            if unit.team != team
                || unit.unit_type != UnitType::ResearchCentre
                || unit.orders != UnitOrder::PowerOn
            {
                continue;
            }

            let old_index = unit.research_topic as usize;
            if old_index < RESEARCH_TOPIC_COUNT && remaining[old_index] > 0 {
                remaining[old_index] -= 1;
                continue;
            }

            let Some(new_index) = remaining.iter().position(|count| *count > 0) else {
                let mut unit = unit;
                unit_order::set_new_order_int(&mut unit, UnitOrder::PowerOff, UnitOrderState::Init);
                self.write_unit(id, unit);
                continue;
            };

            let mut unit = unit;
            if old_index < RESEARCH_TOPIC_COUNT {
                self.update_research_progress(team, unit.research_topic, -1);
            }
            let Some(new_topic) = ResearchTopic::try_from(new_index as u8).ok() else {
                continue;
            };
            unit.research_topic = new_topic;
            self.update_research_progress(team, new_topic, 1);
            remaining[new_index] -= 1;
            self.write_unit(id, unit);
        }

        self.research_allocation(team)
    }

    /// `ResearchMenu_NewTurn(team)` — the team's research turn: deduct
    /// allocation, complete levels, apply upgrades to current values.
    pub fn advance_research(&mut self, team: TeamId) -> Vec<crate::research::ResearchEvent> {
        let index = team.0 as usize;
        if index >= TEAM_SLOTS {
            return Vec::new();
        }
        let teams = &mut self.teams;
        let team_units = &mut self.team_units;
        crate::research::research_new_turn(&mut team_units[index], &mut teams[index], team)
    }

    /// Takes the research events of the last turn (for the HUD log).
    pub(crate) fn take_research_events(&mut self) -> Vec<crate::research::ResearchEvent> {
        std::mem::take(&mut self.research_events)
    }

    /// Takes combat sound events (for `AudioPlayer`).
    ///
    /// Accumulated by `PrepareFire`/`UnitsManager_StartExplosion`; the client reads
    /// them (`max_app::App::collect_combat_sounds`) right after the tick.
    pub(crate) fn take_unit_sounds(&mut self) -> Vec<UnitSound> {
        std::mem::take(&mut self.unit_sounds)
    }

    /// Takes the "enemy spotted" reports of the local player's team
    /// (`UnitInfo::SpotByTeam` → `RadarPing`, `unitinfo.cpp:2833-2834`).
    ///
    /// The facade turns them into [`crate::universe::GameEvent::EnemySpotted`];
    /// the client shows the `MESSAGE_BOX_NOTICE` «Enemy %s in radar range.»
    /// (`GameManager_NotifyEvent`, `game_manager.cpp:3458-3470`).
    pub(crate) fn take_spotted_reports(&mut self) -> Vec<UnitId> {
        std::mem::take(&mut self.spotted_reports)
    }

    /// Takes the sabotage reports — a successful capture or disable
    /// ([`SabotageReport`]).
    ///
    /// The facade turns them into [`crate::universe::GameEvent::Sabotage`]; the
    /// client shows the `GameManager_NotifyEvent` message and the voice
    /// (`game_manager.cpp:3445-3527`, `units_manager.cpp:4339-4488`).
    pub(crate) fn take_sabotage_reports(&mut self) -> Vec<SabotageReport> {
        std::mem::take(&mut self.sabotage_reports)
    }

    /// `UnitInfo::UpdateProduction` (`unitinfo.cpp:2904`) — reset of speeds,
    /// shots, supply and **distribution of the complex stock over building storages** at
    /// the start of the turn.
    ///
    /// The exact C++ order:
    /// 1. a mobile builder in `ORDER_BUILD` pays with raw material
    ///    (`Cargo_GetRawConsumptionRate`), having first cut `build_rate` to
    ///    `BuildMenu_GetMaxPossibleBuildRate`;
    /// 2. `COMMTWR` in `ORDER_POWER_ON` adds gold to the team
    ///    (`Cargo_GetGoldConsumptionRate` = 5);
    /// 3. `GREENHSE` in `ORDER_POWER_ON` — `++storage` and `++team_points`;
    /// 4. shots/speed/disable;
    /// 5. if the unit has a complex — `storage = min(complex.<field>,
    ///    ATTRIB_STORAGE)`, `complex.<field> -= storage`.
    ///
    /// Step 5 is the "mine mining → storages" transfer: `Access_UpdateResourcesTotal`
    /// (see [`Self::update_complex_resources`]) puts the mining into the complex field,
    /// and here it is distributed over storages (`ADUMP`/`FDUMP`/`GOLDSM` etc.).
    /// The remainder beyond the `ATTRIB_STORAGE` sum stays in the complex field and is lost
    /// on the next recomputation — as in C++.
    pub fn update_production(&mut self, unit: &mut UnitInfo) {
        let team_index = unit.team.0 as usize;

        // The mobile builder's pause flag is recomputed every turn:
        // only the payment branch below sets `true`. The pause of a **stationary**
        // factory belongs to `ProductionManager::progress` (the power
        // optimizer) and is not reset here — otherwise the shutdown decision
        // would be lost between `ManageEconomy` and `ProgressBuildState`.
        if unit.is_ground() || unit.is_amphibious() {
            unit.build_paused = false;
        }

        if unit.orders == UnitOrder::Build
            && unit.state != UnitOrderState::UnitReady
            && (unit.is_ground() || unit.is_amphibious())
        {
            let max_rate = crate::production::max_possible_build_rate(
                unit.unit_type,
                i32::from(unit.build_time),
                i32::from(unit.storage),
            );

            if max_rate >= 0 {
                unit.build_rate = unit.build_rate.min(max_rate as u16);
            }

            let target_turns = unit
                .build_list
                .first()
                .and_then(|unit_type| {
                    self.team_units.get(team_index).map(|units| {
                        units
                            .current_unit_values(*unit_type as u16)
                            .get_attribute(ATTRIB_TURNS)
                    })
                })
                .unwrap_or(0);

            let skip_for_ai = self
                .teams
                .get(team_index)
                .is_some_and(|info| info.team_type == TeamKind::Computer)
                && self.ai.settings.opponent >= crate::enums::Opponent::Master as u8
                && target_turns <= 1;

            if !skip_for_ai {
                // C++ `storage -= Cargo_GetRawConsumptionRate(unit_type,
                // build_rate)` (`unitinfo.cpp:2914`) charges raw material **always**
                // and lets the storage go negative; `GameManager_SpawnNewUnits`
                // then advances `build_time` anyway, and the construction
                // "completes on debt". The port must keep the resource
                // non-negative, so charging happens only with
                // a sufficient remainder, and an unpaid turn is marked
                // `build_paused` — such a turn makes no progress
                // (`production::spawn_units`).
                let cost = cargo_raw_consumption_rate(unit.unit_type, i32::from(unit.build_rate));

                if cost > 0 {
                    if i32::from(unit.storage) >= cost {
                        unit.storage -= cost as i16;
                    } else {
                        unit.build_paused = true;
                    }
                }
            }
        }

        if unit.unit_type == UnitType::GoldRefinery && unit.orders == UnitOrder::PowerOn {
            if let Some(team_units) = self.team_units.get_mut(team_index) {
                let reserves = team_units.gold();
                let income = cargo_gold_consumption_rate(UnitType::GoldRefinery).max(0) as u32;
                team_units.set_gold(reserves.wrapping_add(income));
            }
        }

        if unit.unit_type == UnitType::EcoSphere && unit.orders == UnitOrder::PowerOn {
            unit.storage = unit.storage.wrapping_add(1);

            if let Some(info) = self.teams.get_mut(team_index) {
                info.team_points = info.team_points.wrapping_add(1);
            }
        }

        let base = unit.base_values;
        let rounds = base.get_attribute(ATTRIB_ROUNDS);

        if rounds > 0 {
            if rounds > i32::from(unit.ammo) {
                unit.shots = unit.ammo;
            } else if rounds != i32::from(unit.shots) {
                unit.shots = rounds as u8;
            }
        }

        unit.speed = base.get_attribute(ATTRIB_SPEED) as u16;

        if unit.speed > 0 {
            for spotted in unit.spotted_by_team.iter_mut() {
                *spotted = false;
            }
        }

        if unit.orders == UnitOrder::Disable
            || (unit.orders == UnitOrder::Idle && unit.prior_orders == UnitOrder::Disable)
        {
            if unit.team != TeamId::ALIEN {
                // A disable that ended at zero stays zero.
                if unit.disabled_turns_remaining > 0 {
                    unit.disabled_turns_remaining -= 1;
                }

                if unit.disabled_turns_remaining == 0 {
                    if unit.orders == UnitOrder::Idle {
                        unit.prior_orders = UnitOrder::Await;
                        unit.prior_state = UnitOrderState::ExecutingOrder;
                    } else {
                        unit_order::restore_orders(unit);

                        // A hit during disable left DISABLE
                        // as a deferred order; `RestoreOrders` preserves it
                        // for powered buildings.
                        if unit.orders == UnitOrder::Disable {
                            unit.prior_orders = UnitOrder::PowerOff;
                            unit.prior_state = UnitOrderState::ExecutingOrder;

                            unit_order::restore_orders(unit);
                        }
                    }
                }
            }
        }

        if unit.state == UnitOrderState::ReadyToExecuteOrder {
            unit.state = UnitOrderState::ExecutingOrder;
        }

        // `if (complex) { storage = min(complex-><field>, ATTRIB_STORAGE);
        // complex-><field> -= storage; }` (`unitinfo.cpp:3004`).
        if let Some(complex) = unit.complex {
            let capacity = unit.base_values.get_attribute(ATTRIB_STORAGE);
            let cargo = cargo_type_of(unit.unit_type);

            let pulled = state_complex_pull(self, unit.team, complex, cargo, capacity);

            if let Some(value) = pulled {
                unit.storage = value as i16;
            }
        }
    }

    /// `UnitInfo::Resupply` (`unitinfo.cpp:2885`) — ammo replenishment from
    /// the complex stock (`Complex::GetCargoInfo` + `Complex::Transfer(-1,0,0)`)
    /// and regeneration.
    ///
    /// `Regenerate()` (green alien units) is absent from the model —
    /// TODO, as in the rest of the port.
    pub fn resupply(&mut self, unit: &mut UnitInfo) {
        if unit.is_complex_member()
            && unit.base_values.get_attribute(ATTRIB_ATTACK) > 0
            && unit.base_values.get_attribute(ATTRIB_ROUNDS) > i32::from(unit.ammo)
        {
            let Some(complex) = unit.complex else {
                return;
            };
            let (materials, _) = crate::alloc::get_cargo_info(self, unit.team, complex);

            if materials.raw > 0 {
                unit.ammo = unit.base_values.get_attribute(ATTRIB_AMMO) as u8;
                crate::transfer::complex_transfer(self, unit.team, complex, -1, 0, 0);
            }
        }
    }

    /// `GameManager_UpdateScoreGraph` (`game_manager.cpp:2078`): shift the score
    /// graph one place left, the last element — the team's current points.
    pub fn update_score_graph(&mut self) {
        for team in 0..PLAYER_TEAM_COUNT {
            let points = self.teams[team].team_points;
            let graph = &mut self.teams[team].score_graph;
            graph.copy_within(1..SCORE_GRAPH_LEN, 0);
            graph[SCORE_GRAPH_LEN - 1] = points as i16;
        }
    }

    /// `GameManager_AreTeamsFinishedTurn` (`game_manager.cpp:2520`) — the
    /// concurrent round barrier: every playing team has finished its turn.
    pub fn are_teams_finished_turn(&self) -> bool {
        self.first_unfinished_playing_slot().is_none()
    }

    /// The first playing slot whose team has not finished the round
    /// (`GameManager_AreTeamsFinishedTurn`); `None` — all playing teams finished.
    fn first_unfinished_playing_slot(&self) -> Option<usize> {
        (0..PLAYER_TEAM_COUNT).find(|&team| {
            let info = &self.teams[team];
            info.team_type != TeamKind::None
                && info.team_type != TeamKind::Eliminated
                && !info.finished_turn
        })
    }

    // -----------------------------------------------------------------------
    // Team-turn machine (`GameManager_TeamTurnTurnBased` /
    // `GameManager_TeamTurnConcurrent`, `GameManager_GameLoop`)
    // -----------------------------------------------------------------------

    /// The team the next [`Self::next_team`] call will start; `None` — the next
    /// call closes the round ([`TurnEvent::RoundClosed`]/[`TurnEvent::GameOver`]).
    ///
    /// Read-only peek: the application layer needs it for the values C++ takes
    /// *before* the transition (`WinLoss_Status` before `GameManager_TeamTurnFinish`,
    /// `GameManager_PlayerTeam` before `GameManager_UpdateGui` switches it).
    pub fn upcoming_team(&self) -> Option<TeamId> {
        (self.round_team..PLAYER_TEAM_COUNT).find_map(|team| {
            let kind = self.teams[team].team_type;
            (kind != TeamKind::None && kind != TeamKind::Eliminated).then_some(TeamId(team as u8))
        })
    }

    /// Enters a round of the turn machine: resets the round cursor, as
    /// `GameManager_TeamTurnTurnBased` starts its loop at `PLAYER_TEAM_RED`
    /// (`game_manager.cpp:458`).
    ///
    /// The economy of every team is managed by [`Self::next_team`] at the start
    /// of that team's turn (`GameManager_ManageEconomy` inside the C++ loop).
    ///
    /// A **loaded** match does not use this entry: its starting slot is
    /// `GameManager_ActiveTurnTeam`, not `PLAYER_TEAM_RED`, and the economy of that
    /// team must not run again — see [`Self::resume_round`].
    pub(crate) fn begin_round(&mut self) {
        self.round_team = 0;
    }

    /// Resumes the team-turn machine at the saved active team after a V70 load
    /// (`GAME_STATE_10_LOAD_GAME`, `game_manager.cpp:458-480`).
    ///
    /// C++ starts the `for` loop of `GameManager_TeamTurnTurnBased` at
    /// `GameManager_ActiveTurnTeam` (`:458`), skips `GameManager_ManageEconomy`
    /// (`:462-464`) and `GameManager_ProgressBuildState` (`:2450/2468/2484`) for the
    /// loaded phase, and starts **one** team: the load branch breaks out of the loop
    /// after the first `GameManager_UpdateGui` (`:476-480`). This method is that one
    /// step of the loop body:
    ///
    /// * the round cursor is armed at `active_turn_team` (the slot V70 stores in
    ///   `SaveLoad_Load`, `saveload.cpp:905-910`), because the C++ loop variable is
    ///   not part of the save;
    /// * the first playing slot at or after it is started ([`Self::upcoming_team`]
    ///   skips `TEAM_TYPE_NONE`/`TEAM_TYPE_ELIMINATED`, as the C++ loop condition
    ///   does);
    /// * [`TeamTurnEntry::Resumed`] skips the economy/build-progress start-of-turn
    ///   work and keeps the loaded phase.
    ///
    /// Returns `None` when no playing slot is left at or after the saved active
    /// team — C++ then never enters the loop body (`for` bound reached).
    pub(crate) fn resume_round(&mut self) -> Option<TurnEvent> {
        // `GameManager_TeamTurnTurnBased` loop start for the load phase
        // (`game_manager.cpp:458`).
        self.round_team = usize::from(self.active_turn_team.0);
        let team = self.upcoming_team()?;
        Some(self.start_team(team, TeamTurnEntry::Resumed))
    }

    /// One step of the team-turn machine (`GameManager_TeamTurnTurnBased`,
    /// `game_manager.cpp:451-498`; `GameManager_TeamTurnConcurrent`,
    /// `game_manager.cpp:500-581`; the `GameManager_GameLoop` body, `:651-665`).
    ///
    /// Finds the next playing slot (skipping `TEAM_TYPE_NONE`/`TEAM_TYPE_ELIMINATED`),
    /// resets its `finished_turn`, runs `GameManager_ManageEconomy(team)` (round
    /// start only — a loaded match resumes through [`Self::resume_round`], which
    /// skips it), sets `GameManager_ActiveTurnTeam`/`GameManager_GameState` and, for
    /// a computer team, calls `Ai_BeginTurn(team)` — the `GameManager_UpdateGui`
    /// switch (`game_manager.cpp:2430-2488`). For a human team it switches
    /// `GameManager_PlayerTeam` (`:2445`) and returns [`TurnEvent::Human`].
    ///
    /// # Both play modes
    ///
    /// The port iterates the slots sequentially in **both** modes, because the
    /// caller owns the simulation ticks and several teams cannot be advanced
    /// "at once": a `SimultaneousMoves` round visits the same slots in the same
    /// order as a `TurnBased` one, so the observable state evolution does not
    /// depend on the mode (the C++ `TeamTurnConcurrent` economy/AI pass is
    /// expanded into the per-team turn starts, the same order RED..GRAY).
    /// The concurrent contract is kept where it is deterministic:
    ///
    /// * the round closes only through [`Self::end_round`], and in
    ///   `SimultaneousMoves` it additionally waits for the
    ///   [`Self::are_teams_finished_turn`] barrier (`TeamTurnConcurrent`'s
    ///   `while (!GameManager_AreTeamsFinishedTurn())`): if a playing team has
    ///   not finished, the cursor is re-armed on it instead of closing;
    /// * packets 00/52/45 stay with the caller ([`Self::step_begin_turn_barrier`],
    ///   [`Self::step_end_turn_barrier`], [`Self::step_crc_barrier`] and the
    ///   matching `*_barrier_reached` predicates), so `TurnBarrierFsm` keeps the
    ///   network wait/retransmit.
    pub(crate) fn next_team(&mut self) -> TurnEvent {
        loop {
            let Some(team) = self.upcoming_team() else {
                // Cursor exhausted: the concurrent oracle does not close the
                // round until every playing team finished (`TeamTurnConcurrent`).
                if self.play_mode == PlayMode::SimultaneousMoves && !self.are_teams_finished_turn()
                {
                    if let Some(slot) = self.first_unfinished_playing_slot() {
                        self.round_team = slot;
                        continue;
                    }
                }

                // `GameManager_GameLoop`: `GameManager_TeamTurnFinish` → next round.
                return if self.end_round() {
                    TurnEvent::GameOver
                } else {
                    TurnEvent::RoundClosed
                };
            };

            // A round start enters the team with its economy — the C++ loop body
            // (`game_manager.cpp:462-464`).
            return self.start_team(team, TeamTurnEntry::RoundStart);
        }
    }

    /// One started team of the loop body: `finished_turn` reset, the start-of-turn
    /// work selected by `entry`, `GameManager_ActiveTurnTeam`/phase, the round
    /// cursor moved past the team and the AI start.
    ///
    /// The caller owns the slot selection ([`Self::next_team`] scans a whole round,
    /// [`Self::resume_round`] starts exactly one saved slot).
    fn start_team(&mut self, team: TeamId, entry: TeamTurnEntry) -> TurnEvent {
        let slot = team.0 as usize;
        let kind = self.teams[slot].team_type;

        // `GameManager_TeamTurnTurnBased`: `finished_turn` is reset before
        // `GameManager_UpdateGui` (`game_manager.cpp:472`).
        self.teams[slot].finished_turn = false;

        if entry == TeamTurnEntry::RoundStart {
            // `GameManager_ManageEconomy(team)` + `GameManager_ProgressBuildState(team)`
            // of the team turn start (`game_manager.cpp:462-464`, `:2450/2468/2484`).
            // The load branch skips both: the economy of the saved team was already
            // applied before the save.
            self.start_team_turn(team);
        }

        // `GameManager_UpdateGui`: `GameManager_ActiveTurnTeam = team` (`:2411`).
        // The phase is `GAME_STATE_11_TURN_ACTIVE` on a round start (`:2423`), but
        // the loaded `SaveLoadMenu_GameState` on a resume (`:2417`); the port has no
        // 8/11 split (`InGame` is its active phase), so the loaded value is kept.
        self.active_turn_team = team;
        // A new turn belongs to the slot's configured leader again: the
        // `BuiltinForTurn` fallback of the previous turn does not outlive it
        // (`ai-plugin-design.md` §4.5).
        if let Some(fallback) = self.builtin_fallback.get_mut(slot) {
            *fallback = false;
        }
        if entry == TeamTurnEntry::RoundStart {
            self.game_state = GameStateType::InGame;
        }
        // The cursor moves past the started team: after the turn is closed
        // by packet 06 the next step continues with the following slot.
        self.round_team = slot + 1;

        match kind {
            TeamKind::Player => {
                // `TEAM_TYPE_PLAYER`: the local player owns the turn.
                self.player_team = team;
                TurnEvent::Human(team)
            }
            // Engine seam (`ai-plugin-design.md` §3.3): a slot led by an external
            // order source starts **without** `Ai_BeginTurn` and reports
            // `TurnEvent::Driver`; everything else about the turn start (economy,
            // phase, round cursor) is the same. The default map is all-`Builtin`,
            // so this arm never runs in a match that did not ask for a driver.
            TeamKind::Computer if self.slot_driver(team) == SlotDriver::External => {
                TurnEvent::Driver(team)
            }
            _ => {
                // `TEAM_TYPE_COMPUTER`: `Ai_BeginTurn(team)`. A local match
                // never has `TEAM_TYPE_REMOTE` teams, so the remote branch of
                // `GameManager_UpdateGui` has no event of its own here. C++ starts
                // the AI unconditionally, also for the load phase
                // (`game_manager.cpp:2478`).
                self.ai_begin_turn(team);
                TurnEvent::Computer(team)
            }
        }
    }

    /// `GameManager_TeamTurnFinish` (`game_manager.cpp:583`) and the transition
    /// to the next round: [`Self::finish_turn`] (victory check, `finished_turn`
    /// reset, score graph, `turn_counter += 1`, production/research turns),
    /// then [`Self::begin_round`].
    ///
    /// Returns `true` when the match is over
    /// ([`crate::victory::check_end_game_conditions`]) — then the turn counter
    /// stays and no next round is entered, as in C++.
    pub(crate) fn end_round(&mut self) -> bool {
        let over = self.finish_turn();

        if !over {
            self.begin_round();
        }

        over
    }

    /// The common end-of-turn barrier counter (packet 52) if **all** playing
    /// teams sent the same value — `Remote_ServerWaitBarrier`
    /// (`max-brh-docs/protocol.md` §8.6: "waits until all remote teams send
    /// the same counter value").
    ///
    /// `None` — the barrier is not assembled yet (or the teams diverged).
    pub fn end_turn_barrier(&self) -> Option<u8> {
        self.common_barrier(|state, team| state.turn_indices[team])
    }

    /// The common start-of-turn barrier counter (packet 00) — the analog of
    /// [`Self::end_turn_barrier`] by `Remote_FrameSyncCounter`
    /// (`Remote_WaitBeginTurnAcknowledge`, `remote.cpp:1876-1933`).
    ///
    /// `None` — not all playing teams entered the round with one counter.
    pub fn begin_turn_barrier(&self) -> Option<u8> {
        self.common_barrier(|state, team| state.frame_sync_counter[team])
    }

    /// `Remote_StateSyncIndices[team]` — the last applied index of 54.
    #[cfg(test)]
    #[inline]
    pub fn state_sync_index(&self, team: TeamId) -> u8 {
        self.state_sync_indices
            .get(team.0 as usize)
            .copied()
            .unwrap_or(0)
    }

    /// The common next-turn number of the CRC barrier (packet 45): all playing
    /// teams agree. `None` — the barrier is not assembled (desync/waiting).
    pub fn crc_barrier(&self) -> Option<u8> {
        self.common_barrier(|state, team| state.next_turn_indices[team])
    }

    // -----------------------------------------------------------------------
    // Barrier steppers (the local team's pre-increment, `remote.cpp`)
    //
    // The read-only `*_barrier()` above are the "all playing teams agree" view;
    // the "every peer reported this value" view the network FSM needs is below
    // (`*_barrier_reached`). Both stay in the deterministic core: the counters
    // are simulation state (`snapshot_bytes`), so the UI must not write them.
    // -----------------------------------------------------------------------

    /// `Remote_WaitBeginTurnAcknowledge`: `++Remote_FrameSyncCounter[team]` —
    /// the own team's 00 counter of the round (`remote.cpp`). Pre-increment like
    /// C++, so the first report is 1. Returns the new counter.
    pub(crate) fn step_begin_turn_barrier(&mut self, team: TeamId) -> u8 {
        let Some(counter) = self.frame_sync_counter.get(team.0 as usize).copied() else {
            return 0;
        };
        let counter = counter.wrapping_add(1);
        self.frame_sync_counter[team.0 as usize] = counter;
        counter
    }

    /// `Remote_WaitEndTurnAcknowledge`: `++Remote_TurnIndices[team]` — the own
    /// team's 52 counter of the round (`remote.cpp`). Returns the new counter.
    pub(crate) fn step_end_turn_barrier(&mut self, team: TeamId) -> u8 {
        let Some(counter) = self.turn_indices.get(team.0 as usize).copied() else {
            return 0;
        };
        let counter = counter.wrapping_add(1);
        self.turn_indices[team.0 as usize] = counter;
        counter
    }

    /// `Remote_CheckDesync`: `++Remote_NextTurnIndices[team]` — the own team's 45
    /// index of the round (`remote.cpp`). Returns the new index.
    pub(crate) fn step_crc_barrier(&mut self, team: TeamId) -> u8 {
        let Some(index) = self.next_turn_indices.get(team.0 as usize).copied() else {
            return 0;
        };
        let index = index.wrapping_add(1);
        self.next_turn_indices[team.0 as usize] = index;
        index
    }

    /// Packet 00 barrier: every remote team (`TEAM_TYPE_REMOTE`) reports
    /// `counter` in `Remote_FrameSyncCounter` (`Remote_WaitBeginTurnAcknowledge`,
    /// `remote.cpp:1876-1933`).
    pub fn begin_turn_barrier_reached(&self, counter: u8) -> bool {
        self.remote_barrier_reached(|state, team| state.frame_sync_counter[team], counter)
    }

    /// Packet 52 barrier: every remote team reports `counter` in
    /// `Remote_TurnIndices` (`Remote_WaitEndTurnAcknowledge`).
    pub fn end_turn_barrier_reached(&self, counter: u8) -> bool {
        self.remote_barrier_reached(|state, team| state.turn_indices[team], counter)
    }

    /// Packet 45 barrier: every remote team reports `index` in
    /// `Remote_NextTurnIndices` (`Remote_CheckDesync`).
    pub fn crc_barrier_reached(&self, index: u8) -> bool {
        self.remote_barrier_reached(|state, team| state.next_turn_indices[team], index)
    }

    /// Whether every remote team (`TEAM_TYPE_REMOTE`) reports the expected value
    /// (`None` — trivially true, e.g. a local match).
    fn remote_barrier_reached(&self, value: impl Fn(&Self, usize) -> u8, expected: u8) -> bool {
        (0..PLAYER_TEAM_COUNT)
            .filter(|&team| self.teams[team].team_type == TeamKind::Remote)
            .all(|team| value(self, team) == expected)
    }

    /// `GameManager_RefreshOrders`: the team finished its turn — the phase
    /// becomes `GAME_STATE_9_END_TURN`, which [`Self::finish_turn`] requires.
    ///
    /// Packet 06 sets it for `TurnBased` only ([`crate::events::apply_command`],
    /// `remote.cpp:1949`); the sequential loop closes **every** team turn through
    /// this phase, so the caller forces it after 06 — the state change stays in
    /// the deterministic core.
    pub(crate) fn enter_end_turn(&mut self) {
        self.game_state = GameStateType::EndTurn;
    }

    /// The common barrier value by teams (`None` — no agreement).
    ///
    /// `None`/`Eliminated` teams do not participate (as in `Remote_ServerWaitBarrier`).
    fn common_barrier(&self, value: impl Fn(&Self, usize) -> u8) -> Option<u8> {
        let mut common: Option<u8> = None;

        for team in 0..PLAYER_TEAM_COUNT {
            let kind = self.teams[team].team_type;
            if kind == TeamKind::None || kind == TeamKind::Eliminated {
                continue;
            }

            match common {
                None => common = Some(value(self, team)),
                Some(expected) if expected == value(self, team) => {}
                Some(_) => return None,
            }
        }

        common
    }

    /// `GameManager_IsActiveTurn` (`game_manager.cpp:8296`).
    pub fn is_active_turn(&self, team: TeamId) -> bool {
        self.active_turn_team == team
            || self.play_mode == PlayMode::SimultaneousMoves
            || self.play_mode == PlayMode::Unknown
            || self.teams[team.0 as usize].team_type == TeamKind::Remote
    }

    /// Who leads `team`'s slot ([`SlotDriver`]) — `Builtin` for an out-of-range slot.
    ///
    /// The map is the engine seam of `ai-plugin-design.md` §3.3; it is read only by
    /// [`Self::start_team`] and by `Ai_CheckEndTurn`, so the engine never learns what
    /// a driver *is* (N3, N9).
    #[inline]
    pub fn slot_driver(&self, team: TeamId) -> SlotDriver {
        self.slot_drivers
            .get(usize::from(team.0))
            .copied()
            .unwrap_or(SlotDriver::Builtin)
    }

    /// Assigns the slot leader ([`SlotDriver`]).
    ///
    /// Install/config call, not a command: the assignment belongs to the match setup
    /// (`LocalSetup::team_drivers` locally, the lobby/server configuration remotely)
    /// and is deliberately **not** part of the snapshot/CRC — the simulation state
    /// does not depend on it, only which events the turn machine reports.
    pub fn set_slot_driver(&mut self, team: TeamId, driver: SlotDriver) {
        if let Some(slot) = self.slot_drivers.get_mut(usize::from(team.0)) {
            *slot = driver;
        }
    }

    /// Whether the port's own AI runs `team`'s current turn — the built-in slot, or an
    /// external slot whose turn the fallback ladder handed over
    /// ([`Self::begin_builtin_fallback`]).
    #[inline]
    pub fn builtin_drives_turn(&self, team: TeamId) -> bool {
        self.slot_driver(team) == SlotDriver::Builtin
            || self
                .builtin_fallback
                .get(usize::from(team.0))
                .copied()
                .unwrap_or(false)
    }

    /// Hands `team`'s **current** turn to the port's own AI — the `BuiltinForTurn`
    /// fallback of `ai-plugin-design.md` §4.5.
    ///
    /// The slot stays `SlotDriver::External` (the driver keeps it for the following
    /// turns), but `Ai_BeginTurn` runs now and `Ai_CheckEndTurn` is allowed to close
    /// this turn (the flag is reset by the next [`Self::start_team`]). The flag is
    /// match runtime state and **not** part of the snapshot/CRC.
    ///
    /// Returns `false` when the slot is not `External` (nothing to hand over).
    pub fn begin_builtin_fallback(&mut self, team: TeamId) -> bool {
        if self.slot_driver(team) != SlotDriver::External {
            return false;
        }

        let Some(slot) = self.builtin_fallback.get_mut(usize::from(team.0)) else {
            return false;
        };
        *slot = true;

        self.ai_begin_turn(team);

        true
    }

    /// `GameManager_TeamTurnFinish` (`game_manager.cpp:583`) — closing the turn:
    /// victory/defeat check (P7), `finished_turn` reset, score graph,
    /// turn counter.
    ///
    /// Returns `true` if the game is over
    /// ([`crate::victory::check_end_game_conditions`] — a port of
    /// `menu_check_end_game_conditions`): then C++ does not reset
    /// `finished_turn` and does not increment the turn counter.
    pub(crate) fn finish_turn(&mut self) -> bool {
        if self.game_state != GameStateType::EndTurn {
            return false;
        }
        self.game_state = GameStateType::InGame;

        // `menu_check_end_game_conditions(GameManager_TurnCounter, …, false)`.
        if crate::victory::check_end_game_conditions(self) {
            return true;
        }

        for team in 0..PLAYER_TEAM_COUNT {
            self.teams[team].finished_turn = false;
        }

        self.update_score_graph();
        self.turn_counter += 1;

        // `GameManager_TeamTurnFinish` → the next round's `GameManager_UpdateGui`:
        // in a **sequential** (local/hot-seat) match each team's
        // `ManageEconomy`/`ProgressBuildState` pair runs at its own turn start
        // ([`Self::start_team_turn`] from `start_team`). A **concurrent/network**
        // match closes the round through the barrier FSM and never starts a team
        // individually, so the C++ `TeamTurnConcurrent` pass is expanded here:
        // `ManageEconomy` for every team, then `ProgressBuildState` for every team
        // (`game_manager.cpp:507-522`, `Leader`/`UpdateGui`).
        self.production_events.clear();
        self.research_events.clear();
        self.industry_message = None;

        if self.network_game {
            for team in 0..PLAYER_TEAM_COUNT {
                let kind = self.teams[team].team_type;
                if kind == TeamKind::None || kind == TeamKind::Eliminated {
                    continue;
                }

                self.start_team_turn(TeamId(team as u8));
            }
        }

        false
    }

    /// Takes the production events of the last turn (for the HUD log).
    pub(crate) fn take_production_events(&mut self) -> Vec<crate::production::ProductionEvent> {
        std::mem::take(&mut self.production_events)
    }

    /// Appends a line to the complex power message — C++
    /// `ComposeIndustryMessage`/`DrawResourceMessage`
    /// (`production_manager.cpp:308-330/792-804`).
    pub fn push_industry_message(&mut self, message: impl Into<String>) {
        let message = message.into();

        if message.is_empty() {
            return;
        }

        match &mut self.industry_message {
            Some(buffer) => {
                if !buffer.ends_with('\n') {
                    buffer.push('\n');
                }
                buffer.push_str(&message);
            }
            None => self.industry_message = Some(message),
        }
    }

    /// Takes the accumulated power message (for `hud.hint`).
    pub(crate) fn take_industry_message(&mut self) -> Option<String> {
        self.industry_message.take()
    }

    // -----------------------------------------------------------------------
    // Tick loop (DESIGN §5.1, `GameManager_ProcessTick`, `game_manager.cpp:5144`)
    // -----------------------------------------------------------------------

    /// One simulation tick.
    ///
    /// Order (C++ `GameManager_ProcessTick`):
    /// 1. `PathsManager.PollResults()` — path results (P5);
    /// 2. apply input commands (`Remote_Synchronize`/`ProcessNetPackets`);
    /// 3. if the phase ≠ `TURN_ACTIVE` — `UnitsManager_ProcessOrders()`;
    /// 4. if the phase ≠ `TURN_ACTIVE` and there is no `OrdersPending`: `Ai_CheckReactions`
    ///    via the `update_flag` alternation, `DispatchJobs`, `Ai_CheckReactions`,
    ///    `Ai_CheckEndTurn`.
    pub(crate) fn tick(&mut self) {
        tracy_zone!("GameState::tick");

        // Combat sounds accumulate until the client reads them (`App::collect_combat_sounds`
        // right after the tick). Headless runs do not take them, so the queue
        // is trimmed: events are a UI report, not game state.
        const MAX_UNIT_SOUNDS: usize = 256;
        if self.unit_sounds.len() > MAX_UNIT_SOUNDS {
            let excess = self.unit_sounds.len() - MAX_UNIT_SOUNDS;
            self.unit_sounds.drain(0..excess);
        }

        // 1. `ResourceManager_GetPathsManager().PollResults()` — P5.
        self.poll_path_results();

        // 2. Input commands: in arrival order.
        self.apply_pending_commands();

        // 3. Orders. Every routed unit receives the movement budget of this tick
        //    before the pass; the pass advances at most that many whole pixels and
        //    charges them as it moves. The simulation walks the route at the visual
        //    pace ([`MOVEMENT_CELLS_PER_SECOND`]) in **every** phase, so the frame
        //    can draw each unit on the simulation pixel and a shot/intercept always
        //    lands where the sprite is.
        if self.game_state != GameStateType::TurnActive {
            self.grant_movement_budget();
            self.process_orders();
        }

        // 4. AI reactions and end of turn.
        if self.game_state != GameStateType::TurnActive && !self.orders_pending {
            if self.update_flag {
                self.check_reactions();
            }

            self.update_flag = !self.update_flag;

            self.dispatch_path_jobs();
            self.check_reactions();
            self.check_end_turn();
        }
    }

    /// Applies all accumulated commands via [`crate::events::apply_command`].
    pub(crate) fn apply_pending_commands(&mut self) -> usize {
        crate::events::apply_pending(self)
    }

    /// Enqueues a command (in receive order).
    pub(crate) fn enqueue(&mut self, command: Command) {
        self.commands.push(command);
    }

    /// `ResourceManager_GetPathsManager().PollResults()` — P5 pathfinding.
    ///
    /// Synchronously computes and applies all requests in submission order
    /// (DESIGN risk 2): the `GameState::path_requests` queue.
    fn poll_path_results(&mut self) {
        crate::pathfinding::poll_results(self);
    }

    /// `ResourceManager_GetPathsManager().DispatchJobs()` — in the synchronous model
    /// the work is done in [`Self::poll_path_results`]; the call site is kept
    /// so that the tick order matches C++ (DESIGN §5.1).
    fn dispatch_path_jobs(&mut self) {
        crate::pathfinding::dispatch_jobs(self);
    }

    /// `Ai_CheckReactions` (`ai.cpp:407`) — AI reactions to spotted targets,
    /// processing the reminder queue via the `Ai_AiReactionState` alternation.
    fn check_reactions(&mut self) {
        tracy_zone!("check_reactions");

        crate::ai::ai_check_reactions(self);
    }

    /// `Ai_CheckEndTurn` (`ai.cpp:239)` — checking end-of-turn conditions.
    ///
    /// For computer teams the decision is made by the AI player
    /// (`AiPlayer::CheckEndTurn`); humans and remote teams finish the turn
    /// with packet 06.
    pub(crate) fn check_end_turn(&mut self) {
        crate::ai::ai_check_end_turn(self);
    }

    // -----------------------------------------------------------------------
    // Canonical state digest (for determinism tests, groundwork for P7/crc)
    // -----------------------------------------------------------------------

    /// The canonical byte digest of the state.
    ///
    /// Encodes **only** simulation fields in a deterministic order:
    /// map (surface + resources), settings affecting the sim, the five unit
    /// lists (insertion order), the unit's `OrderData`, live attacks, the phase and
    /// barriers. The format is an explicit little-endian writer without `serde` and without
    /// map iteration (DESIGN §6.4): it is the groundwork for `crc.rs` (P7) and a snapshot for
    /// comparing two runs.
    ///
    /// Why not `save.rs`: `save.rs` is the V70 format of the real game's **save
    /// file**; there is no `GameState → V70` writer yet (P7, DESIGN §8.2 item 5), and
    /// the digest must be stable between runs already at P4.
    pub fn snapshot_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(4096 + self.unit_count() * 128);

        out.extend_from_slice(self.map.surface.to_bytes().as_slice());
        out.extend_from_slice(self.map.resources.to_le_bytes().as_slice());
        out.push(u8::from(self.network_game));
        out.push(u8::from(self.settings_effects));
        out.push(u8::from(self.disable_fire));
        out.push(u8::from(self.real_time));

        out.push(self.game_state as u8);
        out.push(self.play_mode as u8);
        put_i32(&mut out, self.turn_counter);
        out.push(self.active_turn_team.0);
        out.push(self.player_team.0);
        out.push(u8::from(self.update_flag));
        out.push(u8::from(self.orders_pending));
        out.push(u8::from(self.combat_effects_active));
        out.push(u8::from(self.delayed_reactions_pending));
        put_u32(&mut out, self.unit_id_counter);
        put_u32(&mut out, self.live_attack_counter);
        for word in self.rng.state() {
            put_u32(&mut out, word);
        }

        for team in 0..TEAM_SLOTS {
            let info = &self.teams[team];
            out.push(team as u8);
            out.push(info.team_type as u8);
            out.push(u8::from(info.finished_turn));
            out.push(info.team_clan as u8);
            put_u32(&mut out, info.team_points);
            put_u16(&mut out, info.number_of_objects_created);
            put_u32(&mut out, self.team_units[team].gold);
            for topic in &info.research_topics {
                put_u32(&mut out, topic.research_level);
                put_u32(&mut out, topic.turns_to_complete);
                put_u32(&mut out, topic.allocation);
            }
            for value in &info.score_graph {
                put_i16(&mut out, *value);
            }
            for value in &info.team_unit_counters {
                put_u32(&mut out, *value);
            }
            for value in &info.casualties {
                put_u32(&mut out, *value);
            }
            put_u32(&mut out, info.stats_gold_spent_on_upgrades);
            out.push(self.turn_indices[team]);
            out.push(self.next_turn_indices[team]);
            put_u16(&mut out, self.team_data_crc16[team]);
            out.push(self.frame_sync_counter[team]);
            out.push(self.frame_sync_counter2[team]);

            // Team complexes — C++ `TeamUnits::complexes` (ascending id
            // order maintained by `CreateComplex`): id, stocks and
            // building count. The `Complex::{raw,fuel,gold,power,workers}` fields
            // are the `Access_UpdateResourcesTotal` cache, but they affect the display and
            // `Complex::Transfer`, so they enter the snapshot/CRC (`state_digest`).
            let complexes = &self.team_units[team].complexes;
            put_u32(&mut out, complexes.len() as u32);
            for complex in complexes {
                put_i16(&mut out, complex.id);
                put_i16(&mut out, complex.raw);
                put_i16(&mut out, complex.fuel);
                put_i16(&mut out, complex.gold);
                put_i16(&mut out, complex.power);
                put_i16(&mut out, complex.workers);
                put_i16(&mut out, complex.buildings);
            }
        }

        put_u32(&mut out, self.pending_attacks.len() as u32);
        for id in &self.pending_attacks {
            put_u16(&mut out, id.0);
        }
        put_u32(&mut out, self.live_attacks.len() as u32);
        for attack in &self.live_attacks {
            put_u32(&mut out, attack.id);
            put_u32(&mut out, attack.targets.len() as u32);
            for target in &attack.targets {
                put_u16(&mut out, target.0);
            }
        }
        out.push(u8::from(self.pending_air_group_leader.is_some()));
        put_u32(&mut out, self.unit_events.len() as u32);

        // Delayed reactions (`UnitsManager_DelayedAttackTargets`).
        out.push(self.delayed_reactions_team.0);
        for targets in &self.delayed_attack_targets {
            put_u32(&mut out, targets.len() as u32);
            for id in targets {
                put_u16(&mut out, id.0);
            }
        }

        // Path request queue (order = submission order).
        put_u32(&mut out, self.path_requests.len() as u32);
        for request in &self.path_requests {
            put_u16(&mut out, request.unit.0);
            put_i16(&mut out, request.destination.x);
            put_i16(&mut out, request.destination.y);
            put_u32(&mut out, request.flags);
            put_i32(&mut out, request.minimum_distance);
            out.push(u8::from(request.board_transport));
        }

        // Group lists (`UnitInfoGroup`): group numbers by slot.
        put_u32(&mut out, self.groups.len() as u32);
        for group in &self.groups {
            match group {
                Some(members) => {
                    out.push(1);
                    put_u32(&mut out, members.len() as u32);
                    for id in members {
                        put_u16(&mut out, id.0);
                    }
                }
                None => out.push(0),
            }
        }
        put_u32(&mut out, self.unit_group.len() as u32);
        for group in &self.unit_group {
            put_u32(&mut out, group.unwrap_or(u32::MAX));
        }

        // Units: canonical order — five lists (+ units outside lists).
        let ids = self.snapshot_unit_ids();
        put_u32(&mut out, ids.len() as u32);
        for id in ids {
            let Some(unit) = self.unit(id) else { continue };
            let data = self.order_data(id);
            put_u16(&mut out, unit.id.0);
            put_u16(&mut out, unit.unit_type as u16);
            out.push(unit.team.0);
            out.push(unit.unit_id);
            out.push(unit.unit_list as u8);
            put_u32(&mut out, unit.flags);
            put_i16(&mut out, unit.grid.x);
            put_i16(&mut out, unit.grid.y);
            put_i16(&mut out, data.move_to.x);
            put_i16(&mut out, data.move_to.y);
            put_i16(&mut out, data.fire_on.x);
            put_i16(&mut out, data.fire_on.y);
            put_i16(&mut out, unit.target_grid.x);
            put_i16(&mut out, unit.target_grid.y);
            out.push(unit.orders as u8);
            out.push(unit.state as u8);
            out.push(unit.prior_orders as u8);
            out.push(unit.prior_state as u8);
            put_u16(&mut out, unit.hits);
            put_u16(&mut out, unit.speed);
            put_u16(&mut out, unit.group_speed);
            out.push(unit.shots);
            out.push(unit.move_and_fire);
            put_i16(&mut out, unit.storage);
            put_i16(&mut out, unit.experience);
            put_i16(&mut out, unit.transfer_cargo);
            out.push(unit.stealth_dice_roll);
            out.push(unit.ammo);
            out.push(unit.targeting_mode);
            out.push(unit.enter_mode);
            out.push(unit.firing_recoil_frames);
            out.push(unit.disabled_turns_remaining);
            out.push(unit.delayed_reaction);
            out.push(u8::from(unit.damaged_this_turn));
            out.push(u8::from(unit.disabled_reaction_fire));
            out.push(u8::from(unit.auto_survey));
            out.push(unit.research_topic as u8);
            out.push(unit.moved);
            out.push(unit.laying_state);
            put_u16(&mut out, unit.movement_wait_count);
            out.push(unit.build_time);
            out.push(unit.total_mining);
            out.push(unit.raw_mining);
            out.push(unit.fuel_mining);
            out.push(unit.gold_mining);
            put_u16(&mut out, unit.build_rate);
            out.push(u8::from(unit.repeat_build));
            out.push(unit.angle);
            out.push(unit.max_velocity);
            out.push(unit.velocity);
            out.push(unit.move_fraction);
            out.push(u8::from(unit.in_transit));
            put_i16(&mut out, unit.pin_count);
            put_u32(&mut out, unit.live_attack);
            out.push(u8::from(unit.tasks_enabled));
            put_u32(&mut out, unit.ai_state_bits);
            put_u16(&mut out, unit.connectors);
            put_u16(
                &mut out,
                unit.complex
                    .map(|complex| complex.0 as u16)
                    .unwrap_or(u16::MAX),
            );
            put_u16(&mut out, unit.parent_unit.map(|p| p.0).unwrap_or(u16::MAX));
            put_u16(&mut out, unit.enemy_unit.map(|p| p.0).unwrap_or(u16::MAX));
            put_u32(&mut out, unit.build_list.len() as u32);
            for unit_type in &unit.build_list {
                put_u16(&mut out, *unit_type as u16);
            }
            for visible in &unit.visible_to_team {
                out.push(u8::from(*visible));
            }
            for spotted in &unit.spotted_by_team {
                out.push(u8::from(*spotted));
            }
            match &unit.path {
                None => out.push(0),
                Some(UnitPath::Ground(path)) => {
                    out.push(1);
                    put_i16(&mut out, path.end_x);
                    put_i16(&mut out, path.end_y);
                    put_u32(&mut out, path.step_index);
                    put_u32(&mut out, path.steps.len() as u32);
                    for step in &path.steps {
                        out.push(step.x as u8);
                        out.push(step.y as u8);
                    }
                }
                Some(UnitPath::Air(path)) => {
                    out.push(2);
                    put_i16(&mut out, path.end_x);
                    put_i16(&mut out, path.end_y);
                    put_i16(&mut out, path.length);
                    out.push(path.angle as u8);
                }
                Some(UnitPath::Builder(path)) => {
                    out.push(3);
                    put_i16(&mut out, path.direction_x);
                    put_i16(&mut out, path.direction_y);
                }
            }
            // Unit attributes (`base_values`) — 14 fields.
            for attribute in 0..crate::unit_values::ATTRIB_COUNT {
                put_i16(&mut out, unit.base_values.get_attribute(attribute) as i16);
            }
        }

        // AI state (P6): tasks, reminders, players, heat maps.
        self.ai.digest_into(&mut out);

        out
    }
}

// ---------------------------------------------------------------------------
// Digest encoders
// ---------------------------------------------------------------------------

fn put_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_i16(out: &mut Vec<u8>, value: i16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_i32(out: &mut Vec<u8>, value: i32) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// `UnitInfo::UpdateProduction`, step 5: take from the complex up to `capacity`
/// resource units into the building storage (`storage = min(complex->field, ATTRIB_STORAGE)`,
/// `complex->field -= storage`). Returns the new `storage` value.
///
/// Complex fields are `int16_t` (C++), so the assignment truncates
/// (`wrapping_*`), even if `capacity` is greater.
fn state_complex_pull(
    state: &mut GameState,
    team: TeamId,
    complex: crate::team::ComplexId,
    cargo: CargoType,
    capacity: i32,
) -> Option<i32> {
    let target = state.complex_mut(team, complex.0 as u16)?;

    let value = match cargo {
        CargoType::Raw => {
            let value = i32::from(target.raw).min(capacity);
            target.raw = target.raw.wrapping_sub(value as i16);
            value
        }
        CargoType::Fuel => {
            let value = i32::from(target.fuel).min(capacity);
            target.fuel = target.fuel.wrapping_sub(value as i16);
            value
        }
        CargoType::Gold => {
            let value = i32::from(target.gold).min(capacity);
            target.gold = target.gold.wrapping_sub(value as i16);
            value
        }
        _ => return None,
    };

    Some(value)
}

// ---------------------------------------------------------------------------
// Helpers: complexes
// ---------------------------------------------------------------------------

impl GameState {
    /// A team complex by id (`TeamUnits::GetComplex`).
    pub fn complex(&self, team: TeamId, complex_id: u16) -> Option<&Complex> {
        self.team_units
            .get(team.0 as usize)?
            .complexes()
            .iter()
            .find(|complex| complex.id == complex_id as i16)
    }

    /// Mutable team complex by id.
    pub fn complex_mut(&mut self, team: TeamId, complex_id: u16) -> Option<&mut Complex> {
        self.team_units
            .get_mut(team.0 as usize)?
            .complexes
            .iter_mut()
            .find(|complex| complex.id == complex_id as i16)
    }

    /// `TeamUnits::OptimizeComplexes(team)` (`teamunits.cpp:170`) in the
    /// economy scope: for each team complex — `Access_UpdateResourcesTotal`
    /// (`access.cpp:912`), i.e. recomputation of `raw/fuel/gold/power/workers`
    /// from buildings (`Cargo_GetNetProduction + Cargo_GetInventory`).
    ///
    /// Mine mining enters here via `raw_mining`/`fuel_mining`/
    /// `gold_mining` (see [`crate::alloc`]), so the allocation from the
    /// `allocate` dialog directly changes the complex income per turn.
    ///
    /// Complex order — the `TeamUnits::complexes` order (the same as in the
    /// C++ list: ascending id).
    pub fn update_complex_resources(&mut self, team: TeamId) {
        let Some(ids) = self.team_units.get(team.0 as usize).map(|units| {
            units
                .complexes
                .iter()
                .map(|complex| complex.id)
                .collect::<Vec<_>>()
        }) else {
            return;
        };

        for id in ids {
            // `UpdateResourcesTotal` touches only complex fields; the composition
            // of buildings and their orders does not change — a loop over an id snapshot is safe.
            crate::alloc::update_resources_total(self, team, crate::team::ComplexId(id));
        }
    }
}

#[cfg(test)]
#[path = "game_tests.rs"]
mod tests;
