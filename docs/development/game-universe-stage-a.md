# Technical specification: GameUniverse — Stage A (facade over `GameState`)

> Status: **approved by the owner on 2026-11-23; handed over to the Developer**.
> The architectural decision —
> [`../architecture/client/game-universe-facade.md`](../architecture/client/game-universe-facade.md)
> (status «approved 2026-11-23»). Here is the step-by-step implementation of
> stage A with mandatory gates: risk 3, item 4 (a single loop without barriers),
> risk 5 (pre-registered for stage B).
>
> **Executor role:** the Developer (DeepSeek v4 Flash). On a discrepancy with the
> architectural document or a doubt about behavior — stop, question the Architect
> (escalation), do not guess. Comments in code — strictly in English; `.md` —
> in Russian.

## 0. Goal and boundaries

**Goal of stage A:** a `GameUniverse` facade **on top of** the existing `GameState`,
without encapsulation. `GameState` stays `pub` with all the `pub` fields/methods;
the tests of phases 1–5 keep calling it directly.

**What stage A does:**

1. The module `max_core::universe`: `GameUniverse<D>`, the trait `Dispatcher`,
   `LocalDispatcher`, the types `StateRef`/`StateDelta`/`EventStream`/`EventBus`/
   `GameEvent`/`NetworkCommand`/`RemoteCommand`/`SubmitOutcome`/`BarrierFacts`/
   `RoutedCommand`/`RemoteHandling`/`RejectSource`.
2. The facade tests (equivalence of `submit→tick→snapshot` ≡ `enqueue→tick→snapshot_bytes`).
3. Integration into `App`: `GameUniverse<LocalDispatcher>` + `snapshot()`/`StateRef`
   for rendering; `state()`/`state_mut()` — temporary delegates (do not remove).
4. Gate 3 (mandatory): migration of `06`/lobby to `submit` (the queue), a comparison of
   `snapshot_bytes` with compensation for the one-tick shift.
5. Decision 1 (clarified): `next_team()` — inside the facade, gated by
   `Dispatcher::advances_turns()`; the trigger is `end_local_turn(team)`, not every `tick()`;
   `local.rs` becomes a consumer of `GameEvent::Turn(TurnNotice)` from the `EventStream`.

**What stage A does NOT do** (guardrails, see §7): encapsulation of `GameState`,
`NetworkDispatcher`, moving `TurnBarrierFsm`, a field-level diff of `StateDelta`,
removing `state()`/`state_mut()`.

## 1. Mandatory reading before the start

- [`../architecture/client/game-universe-facade.md`](../architecture/client/game-universe-facade.md) — §1–§5 in full.
- `game-client/crates/max_core/src/{game,events,crc}.rs` — the anchor points (§4 of the decision).
- `game-client/crates/max_types/src/{input,unit}.rs` — the DTOs `Command`, `UnitPresentation`.
- `game-client/crates/max_app/src/{lib,local,net}.rs` — the current consumers.

## 2. Step 1 — the module `max_core::universe`

Create `game-client/crates/max_core/src/universe.rs` (or `universe/` + `mod.rs`),
register `pub mod universe;` in `lib.rs` (after `pub mod unit_values;`).
No changes to `GameState`/`events.rs`/`crc.rs` — the facade only calls them.

Implement exactly per §1–§3 of the decision:

