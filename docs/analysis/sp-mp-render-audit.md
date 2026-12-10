# SP vs MP Render Audit

Status: audit complete. Owner suspicion checked: **the render engine is a single
presentation layer** (one `Screen::render` + one `WindowPresentation::render_hd` +
one `present`); what diverges is the **presentation driving layer** — two
session-driving mechanisms and duplicated start-phase / game-over glue. Business
logic (`max_core`) has **zero** code dependencies on the presentation layer.

Scope: `game-client/crates/{max_core,max_render,max_app}`.

---

## 1. Executive summary

| Question | Answer |
|---|---|
| Are there two render engines (SP vs MP)? | **No.** All four session entries compose a frame through the same `Screen::render` → `render_session` (1:1) and `WindowPresentation::render_hd` → `render_session_hd` (HD) + `WindowPresentation::present`. |
| Does business logic depend on render? | **No.** `max_core` links only `max_types` (no `max_render`/`max_app`); a grep over `max_core` for presentation identifiers returns only doc-comment words. |
| Does render mutate simulation? | **No.** `render_frame`/`render_frame_hd` take `&self`; `max_render` never names `GameState`. The `&mut self` presentation clocks (`update_visual_units`, `update_color_cycles`, …) touch only frame-only state excluded from `snapshot_bytes`/CRC. |
| Where do the paths diverge? | In the **driving layer** (loop + input→render glue) and in three duplicated sub-screens (start phases, game-over, palette clock), enumerated in §2.5. |

The code is much closer to "one presenter, several drivers" than to "two render
engines". The unification plan (§5) is therefore **convergence of the driving
layer**, not a rewrite of the pixel path.

---

## 2. Session entry points and render paths

### 2.1 Entry-point matrix

| Session | Entry | World install | Frame driver | Frame composition |
|---|---|---|---|---|
| Single local (SP) | `run_ui` menu loop → `Screen::LocalSetup → PreGame → InSession` (`ui_loop.rs:9`, `ui_loop.rs:296`) | `App::new_game_on_surface` (`lib.rs:749`) → `install_world` (`state.rs:228`) → `adopt_universe` (`state.rs:169`) | inline in `run_ui`: `step_local_session` (`ui_loop_step.rs:8`) + `screen.render`/`present` (`ui_loop.rs:746,750,751`) | `Screen::render` → `render_session` (`ui/session_rename.rs:88`) |
| Hot-seat (M-HS) | same local path, `LocalSetup.hot_seat = true`; `SessionChannel::Local` (`local.rs:584`) | `install_world` + `set_player_team` install-tail | same as SP; `draw_local_notice` turn window (`ui/session_rename.rs:192`) | same as SP |
| Network guest (windowed) | `run_ui_session` (`session_ops.rs:333`) → `UiSessionSink` (`sinks.rs:66`) → `run_network_with_sink` (`net/run.rs:22`) | `run_client_session` (`net/landing.rs:414`) → `run_mission_setup` (`net/landing.rs:201`) → `initialize_game_with_supplies` (`net/game.rs:49`) → `install_world` | `run_game_loop` (`net/game_loop.rs:14`) → `play_network_frame` (`net/turn_loop.rs:261`) → `session_step` (`session.rs:77`) → `FrameSink` | `UiSessionSink::render` (`sinks.rs:339`) calls the **same** `Screen::render` + `render_hd` |
| Network guest (headless) | `run_network` (`net/run.rs:8`), `sink = None` | same `run_client_session` | same `run_game_loop`, `HeadlessFrame` | none |
| Network guest (`--connect --sdl`, no HUD) | `connect_interactive` (`main.rs:399`) → `WindowSink` (`sinks.rs:15`) | same | same | `WindowSink::render` (`sinks.rs:26`) — `render_frame` only, no `Screen::render` |
| Network host (headless) | `run_host` (`host/run.rs:16`) → `run_host_game_with_sink` (`host/run.rs:106`), `sink = None` | same `run_client_session` | same `run_game_loop` over `HostHandle` | none |
| Network host (windowed) | `run_ui_host_session` (`session_ops.rs:395`) → `LiveHostGame::run` (`host/live.rs:445`) → `run_host_game_with_sink` | same `run_client_session` | same `run_game_loop` | `UiSessionSink::render` |

Key fact: host and guest share one entry — `run_client_session` (`net/landing.rs:414`),
called by both `run_host_game_with_sink` (`host/run.rs:164`) and
`run_network_with_sink` (`net/run.rs:105/112`). The lockstep driver
`run_game_loop` is generic over the transport (`HostIo`), so the host and the
guest execute the identical `session_step` (`poll input → order → tick → render`).
The "host entered InSession earlier than the guest" defect was already fixed by
this shared entry plus the `UiSessionSink.started` one-shot (`sinks.rs:88,110`)
and the guest lobby-wait (`join_status`, `sinks.rs:639`).

