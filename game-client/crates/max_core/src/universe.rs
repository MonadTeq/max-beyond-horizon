//! `GameUniverse` — the facade over [`GameState`] (stage A).
//!
//! Architecture: `docs/architecture/client/game-universe-facade.md`
//! (approved 2026-11-23); step-by-step tasks:
//! `docs/development/game-universe-stage-a.md`.
//!
//! Stage A is a **thin owning wrapper**: [`GameState`] stays `pub` with all its
//! `pub` fields and methods (guardrail 1), the facade only adds the five pillars:
//!
//! 1. [`GameUniverse::submit`] — the single point of change (routing + queue);
//! 2. [`GameUniverse::tick`] — the single point of time advance (one step, not a
//!    loop);
//! 3. [`GameUniverse::snapshot`] / [`GameUniverse::delta_since`] — pull state out;
//! 4. [`GameUniverse::subscribe`] — pull events out (push channel, drained by
//!    request);
//! 5. [`GameUniverse::drain_outgoing`] / [`GameUniverse::submit_remote`] — the only
//!    contact with the transport (DTOs, not protocol).
//!
//! # Stages
//!
//! * **Stage A (this module):** the facade lives **on top of** `GameState`; the
//!   turn machine (`GameState::next_team`) is called **only from this module**
//!   ([`GameUniverse::end_local_turn`] / [`GameUniverse::begin_local_round`] and
//!   [`GameUniverse::resume_local_round`], gated by [`Dispatcher::advances_turns`]),
//!   the barrier steppers are **not** called
//!   from [`GameUniverse::tick`], `StateDelta` is coarse, and
//!   [`GameUniverse::state`]/[`GameUniverse::state_mut`] are temporary accesses.
//! * **Stage B:** `GameState` becomes private, the barrier FSM (`NetworkDispatcher`)
//!   moves in, the temporary accesses disappear.
//!
//! # Channels and consumers (SDL/UI Stage A, A3)
//!
//! Canonical contract of the facade, mirroring §3 A3 of the plan
//! (`docs/development/sdl-ui-integration.md`).
//!
//! `GameState` is **not** re-exported: it stays `pub(crate)` in [`crate::game`],
//! and the only public entry into the simulation is this facade plus the read-only
//! [`StateRef`]. The facade exposes exactly **two** documented channels, and every
//! consumer picks one of them:
//!
//! 1. **Lockstep channel** — the command channel of a match, local or networked:
//!    * [`GameUniverse::submit`] — the single point of change: routes a command and
//!      queues it;
//!    * [`GameUniverse::tick`] — one simulation step; the queued commands are
//!      applied here, strictly in receive order;
//!    * [`GameUniverse::drain_outgoing`] — takes the transport DTOs planned by the
//!      last tick (plus the broadcast commands queued by `submit`);
//!    * [`GameUniverse::submit_remote`] — feeds a DTO that arrived from a peer (a
//!      replayed command is queued for the next tick; a barrier consent and an
//!      authoritative state sync are applied immediately).
//!
//!    Reading is separate and immutable: [`GameUniverse::snapshot`],
//!    [`GameUniverse::delta_since`], [`GameUniverse::subscribe`].
//!
//! 2. **Local machine** — the sequential team-turn machine of a single-player
//!    match (round entry, load entry, turn close) plus the immediate packet path a
//!    caller needs to observe before the next tick:
//!    * [`GameUniverse::begin_local_round`] — enters a fresh round at the first
//!      playing slot;
//!    * [`GameUniverse::resume_local_round`] — enters a round loaded from V70 at the
//!      saved active team, without a second economy pass;
//!    * [`GameUniverse::end_local_turn`] — closes the current team turn (`06`) and
//!      advances the machine to the next acting team;
//!    * [`GameUniverse::tick`] — the same one-step simulation step as above; `tick`
//!      is the shared clock of both channels;
//!    * [`GameUniverse::apply_now`] — applies an immediate packet (`06`/`01`,
//!      barrier consent `00`/`52`/`45`, state sync `54`) right away, for callers
//!      that must see the effect before the next tick. It is **not** a second
//!      lockstep API: it does not bump `seq`.
//!
//!    The machine runs only when [`Dispatcher::advances_turns`] is `true`
//!    (statically true for [`LocalDispatcher`]); a network dispatcher returns
//!    `false` and the barrier FSM owns the turn.
//!
//! **Consumer rules** — the reason the channels are named at all:
//!
//! * **UI code uses the command channel only**: `submit` for intents, `tick` for
//!   the clock, `drain_outgoing`/`submit_remote` for the transport, and the
//!   immutable snapshot/event accessors for drawing. UI code never calls
//!   `apply_now`, `set_*`, `*_mut` or the local-machine entries: a direct mutation
//!   is invisible to the peers, so it breaks determinism (the gates of Stage B
//!   close the remaining call sites).
//! * **Install code uses the install API only**: the configuration surface
//!   (`with_setup`, `with_setup_and_dispatcher`, `reset_world`, `spawn_unit`,
//!   `load_state`, `set_*`, `*_mut`). It never routes commands — a command needs a
//!   tick and a transport, which a world that is still being built does not have.
//!   SDL/UI Stage C3 adds the narrow application-level install API
//!   (`max_app::App::install_world` / `max_app::App::adopt_universe`): install code
//!   outside the application enters a world through those two entries, while this
//!   surface stays the low-level layer they build on. The split of responsibilities
//!   stays the same.
//! * There is **no third path**: anything that changes the simulation belongs to
//!   exactly one of the two channels, and the render layer is kept read-only by
//!   `cicd/scripts/check_render_readonly.py` (Stage A2).
//!
//! # Determinism
//!
//! `seq`, [`EventBus`] and `outgoing` are **facade** values: they never enter
//! [`GameState::snapshot_bytes`] or any CRC (ADR §3, guardrails 6). The facade
//! calls exactly the same `GameState` methods as the old code path, so a
//! `submit`→`tick` run and an `enqueue`→`tick` run produce byte-identical
//! snapshots (see `tests/universe.rs`).
//!
//! The module is I/O-, thread- and float-free (`max_core` rules).