```rust
pub struct GameUniverse<D: Dispatcher = LocalDispatcher> {
    state: GameState,
    dispatcher: D,
    seq: u64,
    outgoing: Vec<NetworkCommand>,
    bus: EventBus,
}

impl<D: Dispatcher> GameUniverse<D> {
    pub fn new(state: GameState, dispatcher: D) -> Self;
    pub fn submit(&mut self, cmd: Command) -> SubmitOutcome;
    pub fn tick(&mut self);
    pub fn snapshot(&self) -> StateRef<'_>;
    pub fn delta_since(&self, seq: u64) -> Option<StateDelta<'_>>;
    pub fn seq(&self) -> u64;
    pub fn subscribe(&self) -> EventStream;
    pub fn drain_outgoing(&mut self) -> Vec<NetworkCommand>;
    pub fn submit_remote(&mut self, cmd: RemoteCommand);
    // stage A only — temporary accessors, remove in stage B:
    pub fn state(&self) -> &GameState;
    pub fn state_mut(&mut self) -> &mut GameState;
}

pub trait Dispatcher {
    fn route(&mut self, cmd: Command) -> RoutedCommand;
    fn receive(&mut self, cmd: RemoteCommand) -> RemoteHandling;
    fn plan(&mut self, facts: &BarrierFacts) -> Vec<NetworkCommand>;
}

pub struct LocalDispatcher;            // + impl Dispatcher
pub enum RoutedCommand { Local(Command), Broadcast(Command), Drop }
pub enum RemoteHandling { Replay(Command), ApplyStateSync(StateSyncPacket), Ignore }
pub struct BarrierFacts { /* begin_turn, end_turn, crc, state_sync, local_team, play_mode */ }
pub struct StateRef<'a> { /* &GameState + presentation(id) */ }
pub struct StateDelta<'a> { pub from_seq: u64, pub seq: u64, pub checksum: u16, pub state: StateRef<'a> }
pub struct EventStream { cursor: u64 }
pub enum GameEvent { Turn(TurnEvent), Production(ProductionEvent), Research(ResearchEvent),
    Sound(UnitSound), Industry(String), Chat(TeamId, String),
    CommandRejected { cmd: Command, outcome: ApplyOutcome, tick: u64, source: RejectSource } }
pub enum RejectSource { DroppedByRoute, RejectedBySimulation }
pub enum NetworkCommand { Command(Command), StateSync(StateSyncPacket) }
pub enum RemoteCommand { Command(Command), StateSync(StateSyncPacket) }
pub enum SubmitOutcome { Accepted, Dropped }
```

Behavioral requirements (mandatory):

- `submit` → `dispatcher.route(cmd)`: `Local(c)`/`Broadcast(c)` put `c` into
  `state.commands.push` (via `GameState::enqueue`, `game.rs:2700`); `Broadcast`
  additionally does `outgoing.push(NetworkCommand::Command(c))`; `Drop` → `Dropped`.
  **There is no mutation** — the queue only.
- `submit_remote`: `RemoteHandling::Replay(c)` → `state.enqueue(c)`;
  `ApplyStateSync(p)` → `events::apply_state_sync(&mut state, &p)` immediately
  (`events.rs:787`) and `seq += 1`; `Ignore` → nothing.
- `tick()`: wrap `GameState::tick` (`game.rs:2659`) in the order of the phases of §5 of
  the decision; **after** the simulation — `seq += 1`, push `GameEvent`s into the
  `bus`, `outgoing = dispatcher.plan(&BarrierFacts{…})`. `BarrierFacts` is built
  **after phase 3, before phase 4**.
- **Do NOT call the barrier steppers in `tick()`** (see the correction in §2 of the
  decision: the steppers are only `net.rs:1434/1474/1524`; otherwise a single
  `snapshot_bytes` will diverge). `LocalDispatcher::plan` → `vec![]`.
- `seq`/`bus`/`outgoing` **do not** enter `snapshot_bytes`/the CRC (§3 of the decision).
- `#![forbid(unsafe_code)]` is preserved; no `f32`/I/O/threads in the facade.

## 3. Step 2 — the facade tests

A new file(s) `game-client/crates/max_core/tests/universe.rs` (integration) +
inline tests in `universe.rs` if needed. The minimum set:

1. **Equivalence** (key): for a command script, `submit`→`tick` yields a
   `snapshot()`/`state().snapshot_bytes()` byte-for-byte equal to the run of
   `enqueue`→`tick` of the same script. The reference is the existing
   `scripted_replay_is_deterministic` (`game.rs:3458`): carry its scenario over to
   the facade and compare with the old run.
2. **`seq`/`delta_since`**: `delta_since(seq_after)` → `None`; `delta_since(0)`
   after the first tick → `Some` with `from_seq==0`, `seq==1`,
   `checksum == crc::state_digest(&state)`.
3. **`EventStream`**: two `subscribe()` calls give independent cursors; a `drain` of the
   second does not «eat» the events of the first; the events accumulate over a tick
   and are read out on demand.
4. **`submit_remote(StateSync)`**: is applied at once and increments `seq`;
   `submit_remote(Command)` — into the queue (applied on the next tick).
5. **`LocalDispatcher`**: `route` is always `Local`; `plan` is empty; `drain_outgoing`
   is empty; the barrier counters after `tick` **have not** changed (see §2).