### 2.2 World install — already unified

`App::install_world` (`state.rs:228`) is the single world-building entry; it runs
the shared generator `build_world_into` and adopts through `App::adopt_universe`
(`state.rs:169`). The only difference between the local `new_game_on_surface`
(`lib.rs:749`) and the network `initialize_game_with_supplies` (`net/game.rs:49`)
is the dispatcher they pass (`LocalDispatcher` vs `NetworkDispatcher::new`).
Both produce the same canonical world bytes (`game-universe-stage-c.md` §4.1).
`adopt_universe` is the only assignment site of `App.universe` inside the crate
(`state.rs:146-152`).

### 2.3 Frame composition — already unified

- 1:1 path: `Screen::render` (`ui/screen_render.rs:15`) → `render_inner`
  (`ui/screen_render.rs:24`) → for `InSession`, `render_session`
  (`ui/session_rename.rs:88`) → `App::render_frame` (`render/screen.rs:268`,
  tracy zone `render_frame_1_1` at `render/screen.rs:278`). Note: the task's
  "render_1x1" is **not** a method — the 1:1 frame is `App::render_frame`, and the
  screen-level 1:1 draw is `Screen::render`.
- HD path: `WindowPresentation::render_hd` (`window.rs:505`) → for `InSession`,
  `render_session_hd` (`ui/session_rename.rs:150`) → `App::render_frame_hd`
  (`render/screen.rs:42`); non-session screens are the nearest `×S` upscale of the
  1:1 frame (`window.rs:520-529`).
- Present: `WindowPresentation::present` (`window.rs:547`) → `SdlWindow::present`.

Both `UiSessionSink::render` (`sinks.rs:339-389`) and the local menu loop
(`ui_loop.rs:742-751`) call exactly `Screen::render` → `render_hd` → `present`.
The InSession pixel path is one.

### 2.4 Screen transitions

Screens are already **data** — a `Screen` enum (`ui/context.rs:337`) with variants
`MainMenu`, `JoinList`, `CreateForm`, `NewGameMenu`, `MissionSelect`,
`MultiplayerMenu`, `NetworkMenu`, `NetworkOptions`, `ClanSelect`, `Introduction`,
`Credits`, `LocalSetup`, `Preferences`, `PreGame`, `GameOver`, `MissionStory`,
`Help`, `InSession`. Input is a pure `Screen::handle_input → Transition`
(`ui/screen_input.rs:13`, `Transition` enum at `ui/context.rs:86`).

The `InSession` transition happens in two places:
- local (story entry): `finish_story_screen` sets `Screen::InSession`
  (`session_ops.rs:124`);
- network (first match frame): `UiSessionSink::begin_match_frame` sets
  `Screen::InSession` (`sinks.rs:116`) once, guarded by the `started` flag.

### 2.5 Where the paths actually diverge

1. **The driving loop.** Local (SP/HS) runs inline in the synchronous menu loop
   `run_ui` — input via `handle_window_events` (`ui_loop.rs:444`), simulation via
   `step_local_session` (`ui_loop_step.rs:8`), draw inline. Network (host/guest)
   runs the async `run_game_loop` and goes through the shared `session_step`
   (`session.rs:77`) + `SessionFrame`/`SinkFrame` (`session.rs:43`, `net.rs:610`).
   The local match **does not use `session_step`** — `session.rs:55-58` documents
   that a local match "polls the input and draws outside the step". This is the
   core architectural split.

2. **Start phases (mobilization + landing).** Local: `Screen::PreGame`
   (`ui/context.rs:397`) rendered through `Screen::render` (`ui/screen_render.rs:250`),
   input via `Screen::handle_pregame` (`ui/pre_game.rs`). Network:
   `run_mission_setup` (`net/landing.rs:201`) drives the **same** `PreGameFlow` /
   `Mobilization` / `LandingScreen` data, but the draw is duplicated in
   `UiSessionSink::draw_mission_setup` / `render_mission_setup`
   (`sinks.rs:151,195`) and the input is duplicated in
   `UiSessionSink::mission_setup_frame` (`sinks.rs:398`). Two glue layers over one
   screen model.

3. **Game-over.** Local: `Screen::GameOver` → `winloss::draw_game_over`
   (`ui/screen_render.rs:344-347`). Network: `FrameSink::session_over` →
   `UiSessionSink::session_over` → `winloss::draw_result` (`sinks.rs:521,569`) — a
   second, slightly different result-rendering path.

