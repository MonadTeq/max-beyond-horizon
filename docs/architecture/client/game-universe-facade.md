# GameUniverse — the core facade over `max_core`

> Status: **APPROVED by the owner on 2026-11-23** (the decisions of §7 are accepted in
> full; item 4 — in the corrected wording of §2, replacing the original one, which
> mixed `turn_counter` and the barrier counters). An architectural decision draft;
> implementation — in stages (A)→(B), see §6.
>
> Sources: `game-client/crates/max_core/src/{game,events,crc,lib}.rs`,
> `game-client/crates/max_types/src/{input,unit,lib}.rs`,
> `game-client/crates/max_net/src/wire/command.rs`,
> `game-client/crates/max_app/src/{lib,local,net}.rs`.
> Layer boundaries — `max_types::lib.rs:1-33`, `max_core::lib.rs:1-104`,
> `../README.md` (the layer diagram).

## 0. The essence of the decision

`GameUniverse` is a **thin owning wrapper** over `GameState` that:

- hides everything mutating (`submit`/`tick`/`submit_remote`) and all state/event I/O
  behind a pull interface;
- **knows nothing** about rendering and the network: rendering reads `snapshot()`,
  the transport exchanges the DTOs `NetworkCommand`/`RemoteCommand`;
- holds `seq` (the state version) and `EventBus` (a push buffer read out on demand);
- delegates «what is on the other side of submit» and «the barrier FSM» through the
  `Dispatcher` trait.

Philosophy: minimalism, dependency inversion, testability, determinism inside.
Four pillars + transport:

1. `submit(cmd: Command)` — the single point of change;
2. `tick()` — the single point of time advancement (a step, not a loop);
3. `snapshot() -> StateRef` + `delta_since(seq) -> Option<StateDelta>` — the pull output of the state;
4. `subscribe() -> EventStream` — the pull output of events (a push channel taken on demand);
5. `drain_outgoing() -> Vec<NetworkCommand>` + `submit_remote(cmd: RemoteCommand)` —
   the only contact with the transport (a DTO, not the protocol).

---

## 1. The structure of `GameUniverse` and the exact signatures

```rust
// New module max_core::universe (Application; does NOT depend on max_net/max_app).

pub struct GameUniverse<D: Dispatcher = LocalDispatcher> {
    state: GameState,               // ownership, single-threaded lockstep (Q20)
    dispatcher: D,                  // inversion: local / network
    seq: u64,                       // monotonic state version (for delta_since)
    outgoing: Vec<NetworkCommand>,  // buffer filled in tick, returned by drain_outgoing (Q24)
    bus: EventBus,                  // the push side of events (Q4)
}

impl<D: Dispatcher> GameUniverse<D> {
    // — the single point of change —
    pub fn submit(&mut self, cmd: Command) -> SubmitOutcome;

    // — the single point of time advancement (a step, not a loop; Q23) —
    pub fn tick(&mut self);

    // — the pull output of the state —
    pub fn snapshot(&self) -> StateRef<'_>;                  // Q20: &State, no Arc
    pub fn delta_since(&self, seq: u64) -> Option<StateDelta<'_>>;
    pub fn seq(&self) -> u64;

    // — the pull output of events —
    pub fn subscribe(&self) -> EventStream;                  // a push channel taken on demand

    // — the only contact with the transport (a DTO, not the protocol) —
    pub fn drain_outgoing(&mut self) -> Vec<NetworkCommand>; // Q24: a synchronous Vec at the end of tick
    pub fn submit_remote(&mut self, cmd: RemoteCommand);

    // — constructors / loading (state mutation outside tick, also counted in seq) —
    pub fn from_save(save: &crate::save::SaveFile) -> Self;
    pub fn into_state(self) -> GameState;                    // stage (A) only, for migration
}

impl GameUniverse<LocalDispatcher> {
    // — local turn completion (LocalDispatcher only, stage A) —
    pub fn end_local_turn(&mut self, team: TeamId);
    // 06 immediately + enter_end_turn() + the turn machine up to Human/Computer/GameOver (§4)

    // — round entry (match start; LocalDispatcher only, stage A) —
    pub fn begin_local_round(&mut self);
    // begin_round() + the turn machine up to the first active Human/Computer/GameOver (§4)

    // — round resume after a V70 load (LocalDispatcher only, stage A) —
    pub fn resume_local_round(&mut self) -> bool;
    // resume_round(): the cursor on active_turn_team, WITHOUT manage_economy (GAME_STATE_10_LOAD_GAME);
    // one atomic operation — one TurnNotice, seq += 1; false if there are no playing slots
}
```

Key semantic decisions:

1. **`submit` ≠ `apply_command`.** `submit` is *intake and ordering*
   (routing by the `Dispatcher` → `state.commands.push`). The real mutation
   happens in `tick` through `events::apply_pending` → `apply_command`, strictly
   in arrival order (`events.rs:8-14`, `game.rs:2695`). This preserves the
   existing contract «commands are applied at the start of a tick».
2. **`submit` is queue only; `StateSync` (packet 54) is immediate** (owner decision).
   `RemoteCommand::StateSync` is applied at once (`events::apply_state_sync`,
   `events.rs:787`), because it is authoritative state rather than an «intent».
   Shifting packet `06`/lobby commands by one tick is the accepted price for a
   single path (gate — §6, risk 3).
3. **`seq` is a facade, not a simulation, quantity.** It **must not** be added to
   `snapshot_bytes()`/the CRC (`game.rs:2750`), otherwise determinism /
   `crc::state_digest` breaks. `seq` is incremented on every observable state
   change — that is, in every mutating facade operation outside `tick()`:
   `tick`, `submit_remote(RemoteCommand::StateSync)`, `from_save`,
   `end_local_turn(team)`, `begin_local_round()`, `resume_local_round()`. Operations that only
   queue a command (`submit`, `submit_remote(RemoteCommand::Command)`) do not change
   `seq` — the mutation happens in the next `tick`.
4. **`snapshot() -> StateRef`** is a borrow tied to `&self`;
   the borrow ends before the next `submit`/`tick` (the borrow checker
   guarantees this). No clone, no `Arc`, no buffer (Q20).
5. **The turn machine is a facade operation gated by policy, not a phase of `tick()`.**
   `next_team()` is called only by the facade and only when `dispatcher.advances_turns()`
   (Local = `true`, Network = `false`). The triggers are `end_local_turn(team)` (immediate `06` +
   `enter_end_turn()` + a run of `next_team()` up to `Human`/`Computer`/`GameOver`),
   `begin_local_round()` (round entry, match start) and `resume_local_round()`
   (resume after a V70 load: the cursor on `active_turn_team`, without `manage_economy`), and not every
   tick: a network match advances the turn through the barrier FSM (`net.rs:2020-2024`), not through `next_team()`,
   and the simultaneous mode requires a synchronous `finished_turn` (`are_teams_finished_turn`,
   `game.rs:2277`). In detail — §2, §3 (`TurnNotice`), §4, §7.1.
6. **Round entry — `begin_local_round()` / `resume_local_round()`.** The match
   start (`start_local_game`) enters the round through `begin_local_round()`, and
   the save load (`start_local_game_from_save`) — through `resume_local_round()`
   (resume: the cursor on `active_turn_team`, without `manage_economy`), and not through a direct
   `state.begin_round()`/`state.next_team()` from the application: the reset/restoration of the
   round cursor and the first step of the machine are inseparable, and `next_team()` is facade-only (§4).
   `GameState::begin_round` remains `pub` for configuration scenarios.
   **FIXED (2026-11-23):** the turn resume after a load no longer repeats
   `manage_economy`. The resume path of the V70 load is implemented: `GameState::resume_round()`
   puts the cursor on `active_turn_team` without `manage_economy`, the facade
   `GameUniverse<LocalDispatcher>::resume_local_round() -> bool` is one atomic
   operation (one `TurnNotice`, `seq += 1`, `false` if there are no playing slots),
   `start_local_game_from_save` enters the round through resume. The semantics of
   `GAME_STATE_10_LOAD_GAME` is reproduced: C++ resumes from
   `GameManager_ActiveTurnTeam` and skips `GameManager_ManageEconomy` /
   `GameManager_ProgressBuildState` (`game_manager.cpp:458-480`, `:2450/2468/2484`).
   The autosave is written at the moment of `GameManager_UpdateGui(enable_autosave=true)` — already after
   `manage_economy` of the first command (`game_manager.cpp:2500`, `local_finish_round`) —
   and matches C++.

---

## 2. `Dispatcher` trait + `LocalDispatcher` / `NetworkDispatcher`

### Principle: `Dispatcher` is pure policy and does not touch `GameState`

The facade performs **all** the mutation; `Dispatcher` only *classifies* commands and
*plans* the barrier flow. That is how `max_core` stays transport-agnostic.