use crate::ai::AiState;
use crate::classification::Environment;
use crate::crc;
use crate::enums::{
    GameStateType, PlayMode, ResearchTopic, UnitOrder, UnitOrderState, UnitType, VictoryType,
    RESEARCH_TOPIC_COUNT,
};
use crate::events::{self, ApplyOutcome, CommandQueue, StateSyncPacket, UnitEvent};
use crate::game::{GameState, OrderData, TurnEvent, UnitSound, PLAYER_TEAM_COUNT, TEAM_SLOTS};
use crate::geo::Point;
use crate::input::{Command, Packet12MissionSupply};
use crate::pathfinding::PathRequest;
use crate::production::ProductionEvent;
use crate::research::ResearchEvent;
use crate::save_write::SaveMeta;
use crate::team::{Cargo, Complex, TeamId, TeamInfo, TeamKind, TeamUnits};
use crate::tracy_zone;
use crate::unit::{UnitId, UnitInfo, UnitListKind, UnitPresentation};
use crate::victory::{self, CargoType, MissionCategory, NetProduction, WinLossStatus};

use max_types::map::Map;
mod state_ref_access;
mod state_ref_data;
mod state_ref_view;
mod universe_commands;
mod universe_economy;
mod universe_lifecycle;
mod universe_local;
mod universe_mutators;
mod universe_turn;
mod universe_turn_machine;

/// How many events the push buffer keeps before the oldest ones are dropped.
///
/// Events are a UI/QA report, not game state: trimming them cannot affect
/// determinism (ADR §3). The value is a stage-A compromise between memory and
/// how far behind a consumer (render, QA log) may lag.
const MAX_BUFFERED_EVENTS: usize = 8192;

