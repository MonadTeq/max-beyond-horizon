# Technical specification: GameUniverse — stage C (network integration of the facade, `App<D>`)

> Status: **handed over to the Developer**.
> The architectural decision —
> [`../architecture/client/game-universe-facade.md`](../architecture/client/game-universe-facade.md)
> (§7, owner decision **8**; §2 — `Dispatcher`/`NetworkDispatcher`; §6 — risks).
> The previous stages — [`../development/game-universe-stage-a.md`](../development/game-universe-stage-a.md)
> (the facade over `GameState`) and [`../development/game-universe-stage-b.md`](../development/game-universe-stage-b.md)
> (full encapsulation). Both are done: `App` owns `GameUniverse<LocalDispatcher>`,
> `NetworkDispatcher` is implemented and covered by tests, but the network driver `net.rs` still
> goes through a **temporary bridge** (`App::universe()`/`universe_mut()` + the facade
> `step_*_barrier`/`submit_remote`/`drain_outgoing`).
>
> **The role of the implementer:** the Developer (DeepSeek v4 Flash). On a divergence from
> the architectural document or a doubt about behaviour — stop, a question to the Architect
> (escalation), do not speculate. Comments in code — strictly in English; `.md`
> — in Russian.

## 0. Goal and scope

**The goal of stage C:** implement ADR decision 8 — move `App` to the generic
`App<D: Dispatcher = LocalDispatcher>` with the field `universe: GameUniverse<D>`,
separate the local and the network surfaces, and switch the network driver `net.rs`
from the temporary bridge to the facade path controlled by `NetworkDispatcher`.
A mode switch = creating a new `App<D>` (ADR §7.8, monomorphization, zero-cost).

**What is done in stage C** (ADR §7.8 + §2):

1. `App<D: Dispatcher = LocalDispatcher>`; the field `universe: GameUniverse<D>`.
2. The common surface in `impl<D: Dispatcher> App<D>`: `state_ref`/`submit`/`tick`/
   `drain_outgoing`/`submit_remote`/`snapshot`/`digest` + access to the config layer and
   `step_*_barrier` + the whole UI/menu/render surface that does not depend on a particular
   dispatcher.
3. The local surface in `impl App<LocalDispatcher>`: `new`/`new_game`/
   `new_game_on_surface`/`load_game`/`load_save`/`load_save_bytes`/`run_demo`/
   `end_local_turn`/`begin_local_round`/`resume_local_round`/`start_local_game*`.
4. The network surface in `impl App<NetworkDispatcher>`: the constructor `new_network`,
   `initialize_game`, `run_game_loop` (+ `pump_events`/`handle_session_event`/
   `wait_barrier`/`broadcast_outgoing`/`send_frame_barrier`/`flush_hud_orders`/
   `send_barrier`).
5. `net.rs` builds `App<NetworkDispatcher>`; the barrier path — only through the facade:
   `submit_remote` (00/52/45 → `ApplyBarrier`, 54 → `ApplyStateSync`, the rest →
   `Replay`) + `step_*_barrier` + `drain_outgoing` + `submit(Broadcast)` → broadcasting.
6. Removal of the bridge (`universe()`/`universe_mut()`/the bridge `submit_remote`/`apply`/
   `enqueue`/`flush_commands`) — **after** passing gates a/b/c.

**What is NOT done in stage C** (guardrails, §7): changing the semantics of the barrier FSM
(retransmit 3 s / timeout 30 s / resume-54), moving `06`/`01` to `submit`,
routing the `13 Seed`/`12 MissionSupply` lobby through `NetworkDispatcher`, the field
diff `StateDelta`, any changes to `snapshot_bytes`/CRC.

### 0.1 Order and dependencies (mandatory to follow)

1. **§2 (the generic refactor, isolated)** — `App<D>` with `D = LocalDispatcher`
   by default; behaviour does not change; the bridge is **retained** in a re-typed
   form, so all existing call-sites compile without edits.
2. **§3 (the facade additions, additive)** — `dispatcher()`/`dispatcher_mut()`,
   `with_setup_and_dispatcher`; tests.
3. **§4 (the network surface + the driver switch)** — `App<NetworkDispatcher>`,
   moving the `net.rs` driver to the facade path; gates (a)/(b) here.
4. **§5 (removal of the bridge)** — only after gates (a)/(b).
5. **§6 (gate (c) live-smoke + (d) determinism)** — the full check.

### 0.2 Architect decisions (A1–A6)

- **A1 — generic bounds of the borrow checker.** The FSM methods `begin/end/crc` are split into
  a **counter step** (the facade `step_*_barrier`) and a **pure record+packet**
  (`record_begin/record_end/record_crc`), so that there is no double `&mut` borrowing
  (`self.universe.dispatcher_mut().begin(&mut self.universe)`).
