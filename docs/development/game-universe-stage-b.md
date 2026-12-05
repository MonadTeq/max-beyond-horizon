# Technical specification: GameUniverse — stage B (full encapsulation)

> Status: **handed over to the Developer**.
> Architectural decision —
> [`../architecture/client/game-universe-facade.md`](../architecture/client/game-universe-facade.md)
> (§6 "Stage B", §6 "Risks and mandatory gates", §7). Previous stage —
> [`../development/game-universe-stage-a.md`](../development/game-universe-stage-a.md)
> (done: the facade `GameUniverse<LocalDispatcher>` already exists in
> `game-client/crates/max_core/src/universe.rs`, `App` owns `universe`).
>
> **Executor role:** Developer (DeepSeek v4 Flash). On a discrepancy with the
> architectural document or a doubt about behavior — stop, ask the Architect
> (escalation), do not speculate. Code comments are strictly English; `.md`
> — Russian.

## 0. Goal and boundaries

**Stage B goal:** full encapsulation of `GameState` behind the `GameUniverse`
facade. The public surface is only the facade + the read-only `StateRef`. Direct
mutations of `GameState` from `max_app` and from integration tests disappear;
`NetworkDispatcher` (in `max_app`) takes over the barrier FSM; `max_net` is able
to encode `NetworkCommand`/`RemoteCommand`.

**What stage B does** (ADR §6 "Stage B", items 1–6):

1. `GameState` → private in the `universe` module; mutating methods →
   `pub(crate)`; the public surface is the facade + `StateRef`.
2. `NetworkDispatcher` in `max_app` (implements `Dispatcher`, moves
   `TurnBarrierFsm` from `net.rs` **verbatim**); `max_net` adds
   `encode`/`decode` for `NetworkCommand`/`RemoteCommand`.
3. `local.rs`/`net.rs` → pure consumers of `EventStream`/`drain_outgoing`/
   `submit_remote` (the turn machine belongs to the facade since stage A; the
   barrier FSM belongs to `NetworkDispatcher`).
4. The phase 1–5 tests are rewritten against the facade: `spawn_unit`/`set_order`/
   `write_unit`/`tick`/`snapshot_bytes` → `submit`/`tick`/`snapshot`;
   the internal `mod tests` stay (they see `pub(crate)`); the integration
   `tests/*.rs` move to the public API.
5. Removal of `state_mut()` from `App`; `into_state` is removed.
6. Field-level `StateDelta` diff (`DirtySet<UnitId>`) — **optional**, as a separate
   final step marked "on demand" (owner decision §7.3).

**Mandatory gates** (as separate steps, "not to be checked at the end"):

- **Gate 5 (barriers):** `TurnBarrierFsm` is moved **verbatim** (retransmit
  3 s, timeout 30 s, resume-54); the timeout and resume tests — **before** the
  old code is deleted; the `step_*_barrier` steppers remain `GameState` calls
  without a behavior change.
- **Gate 3 (tick shift):** all `06`/lobby/hot-seat scenarios in two modes
  (old `enqueue`+`tick` vs new `submit`+`tick`) with a comparison of
  `snapshot_bytes` and compensation (N+1 ticks).
- **Determinism:** golden `snapshot_bytes`/`replay_digest`/CRC pinning without
  changes.

### 0.1 Order and dependencies (mandatory)

The order minimizes risk and accounts for two Rust facts:

1. **`pub(crate)` is the crate boundary.** `pub(crate)` methods of `max_core` are
   not visible from `max_app` (a different crate). Therefore the
   steppers/mutators that `max_app` needs (`NetworkDispatcher`, menu, QA), after
   encapsulation **must** go through the public facade passthrough.
2. **E0446 "private type in public interface".** As soon as `GameState` stops
   being re-exported, the methods `GameUniverse::state()/state_mut()`
   (`universe.rs:649/654`) and the delegates `App::state()/state_mut()`
   (`lib.rs:879/886`) stop compiling. Therefore the **final visibility cut**
   (private fields + `pub(crate)` + removal of `state_mut()`) is one
   indivisible last step, performed only after all calls have already been
   moved to the new facade layer.