// ---------------------------------------------------------------------------
// Dispatcher
// ---------------------------------------------------------------------------

/// Transport policy: what happens around a command.
///
/// The dispatcher is **pure policy and never touches [`GameState`]** — the facade
/// performs every mutation. That keeps `max_core` transport-agnostic (ADR §2).
pub trait Dispatcher {
    /// Route of a locally submitted command.
    fn route(&mut self, cmd: Command) -> RoutedCommand;

    /// What to do with a command that arrived from a peer.
    fn receive(&mut self, cmd: RemoteCommand) -> RemoteHandling;

    /// Barrier plan after a tick: which DTOs to send.
    ///
    /// `facts` is a read-only slice of the barrier counters (the facade builds it
    /// from `GameState` right after the rules phase and before the checksum).
    fn plan(&mut self, facts: &BarrierFacts) -> Vec<NetworkCommand>;

    /// Whether the facade owns the sequential team-turn machine (`next_team`).
    ///
    /// [`LocalDispatcher`] returns `true`: the facade advances the turn itself,
    /// triggered by [`GameUniverse::end_local_turn`]. A network dispatcher
    /// (stage B) returns `false`, because a networked match advances the turn
    /// through the barrier FSM (`max_app::net`) and the simultaneous mode needs a
    /// synchronous `finished_turn` for `are_teams_finished_turn` (ADR §1 item 5,
    /// §2). The default is `false` — fail-closed: a dispatcher that has not
    /// declared the machine does not start it.
    fn advances_turns(&mut self) -> bool {
        false
    }
}

/// Routing decision for a locally submitted command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoutedCommand {
    /// Apply locally only (`00`/`52`/`45`, single-player).
    Local(Command),
    /// Apply locally and broadcast to peers
    /// (`06`/`08`/`09`/`10`/`11`/`12`/`14`/`18`/`20`/`38`/`41`/`43`/`50`; the route
    /// table is ADR §2, `game-universe-facade.md`). Packet `53` is **not** here:
    /// it is a `Local` barrier/projection packet like `00`/`01`/`45`/`52`.
    /// Packet `09` is the team state (gold, upgrade spending, research allocation):
    /// C++ sends it as `REMOTE_MULTICAST` (`remote.cpp:2085`) because those fields
    /// are part of the simulated team state and enter the CRC.
    Broadcast(Command),
    /// Drop (a forbidden order of an inactive command and the like).
    Drop,
}

/// What to do with a command received from a peer.
// The variant sizes follow the approved ADR signatures
// (`game-universe-facade.md` §2): `StateSyncPacket` is a full packet-54 DTO, so
// boxing it would change the public shape the transport layer expects.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteHandling {
    /// Put into the queue in receive order.
    Replay(Command),
    /// Apply the barrier-consent packet `00`/`52`/`45` **immediately** (A4).
    ///
    /// A barrier packet is not a lockstep command: [`GameState::begin_turn_barrier_reached`]
    /// and the other consent predicates are read by `net::wait_barrier`, which does not
    /// advance time. A `Replay`ed barrier would deadlock the barrier wait until its
    /// 30-second timeout and shift the CRC counters by one tick (decision A4,
    /// `game-universe-stage-b.md` §0.2). The facade applies it right away through
    /// `events::apply_command` and counts it as a state version.
    ApplyBarrier(Command),
    /// Apply the authoritative state immediately (packet 54).
    ApplyStateSync(StateSyncPacket),
    /// Ignore.
    Ignore,
}