- **A2 — access to the dispatcher.** `GameUniverse<D>` gains `dispatcher()`/
  `dispatcher_mut()` — the documented entry point of the asynchronous driver (a pair to
  `drain_outgoing`/`submit_remote`).
- **A3 — the network constructor and the common world generator.** `with_setup_and_dispatcher(map,
  team_kinds, dispatcher)`; the world generator is moved out into the generic `build_world`.
- **A4 — the lobby stays local.** `12`/`13` do not go through
  `NetworkDispatcher::route`; `run_lobby` collects the setup data into `LobbyInfo`.
- **A5 — `06`/`01` stay immediate** via `apply_now` + `send_untracked`,
  not via `submit`/`drain_outgoing`.
- **A6 — the semantics of `submit_remote`** becomes a passthrough of `universe.submit_remote`
  (Replay/ApplyBarrier/ApplyStateSync), replacing the immediate bridge.

## 1. Required reading before the start

- [`../architecture/client/game-universe-facade.md`](../architecture/client/game-universe-facade.md) — §2, §5, §7 (item 8).
- [`../development/game-universe-stage-b.md`](../development/game-universe-stage-b.md) — §0.2, §6, §7.
- `game-client/crates/max_core/src/universe.rs` — in full.
- `game-client/crates/max_app/src/lib.rs` — `App` `:544-689`, `impl App` `:812-3658`, the bridge `:879-943`, `new_game*` `:2822/2864`.
- `game-client/crates/max_app/src/net.rs` — `run_network_with_sink` `:1105`, `run_lobby` `:936`, `initialize_game` `:1194`, `run_game_loop` `:1577`, `handle_session_event` `:1830`, `wait_barrier` `:1529`, `broadcast_outgoing` `:1487`, `flush_hud_orders` `:1465`.
- `game-client/crates/max_app/src/net/dispatcher.rs` — `TurnBarrierFsm` `:79-281`, `NetworkDispatcher` `:342-554`.
- `game-client/crates/max_app/src/local.rs` — the `TurnNotice` consumer `:828`, `local_begin_round`/`local_resume_round`/`local_close_turn`.

## 2. Step 1 — the generic refactor of `App<D>` (isolated)

> Typing only, without a behaviour change. `App` is still `App<LocalDispatcher>`
> (default). The bridge is re-typed, not removed.

The file `game-client/crates/max_app/src/lib.rs`:

1. `pub struct App` (`:544`) → `pub struct App<D: Dispatcher = LocalDispatcher>`;
   the field `universe: GameUniverse<LocalDispatcher>` (`:551`) → `universe: GameUniverse<D>`.
2. `impl App` (`:812`) is split:
   - `impl<D: Dispatcher> App<D>` — the surface that does not require a particular
     dispatcher: `state_ref`, `submit`, `tick`, `drain_outgoing`, `snapshot`,
     `digest`, menu/render/HUD/UI + the **temporary bridge** in a re-typed form
     (`universe() -> &GameUniverse<D>`, `universe_mut() -> &mut GameUniverse<D>`,
     the bridge `submit_remote`/`apply`/`enqueue`/`flush_commands` stays until §5).
   - `impl App<LocalDispatcher>` — `new`, `new_game`, `new_game_on_surface`,
     `load_game`, `load_save`, `load_save_bytes`, `run_demo`.
3. `local.rs` (`start_local_game*`, `local_begin_round`/`local_resume_round`/
   `local_close_turn`) — compile without changes (the type `App<LocalDispatcher>`).
4. All call-sites in tests/binaries stay `App<LocalDispatcher>` without edits
   (default). The compiler is the type oracle.

Criterion: `cargo check -p max_app` and `cargo test -p max_app` are green; `max_core`/`max_net` untouched.

## 3. Step 2 — the facade additions in `max_core` (additive)

1. **A2:** `pub fn dispatcher(&self) -> &D` and `dispatcher_mut(&mut self) -> &mut D`.
2. **A3:** `pub fn with_setup_and_dispatcher(map, team_kinds, dispatcher) -> Self`;
   `with_setup` delegates to it with `LocalDispatcher`.
3. Tests: `dispatcher()`/`dispatcher_mut()`; `with_setup_and_dispatcher(NetworkDispatcher)`
   yields a world with `snapshot_bytes` byte-for-byte equal to `with_setup(LocalDispatcher)`.

Criterion: `cargo test -p max_core` is green; additive, the golden does not change.

## 4. Step 3 — the network surface and switching the driver to the facade

### 4.1 The common world generator (A3)
Move the body of `new_game_on_surface` into the generic `build_world<D>(config, surface,
dispatcher) -> (GameUniverse<D>, NewGameReport)`; the local `new_game_on_surface`
calls `build_world(..., LocalDispatcher)`; the network `initialize_game` —
`build_world(..., NetworkDispatcher::new(...))` without entering a round.