```rust
pub trait Dispatcher {
    /// The route for a locally submitted command.
    fn route(&mut self, cmd: Command) -> RoutedCommand;

    /// What to do with a command that came from a peer.
    fn receive(&mut self, cmd: RemoteCommand) -> RemoteHandling;

    /// The barrier plan after a tick — which DTOs to send.
    /// `facts` — a read-only slice of the barrier counters (the facade builds it from GameState).
    fn plan(&mut self, facts: &BarrierFacts) -> Vec<NetworkCommand>;

    /// Whether the facade owns the sequential turn machine (`next_team`).
    ///
    /// `LocalDispatcher` → `true` (the facade advances the turn itself);
    /// `NetworkDispatcher` → `false` (the turn is advanced by the barrier FSM, `net.rs:2020-2024`).
    /// Default `false` (fail-closed): a dispatcher that has not declared the machine does not run it.
    fn advances_turns(&mut self) -> bool {
        false
    }
}

pub enum RoutedCommand {
    Local(Command),      // apply to itself only (barrier 00/52/45, single-player game)
    Broadcast(Command),  // apply to itself and broadcast to peers (08/38/41/50/06/11/53/18/43…)
    Drop,                // drop (a forbidden order of an inactive command, etc.)
}

pub enum RemoteHandling {
    Replay(Command),                 // queue, in arrival order (simulation commands)
    ApplyBarrier(Command),           // immediate barrier consent (00/52/45) — counters
    ApplyStateSync(StateSyncPacket), // authoritative state at once (packet 54)
    Ignore,
}

/// A read-only slice of the barrier counters (values from GameState, CRC-relevant).
pub struct BarrierFacts {
    pub begin_turn: Option<u8>,   // GameState::begin_turn_barrier (game.rs:2432)
    pub end_turn:   Option<u8>,   // GameState::end_turn_barrier   (game.rs:2423)
    pub crc:        Option<u8>,   // GameState::crc_barrier        (game.rs:2447)
    pub state_sync: [u8; TEAM_SLOTS], // GameState::state_sync_indices
    pub local_team: TeamId,
    pub play_mode: PlayMode,
}
```

### `LocalDispatcher` (in `max_core`)

Zero-sized, deterministic. `route` → always `Local` (there is no network); `receive` →
`Ignore`; `plan` → `vec![]`; `advances_turns` → `true` (the facade owns the turn machine itself).