/// Read-only slice of the barrier counters (the values are `GameState` fields,
/// CRC-relevant).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarrierFacts {
    /// `GameState::begin_turn_barrier` — the common packet 00 counter.
    pub begin_turn: Option<u8>,
    /// `GameState::end_turn_barrier` — the common packet 52 counter.
    pub end_turn: Option<u8>,
    /// `GameState::crc_barrier` — the common packet 45 index.
    pub crc: Option<u8>,
    /// `GameState::state_sync_indices` — the last applied 54 index per team.
    pub state_sync: [u8; TEAM_SLOTS],
    /// The local team (`GameState::player_team`).
    pub local_team: TeamId,
    /// The play mode (`GameState::play_mode`).
    pub play_mode: PlayMode,
}

/// The single-player dispatcher: no network, deterministic, zero-sized.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LocalDispatcher;

impl Dispatcher for LocalDispatcher {
    /// There is no network: every command is local.
    fn route(&mut self, cmd: Command) -> RoutedCommand {
        RoutedCommand::Local(cmd)
    }

    /// Single-player never receives remote commands.
    fn receive(&mut self, _cmd: RemoteCommand) -> RemoteHandling {
        RemoteHandling::Ignore
    }

    /// No barrier plan in a local match — and **no barrier steppers** are stepped.
    ///
    /// The steppers (`step_begin_turn_barrier`/`step_end_turn_barrier`/
    /// `step_crc_barrier`) belong to the network path only: in the original
    /// `Remote_IsNetworkGame = false` skips the barrier path, and the single-player
    /// snapshot must stay identical to the current one (ADR §2, owner item 4).
    fn plan(&mut self, _facts: &BarrierFacts) -> Vec<NetworkCommand> {
        Vec::new()
    }

    /// The facade owns the sequential team-turn machine in a local match
    /// (ADR §2: `LocalDispatcher` → `true`).
    fn advances_turns(&mut self) -> bool {
        true
    }
}

// ---------------------------------------------------------------------------
// Transport DTOs
// ---------------------------------------------------------------------------

// The DTOs are `max_types` data (stage B refinement): they are pure wrappers over
// `Command`/`StateSyncPacket`, so the transport layer encodes them without
// importing this module. The re-export keeps the facade API and every existing
// `max_core::universe::{NetworkCommand, RemoteCommand}` path unchanged.
pub use max_types::universe::{NetworkCommand, RemoteCommand};

/// Result of a local submission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubmitOutcome {
    /// The command was accepted into the queue (or applied).
    Accepted,
    /// The command was dropped by the dispatcher route.
    Dropped,
}

/// Where a rejected command was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RejectSource {
    /// The dispatcher route returned [`RoutedCommand::Drop`].
    DroppedByRoute,
    /// The simulation rejected the command while applying it.
    ///
    /// Reserved for stage B: `GameState::tick` applies the queue through
    /// [`crate::events::apply_pending`], which reports only a count, so the facade
    /// cannot observe a per-command outcome yet. The variant exists so that the
    /// event shape does not change later.
    RejectedBySimulation,
}

/// Result of a local turn close — `GameManager_RefreshOrders` and the team-turn
/// machine ([`GameUniverse::end_local_turn_with`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalTurnClose {
    /// The turn was transferred: `finished_turn` is set and the machine ran (or the
    /// closing team's movement is still draining).
    Closed {
        /// The machine finished the match ([`TurnEvent::GameOver`]).
        over: bool,
    },
    /// The shortage interrupted the transfer (`game_manager.cpp:854-856`): the
    /// team's turn is **not** closed, its factories were stopped by the optimizer
    /// and the button must stay released so the player can reallocate and press
    /// End Turn again.
    Interrupted {
        /// The optimizer's composed WARN (`DrawResourceMessage`,
        /// `production_manager.cpp:792-804`) for the top message line, if any.
        message: Option<String>,
    },
}

impl LocalTurnClose {
    /// Whether the turn was transferred.
    pub const fn is_closed(&self) -> bool {
        matches!(self, Self::Closed { .. })
    }
    /// Whether the machine finished the match.
    pub const fn is_over(&self) -> bool {
        matches!(self, Self::Closed { over: true })
    }
}