6. **`SubmitOutcome`**: `submit` of a forbidden command → `Dropped` (via
   `RoutedCommand::Drop`), of a valid one → `Accepted`.
7. **The gate of item 4 (mandatory):** a single-player game (`LocalDispatcher`) passes
   the full cycle `submit(06) → tick → finish_turn → turn_counter+1` **without** calling
   `step_*_barrier` (the barrier counters stay `0`), and its `snapshot_bytes` is
   identical to the network run with the barriers disabled.

Criterion: `cargo test -p max_core` is green, including all the existing tests of
phases 1–5 (they must not change).

## 4. Step 3 — integration into `App`

The file `game-client/crates/max_app/src/lib.rs`:

1. Replace the field `state: GameState` with `universe: GameUniverse<LocalDispatcher>`
   (or add it as a new owned field — but there must be one state, not two).
2. Temporary delegates (stage A only, mark `// Stage A only`):
   - `pub fn state(&self) -> &GameState { self.universe.state() }` (`lib.rs:852`);
   - `pub fn state_mut(&mut self) -> &mut GameState { self.universe.state_mut() }` (`lib.rs:857`).
   This keeps all the existing `state()`/`state_mut()` calls compiling
   without changes.
3. Add `pub fn snapshot(&self) -> StateRef<'_>` and move rendering
   (`update_visual_units`, `hud`, reading `presentation`) to `snapshot()`/`StateRef`.
   **Do NOT remove `state()` before stage B** (risk 7 of the decision).
4. Leave `digest()`/`snapshot()`/`apply()`/`enqueue()` (`lib.rs:3430-3455`) as they are
   for now — they work through the delegates.

Criterion: `cargo check -p max_app` and `cargo test -p max_app` are green; rendering
reads the state via `snapshot()` without changing the output.

## 5. Step 4 — Gate 3 (mandatory): migration of queue-able commands to `submit`

**Task:** unify the command path TO THE QUEUE `submit` for those commands that can be
shifted by one tick — **but NOT for turn completion.** `local_end_turn` (`local.rs:1032`)
is **NOT** moved to `submit(06)`: it becomes the facade method `end_local_turn(team)`
(§6), which applies `06` **immediately**. The lobby commands are moved to `submit`
(`net.rs:1049`, `run_lobby`) along with the other queue-able commands (applied at the
start of the next tick).

**Gate 3 (mandatory, not «check at the end»):**

1. Run the queue-able scenarios (lobby 13/12) in two modes:
   - old: `enqueue`/`apply` + `tick` (the current code);
   - new: `submit` + `tick`.
2. Compare `snapshot_bytes` **with shift compensation** — the new run does
   `N+1` ticks instead of `N` (the command is applied a tick later).
3. Criterion: a byte-for-byte match after compensation for the queue-able scenarios
   (lobby 13/12).
4. If even one scenario does not converge, it is not an «acceptable shift» but a bug
   in the classification of `RoutedCommand::Local` vs `Broadcast`. Stop → the Architect.