4. **Palette/color-cycle clock.** Local runs the free-running frame clock
   (`update_color_cycles`, `anim.rs:292`); network calls `lock_presentation_to_turn`
   (`anim.rs:366`, invoked at `net/game_loop.rs:25`) to anchor the cycle to the
   shared turn counter (`sync_palette_to_turn`, `anim.rs:331`) so the host and the
   guest paint the same water/mine/beacon phase (`docs/qa/network-diagnosis-2026-12-09.md`
   P1-4). This is presentation-only (not in CRC) but it is a deliberate SP/MP
   behavioral fork of the presentation clock.

5. **Input plumbing.** Local input is the menu-loop `InputEvent → Screen::handle_input
   → Transition`; network input is `UiSessionSink::poll_input → handle_session_input
   → Transition` (`sinks.rs:259,294`). Same `Transition` type, two pumpers.

---

## 3. Business-logic ↔ render dependency audit

### 3.1 Crate boundaries (compile-time)

- `max_core/Cargo.toml` depends on **`max_types` only** (plus `serde`, `tracing`,
  optional `opentelemetry`, optional `tracy-client`). No `max_render`, no
  `max_app`, no `max_assets`.
- `max_render` depends on `max_core` + `max_assets`.
- `max_app` depends on all of them (the top-level application).

The layering is the intended `max_core ← max_render ← max_app` direction; the
simulation crate cannot name a presentation type because it does not link it.

### 3.2 `max_core` → presentation (grep)