// ---------------------------------------------------------------------------
// Events
// ---------------------------------------------------------------------------

/// One step of the team-turn machine **with the values the application peeks
/// before the transition** (ADR §3).
///
/// The step itself is `GameState::next_team`; the two extra fields are exactly
/// what `local.rs` read before calling it (C++ `GameLoop` reads
/// `WinLoss_Status` before `GameManager_TeamTurnFinish` and
/// `GameManager_PlayerTeam` before `GameManager_UpdateGui` switches it), now
/// computed inside the facade because the machine lives here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TurnNotice {
    /// The core transition (`Human`/`Computer`/`RoundClosed`/`GameOver`).
    pub event: TurnEvent,
    /// `GameManager_PlayerTeam` **before** the switch — the hot-seat «Begin turn»
    /// window is shown when `previous_player_team != team` (`local.rs:790-804`).
    pub previous_player_team: TeamId,
    /// `WinLoss_EvaluateStatus` **before** `finish_turn` — only on the closing step
    /// (`upcoming_team().is_none()`); `None` for `Human`/`Computer`/`RoundClosed`.
    pub status: Option<WinLossStatus>,
}

/// One facade event — a UI/QA report, never simulation state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameEvent {
    /// The team-turn machine produced a step, with the pre-transition peek data.
    Turn(TurnNotice),
    /// A production report of the last turn (`spawn`/`interrupt`).
    Production(ProductionEvent),
    /// A research report of the last turn (completed topic levels).
    Research(ResearchEvent),
    /// A combat sound.
    Sound(UnitSound),
    /// An enemy was spotted by the **local player's** team — `RadarPing`
    /// (`unitinfo.cpp:3711`): the client shows the `MESSAGE_BOX_NOTICE`
    /// «Enemy %s in radar range.» (`GameManager_NotifyEvent(this, 0)`,
    /// `game_manager.cpp:3458`). A UI report, never simulation state.
    EnemySpotted {
        /// The spotted enemy.
        unit: UnitId,
    },
    /// A successful sabotage action — capture or disable
    /// (`UnitsManager_CaptureUnit`/`UnitsManager_DisableUnit`,
    /// `units_manager.cpp:4339-4488`).
    ///
    /// The client picks the message and the voice by the side of the report
    /// (`GameManager_NotifyEvent`, `game_manager.cpp:3489-3501`, `:3518-3526`).
    /// A UI report, never simulation state.
    Sabotage(crate::game::SabotageReport),
    /// A failed sabotage action — a revealed attempt or an already-disabled target
    /// (`UnitsManager_AttemptStealthAction`, `units_manager.cpp:4287-4332`).
    ///
    /// The client picks the message and the voice by the side of the report; the
    /// already-disabled branch is saboteur-only and silent
    /// (`game_manager.cpp:3503-3515`, `units_manager.cpp:4316-4327`). A UI report,
    /// never simulation state.
    SabotageFailed(crate::game::SabotageFailureReport),
    /// A combat notice of the local client — the victim's «under attack»/
    /// «destroyed» and the visible enemy's «destroyed at [x,y]» report of
    /// `UnitInfo::AttackUnit` (`unitinfo.cpp:1594-1610`,
    /// `GameManager_NotifyEvent(unit, 1)`, `game_manager.cpp:3473-3487`).
    ///
    /// A UI report, never simulation state.
    Combat(crate::game::CombatNotice),
    /// An own off-screen unit opened reaction fire (`V_M250`,
    /// `units_manager.cpp:4737`/`:4914`).
    ReactionFire {
        /// The reacting unit.
        unit: UnitId,
    },
    /// An own submarine was surfaced by an enemy `SpotByTeam` (`V_M201`,
    /// `unitinfo.cpp:2836-2837`).
    SubmarineSpotted {
        /// The surfaced submarine.
        unit: UnitId,
    },
    /// The first gold of a powered gold refinery (`V_M276`,
    /// `unitinfo.cpp:2924-2925`).
    GoldEarned {
        /// The team that earned it.
        team: TeamId,
    },
    /// The first ecosphere point of an **enemy** team (`V_M098 + team * 2`,
    /// `unitinfo.cpp:2933-2935`).
    EnemyEcosphere {
        /// The team whose ecosphere produced its first point.
        team: TeamId,
    },
    /// An own unit's ammo fell below its `ATTRIB_ROUNDS` (`V_M270` when selected,
    /// `unitinfo.cpp:2943-2944`).
    AmmoLow {
        /// The unit.
        unit: UnitId,
    },
    /// A complex power message.
    Industry(String),
    /// In-game chat (packet 18).
    Chat(TeamId, String),
    /// A team was eliminated by the host session policy
    /// (`PLAN-host-mode.md` §4, H4).
    ///
    /// `sequence` is the deterministic elimination tick carried by the host
    /// heartbeat — never a wall-clock stamp, so every client records the same
    /// value.
    PlayerEliminated {
        /// Eliminated team.
        team: TeamId,
        /// Deterministic elimination tick (`ticks_without_heartbeat`).
        sequence: u32,
    },
    /// A command was rejected — full context is kept (owner decision 7).
    CommandRejected {
        /// The command.
        cmd: Command,
        /// The full application outcome, not only its kind.
        outcome: ApplyOutcome,
        /// The state version (`seq`) at which the command was rejected.
        tick: u64,
        /// Who rejected it.
        source: RejectSource,
    },
}