5. **`06` (turn completion) does NOT migrate to `submit` (the Architect's decision; ADR §1/§5).**
   In simultaneous mode `06` only sets `finished_turn` without `EndTurn`
   (`events.rs:574-580`); the round is closed via `are_teams_finished_turn`
   (`game.rs:2277`), which needs a **synchronous** `finished_turn`. A deferred `06` on
   the next tick will enter `EndTurn` again and close the turn of the new command. The `06`
   scenarios are validated in §6 (the «no shift» gate, byte-for-byte), not here.

## 6. Step 5 — Decision 1 (clarified): the turn machine inside the facade, gated by policy

After gate 3 is green:

1. In `Dispatcher` add `fn advances_turns(&mut self) -> bool` (default `false`);
   `LocalDispatcher` → `true` (ADR §2).
2. In `GameUniverse<LocalDispatcher>` add `end_local_turn(team)` (ADR §1):
   an immediate `events::apply_command(command_finished_turn(team))` + `enter_end_turn()`
   + a run of `next_team()` up to `Human`/`Computer`/`GameOver` (via `RoundClosed` —
   continuation), emitting each step as `GameEvent::Turn(TurnNotice)`. The peek data
   (`previous_player_team` before the switch, `evaluate_status` before `finish_turn` with
   `upcoming_team().is_none()`) is computed **before** the transition and put into `TurnNotice` (ADR §3).
3. `local.rs`: `local_next_team` (`local.rs:784`) stops calling `state_mut().next_team()`
   and becomes a consumer of `TurnNotice` from the `EventStream`; `local_end_turn` (`local.rs:1032`)
   becomes `universe.end_local_turn(team)`. The same transition for the AI path
   (`local.rs:1235-1247`: `apply(06)+enter_end_turn+local_next_team` → `end_local_turn`).
4. At stage A it is permissible to leave `begin_round`/`end_round` `pub` for configuration
   scenarios (`start_local_game`, `local.rs:615`); `next_team` — inside the facade only.

**Regression gate (risk 4):** the hot-seat «Begin turn» window, AI ticks,
`finish_turn`/`evaluate_status` are identical; the golden `hs-2.qa`/`sp-tb.qa` with no frame changes;
`snapshot_bytes` is deterministic; the line order of the HUD log (RoundClosed → production/research →
the next Human) is preserved. The «06 without shift» gate: `end_local_turn` yields byte-for-byte the same
`snapshot_bytes` as the current `apply(06)+enter_end_turn+local_next_team`.

**The path-distinguishability gate (the owner's clarification):** `end_local_turn(team)` is the only
trigger of the turn machine in a single-player game; it applies `06` immediately. Separately: `submit(06)`
in a single-player game **must not** close the turn immediately (it goes into the queue and is applied at
the start of the next `tick()`). The two paths must be **distinguishable in a test**: if their behavior
is indistinguishable, `end_local_turn` and `submit` are not separated enough.

## 7. Guardrails (forbidden in stage A)

1. Do not encapsulate `GameState` (it stays `pub`, the fields `pub`).
2. Do not remove `state()`/`state_mut()` from `App` (until stage B).
3. Do not implement `NetworkDispatcher` (stage B).
4. Do not move `TurnBarrierFsm` (stage B; gate 5 below).
5. Do not do a field-level diff of `StateDelta` (`DirtySet`) — a coarse delta only.
6. Do not add `seq`/`EventBus`/`outgoing` to `snapshot_bytes`/the CRC.
7. Do not step `step_*_barrier` in `tick()`.
8. Comments in code — English; `#![forbid(unsafe_code)]`; no `f32`/I/O/threads.

## 8. Gate 5 (pre-registered for stage B, not to be performed in stage A)

When moving `TurnBarrierFsm` from `net.rs` (header 16-30) into `NetworkDispatcher`:

- move **verbatim**, without «improvements» (retransmit 3 s, timeout 30 s, resume-54);
- cover the timeouts and resume with tests **before** removing the old code;
- the `step_*_barrier` steppers (`net.rs:1434/1474/1524`) remain calls to
  `GameState` and do not change behavior.

## 9. Acceptance criteria (DoD) and validation

- `cargo check` — green.
- `cargo test -p max_core` — green (the existing phases 1–5 **plus** the new facade tests).
- `cargo test -p max_app` — green.
- Gate 3 passed: `snapshot_bytes` is identical after shift compensation for the queue-able
  scenarios (lobby 13/12); `06` (turn completion) does NOT migrate to `submit` and is validated
  in §6 without a shift.
- Gate 4 (item 4) passed: the single loop `submit → tick → finish_turn →
  turn_counter+1` without `step_*_barrier`; `snapshot_bytes` is identical to the network
  run with the barriers disabled.
- Decision 1 (clarified) passed: `next_team` is called only by the facade and only via
  `end_local_turn`, gated by `advances_turns()`; `local.rs`/`net.rs` do not call it
  directly; `TurnEvent` is delivered only as `GameEvent::Turn(TurnNotice)` via the `EventStream`.
- The path-distinguishability gate passed: `end_local_turn` (an immediate `06`) and `submit(06)`
  (the queue) yield **distinguishable** behavior in a test.
- Determinism is not violated: the golden `snapshot_bytes`/`replay_digest` have not changed
  (except for the documented shift closed by gate 3).

**The full check** (as in [`../build.md`](../build.md)): `bash ci.sh`
(`cicd/ci.sh`). Quick iteration — `cargo test -p max_core`.

---

After stage A is green — return to the Architect for the stage B technical specification
(encapsulation, `NetworkDispatcher`, field-level diff).