> **Barrier steppers — the network path only (a clarification to the owner's item 4).**
> `step_begin_turn_barrier`/`step_end_turn_barrier`/`step_crc_barrier`
> (`game.rs:2463/2474/2485`) **are not called in `tick()`** — their only
> calls in production are `max_app/net.rs:1434/1474/1524` (the `TurnBarrierFsm` state machine); in
> `local.rs` they are absent. In a single-player game (`network_game = false`) the
> barrier counters remain `0`, and that is correct: `Remote_IsNetworkGame = false` in
> C++ skips the barrier path. `finish_turn` (`game.rs:2570`) is gated by the phase
> `game_state == EndTurn`, and `manage_economy` (`game.rs:1865`) is called from
> `next_team` (`game.rs:2373`) — neither **depends** on the barrier
> counters. Hence:
>
> * `LocalDispatcher::plan()` is empty and does **not** step the steppers — correct;
> * the facade `tick()` does **not** step the barriers (it repeats `GameState::tick`,
>   `game.rs:2659`), otherwise the single-player `snapshot_bytes` would diverge from the current one;
> * the steppers stay with `NetworkDispatcher` (stage B), as now in `net.rs`
>   (gate 5 — a move without a behavior change).
>
> **Gate of item 4 (mandatory, stage A):** a test that a single-player game
> (`LocalDispatcher`) passes the full cycle `submit → tick → finish_turn →
> turn_counter+1` **without** calling `step_*_barrier`, and that its `snapshot_bytes` is identical
> to a network run with the barriers disabled.

### `NetworkDispatcher` (in `max_app`)

Implements the trait **on the application side** (owns `SessionHandle` and moves
the current `TurnBarrierFsm` out of `net.rs`).

`route` (exhaustively over `Command`): barriers/local settings
`00`/`01`/`52`/`45`/`53` → `Local`; `13 Seed` → `Drop` (re-seeding the RNG in the middle of
a match is forbidden); everything else → `Broadcast`. `14 Deploy`/`12 MissionSupply` are
init-only, the final classification is up to the analyst (recommendation: 14 → `Drop`,
12 → `Broadcast`). `54` does not take part in `route` (it is `StateSync`, not `Command`).

`receive`: `RemoteCommand::Command` with a consent barrier (`00`/`52`/`45`) →
`ApplyBarrier` (immediately); other `RemoteCommand::Command` → `Replay`
(in arrival order); `RemoteCommand::StateSync` → `ApplyStateSync`. `plan`:
a pre-increment of the barrier counters and the generation of
`NetworkCommand::Command(TurnBarrier/EndTurnBarrier/CrcBarrier)` + resume-54.

> `advances_turns()` → `false`: a network match advances the turn through `TurnBarrierFsm`
> (`net.rs:2020-2024`) and **not** through `next_team()`. The facade `tick()` does not touch
> the turn machine in any network match.

### Where the barrier logic lives (the exact separation)

| Layer | What lives there | Where it is now |
|---|---|---|
| **Counters** (CRC state) | `turn_indices`, `next_turn_indices`, `frame_sync_counter`, `frame_sync_counter2`, `team_data_crc16`, `state_sync_*` | stay in `GameState` (`game.rs:300-317`) |
| **Steppers** (pre-increment) | `step_begin_turn_barrier`/`step_end_turn_barrier`/`step_crc_barrier` | stay in `GameState` (`game.rs:2463/2474/2485`) |
| **Consent predicates** | `*_barrier()` / `*_barrier_reached()` | stay in `GameState` (`game.rs:2423-2511`) |
| **The wait/retry/timeout FSM** | `TurnBarrierFsm` (retransmit 3 s, timeout 30 s, resume) | moves to `NetworkDispatcher` (`max_app::net`, header 16-30) |
| **`seq`** (the version for the delta) | `u64` | new, in `GameUniverse` |

The steppers remain `pub` (stage A) and are called by the facade/`NetworkDispatcher`; at
stage B — `pub(crate)` and available to the facade only.

---

## 3. The types `StateRef` / `StateDelta` / `EventStream` / `NetworkCommand` / `RemoteCommand`

### `StateRef<'a>` — a borrowed snapshot (Q20, Q22)

```rust
pub struct StateRef<'a> { state: &'a GameState }

impl<'a> StateRef<'a> {
    // Q22: UnitPresentation is PART of the snapshot.
    pub fn presentation(&self, id: UnitId) -> Option<&UnitPresentation>; // game.rs:807
    // + pass-through to the read-only methods of GameState:
    // unit(id), unit_list(kind), units_at(grid), turn_counter, active_turn_team,
    // game_state, play_mode, teams, map, state_checksum(), state_digest(), …
}
```

#### What is included in `StateRef` and what is not

| Included (read by the renderer/QA/network) | Not included (facade/UI non-state) |
|---|---|
| `map`, `teams`, `team_units`, `rng` | `seq` (a version, not in `snapshot_bytes`) |
| the `UnitInfo` units (5 lists, `game.rs:790`) | `EventBus` / event cursors |
| **`UnitPresentation`** (Q22, `game.rs:807`) | `outgoing` (the transport buffer) |
| `turn_counter`, `game_state`, `active_turn_team`, `play_mode`, `player_team` | `save_meta` (V70-only, `game.rs:359-364`) |
| barrier counters (CRC state, `game.rs:300-317`) | `production_events`/`research_events`/`industry_message`/`unit_sounds` (UI reports) |
| `state_checksum()`/`state_digest()` (`crc.rs:179/205`) | — |

`UnitPresentation` is not part of `snapshot_bytes`/the CRC (`max_types::unit.rs:135-143`,
`game.rs:212-214`), but it is part of the facade snapshot per Q22 — the renderer reads it through
`StateRef::presentation`. There is no cloning.

### `StateDelta<'a>` — the change envelope (a coarse delta)

Given Q20 (old snapshots must not be buffered), the honest minimal delta is
*coarse*:

```rust
pub struct StateDelta<'a> {
    pub from_seq: u64,           // from which version (the exclusive base)
    pub seq: u64,                // up to which version
    pub checksum: u16,           // crc::state_digest at seq (crc.rs:205)
    pub state: StateRef<'a>,     // the full current snapshot (borrowed, not a clone)
}

// delta_since(seq) -> None ⇔ seq >= self.seq  (the caller is already up to date)
```

> **Facade values, not in the CRC (the owner's clarification, item 2):** `from_seq`/`seq`/
> `checksum` are **facade** quantities. They are not part of `snapshot_bytes()` nor
> of any CRC. `checksum` is `crc::state_digest(&state)` (`crc.rs:205`),
> that is, the CRC16 of the state **without `seq`**. Nobody must add `seq`
> to the digest «for good order» — that would break the parity with `crc.rs` and the C++ generator.

The `state` inside the delta allows obtaining both the version and a fresh
state in one call (without a second `snapshot()`). A field-level diff of units
(`DirtySet<UnitId>` through `write_unit`/`spawn_unit`/`destroy_unit`,
`game.rs:859/1290/1541`) is **stage B only** and only if profiling
shows that transferring the full `State` over the network is expensive. **Do not do it right away**
(owner decision).

### `EventStream` — the pull channel of events (Q4)

```rust
pub struct EventStream { cursor: u64 }      // a monotonic cursor

impl GameUniverse {
    pub fn subscribe(&self) -> EventStream; // a fresh cursor from the current position
}
impl EventStream {
    pub fn drain(&mut self, universe: &mut GameUniverse) -> Vec<GameEvent>;
    pub fn try_drain(&mut self, universe: &GameUniverse) -> &[GameEvent]; // without mutation (optional)
}

pub enum GameEvent {
    Turn(TurnNotice),                   // the turn machine: TurnEvent + peek data before the transition
    Production(ProductionEvent),        // spawn/interrupt (game.rs:281)
    Research(ResearchEvent),            // topic levels (game.rs:284)
    Sound(UnitSound),                   // combat sounds (game.rs:153)
    Industry(String),                   // complex message (game.rs:292)
    Chat(TeamId, String),               // chat (game.rs:319)
    CommandRejected {                   // diagnostics: do NOT lose context (owner decision)
        cmd: Command,                   // which command
        outcome: ApplyOutcome,          // the full enum (events.rs:161), not just kind
        tick: u64,                      // at which tick it was rejected
        source: RejectSource,           // DroppedByRoute | RejectedBySimulation
    },
}

pub enum RejectSource { DroppedByRoute, RejectedBySimulation }

/// The turn machine report: the core [`TurnEvent`] + the values the application takes
/// BEFORE the transition (peek, `local.rs:790-804`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TurnNotice {
    /// The core transition itself (`Human`/`Computer`/`RoundClosed`/`GameOver`, `game.rs:176`).
    pub event: TurnEvent,
    /// `GameManager_PlayerTeam` BEFORE the change (`next_team` switches it for Human) —
    /// for the hot-seat «Begin turn» window (`previous_player_team != team`).
    pub previous_player_team: TeamId,
    /// `WinLoss_EvaluateStatus` BEFORE `finish_turn` — on the closing step only
    /// (`upcoming_team().is_none()`); `None` for Human/Computer/RoundClosed.
    pub status: Option<WinLossStatus>,
}
```

**The buffer and cursors (owner decision, item 6):** `EventBus` (private) holds
**one** append-only buffer with monotonic numbers; `subscribe()` returns an
**independent** cursor. Rendering, QA/replay and logging drain their own
ranges without competing for a single cursor. Multicast is not needed. Trimming is by the
**minimum** active cursor (or by K ticks, like `unit_sounds`,
`game.rs:2663-2667`). Events are a UI/QA report, not state, so trimming does not
affect determinism.

`TurnNotice` (with `TurnEvent` inside) enters the stream when the turn machine advances (see §4).

### `NetworkCommand` / `RemoteCommand` — transport DTOs (not the protocol)

```rust
pub enum NetworkCommand {
    Command(Command),                 // 00/52/45/08/38/41/50/06/11/53/18/43/…
    StateSync(StateSyncPacket),       // packet 54 (max_types::events, a re-export of events.rs:694)
}

pub enum RemoteCommand {
    Command(Command),
    StateSync(StateSyncPacket),
}
```

Relation to what exists: `Command` is already a pure DTO (`max_types::input::Command`,
`input.rs:541`), `StateSyncPacket` is already a pure DTO (`max_types::events`,
`events.rs:694`). `max_net` already knows `Command ⇄ wire`
(`max_net/wire/command.rs:677/702`) and `state_sync_for`. That is, **no new
duplicate structures are needed** — only thin wrappers over them at the facade
boundary. «DTO, not the protocol»: the facade yields typed DTOs, `max_net` encodes
them into bytes; protocol formats do not leak into the facade.

---

## 4. Mapping: an existing module/function → its role in the facade

| Existing | Role in the facade |
|---|---|
| `max_types::input::Command` (`input.rs:541`) | the `submit` input; the `NetworkCommand::Command` output |
| `events::CommandQueue` (`events.rs:111`) | the internal queue; `submit` → `push`, tick → `pop_front` |
| `events::apply_pending` (`events.rs:182`) | the `apply` phase inside tick |
| `events::apply_command` (`events.rs:194`) | the **internal** mutation of one packet (not a public entry point) |
| `events::apply_unit_state`/`apply_state_sync` (`events.rs:700/787`) | `submit_remote(RemoteCommand::StateSync)` — immediately |
| `events::UnitEvent`/`process_unit_event` (`events.rs:68/86`) | **not** an outward event; processed in tick (`game.rs:1791`) |
| `GameState::tick` (`game.rs:2659`) | the body of the facade `tick` phase |
| `GameState::process_orders` (`game.rs:1759`) | the «rules» phase (the order machine, 5 lists) |
| `GameState::manage_economy` (`game.rs:1865`) | the «rules/counters» phase, triggered by the **turn machine** (`next_team`, `game.rs:2373`), not by every tick |
| `production::progress_build_state` + `advance_research` (`game.rs:2043/2608`) | the phases of `finish_turn` → the `Production`/`Research` events |
| AI: `ai_begin_turn`/`ai_check_reactions`/`ai_check_end_turn`/`dispatch_path_jobs` (`game.rs:2682-2690`, `next_team:2392`) | phases inside tick + the turn machine |
| `TurnEvent`/`begin_round`/`next_team`/`end_round`/`finish_turn` (`game.rs:176/2311/2345/2407/2570`) | the turn machine → emits `GameEvent::Turn` into the stream |
| `step_*_barrier` + `*_barrier(_reached)` (`game.rs:2423-2511`) | barrier logic: the steppers in `GameState`, the FSM in `NetworkDispatcher` |
| `crc::state_checksum`/`state_digest`/`replay_digest_bytes` (`crc.rs:179/205/242`) | the «hash/CRC» phase; `state_digest` is the `StateDelta::checksum` field |
| `GameState::snapshot_bytes` (`game.rs:2750`) | the basis of `StateRef`/the determinism control (not `seq`!) |
| `GameState::presentation` (`game.rs:807`) | `StateRef::presentation` (Q22) |
| `take_production_events`/`take_research_events`/`take_unit_sounds`/`take_industry_message` (`game.rs:2616/2054/2062/2642`) | replaced: a push into `EventBus` → `EventStream::drain` |
| `max_net/wire/command.rs:677/702` | encoding/decoding of `NetworkCommand`/`RemoteCommand` (a thin add-on) |
| `max_app::App::apply`/`enqueue`/`state_mut` (`lib.rs:3430/3441/857`) | replaced by `submit`/`snapshot` (two paths → one) |
| `max_app::local.rs`/`net.rs` (the TurnEvent consumers) | migrate to `EventStream` + `drain_outgoing`/`submit_remote` |

**In particular: the turn machine is inside the facade, gated by policy (a clarification of decision 1).**
`next_team()` and the event emission are called **only** by the facade, but through the operations
`end_local_turn(team)` (turn completion) and `begin_local_round()` (round entry), and not
unconditionally inside `tick()`. The logic from `local.rs:790-804`
(peek: `previous_player_team` before the switch, `evaluate_status` before `finish_turn`) moves
into the facade core and is packed into `TurnNotice`. The run continues up to `Human`/`Computer`/`GameOver`
(on `RoundClosed` — the loop continues, like `local.rs:789-826`). `manage_economy` remains
a phase inside `next_team` (`game.rs:2373`). At stage A it is permissible
to leave `begin_round`/`end_round` `pub` for configuration scenarios; `next_team` — inside the facade only.

---

## 5. The order of phases inside `tick()` (fixed)

The owner's conceptual phases → the concrete calls:

| # | The owner's phase | Concretely in the facade |
|---|---|---|
| 1 | **commands** | `state.poll_path_results()` (P5, `game.rs:2670`) + the `submit` intake already in the queue |
| 2 | **apply** | `state.apply_pending_commands()` → `events::apply_command` in arrival order (`game.rs:2673`) |
| 3 | **rules/counters** | `state.process_orders()` (if the phase ≠ `TurnActive`, `game.rs:2676`); then the AI: `check_reactions`/`dispatch_path_jobs`/`check_reactions`/`check_end_turn` (if `!orders_pending`, `game.rs:2681-2690`) |
| 4 | **hash/CRC** | `seq += 1`; `checksum = crc::state_digest(&state)` (`crc.rs:205`) — **after** the mutations |
| 5 | **events** | push `GameEvent::{Production,Research,Sound,Industry,Chat,Turn,CommandRejected}` into `EventBus` |
| 6 | **outgoing** | `self.outgoing.extend(self.dispatcher.plan(&facts))`: the broadcast commands accumulated by `submit` (`Broadcast`), **plus** the barrier plan of `plan()`. `drain_outgoing()` returns everything since the last drain (once per network loop iteration). An `=` overwrite is forbidden (it loses `Broadcast` packets) |

The order of phases 1–3 repeats the existing `GameState::tick` **bit-for-bit**
(`game.rs:2659-2692`) — the facade merely adds 4–6 (the version, the events, outgoing)
*after* the simulation, without touching determinism. `seq`/`bus`/`outgoing` are not
part of `snapshot_bytes`.

> **The turn machine is NOT part of `tick()` (a clarification of decision 1).** Phases 1–3 are the simulation
> step; `next_team()`/`manage_economy`/`finish_turn` are a separate facade operation
> `end_local_turn` (§1), gated by `Dispatcher::advances_turns()` (§2). An unconditional
> run inside `tick()` would advance the network turn up to barriers 52/45 (`net.rs:2020-2024`) and
> would break the simultaneous mode (a synchronous `finished_turn` for
> `are_teams_finished_turn`, `game.rs:2277`). `finish_turn` inside the machine fills
> `production_events`/`research_events`, which the facade then takes in phase 5; the order
> of their delivery into `EventBus` relative to `TurnNotice` is a mandatory gate of the technical specification (§6, risk 4).

> **When `BarrierFacts` is built (the owner's clarification, item 3):**
> `BarrierFacts` is built **after phase 3 and before phase 4**. Then `dispatcher.plan()`
> sees the **fresh** barrier counters (the steppers have already stepped, `game.rs:2463-2485`),
> while `checksum` has not been computed yet — which is correct: `plan()` does not need the state
> CRC, it operates on the counters only. The order «rules → barriers →
> checksum → events → outgoing» is fixed.

---

## 6. The migration plan (A)→(B)

### Stage A — the facade ON TOP OF `GameState`

1. A new module `max_core::universe` (or the file `universe.rs`), the types of §1–§3,
   `LocalDispatcher`.
2. `GameState` remains `pub` with all its `pub` fields/methods; `max_core::lib.rs`
   keeps re-exporting as now.
3. Add `GameUniverse<LocalDispatcher>` as an **additional** entry point;
   `App` starts using `submit`/`tick`/`snapshot` in parallel with the old
   `state()`/`state_mut()`/`apply()`/`enqueue()` (the two paths coexist,
   determinism is preserved — the facade calls the same `GameState` methods).
4. **Borrowing (risk 7):** at stage A introduce `snapshot()` **next to** the old
   `state()` (`lib.rs:852`), move the renderer to `snapshot()`, but **do not remove**
   `state()` until stage B. Then the borrow-checker refactor of `update_visual_units`/`hud`
   is done gradually rather than in one piece.
5. The tests of phases 1–5 are **not touched** — they call `GameState` directly and keep
   passing; the facade is covered by a new test suite (`submit`→`tick`→`snapshot`
   identical to `enqueue`→`tick`→`snapshot_bytes`).
6. `GameUniverse` is introduced into `App`; the renderer moves to `snapshot()`/`StateRef`
   (the Q21 pull), but `state_mut()` temporarily remains.

### Stage B — full encapsulation

1. `GameState` → a **`pub(crate)` struct** (not `pub`, and not «private in the universe module»);
   the mutating methods → `pub(crate)`; **all** free functions of the domain modules taking
   `&GameState` → `pub(crate)`; the re-export of `&GameState` functions from `lib.rs` is removed;
   outward — the facade + `StateRef`.
2. Moving the ownership of the turn machine and the barrier FSM (§4): `local.rs`/`net.rs`
   become pure consumers of `EventStream`/`drain_outgoing`/`submit_remote`.
3. `NetworkDispatcher` in `max_app` implements `Dispatcher` (moving `TurnBarrierFsm`),
   `max_net` adds `encode/decode` for `NetworkCommand`/`RemoteCommand`.
4. The tests of phases 1–5 are rewritten onto the facade: `spawn_unit`/`set_order`/`write_unit`/
   `tick`/`snapshot_bytes` → `submit`/`tick`/`snapshot`; the internal `mod tests`
   remain (they see `pub(crate)`), the integration ones (`tests/*.rs`) move to
   the public API of the facade.
5. Removing `state_mut()` from `App`; `into_state` is removed.

### Risks and mandatory gates

1. **~460 tests of phases 1–5** (the integration `tests/*.rs`) depend on the direct
   `GameState` methods (`spawn_unit`, `set_order`, `write_unit`, `tick`, `enqueue`,
   `snapshot_bytes`). The move is the bulkiest step of stage B; the tests of phases 1–5
   are migrated mechanically, keeping the golden `snapshot_bytes`.
2. **`max_app` direct mutations** through `state_mut()` (`start_local_game`
   `local.rs:615`, `initialize_game` `net.rs:1184`, `local_end_turn` `local.rs:1032`,
   and dozens of others) — each becomes a `submit`/configuration method of the facade;
   the risk of losing one of the «setup» fields (`network_game`, `enemy_halt`,
   `victory_*`, `mission_*`).
3. **The one-tick shift is the most dangerous (a mandatory gate).** Two command paths
   (an immediate `apply` vs `enqueue`) are unified into one (`submit` → queue).
   **Gate:** run **all** the `06`/lobby/hot-seat scenarios in two modes
   (the old `enqueue`+`tick` vs the new `submit`+`tick`) and compare `snapshot_bytes`
   **with shift compensation** (a run of N+1 ticks instead of N). If even one scenario
   does not converge, it is not an «acceptable shift» but a bug in the command
   classification (`RoutedCommand::Local` vs `Broadcast`), or `local_end_turn` contains an implicit
   immediate mutation that must be moved into a separate configuration method of the
   facade. This is a separate step of the technical specification, not «check at the end».
4. **The turn machine** moves from `local.rs`/`net.rs` into the facade — a regression in
   hot-seat (the «Begin turn» window), in AI ticks, in `finish_turn`/`evaluate_status`
   (peek before the transition, `local.rs:790-804`).
5. **Barriers (a mandatory gate).** `TurnBarrierFsm` in `net.rs` (header 16-30)
   moves **verbatim**, with the same timeouts (retransmit 3 s, timeout 30 s)
   and the same resume-54. Any «improvement» during the move is a regression of 45/54. The requirement of
   the technical specification: «a move without a behavior change; cover with tests for the timeouts and resume **before**
   removing the old code».
6. **`delta_since`**: the no-buffering rule (Q20) ⇒ a coarse delta; a field-level diff requires
   change-tracking (a risk for the 460 tests if done right away).
7. **Borrowing of `StateRef`**: the compiler will catch it, but the refactor of
   `update_visual_units`/`hud` in `App` may turn out bulkier than it seems —
   see stage A, item 4 (do not remove `state()` until stage B).
8. **Determinism**: `seq`, `EventBus`, `outgoing` must not get into
   `snapshot_bytes`/the CRC; any reordering of the phases must yield the same snapshot
   byte for byte.

---

## 7. The owner's decisions (recorded)

1. **The turn machine is inside the facade, gated by policy (clarified on 2026-11-23,
   replacing the original wording «inside `tick()`»).** The turn machine belongs to the facade
   and to the facade only (`next_team()` is called by neither `local.rs` nor `net.rs`), but it is a
   **facade operation gated by `Dispatcher::advances_turns()`**
   (`LocalDispatcher` → `true`, `NetworkDispatcher` → `false`), and **not a phase of every
   `tick()`**. The triggers are `GameUniverse<LocalDispatcher>::end_local_turn(team)` (turn completion),
   `begin_local_round()` (round entry, match start) and `resume_local_round()` (resume after a V70 load, `false` if there are no playing slots):
   an immediate `06` + `enter_end_turn()` + a run of `next_team()` up to
   `Human`/`Computer`/`GameOver`, with the emission of `GameEvent::Turn(TurnNotice)` (the peek data
   `previous_player_team`/`status` is read **before** the transition). `NetworkDispatcher`
   (stage B) returns `false` and advances the turn through the barrier FSM, as now
   (`net.rs:2020-2024`). At stage A it is permissible to leave `begin_round`/`end_round`
   public for configuration scenarios.
2. **`submit` is queue only; `StateSync` (54) and barrier consent
   (`00`/`52`/`45`) are immediate.** Barrier consent is an FSM channel, not a
   lockstep command: `wait_barrier` does not tick, so a deferred `Replay`
   of barriers yields a 30-second deadlock and a one-tick shift of the CRC counters. The mechanism is
   «immediate barrier facts» (`RemoteHandling::ApplyBarrier`, §2/§6), gated by
   §6 step 5.
3. **`StateDelta` is coarse now, the field-level diff is stage B.** Do not do it right away.
4. **`Dispatcher` is generic: `GameUniverse<D = LocalDispatcher>`.** Monomorphization,
   zero-cost; changing the type means creating a new `GameUniverse`, not swapping a `Box`.
5. **`NetworkDispatcher` is in `max_app`; `max_core` has the trait + `LocalDispatcher` only.**
   `TurnBarrierFsm` lives in `max_app::net`.
6. **`EventStream` has one buffer and N cursors; trimming is by `min(cursor)` or by K ticks.**
   Multicast is not needed.
7. **`submit -> SubmitOutcome`; `ApplyOutcome` goes into `GameEvent::CommandRejected`.**
   `CommandRejected` carries the full context: `cmd`, `outcome` (the whole enum),
   `tick`, `source` (DroppedByRoute / RejectedBySimulation).
8. **Dispatcher ownership in `App`.** `App` becomes `App<D: Dispatcher = LocalDispatcher>`
   (a continuation of decision 4); the field `universe: GameUniverse<D>` (public — the facade is the
   documented configuration/test layer, ADR §3/A3; the internal fields of `GameUniverse`
   are private); the local surface is `impl App<LocalDispatcher>`, the network one is
   `impl App<NetworkDispatcher>`; switching the mode means creating a new `App<D>`.
   **It is carried out as a separate stage of the network integration and is not part of stage B.**

---

## 8. Handover to implementation

After this document is fixed — a step-by-step technical specification to the Developer for **stage A**, with
mandatory gates:

- risk 3 (the one-tick shift) — as a separate step with a comparison of `snapshot_bytes` in
  two modes;
- risk 5 (moving `TurnBarrierFsm` without a behavior change) — tests for the timeouts and
  resume before removing the old code.

Stage B starts only after stage A is green.