/// The append-only event buffer behind [`EventStream`] cursors.
///
/// One buffer, N independent cursors (owner decision 6); trimming is by size and
/// never affects determinism.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct EventBus {
    events: Vec<GameEvent>,
    /// Absolute number of the first buffered event (grows when the buffer is trimmed).
    base: u64,
}

impl EventBus {
    pub(crate) fn push(&mut self, event: GameEvent) {
        self.events.push(event);

        if self.events.len() > MAX_BUFFERED_EVENTS {
            let excess = self.events.len() - MAX_BUFFERED_EVENTS;
            self.events.drain(..excess);
            self.base += excess as u64;
        }
    }

    /// Absolute number of the next event to be pushed.
    pub(crate) fn position(&self) -> u64 {
        self.base + self.events.len() as u64
    }
}

/// An independent event cursor (owner decision 6: one buffer, N cursors).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EventStream {
    cursor: u64,
}

impl EventStream {
    /// A cursor that starts at the current end of the buffer.
    pub fn new() -> Self {
        Self { cursor: 0 }
    }

    /// Takes every event after the cursor and advances it.
    ///
    /// Events dropped by trimming are reported as absent — they are a report, not
    /// state (ADR §3). A second stream is not affected: the buffer is shared, the
    /// cursors are not.
    pub fn drain<D: Dispatcher>(&mut self, universe: &mut GameUniverse<D>) -> Vec<GameEvent> {
        let bus = &universe.bus;
        let start = self.cursor.saturating_sub(bus.base) as usize;
        let events = if start < bus.events.len() {
            bus.events[start..].to_vec()
        } else {
            Vec::new()
        };
        self.cursor = bus.position();
        events
    }

    /// The events after the cursor without consuming them.
    pub fn try_drain<'a, D: Dispatcher>(
        &mut self,
        universe: &'a GameUniverse<D>,
    ) -> &'a [GameEvent] {
        let bus = &universe.bus;
        let start = self.cursor.saturating_sub(bus.base) as usize;
        if start < bus.events.len() {
            &bus.events[start..]
        } else {
            &[]
        }
    }

    /// The cursor position (absolute event number).
    pub const fn cursor(&self) -> u64 {
        self.cursor
    }
}