Grep for `max_render|max_app|SdlWindow|RgbaBuffer|WindowPresentation|FrameSink|
SessionSink` across `max_core/src` returns **only doc-comment references**
(e.g. `frames.rs:72` "max_app/tests/unit_sprites.rs", `game.rs:473` "by the
`max_app` renderer", `universe.rs:88` "`max_app::App::install_world`"). Zero code
uses of any presentation identifier. **No violation.**

### 3.3 Render → simulation (grep)

Grep for `GameState|universe_mut|GameUniverse|apply_now|submit(|snapshot_bytes|
StateRef` across `max_render/src` returns only `gpu_present/*.rs` wgpu
`CommandBuffer::submit()` calls — GPU command-buffer submission, not game
commands. `max_render` never touches the simulation. **No violation.**

In `max_app`, the frame producers take `&self` (`render_frame`, `render_frame_hd`,
`render/screen.rs:42,268`) and read through the read-only `App::state_ref`
(`state.rs:320`). The `&mut self` frame clocks mutate **presentation state only**,
each documented "not part of the snapshot/CRC":
`update_visual_units` (`visuals.rs:222`), `update_color_cycles` (`anim.rs:292`),
`update_unit_animations` (`visuals.rs:13`). **No simulation mutation from render.**

### 3.4 Boundary nuances (documented, not violations)

1. **`UnitPresentation` lives in `max_core`** (`game.rs:471-474`,
   `game/units.rs:34-53`). These are the C++ `UnitInfo` presentation fields
   (shadow, sprite bounds, brightness, sound, turret offsets/frames, cursor,
   bobbing) moved out of the simulation into a parallel `presentations` table.
   They are in `max_core` for **V70 byte fidelity** (`save.rs` serializes them),
   and are excluded from `snapshot_bytes`/CRC (`game/units.rs:36`). They are data,
   not a render dependency.
2. **`frames.rs`** (`max_core`) holds per-type frame counts (`Unit::GetFrameInfo`).
   Shared data: the deployment RNG consumes slab frame draws (`deploy.rs:43`), the
   renderer consumes the same table for sprite selection. Shared knowledge, not a
   dependency edge.
3. **`ColorCycles` is presentation state inside `App`** (`lib.rs:497`, plus
   `palette_locked_to_turn`/`palette_turn`/`cycle_palette`). The only coupling to
   the simulation is `sync_palette_to_turn` reading `state_ref().turn_counter()`
   (`anim.rs:332`) — a read-only anchor. Directionally clean, but see plan phase 5.

**Verdict: business logic never depends on render, and render never mutates
simulation state. The layer purity the owner requires already holds.**

---

## 4. Conclusion

There is **one presentation layer** (one `Screen` enum, one `Screen::render`,
one `render_hd`/`render_session_hd`, one `present`) and **one install path**
(`install_world`/`adopt_universe`, shared generator). There are **two driving
mechanisms** (local inline menu loop vs. network `FrameSink` + `session_step`)
and three duplicated presentation sub-screens (start phases, game-over, palette
clock policy). The suspicion "SP render engine differs from MP" is **not
confirmed** at the pixel level; it is **confirmed** at the driver level.

---

## 5. Unification plan

Goal: one sink/presenter contract for every session, screens already data
(`enum Screen` — done), business logic with zero render knowledge (already true;
keep it enforced). Phases are ordered by risk; each must preserve golden frames,
`snapshot_bytes`/CRC, and the byte-for-byte 1:1 frame.

### Phase 1 — Route the local match through `session_step`

Make SP and hot-seat go through the same `session_step` skeleton as the network
session. Introduce a dispatcher-generic `LocalFrame` (analogous to `SinkFrame`,
`net.rs:610`) that the menu loop passes to `session_step`, and fold
`step_local_session` (`ui_loop_step.rs:8`) into `session_tick` (`local.rs:680`).
This makes `poll input → order → tick → render` literally one function for all
four entries. Non-session screens (main menu, setup) stay in the menu loop.

### Phase 2 — One sink/presenter contract

Generalize `FrameSink` (currently fixed to `App<NetworkDispatcher>`, `net.rs:525`)
into a dispatcher-generic `SessionSink<D: Dispatcher>` (or reuse the existing
`SessionFrame<D>`, `session.rs:43`) so `UiSessionSink`, `WindowSink`,
`HeadlessFrame`, and the local menu-loop frame are one trait. The presenter
(`WindowPresentation`) is already a single owner; make every driver hold
`&mut Presentation` + `&mut dyn SessionSink` rather than local copies of the
render/present sequence.

### Phase 3 — Unify start phases

Drive the network start phases through the **same** screen driver as local:
`run_mission_setup` (`net/landing.rs:201`) should set `Screen::PreGame(flow)` and
call `Screen::render` + `Screen::handle_pregame`, deleting the duplicated
`UiSessionSink::draw_mission_setup` / `render_mission_setup` / `mission_setup_frame`
(`sinks.rs:151,195,398`). The `PreGameFlow`/`Mobilization`/`LandingScreen` model is
already shared, so only the glue is merged. Keep the packet-12 exchange loop in
`net/landing.rs` (it is transport, not presentation).

### Phase 4 — Unify game-over

Replace the network `session_over`/`winloss::draw_result` (`sinks.rs:521,569`)
with the local `Screen::GameOver` + `winloss::draw_game_over`
(`ui/screen_render.rs:344`), or promote both to one `ResultView`-driven screen so
the network path stops maintaining a parallel result renderer.

### Phase 5 — Move presentation state out of `App`

Extract the frame-only state — `visual_units`, `visual_goals`, `visual_paths`,
`frame_anims`, `hover_anims`, `water_bob_anims`, `color_cycles`, `cycle_palette`,
`palette_turn`, `vision`, `panel_anim`, `landing_anim`, `corpse_visuals` (all
`App` fields, `lib.rs` + `state.rs:111-131`) — into the presenter owner
(`WindowPresentation` or a sibling `PresentationState` that has no access to the
universe). This makes "presentation-only" structurally enforced instead of
convention-enforced, and removes the `ColorCycles` presentation type from `App`.

**Status (2026-12-10): done.** The frame-only state lives in
`max_app::presentation_state::PresentationState` (`App.presentation`), a type
with no access to the universe or `GameState`: visual positions, targets, routes
and speeds, presentation corpses, explosion offsets and parents, the closing
team, the frame-side vision, the unit animation clocks (`frame_anims`,
`hover_anims`, `water_bob_anims`, `growth_anims`), the panel and landing
animations, and the palette clock and policy (`color_cycles`, `palette_clock`,
`palette_turn`, `cycle_palette`). The frame clocks still read the match through
`App::state_ref` and write only presentation fields; `App` no longer names
`ColorCycles` as its own field. The extraction was made in six behaviour-neutral
steps (one commit per field group), each gated by `cargo nextest`, the QA golden
bank, the phase 4/5/p7 CRC pins and the NETPROF frame numbers: no CRC/golden
re-pin, and the 1:1 frames of the visual-screens scenario are pixel-identical to
the pre-change commit (19/19 frames, 0 differing pixels).

### Phase 6 — Make the palette clock policy explicit

Model the local/network palette divergence as a clock policy
(`PaletteClockPolicy::Frame | Turn`) set once per session type, replacing the
`palette_locked_to_turn` bool (`anim.rs:366`) and the driver-side
`lock_presentation_to_turn` call in the game loop (`net/game_loop.rs:25`). This
keeps the host/guest palette determinism (the reason the fork exists) while moving
the decision out of the simulation driver.

### Phase 7 — Compile-time enforcement (CI)

Keep `max_core` render-free as a CI gate: a workspace check (e.g.
`cargo machete`/`cargo udeps`, or a deny rule) that `max_core` never gains
`max_render`/`max_app`/`max_assets` as dependencies, and a lint that the frame
producers stay `&self` (simulation mutation only through `App::submit` /
`App::tick` / `install_world`).

### Non-goals

- Do **not** touch `build_world_into` / `adopt_universe` / the golden install-tail
  order (`state.rs:166-168`).
- Do **not** change the 1:1/HD pixel path (`render_session`, `render_session_hd`)
  or the `×S`/AA/bloom output rules.
- Do **not** fold `UnitPresentation` or `frames.rs` out of `max_core` — they are
  V70-fidelity data, not render coupling.