### 4.2 The constructor and the surface of `App<NetworkDispatcher>`
`impl App<NetworkDispatcher>`: `new_network(config, local_team, play_mode)`;
move `initialize_game`/`run_game_loop`/`pump_events`/`handle_session_event`/
`wait_barrier`/`broadcast_outgoing`/`send_frame_barrier`/`flush_hud_orders`/
`send_barrier` into this impl. `run_network`/`run_network_with_sink` — for the lobby
(`App<LocalDispatcher>`), after `initialize_game` they build the network App.

### 4.3 `run_lobby` — collecting the setup data instead of `app.submit` (A4)
`LobbyInfo` gains `mission_supplies`; `12` → `info.mission_supplies[team]`,
`13` — ignore; `initialize_game` reads `LobbyInfo` directly.

### 4.4 The barrier path through the facade (A1/A2/A5/A6)
The FSM split `begin/end/crc` → `step_*_barrier` + `record_*`; `handle_session_event`
→ `universe.submit_remote` (Replay/ApplyBarrier/ApplyStateSync); `flush_hud_orders`
→ `submit(Broadcast)` + `broadcast_outgoing`→`drain_outgoing`; `06`/`01` stay
on `apply_now` + `send_untracked`.

### 4.5 Migration of the driver tests
`net.rs` tests → `App::<NetworkDispatcher>::new_network`; `dispatcher.rs` tests →
the `record_*` split.

Criterion: `cargo check`/`cargo test -p max_app` are green; gates (a)/(b).

## 5. Step 4 — Removal of the bridge (after gates a/b)

Remove `universe()`/`universe_mut()`/the bridge `submit_remote`/`apply`/`enqueue`/
`flush_commands` from `App`; mark `apply_now`/`flush_commands`/`apply_state_sync`/
`apply_barrier` in `universe.rs` as the FSM channel.

## 6. Gates (mandatory)

- **(a) the barrier path is identical to the legacy bridge:** packet-for-packet/counter-for-counter
  on the same scenarios; timeouts/resume-54 green; only after that — remove the bridge.
- **(b) Broadcast transmission:** `submit(Broadcast)` → `drain_outgoing` → to the peers;
  `Local`/`Drop` are not broadcast; `outgoing` accumulates.
- **(c) live-smoke + net tests:** `cargo test -p max_app` — all net/FSM tests green.
  **Owner decision (2026-11-24):** `ci.sh --smoke`/`--smoke3` (Horizon/Docker) —
  **moved into the owner's release gate** (qa-plan.md layer 4), and not into the acceptance of stage C.
  Rationale: the `NetworkDispatcher` logic (the barrier FSM, `Broadcast`/`Local`/`Drop`,
  timeouts/resume-54) is proven by the native gates (a)/(b)/(d) + 24 net tests;
  Horizon-smoke checks the **integration** with the real transport (enet/QUIC) and
  the C++ oracle, not the NetworkDispatcher logic. **The condition for running the release gate:**
  before every release (release-checklist.md), not less often than before a merge into main.
  `live-smoke.sh`/the Docker infrastructure remain.
- **(d) determinism/golden unchanged.**

## 7. Guardrails

1. Do not remove the bridge before §4 and gates (a)/(b).
2. Do not change the timeouts/counters/phases of the FSM (the split is mechanical only).
3. Do not move `06`/`01` to `submit`/`drain_outgoing` (A5); do not route the `13`/`12` lobby through `NetworkDispatcher` (A4).
4. Do not introduce `Box<dyn Dispatcher>`/an enum — monomorphization of `App<D>`.
5. Do not add `dispatcher`/`seq`/`outgoing`/`bus` to `snapshot_bytes`/CRC.
6. Do not move `begin_local_round`/`resume_local_round`/`end_local_turn` into `impl<D: Dispatcher>`.
7. Comments in code — English; `#![forbid(unsafe_code)]`; no `f32`/I/O/threads in `max_core`.

## 8. Acceptance criteria (DoD)

- `cargo check`/`cargo test` (all crates) — green.
- Gates (a)/(b)/(d) passed natively; gate (c) Horizon-smoke — **moved into the owner's release
  gate** (§6, decision 2026-11-24; the condition for running — before every release).
- The bridge is removed: `rg '\b(universe|universe_mut)\(' crates/max_app/src` → empty;
  `App` never mentions `LocalDispatcher` in `impl<D: Dispatcher>`.
- The full check: `bash cicd/ci.sh` (natively; without `--smoke`, which goes to the release gate).

---

After a green §8 — return to the Architect for the acceptance of stage C; the further stages —
by the owner's decision.