// ---------------------------------------------------------------------------
// StateRef / StateDelta
// ---------------------------------------------------------------------------

/// A borrowed snapshot — no clone, no `Arc`, no buffer (Q20).
///
/// The borrow ends before the next `submit`/`tick` (the borrow checker enforces
/// it). `UnitPresentation` is part of the snapshot (Q22) even though it is not
/// part of `snapshot_bytes`/CRC.
#[derive(Debug, Clone, Copy)]
pub struct StateRef<'a> {
    state: &'a GameState,
}

impl<'a> StateRef<'a> {
    // — stage B §6: the rest of the read surface used by `max_app` —
    //
    // Every accessor below is a 1:1 read of a `GameState` field/method or of a
    // read-only `max_core` query helper that takes `&GameState`. They exist so that
    // `max_app` never has to name `GameState` (stage-b §6 item 1); none of them
    // mutates the state or advances `seq`.

    // — engine seam: slot leaders (`ai-plugin-design.md` §3.3) —

    // — stage B §6: read-only `max_core` query helpers the UI layer needs —
    //
    // `max_app` calls these `max_core` functions with `&GameState` today; after
    // stage B the state is not nameable there, so the read-only subset is exposed
    // on `StateRef` as a 1:1 forward (`AI hooks`/access/production/victory/transfer
    // queries, stage-b §6 item 1).

    // — stage B §7: read-only helper delegates for the integration scenarios —
}

impl<'a, D: Dispatcher> From<&'a GameUniverse<D>> for StateRef<'a> {
    /// The read view of a facade instance — the same as [`GameUniverse::snapshot`],
    /// written as a conversion for the scenario/menu tests.
    fn from(universe: &'a GameUniverse<D>) -> Self {
        universe.snapshot()
    }
}

/// A coarse change envelope: from `from_seq` to `seq` with the current snapshot.
///
/// `from_seq`/`seq`/`checksum` are **facade** values and never enter
/// `snapshot_bytes`/CRC (ADR §3). A field-level diff (`DirtySet`) is stage B.
#[derive(Debug, Clone, Copy)]
pub struct StateDelta<'a> {
    /// The excluding base version.
    pub from_seq: u64,
    /// The version the snapshot belongs to.
    pub seq: u64,
    /// `crc::state_digest` of the state at `seq`.
    pub checksum: u16,
    /// The full current snapshot (borrowed, not cloned).
    pub state: StateRef<'a>,
}

// ---------------------------------------------------------------------------
// GameUniverse
// ---------------------------------------------------------------------------

/// The owning facade over [`GameState`] (stage A).
#[derive(Debug, Clone)]
pub struct GameUniverse<D: Dispatcher = LocalDispatcher> {
    state: GameState,
    dispatcher: D,
    seq: u64,
    outgoing: Vec<NetworkCommand>,
    bus: EventBus,
}

impl<D: Dispatcher> GameUniverse<D> {
    // — the dispatcher: the asynchronous driver's entry point (A2) —

    // — engine seam: slot leaders (`ai-plugin-design.md` §3.3) —

    // — lockstep channel (A3): submit → tick → drain_outgoing, plus submit_remote —
    //
    // The command channel of any match, local or networked: `submit` queues, `tick`
    // applies in receive order, `drain_outgoing` hands the DTOs to the transport and
    // `submit_remote` brings peer DTOs in. UI code writes here and nowhere else;
    // `apply_now`, `set_*` and `*_mut` are not part of this channel (see the module
    // docs, "Channels and consumers").

    // — pull state out —

    // — pull events out —

    // — the only contact with the transport —

    // — stage B: configuration/test layer (stage-b §3, ADR §6 risk 2) —
    //
    // Setup mutators have no `Command` equivalent: they configure a match (or a
    // test fixture) instead of moving the lockstep simulation forward. They stay
    // `pub` on the facade as a documented config/test surface and are 1:1 calls,
    // so the behavior of `GameState` and every golden digest is unchanged. None of
    // them advances `seq`: configuration is not an observable simulation step.

