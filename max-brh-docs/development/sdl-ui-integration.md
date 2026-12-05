# Plan: wiring SDL rendering/UI into the game (on top of the facade)

Version: 0.1 (Architect's draft) · 2026-11-24.

## 0. Assessment result

The `GameUniverse` facade is wired **correctly and almost completely**: rendering reads
state only through `StateRef`, the network loop is closed
(`input→submit→tick→drain_outgoing→render`), the local match runs through the facade's
local machine, `GameState` does not leave the facade. The remaining gaps are
**"wired through a second, wide channel"**, not "not wired": UI menu mutations write to
`&mut universe` directly, the local/network loops are two different skeletons
(`online: bool`), "issue an order" goes by different paths (`apply_now` vs `submit`).

## 1. Component status

| Component | Status |
|---|---|
| Map/unit rendering (`render.rs`) | ✅ reads only `state_ref()` |
| HUD/panels/overlays/cursor | ✅ read `state_ref()` |
| `Screen::render`/`render_session` | ✅ |
| SDL events/window (`run_ui`) | ✅ |
| Menu→local/network match | ✅ |
| Network game loop | ✅ closed |
| Local game loop | ⚠️ closed, but through a second channel (direct `universe.tick`, orders `apply_now`) |
| Input into the game | ⚠️ two paths (`online=false` → `apply_now`; `online=true` → `submit`) |
| End Turn | ⚠️ local ✅; the demo path is a direct `set_game_state`+`finish_turn` |
| Menu mutations | ⚠️ `UpgradeMenu`/`ResearchMenu` — by packets 09/10 (the command channel); alloc/parent/auto_survey/build_time — audited exceptions (a separate track, §3 B2 table) |
| Audio | ✅ from facade events |
| Recorder/QA | ✅ |
| Determinism (digest/golden) | ✅ |

## 2. Key "disjoint" places

1. **Wide public facade channel** (`apply_now`+`set_*`+`*_mut`) + `App.universe` = `pub`.
2. **UI mutations bypassing the command channel** (menu commits) — for `UpgradeMenu`
   (gold + `gold_spent_on_upgrades`) and `ResearchMenu` (research allocation)
   **closed by packet 09**; the remaining paths are audited and documented in §3
   (B2 table).
3. **`end_turn` demo path** — a direct `set_game_state`+`finish_turn`.
4. **Two loop skeletons** (local vs network) + `online: bool`.
5. **World configuration** — a legitimate install path, but not separated from the UI
   path.

## 3. Plan (owner decision 2026-11-24: **A→B→C1/C2→D**; C3 — a separate track after D)

### Stage A — Baseline and boundaries
- **A1 Baseline gate:** `--demo`, `--new-game`, `qa_run`, `qa_golden_check`,
  `--connect --sdl`, `soak` — record digests/golden.
- **A2 Guardrail on render reads:** the invariant "render/HUD/panels do not take
  `&mut`" (test/lint).
- **A3 Canonize the facade contract:** two channels — lockstep
  (`submit/tick/drain_outgoing/submit_remote`) and the local machine
  (`apply_now`/`begin_local_round`/`resume_local_round`/`end_local_turn`/`tick`);
  UI — only the command channel, install — only the narrow install API.

### Stage B — Remove direct UI mutations (narrow command channel)
- **B1** `end_turn` demo path → **`GameUniverse::end_local_turn(team)`** (verify
  decision 1, NOT `submit(06)` — a deferred 06 would enter EndTurn again).
- **B2** menu commits → generation of `Command` in `hud.pending`; **grep over all
  `*_mut`/`set_*`/`apply_now`/`state_mut` in the UI layer** — every finding is either
  moved to the command channel or explicitly documented as "install-only, does not
  mutate the simulation".
- **B3** centralize the local `tick` (the only `App::tick`); **equivalence gate
  `apply_now` vs `submit`+`tick`**: for every path that had `apply_now`, run N+1 ticks
  and compare `snapshot_bytes` — a mismatch = a command-classification bug, not a
  "shift".
- Gates: QA scripts `alloc/xfer/upgrade/research/unitmenu` + golden unchanged; digest
  stable.
- **Determinism requirement (not hygiene):** B closes **all** mutation paths bypassing
  `submit`/`apply_now` — not only those visible in menus. If after B even one mutation
  path outside the command channel remains, determinism is not guaranteed.
- **Out of B:** C1/C2 (loop structure), `handle_session_input` (protocol), C3 (install
  API).

#### B2 — audit status (2026-11-24, PACKET 09)

Packet **09** (team state: `gold`, `gold_spent_on_upgrades`, `research_topics`) added
as `Command::TeamState` — broadcast, bit-for-bit per the oracle (`remote.cpp:2067/2088`,
the layout is in
[`../architecture/client/protocol.md`](../architecture/client/protocol.md) §8.4).
Items 1–2 are closed, the remaining paths are classified:

| № | Path | Where | Status |
|---|---|---|---|
| 1 | `UpgradeMenu` commit: `gold` + `gold_spent_on_upgrades` | `App::commit_upgrade_menu` | **closed** — `Command::TeamState` (09) |
| 2 | `ResearchMenu` commit: `research_topics[].allocation` + rebuilding the centers | `App::commit_research_menu` | **closed** — `Command::TeamState` (09) |
| 3 | `AllocMenu` per-click: extraction/delivery of the complex, `balance`, `complex_mut` | `allocmenu.rs:288`, `App::optimize_allocation`/`reduce_production_allocation`/`allocation_balance` | **separate track**: no carrier — 11 carries only the complex totals, 08/P5 — four mine fields, `Balance` has no packet; C++ writes just as directly (`allocmenu.cpp:790-792`) |
| 4 | `parent_unit` when X-FER opens | `lib.rs:1631` | **separate track**: there is no "parent-only" packet (the field travels in 08/P3 on `Done`), C++ writes it when the window opens and keeps it after `Cancel` |
| 5 | `auto_survey` (the `Auto` toggle) | `lib.rs:1909` | **separate track**: the field is not in 08 (only the V70 save), C++ also toggles it locally |
| 6 | `build_time` (`ORDER_CLEAR` debris) | `lib.rs:3042` (`unitmenu::clear_order`) | **closed**: `ORDER_CLEAR` — processor 4 (`Remote_Init`, `remote.cpp:686-692`), a queued P4 carries `build_time` in its tail (`Remote_OrderProcessor4_Write`), therefore the `build_time` set by the handler reaches the core/network |
| 7 | `enemy_halt` | `preferences.rs:1897` | **install/preferences**: not part of `snapshot_bytes`, written from `Preferences` |
| 8 | save meta (V70 header/preferences/camera) | `saveload.rs:950` | **not simulation**: the save header, outside snapshot/CRC |
| 9 | RNG roll `stealth_dice_roll` | `ui.rs:3199` | **not a mutation**: the value travels in 08/P3, the RNG is consumed as in C++ |
| 10 | world install (map/resources/starting units, `--new-game`, load) | `local.rs:693-706`, `net.rs:2142`, `App::load_save_bytes` | **install API**, not UI (Stage C3) |

Gates of packet 09:

- the layout bit-for-bit —
  `max_net/src/wire/mod.rs::packet_09_matches_the_oracle_byte_layout`;
- the route class (broadcast, not local) —
  `net/dispatcher.rs::dispatcher_routes_simulation_broadcast_barriers_local_and_seed_drop`;
- the apply semantics (gold/spending/rebuild/turning off the centers) —
  `max_core/tests/team_state.rs`;
- the **equivalence gate** "single-player match == broadcast → peer" —
  `max_app/tests/channel_equivalence.rs::upgrade_menu_commit_matches_the_broadcast_apply_on_a_peer`
  and `research_menu_commit_matches_the_broadcast_apply_on_a_peer` (comparison of
  `snapshot_bytes`).

### Stage C — Unified loop skeleton (C1/C2)
- **C1** a common session step `poll input → order → tick → render`
  (dispatcher-generic).
- **C2** remove `online: bool` (the capability comes from the dispatcher).
- Gates: local/network/host match — one skeleton;
  `PacketHistogram`/`barrier_timeouts`/`desyncs`/`digest` unchanged.
- **C2 — a mandatory gate before C3** (otherwise C3 changes the contract in two places
  at once).

### Stage D — Determinism and regression (the safety net, BEFORE C3)
- **D1** channel equivalence by test (`apply_now` ≡ `submit` for one simulation).
- **D2** golden regression.
- **D3** CI/soak.
- **DoD:** menu → match → turns → render → input are interactively playable in an
  SDL window; render reads only `StateRef`; UI writes only with commands; one loop;
  golden/qa/digest green.

### Stage C3 — narrow install API (**a separate track**, after D)
> A separate spec with its own gates; acceptance A→B→C1/C2→D **does not depend on C3**.
- `App.universe` → `pub(crate)`; install via `install_world`/`adopt_universe`.
- **`handle_session_input` — out of C3 scope** (a protocol change requires a separate
  owner decision).
- **C3 risk:** changes the public surface of `App.universe`; the QA runner and the
  network driver may need edits; regressions are caught by golden/CI (stage D), not
  manually.

## 4. Out of scope (not touched)

- MVE player (C3/C4), music (D2) — media, not state consumers (queued in 1.4.1).
- Animations (C1/C2) — visually neutral to CRC.
- debug Preferences (B6) — purely UI settings, outside the snapshot.

## 5. Risk for the owner

Stage C2/C3 changes the public surface `App.universe` and the `handle_session_input`
protocol (touches the network driver + QA runner) — gates D1/D3 are mandatory. If the
narrow install API is risky at the current pace — C3 can be moved into a separate track
after C1/C2.