Final step order: **§2 (gate 5, isolated) → §3 (facade config layer,
additive) → §4 (test migration) → §5 (gate 3) → §6 (migration of `max_app`
off `state_mut`) → §7 (final encapsulation cut) → §10 (optional field-level
diff)**.

### 0.2 Architect decisions on the contested points of the ADR (recorded here)

- **A1 — visibility of the steppers.** ADR §2 (table "Where the barrier logic
  lives", row 247–248) requires: at stage B the `step_*_barrier` steppers become
  `pub(crate)` and "available only to the facade", while the FSM lives in
  `max_app` (`NetworkDispatcher`). `pub(crate)` in `max_core` is not visible from
  `max_app`, hence the resolution: the facade adds three **public passthroughs**
  `GameUniverse::step_begin_turn_barrier` / `step_end_turn_barrier` /
  `step_crc_barrier` (they return the new counter), which 1:1 wrap the
  now-`pub(crate)` steppers. `NetworkDispatcher` steps the barriers **only
  through the facade**, never touching `GameState`. This is the only addition to
  the mutating surface of the facade, and it is a transport channel of the same
  class as `submit_remote`/`drain_outgoing`.
- **A2 — `Dispatcher::plan` vs the asynchronous FSM.** `plan(&BarrierFacts)` is a
  synchronous hook of `tick()` (`universe.rs:579`); the current FSM
  (`run_game_loop`, `net.rs:1824`) steps the barriers **asynchronously** (await
  of retransmits/timeouts), outside `tick()`. Therefore `NetworkDispatcher::plan()`
  returns `vec![]` (like `LocalDispatcher`); the barrier packets of the FSM are
  delivered to the transport by the `run_game_loop` driver (as today, through
  `SessionHandle`), but are assembled from the `NetworkCommand` DTOs and stepped
  through the facade. `drain_outgoing`/`submit_remote` are the channel of the
  **lockstep** path (`submit` → `tick` → `drain_outgoing`); the agreement
  predicates (`*_barrier_reached`) and the counters are read through
  `StateRef`/`BarrierFacts`.
- **A3 — the configuration surface of the facade.** `spawn_unit`/`write_unit`/
  `set_order`/`set_order_data`/`write_presentation` and the "setup" fields
  (`network_game`, `enemy_halt`, `victory_*`, `mission_*`, `play_mode`,
  `rng` seed, `save_meta`) have **no** equivalent in `Command` — they are
  setup/config, not a lockstep mutation (ADR §6, risk 2). They remain `pub` as
  the **documented config/test layer of the facade** (by analogy with
  `GameState::begin_round`/`end_round`, left `pub` for "configuration
  scenarios", ADR §4). The real lockstep mutators (`tick`,
  `apply_pending_commands`, `enqueue`, `process_orders`, `manage_economy`,
  `next_team`, `begin_round`, `resume_round`, `end_round`, `enter_end_turn`,
  `finish_turn`, `step_*_barrier`, `check_end_turn`) — `pub(crate)`.
- **A4 — immediate barrier facts (supplements ADR decision 2).**
  `NetworkDispatcher::receive` classifies the incoming `RemoteCommand::Command`:
  the agreement barrier `TurnBarrier`/`EndTurnBarrier`/`CrcBarrier` (00/52/45) →
  `ApplyBarrier` (immediately, `events::apply_command` → `seq += 1`); 54 →
  `ApplyStateSync`; everything else → `Replay` (queued until `tick`). The
  `App::submit_remote` bridge (immediate semantics) remains until §6 and is
  replaced by the facade `GameUniverse<NetworkDispatcher>::submit_remote` with
  this rule.

## 1. Required reading before start

- [`../architecture/client/game-universe-facade.md`](../architecture/client/game-universe-facade.md) — §1–§7 in full.
- `game-client/crates/max_core/src/universe.rs` — the current facade (stage A), in full.
- `game-client/crates/max_core/src/game.rs` — `GameState`: the structure (`:217-394`),
  the mutators, `tick` (`:2738`), `snapshot_bytes` (`:2829`), the barriers (`:2502-2598`).
- `game-client/crates/max_app/src/net.rs` — `TurnBarrierFsm` (`:1393-1583`),
  `BarrierPending` (`:1599-1630`), `run_game_loop` (`:1824-2069`),
  `handle_session_event` (`:2072`).
- `game-client/crates/max_app/src/local.rs` — the consumer of `TurnNotice`
  (`local_next_team`, `:822`), `start_local_game` (`:619`).
- `game-client/crates/max_net/src/wire/{command,state}.rs` — `decode_command`/
  `encode_command` (`command.rs:677/702`), `StateSync`/`to_core`/`state_sync_for`
  (`state.rs:218/577/600`).

## 2. Step 1 — Gate 5 (mandatory): `NetworkDispatcher` + moving `TurnBarrierFsm`

> An isolated step: performed **before** encapsulation, while `GameState` is
> still `pub`. The goal is to move the FSM without a behavior change and to prove
> the equivalence of the old and new code without touching the 460 tests of
> phases 1–5.

### 2.1 `max_net`: encode/decode for `NetworkCommand`/`RemoteCommand`

The file `game-client/crates/max_net/src/wire/command.rs` (or a new
`wire/network.rs`, registered in `wire/mod.rs`):

1. `pub fn decode_network_command(kind: u8, r: &mut Reader<'_>) -> WireResult<NetworkCommand>`
   and `pub fn encode_network_command(cmd: &NetworkCommand, w: &mut Writer) -> WireResult<()>`
   — a thin wrapper: `NetworkCommand::Command(c)` → the existing
   `decode_command`/`encode_command` (`command.rs:677/702`); `NetworkCommand::StateSync(p)` →
   the existing `decode_state_sync`/`encode_state_sync` (`state.rs:286/393`).
2. Likewise `decode_remote_command`/`encode_remote_command` for
   `RemoteCommand`.
3. **The missing link:** `StateSync` (wire) already has `to_core() ->
   max_types::events::StateSyncPacket` (`state.rs:577`), but there is **no**
   reverse `from_core(StateSyncPacket) -> StateSync`. Add it (or encode
   `StateSyncPacket` directly), so that the encode direction of the facade DTO
   works. `StateSyncPacket` is described in `game-client/crates/max_types/src/events.rs:119`.
4. Export the new functions from `game-client/crates/max_net/src/lib.rs`
   (`:55-59`).

Criterion: `cargo test -p max_net` green; the round-trip
`decode(encode(x)) == x` for all variants of `NetworkCommand`/`RemoteCommand`
(including `StateSync` with `is_last` and an empty `units`).

### 2.2 `NetworkDispatcher` + verbatim move of the FSM

A new file `game-client/crates/max_app/src/net/dispatcher.rs` (or a struct in `net.rs`).

1. Move **verbatim** into the `NetworkDispatcher` module:
   - `BarrierPhase` (`net.rs:1360-1384`),
   - `TurnBarrierFsm` (`net.rs:1393-1583`) — the fields and all methods
     (`begin`/`complex`/`note_complex`/`end`/`sync`/`resume_state_sync`/`crc`/
     `*_reached`/`crc_matches`/`reached`/`mark_local_finished`/`on_turn_finished`),
   - `WaitOutcome` (`net.rs:1586-1592`), `BarrierPending` (`net.rs:1599-1630`),
     `BarrierPoll` (`net.rs:1632-1635`),
   - the constants `BARRIER_RETRY`/`BARRIER_TIMEOUT` (`net.rs:1354-1357`, values
     from `max_net::session::DEFAULT_BARRIER_REPEAT`/`DEFAULT_BARRIER_TIMEOUT`).
2. **The only permitted mechanical change** (see §0.2 A1): the parameter
   `&mut GameState` of `begin`/`end`/`crc` is replaced by `&mut GameUniverse<D>`
   (or `&mut GameUniverse<LocalDispatcher>`), and the calls
   `state.step_*_barrier(...)` are replaced by the facade passthroughs
   `universe.step_*_barrier(...)`. The logic (counters, phases, packets,
   retransmit 3 s, timeout 30 s, resume-54) remains **byte-for-byte** as before.
3. `impl Dispatcher for NetworkDispatcher` (ADR §2):
   - `route` (exhaustively over the 18 variants of `Command`): `00`/`01`/`52`/`45`/`53` →
     `Local`; `13 Seed` → `Drop` (re-seeding the RNG mid-game is forbidden);
     everything else (`06`/`08`/`10`/`11`/`12`/`14`/`18`/`20`/`38`/`41`/`43`/`50`) →
     `Broadcast`. `54` does not take part in `route` (it is `StateSync`, not `Command`).
   - `receive`: the agreement barrier `00`/`52`/`45` → `ApplyBarrier` (immediately, A4);
     the other `Command`s → `Replay`; `StateSync` → `ApplyStateSync`.
   - `advances_turns` → `false` (the turn is advanced by the barrier FSM, `net.rs:2020-2024`).
   - `plan` → `vec![]` (see §0.2 A2).

### 2.3 Switching the network driver to the facade path

In `game-client/crates/max_app/src/net.rs`:

1. `run_game_loop` (`:1824-2069`), `pump_events` (`:1638`),
   `handle_session_event` (`:2072`) stop calling
   `fsm.begin/end/crc(app.state_mut())` and `apply_state_sync(app.state_mut(), …)`
   (`:2118`). Incoming packets go through `app.submit_remote(RemoteCommand::…)`;
   the outgoing barrier DTOs — through the facade (`drain_outgoing` for the
   lockstep part; the FSM packets — into `SessionHandle`, as today).
2. `initialize_game` (`net.rs:1188`, direct `state_mut` in `:1256/1262`) and
   `run_lobby` (`:930`) — only through the config layer of the facade (see §3).

### 2.4 Gate 5 (mandatory, "not to be checked at the end")

**Before deleting the old `TurnBarrierFsm`:**

1. Add **timeout and resume** tests (there is currently no coverage for
   `BarrierPending`): retransmit through `BARRIER_RETRY` (3 s), the timeout log
   through `BARRIER_TIMEOUT` (30 s, once, followed by waiting — as in
   `net.rs:1618-1630`), resume-54 (`resume_state_sync`, the existing test
   `net.rs:2848` — keep and move).
2. Run the old `TurnBarrierFsm` and the new `NetworkDispatcher` on the **same**
   scenarios (`synthetic_state`, as `net.rs:2531/2875`) and compare:
   identical counters after each `step_*_barrier`, identical packets
   (`00`/`52`/`54`/`45`), identical `reached()`/`crc_matches()`.
3. **Criterion:** packet-for-packet and counter-for-counter identical; the
   timeouts (30 s) and resume-54 green. Only after that delete the old
   `TurnBarrierFsm` (`net.rs:1393-1583`).

Step criterion: `cargo test -p max_net` and `cargo test -p max_app` green;
the existing FSM tests (`net.rs:2219-2920`) pass, including against the new
`NetworkDispatcher`.

## 3. Step 2 — Facade config/test layer and `StateRef` completeness (additive)

> While `GameState` is still `pub`; nothing breaks. Prepares the surface onto
> which the tests move in §4, and `max_app` in §6.

The file `game-client/crates/max_core/src/universe.rs`:

1. **Config/test layer of `GameUniverse` (pub)** — a passthrough to the setup
   mutators that are absent from `Command` (ADR §6, risk 2): `spawn_unit` (`game.rs:1311`),
   `destroy_unit` (`:1562`), `write_unit` (`:880`), `set_order` (`:1626`),
   `set_order_data` (`:868`), `write_presentation` (`:841`), `unit_mut` (`:818`),
   `presentation_mut` (`:835`), `load_state` (`:547`), `set_save_meta`, as well as
   the setters of "setup" fields: `network_game` (`game.rs:350`), `enemy_halt`
   (`:373`), `play_mode` (`:258`), `game_state` (`:256`), `victory_type`/
   `victory_limit` (`:392/393`), `mission_index`/`mission_category`
   (`:387/389`), `settings_effects`/`disable_fire`/`real_time` (`:355-360`),
   `rng` seed (`:226`), `save_meta` (`:383`), `team_units`/`teams` (`:222/224`).
   Constructors: `with_setup(map, team_kinds)` (a wrapper of `game.rs:486`),
   `Default`, `from_save` (already present, `universe.rs:687`).
2. **`StateRef` completeness** (`universe.rs:366-456`): add the read-only
   passthroughs that `max_app`/the tests need: `order_data` (`game.rs:861`),
   `is_active_turn` (`:2634`), `upcoming_team` (`:2319`),
   `are_teams_finished_turn` (`:2293`), `begin/end/crc_turn_barrier` (`:2511/2502/2526`),
   `*_barrier_reached` (`:2576/2582/2588`), the barrier counters
   (`turn_indices`/`frame_sync_counter`/`next_turn_indices`/`state_sync_indices`/
   `team_data_crc16`, `game.rs:319-333`), `chat_log` (`:338`), `mission_supplies`
   (`:340`), `replay_digest_bytes` (`crc.rs:242`).
3. **Barrier passthroughs** (see §0.2 A1): `step_begin_turn_barrier` /
   `step_end_turn_barrier` / `step_crc_barrier` (wrappers of `game.rs:2542/2553/2564`,
   they return the new counter).

Criterion: `cargo check -p max_core` green; the existing phase 1–5 tests have
**not changed** (the facade is additive).

## 4. Step 3 — Migration of the phase 1–5 integration tests to the facade

> The largest step (ADR §6, risk 1: ~460 tests). Split into substeps;
> `GameState` is still `pub` at this point, so the tests can be migrated in
> batches, keeping the suite green after each.

### 4.1 Helpers in `tests/support/mod.rs`

The file `game-client/crates/max_core/tests/support/mod.rs` (`:20-136`):

1. `game()` (`:20`) and `fog_game()` (`:37`) → return
   `GameUniverse<LocalDispatcher>` (configuration through the config layer of §3).
2. `spawn` (`:44`), `order_move` (`:51`), `order_fire` (`:63`), `set_hovering`
   (`:128`), `start_turn` (`:99`) → rewrite against the facade passthroughs.
3. `run_until` (`:75`), `ticks` (`:90`), `run_turns` (`:105`) → onto
   `universe.tick()`.
4. `support/phase5.rs` (AI harness) — likewise.

### 4.2 Mechanical migration of `tests/*.rs`

The files `game-client/crates/max_core/tests/*.rs` (≈50 files: `phase1_*`, `phase2_*`,
`phase3_*`, `phase4_*`, `phase5_*`, `ai_*`, `p7.rs`, `builder_cancel.rs`, …):

1. `GameState::new()/with_setup()/from_save()` → the facade constructors of §3;
   `state.spawn_unit(...)` → `universe.spawn_unit(...)`; `state.set_order(...)` →
   `universe.set_order(...)`; `state.write_unit(...)` → `universe.write_unit(...)`;
   `state.tick()` → `universe.tick()`; `state.snapshot_bytes()` →
   `universe.snapshot().snapshot_bytes()`.
2. The scenarios where a command went through `state.enqueue(...)` → `universe.submit(...)`
   **with shift compensation** (see §5, gate 3). The order-sensitive tests
   (`phase1_events.rs:81-222`) preserve the arrival order.
3. The **internal `mod tests`** (inline `#[cfg(test)]` in `game.rs`, `events.rs`,
   `crc.rs` and others) are **not touched** — they see `pub(crate)` after §7.

### 4.3 Golden pinning

- `phase4_crc.rs`, `phase4_hash.rs`, `p7.rs`, `universe.rs`,
  `universe_turn.rs`, `universe_gate3.rs`, `universe_load_resume.rs` — the golden
  `snapshot_bytes`/`replay_digest`/`state_checksum`/`state_digest` **do not change**
  by a single byte. Any discrepancy — stop → the Architect.

Criterion: `cargo test -p max_core` green (all phases 1–5 **plus** the facade
tests); the golden digests unchanged.

## 5. Step 4 — Gate 3 (mandatory): tick shift — all scenarios

**Task:** prove byte-for-byte equivalence of the old and new paths for all
command scenarios, with explicit shift compensation.

1. Run **all** `06`/lobby/hot-seat scenarios in two modes:
   - old: `enqueue`/`apply` + `tick` (the reference code before the migration);
   - new: `submit` + `tick`.
2. Compensation:
   - **queue-able** commands (lobby 13/12, hot-seat order commands 08/38/41/…):
     `GameState::tick` clears the queue at step 2 **before** the rules phase, so
     `submit` and `apply` commit in the **same tick** — the compensation is
     **0 extra ticks** (not N+1; N+1 would give a real extra step). Compare
     `snapshot_bytes` at equal K.
   - **`06` (end of turn):** does NOT migrate to `submit` — it is applied
     immediately through `end_local_turn(team)` (`universe.rs:718`), without a
     shift; compare byte-for-byte with `apply(06)+enter_end_turn+local_next_team`
     (stage A decision §5; ADR §1/§5). Separately verify the distinguishability of
     `end_local_turn` (immediate `06`) and `submit(06)` (queue) — the stage A
     path-distinguishability gate is preserved.
3. **Criterion:** byte-for-byte match after compensation for all scenarios.
   If even one does not converge — that is not an "acceptable shift" but a bug
   in the classification of `RoutedCommand::Local` vs `Broadcast` or an implicit
   immediate mutation in `local_end_turn`. Stop → the Architect.

## 6. Step 5 — Migrating `max_app` off `state()`/`state_mut()`

> While `GameState` is still `pub`; a mechanical migration of the calls with full
> type information. After that `App::state()/state_mut()` can be deleted.

The files `game-client/crates/max_app/src/{lib,local,net,hud,ui,render,qa/runner,
saveload,preferences,soak,menu*}.rs` (≈298 call sites, see `lib.rs`):

1. Reads `self.state().X` → `self.state_ref().X` (or `EventStream` for
   events); `self.state().snapshot_bytes()` (`lib.rs:3555`) → `state_ref().
   snapshot_bytes()`.
2. Direct mutations through `state_mut()` (`lib.rs:886`) → the config layer of the facade (§3)
   or `submit(...)`. Particular attention to the "setup" fields (ADR §6, risk 2):
   `start_local_game` (`local.rs:642`), `start_local_game_from_save`
   (`local.rs:1683`), `initialize_game` (`net.rs:1262`), `load_save`
   (`lib.rs:2763`), `preferences.rs:1889`.
3. `local.rs`: `local_next_team` (`:822`) is already a consumer of `TurnNotice`;
   finish off the remaining `state_mut().take_*` (`:979/1019`) and the direct `tick()`
   (`:1198/1231`) → through the facade/`EventStream`.
4. `net.rs`: after §2 no direct `state_mut()` remains (except in tests; the
   `net.rs:2531-2919` tests are moved to the facade/`NetworkDispatcher`).
5. `App::flush_commands` (`lib.rs:912-914`, uses
   `universe.state_mut().apply_pending_commands()`) → a facade config method
   (for example `GameUniverse::flush_commands`).
6. **Mandatory precondition (A4):** before switching `App →
   `GameUniverse<NetworkDispatcher>` introduce `RemoteHandling::ApplyBarrier`
   (00/52/45 — immediately) in `universe.rs::submit_remote`; without this the barrier
   path `wait_barrier` deadlocks on the 30-second timeout.
6b. **Wire up `drain_outgoing`** in `run_game_loop`: after `app.tick()` take
   `app.drain_outgoing()` and send `NetworkCommand::Command` through `SessionHandle`
   (broadcast 06/08/38/41/50/18/…). At the same time change `outgoing` to accumulation
   (`extend`, not `=`) — otherwise `submit(Broadcast)` loses the packet on the next
   `tick` (`plan()` returns `vec![]`). The barrier packets of the FSM stay outside
   `drain_outgoing` (A2).

Criterion: `cargo check -p max_app` green; `App::state()/state_mut()`
(`lib.rs:879/886`) are **no longer called** anywhere (they remain only as
temporary delegates until §7).

## 7. Step 6 — Final encapsulation cut (last)

> One indivisible step: privacy + `pub(crate)` + removal of
> `state()/state_mut()/into_state`. Performed only after §6 is green.

The file `game-client/crates/max_core/src/game.rs`:

1. `pub struct GameState` (`game.rs:217`) → **`pub(crate) struct GameState`**; the fields
   (`:217-394`) — drop `pub`; the struct is **no longer** re-exported from
   `lib.rs` (`:167-171`); the public surface is the facade. *(this flip makes the compiler
   the source of the complete list of E0446 leaks)*.
2a. **Domain free functions with `&GameState` in the public signature.** All `pub fn`/
   `pub` methods on `pub` types that mention `GameState` (~260, the modules
   `access`/`ai`(+submodules)/`alloc`/`combat`/`complex`/`crc`/`deploy`/`events`/
   `pathfinding`/`power`/`production`/`research`/`save_write`/`transfer`/
   `unit_order`/`victory`) → `pub(crate)`. All `pub use` lines in `lib.rs` that
   lead to such functions are removed. GameState-free types/constants/functions
   remain `pub`. The read-only `pub` methods of `GameState` itself are not touched
   (unreachable from outside after `pub(crate) struct`).
2. Lockstep mutators → `pub(crate)` (visible to the facade and to inline `#[cfg(test)]`):
   `tick` (`:2738`), `apply_pending_commands` (`:2774`), `enqueue` (`:2779`),
   `process_orders` (`:1780`), `manage_economy` (`:1886`), `next_team` (`:2400`),
   `begin_round` (`:2336`), `resume_round` (`:2361`), `end_round` (`:2486`),
   `enter_end_turn` (`:2607`), `finish_turn` (`:2649`), `check_end_turn`
   (`:2809`), `step_*_barrier` (`:2542/2553/2564`), `take_*_events`
   (`:2695/2075/2083/2721`). The setup mutators covered by the config layer of §3 —
   `pub(crate)`. The read-only ones (`unit`/`unit_list`/`units_at`/`presentation`/
   `*_barrier`/`*_barrier_reached`/`state_checksum`/`state_digest`/
   `snapshot_bytes`) — remain `pub` (they are seen by `StateRef`, `universe.rs:366`).
3. `game-client/crates/max_core/src/universe.rs`: remove `state()` (`:649`),
   `state_mut()` (`:654`), `into_state()` (`:698`); make sure that the facade is the only
   public entry point.
4. `game-client/crates/max_app/src/lib.rs`: remove `App::state()` (`:879`),
   `App::state_mut()` (`:886`); the fields `universe`/`universe_events`/`turn_events`
   (`:549/552/559`) are the only access points.

Criterion: `cargo check` and `cargo test` (all crates) green; `GameState` is not
mentioned in a single public API of `max_core`/`max_app`; `state_mut()` exists
neither in `App` nor in the facade; `into_state` is absent.

## 8. Guardrails (forbidden / not earlier)

1. Do not delete the old `TurnBarrierFsm` before gate 5 is passed (§2.4).
2. Do not change the FSM timeouts/counters/phases (retransmit 3 s, timeout 30 s,
   resume-54) — the move is **verbatim**.
3. Do not step `step_*_barrier` in `tick()` (they stay with the FSM/`NetworkDispatcher`;
   ADR §2, correction to item 4).
4. Do not migrate `06` to `submit` (the immediate path `end_local_turn`; ADR §1/§5).
5. Do not add `seq`/`EventBus`/`outgoing` to `snapshot_bytes`/CRC; do not change the golden
   `snapshot_bytes`/`replay_digest`/`state_checksum`/`state_digest`.
6. Do not do the field-level `StateDelta` diff before §10 (owner decision §7.3).
7. The final visibility cut (§7) — only after §6; do not do it "in parts".
8. Code comments are English; `#![forbid(unsafe_code)]`; no
   `f32`/I/O/threads in `max_core`.

## 9. Acceptance criteria (DoD) and the full check

- `cargo check` — green (all crates).
- `cargo test -p max_core` — green: phases 1–5 (moved to the facade) **plus**
  the facade tests; the golden digests unchanged.
- `cargo test -p max_app` — green (including the moved FSM tests and
  timeout/resume).
- `cargo test -p max_net` — green (encode/decode round-trip).
- **Gate 5** passed: the FSM is moved verbatim; timeout (30 s)/retransmit (3 s)/
  resume-54 are covered before the old code is deleted; `step_*_barrier` are
  `GameState` calls without a behavior change (through the facade passthroughs).
- **Gate 3** passed: `06`/lobby/hot-seat converge byte-for-byte after
  compensation (N+1 for queue-able; no shift for `06`); the paths
  `end_local_turn` vs `submit(06)` are distinguishable.
- **Encapsulation** complete: `GameState` = `pub(crate)`; not a single `pub` signature
  of `max_core` (fn/struct/enum/trait/type/const/static and `pub use` in `lib.rs`)
  mentions `GameState`; `state_mut()`/`into_state` are removed. **Gate:**
  `rg 'pub (fn|struct|enum|trait|type|const|static)[^{;]*\bGameState\b' crates/max_core/src`
  → empty.
- **Determinism** not violated: the golden `snapshot_bytes`/`replay_digest`/CRC pinning
  is identical to the reference.

> Acceptance of stage B does **not** depend on migrating `App` to `GameUniverse<NetworkDispatcher>`
> (generic `App<D>`): that is a separate stage of network integration. Until then the network driver
> stays on the temporary bridge (`app.universe_mut()` + the facade `step_*_barrier`/
> `submit_remote`/`drain_outgoing`), which does not mention `GameState` and does not violate the DoD.

**Full check** (as in [`../build.md`](../build.md)):
`bash ci.sh` (`cicd/ci.sh`). Quick iteration —
`cargo test -p max_core` / `cargo test -p max_app`.

## 10. Step 7 (OPTIONAL, "on demand") — field-level `StateDelta` diff

> Perform **only** if profiling shows that transferring the full
> `State` over the network is expensive (owner decision §7.3; ADR §3 "coarse delta
> now"). Not part of the mandatory scope.

1. In `game-client/crates/max_core/src/universe.rs` extend `StateDelta`
   (`:463-472`) with a `dirty: DirtySet<UnitId>` field.
2. `DirtySet<UnitId>` — change tracking at the unit mutation points:
   `spawn_unit` (`game.rs:1311`), `write_unit` (`:880`), `destroy_unit`
   (`:1562`) — they mark the affected `UnitId`s; reset when the delta is taken.
3. `delta_since(seq)` fills `dirty`; `seq`/`checksum` still do **not**
   enter the CRC.
4. Criterion: the golden digests unchanged; `delta_since` returns only
   the changed units; 460 tests green.

---

After §7 is green (and optionally §10) — return to the Architect for acceptance
of stage B and the plan for stage C (if applicable).