    // — stage C §5: the barrier-FSM channel —
    //
    // `apply_now`/`flush_commands`/`apply_state_sync`/`apply_barrier` are the
    // **immediate** channel of the barrier FSM (`max_app::NetworkDispatcher`), not
    // the lockstep `submit` path: the barrier wait (`net::wait_barrier`) and the
    // per-frame pacing packet (`01`, decision A5) observe the effect before the
    // next `tick`, and the consent counters they touch are simulation state
    // (`snapshot_bytes`), so a queued replay would shift them by a tick. Peer
    // packets reach this channel only through [`Self::submit_remote`]
    // (`RemoteHandling::ApplyBarrier`/`ApplyStateSync`); the application's
    // immediate commands (`06`/`01`) use `apply_now` directly. They are not a
    // second lockstep API: `apply_now`/`flush_commands` do not bump `seq`.

    // — stage B §6: UI/QA report passthroughs for the local loop —
    //
    // The local match (`local.rs`) consumes the core's report queues at the turn
    // boundary, before the next `tick` — at that moment the facade has not drained
    // them into the `EventStream` yet. These 1:1 passthroughs keep that timing
    // (stage-b §6 item 3: `take_*` through the facade) without changing behavior;
    // a consumer that polls the stream after a tick uses `EventStream` instead.

    // — stage B: barrier steppers, reachable only through the facade (A1) —

    // — stage B: simulation/turn passthroughs for the scenario harness (§4.1) —
    //
    // The phase 1-5 integration scenarios drive the simulation in steps that are
    // not a `Command` and not a plain `tick()`: the start-of-turn economy pass,
    // the team-turn machine, the end-turn phase and the visibility scan. Stage B
    // §4.1 moves these test harness calls onto the facade, so each one is a 1:1
    // passthrough with the same behavior as the `GameState` call it wraps. They
    // are **not** lockstep mutations of the `submit` path (no `seq` bump, no
    // outgoing plan): the caller observes the returned value, exactly as the
    // old harness did.

    // — stage B §7: the remaining setup/test writers used by the integration
    // scenarios after the encapsulation cut (1:1 calls, no `seq` bump) —

    // — local-machine channel (A3): closing a turn through the sequential machine —
    //
    // The turn close lives in the dispatcher-generic block, not in the
    // `LocalDispatcher` block, so that the demo (non-local, non-network) path of
    // the application reaches the *same* facade operation as a local match: the
    // owner decision for SDL/UI Stage B (B1) is `end_local_turn`, never a queued
    // `06` — a queued `06` is applied inside the next `tick` and enters `EndTurn`
    // again. The `Dispatcher::advances_turns` gate keeps a network dispatcher out
    // (fail-closed), exactly as before the method moved here.

    // — internals —
}

impl GameUniverse<LocalDispatcher> {
    // — local-machine channel (A3): begin_local_round / resume_local_round,
    // tick and apply_now —
    //
    // The sequential team-turn machine of a single-player match, plus the immediate
    // packet path that must be observable before the next tick (`apply_now` lives in
    // the dispatcher-generic block above). Every entry is gated by
    // `Dispatcher::advances_turns`; a network match advances turns through the
    // barrier FSM instead, and the UI never closes a turn directly.
    // `end_local_turn` itself is dispatcher-generic (SDL/UI Stage B, B1): the demo
    // path must close a turn through the same facade operation as a local match.
}

impl Default for GameUniverse<LocalDispatcher> {
    fn default() -> Self {
        Self::new(GameState::new(), LocalDispatcher)
    }
}

/// Stage-A/B equivalence scenarios (`tests/universe*.rs` before §7): they need
/// the legacy `GameState` path next to the facade path, which is crate-private
/// after the encapsulation cut.
#[cfg(test)]
mod scenario_tests;
