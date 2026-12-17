# Profiling: Tracy and RenderDoc

Version 1.0 · 2026-11-28. Owner decision: the instrumentation is **Tracy**
(zones in the hot paths, frame graph) and **RenderDoc** (per-frame analysis of the
presentation GPU path). The document describes the `profile-tracy` feature,
enabling it, reading the frame graph, capturing a RenderDoc frame, the relation to
`hd_frame_bench` and the rule «the profile does not change behavior».

## Summary

| Question | Decision |
|---|---|
| Client | `tracy-client` 0.19 (crate `tracy-client-sys` 0.31, Tracy client **0.15.0**, protocol 83) |
| Feature | `profile-tracy` in `max_core`, `max_render` and `max_app` (`max_app` forwards to both) |
| Wrappers | `max_core::tracy` + the macros `tracy_zone!` / `tracy_frame!`; without the feature — an empty expansion |
| Enabling | the `--tracy` flag **or** `MAXBRH_TRACY=1`; without them the client does not start |
| Build | `cargo build -p max_app --features profile-tracy` (GUI), `--no-default-features` (headless) |
| Server | Tracy.exe 0.15.0, `localhost:8086` (broadcast loopback only, on-demand) |
| GPU path | SDL3 GPU → Vulkan/SPIR-V at `--aa fxaa|smaa`; `--aa off` — Canvas |
| Bench | `hd_frame_bench` measures the **CPU frame** `S` and VRAM; `gpu_aa --bench` — the GPU AA chain (Off/FXAA/SMAA) at `S=2/4` |
| GPU zones | `canvas.*` / `gpu.*` — the CPU side of the passes; SDL3 gives no GPU timestamps (see «GPU load of the presentation») |
| GPU load | measured externally (`GPU Engine` per pid): the frame upload is the source; fixed by skipping identical frames |

## Rule: the profile does not change behavior

The instrumentation is **observation**. It does not read or write simulation
fields, does not introduce time dependencies and does not change the order of
calls:

1. **Without the feature — zero.** `tracy-client` is an optional dependency and is
   not part of the normal build. The `tracy_zone!` macro in a build without the
   feature expands to nothing (the argument is a literal, nothing is evaluated):
   there is no clock read, no branch, no socket. The behavior and the determinism
   are as before.
2. **With the feature — the client only by flag.** The zones are compiled in, but
   the client is not started until `--tracy` is passed (or `MAXBRH_TRACY=1`): each
   zone costs one atomic read (`Client::running()` → `None`).
3. **On-demand.** Even a running client collects nothing until Tracy.exe connects
   (`ondemand`): the overhead outside a profiling session is minimal.
4. **Nothing from the state.** `snapshot_bytes`, `state_digest` and the packet 45
   CRC know nothing about the zones: the zones are `RAII` wrappers around calls,
   not simulation data. The determinism gates (`phase5_ai_determinism`,
   `presentation_gate`, golden 1:1) stay green without the feature and with it.
5. **The «before/after» check.** The same run with `--tracy` and without prints the
   same `state_digest`/`replay_crc` (see «Checks» below).

Hence the rule for the agents: **profiling wrappers must not be used for branching,
behavior counters or data modification**. A zone is only a time boundary.

## Tracy: building and running

### Build

```sh
# GUI client with the zones (default features: sdl-from-source + sound)
cargo build -p max_app --features profile-tracy

# headless (CI/server/--demo) with the zones
cargo build -p max_app --no-default-features --features profile-tracy

# type check only
cargo check -p max_core -p max_app --features profile-tracy
```

`profile-tracy = ["dep:tracy-client"]` in `max_core`;
`profile-tracy = ["max_core/profile-tracy"]` in `max_app` — one feature
instruments both layers and one client per process.

Build specifics:

- `tracy-client-sys` compiles the Tracy C++ client, so a C++ compiler is needed:
  MSVC (`cl.exe` from Visual Studio Build Tools — it is also needed to link the
  Rust build `*-pc-windows-msvc`) on Windows, `gcc`/`clang` on Linux. This is the
  price of the profiling build **only**.
- The features `enable`, `ondemand`, `broadcast`, `only-localhost` are enabled;
  `flush-on-exit` is **not** (it would wait for the server indefinitely on exit),
  nor `crash-handler` (game crashes are not intercepted), nor the system tracing
  (ETW/context-switch — not needed and heavier).
- The same `maxgame.exe` binary; there is no separate «profiling» name.

### Running

```sh
# Tracy.exe 0.15.0 started in advance — recording begins when the server connects
maxgame.exe --tracy

# the same via the environment (convenient for --demo/--new-game and the examples)
MAXBRH_TRACY=1 maxgame.exe --demo origins/max-original/SAVE1.CAM --turns 5

# HD frame (the CPU-heavy remaster path) + GPU antialiasing
maxgame.exe --hd --aa fxaa --tracy
```

- `--tracy` is accepted by **any** build: without the feature the line
  `TRACY: сборка без feature profile-tracy — профилирование недоступно`
  (quoted log, RU) is printed and the run continues (this is not a startup
  error).
- `MAXBRH_TRACY` understands `1`/`true`/`yes`/`on` (case-insensitive), like
  `MAX_TICK_PROFILE` of `max_app::profile`.
- The flag works in all modes (`--ui`, `--demo`, `--new-game`, `--connect`,
  `--host`): the client starts in `main` before the first frame. Frame markers are
  placed by the GUI loop (`run_ui`) and the session loops
  (`UiSessionSink`/`WindowSink` for `--connect --sdl`); in fully headless modes
  (`--demo`, `--new-game`, `--host` without a window) there are no frames, Tracy
  shows only the zones.

### Tracy.exe: connecting

1. Download Tracy 0.15.0 (protocol 83) and start `Tracy.exe` **before** the game if
   recording from the first frame is needed: `ondemand` starts collecting data from
   the moment the server connects, earlier frames are not stored.
2. The local process (`maxgame.exe`) appears in the Tracy client list, press
   **Connect**. The client announces itself only on loopback (`only-localhost`),
   port **8086/TCP** (the server connects to the client).
3. If the list is empty — **Connect to client** → `127.0.0.1` (port `8086`).
   An empty list usually means: the game was started without `--tracy`, the build
   is without the feature, or a firewall blocks the loopback UDP announcement
   (manual connection works).
4. The trace is read **online**. `flush-on-exit` is off: the rest of the buffer on
   process exit may not reach the server, so recording must run until the game
   ends.

### Reading the frame graph

- **Frame graph** («Frames») — one frame per `tracy_frame!()`. The marker is placed
  at the end of the drawn iteration of the main loop (after `present`), i.e. the
  frame includes `pacer.wait()` (the sleep up to 60 Hz) as well. Therefore the
  «frame time» in the graph ≈ 16.7 ms at 60 Hz is the **wall** clock, not the cost
  of the work. Look at the cost by the zones inside the frame, not by the frame
  height; frame spikes = a frame that did not fit the budget.
- **Timeline** — the nesting of the zones. One GUI-path frame:
  `App::tick` → (`GameUniverse::tick` → `GameState::tick` → `process_orders`,
  `check_reactions`, the `TaskManager::*` zones) and next to it
  `update_visual_units`, `render_frame_1_1`/`render_frame_hd`, `present`.
- **Statistics** — an aggregate by zone (total/avg/count): convenient to find the
  dominant zone over dozens of frames without studying the timeline.
- **Threads.** The simulation is single-threaded (`max_core` forbids threads), the
  working zones are on `main`; the service thread of the Tracy client carries no
  game data.
- **Network.** The `barrier_45_crc`/`barrier_52_end_turn` zones are visible only in
  a networked game; a local one has none. Waiting for the barriers is idle time
  between frames, not an «expensive zone».

### Zones

| Zone | Where | What it measures |
|---|---|---|
| `GameUniverse::tick` | `max_core::universe` | the whole facade step: rules, barrier facts, step events, transport plan |
| `GameState::tick` | `max_core::game` | the rules tick: path results, commands, orders, reactions/end of turn |
| `process_orders` | `max_core::game` | the traversal of the five unit lists (`UnitsManager_ProcessOrders`) |
| `check_reactions` | `max_core::game` | `Ai_CheckReactions` (AI reactions) |
| `TaskManager::execute_reminders` | `max_core::ai::task_manager` | the queue of `priority`/`normal`/`deferred` reminders |
| `TaskManager::check_computer_reactions` | `max_core::ai::task_manager` | the check of the computer task reactions |
| `TaskManager::find_task_for_unit` | `max_core::ai::task_manager` | selecting a task for a unit (`FindTaskForUnit`) |
| `TaskManager::begin_turn` / `end_turn` | `max_core::ai::task_manager` | planning the start/end of a team's turn |
| `barrier_45_crc` | `max_core::universe` | the `step_crc_barrier` stepper (packet 45) |
| `barrier_52_end_turn` | `max_core::universe` | the `step_end_turn_barrier` stepper (packet 52) |
| `App::tick` | `max_app` | the application tick: facade + sounds + auto-select |
| `update_visual_units` | `max_app` | the presentation state of the frame (positions, animations) |
| `render_frame_1_1` | `max_app::render` | the 640×480 frame (pixel-perfect) |
| `render_frame_hd` | `max_app::render` | the 640·S×480·S frame (remaster) |
| `present` | `max_app` (bin) | frame selection (`hd_buffer`/1:1) + `SdlWindow::present`: Canvas upload or GPU FXAA + blit |
| `canvas.frame` | `max_render::sdl_window` | the whole Canvas path `aa = Off`: upload + clear/copy + present |
| `canvas.upload` | `max_render::sdl_window` | `SDL_UpdateTexture` of the frame into a streaming texture (the expensive part, see «GPU load of the presentation») |
| `canvas.skip` | `max_render::sdl_window` | the frame is byte-for-byte equal to the uploaded one — the upload is skipped (the zone counter against `canvas.upload` = the share of identical frames) |
| `canvas.blit` | `max_render::sdl_window` | `clear` of the window + `SDL_RenderCopy` of the frame into the content rect |
| `canvas.present` | `max_render::sdl_window` | `SDL_RenderPresent` (the swapchain present of the Canvas path) |
| `gpu.frame` | `max_render::gpu_present` | the whole GPU frame `aa != Off`: swapchain + upload + AA + blit + submit |
| `gpu.swapchain` | `max_render::gpu_present` | `wait_and_acquire_swapchain_texture` (the compositor wait point) |
| `gpu.upload` | `max_render::gpu_present` | the copy pass `RgbaBuffer` → source texture (through a transfer buffer) |
| `gpu.fxaa` | `max_render::gpu_present` | the FXAA render pass (fullscreen triangle) |
| `gpu.smaa.edge` / `.blend` / `.neighbor` | `max_render::gpu_present` | the three SMAA passes separately |
| `gpu.blit` | `max_render::gpu_present` | blit of the AA target into the swapchain content rect (with the bars cleared) |
| `gpu.submit` | `max_render::gpu_present` | submit of the command buffer (+ fence wait in bench mode) |

An example for the CLI utilities and the examples: `hd_frame_bench` with
`MAXBRH_TRACY=1` gives frames and a `render_frame_hd` zone for every measured
frame.

## AA performance and the `gpu_aa --bench` bench

`hd_frame_bench` measures the **CPU frame** and does not depend on `aa`
(`gpu-aa-design.md`), while `present` in a window is throttled by the Windows
compositor to the display rate — so the cost of the AA pass is measured by a
separate tool:

```sh
cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- --bench
```

How the measurement works (`examples/gpu_aa.rs`, the bench mode of `SdlWindow`):

- the `640·S × 480·S` frame (the synthetic geometry of the gate) is uploaded into
  a texture and run through the AA chain **offscreen** (without a swapchain): the
  compositor does not take part, so the real cost is visible;
- every submission **waits for the fence**
  (`SDL_SubmitGPUCommandBufferAndAcquireFence` + `SDL_WaitForGPUFences`), i.e. the
  frame time is the GPU work, not the submit;
- the chain is repeated `BENCH_REPEATS = 64` times in one command buffer, and the
  cost of the chain is computed as `(mode − reference) / 64`: the frame upload (it
  is the same in all modes) does not blur the difference;
- `reference` — the same upload + submit without an AA pass (the GPU reference; in
  the game `aa = Off` goes through Canvas, but isolating the cost of the pass needs
  the same path).

Measurement on the reference machine (RTX 3080 Ti + Intel UHD 630, release,
20 frames/cell, 3–5 runs). The spread is measurement noise: with FXAA one pass is
close to the timer resolution floor, so its `S=4` value wanders up to ~0.08 ms;
SMAA has three passes, and the chain is stable within ±10 %:

| S | mode | frame (upload+AA), ms | AA chain, ms | share | frames/s (output path only) | one pass, ms |
|---|---|---|---|---|---|---|
| 2 | off (GPU reference) | 1.57–1.69 | 0 | — | — | — |
| 2 | FXAA (1 pass) | 1.57–1.77 | 0.031–0.035 | 1.6–2.3 % | 565–663 | 0.031–0.035 |
| 2 | SMAA (3 passes) | 1.61–1.87 | 0.134–0.140 | 7.2–8.7 % | 534–620 | 0.045–0.047 |
| 4 | FXAA | 5.32–5.99 | 0.032–0.082 | 0.6–1.5 % | 163–188 | 0.032–0.082 |
| 4 | SMAA | 5.40–6.13 | 0.158–0.166 | 2.6–2.9 % | 163–185 | 0.053–0.055 |

Conclusions for the gate:

- **The AA pass does not drop fps below a reasonable threshold.** At `S=2` the
  SMAA chain is **0.14 ms** (0.8 % of the 16.67 ms budget), FXAA — 0.03 ms. The
  `S=2` CPU frame per `hd_frame_bench` is **18.95 ms (52.8 fps)**; the SMAA
  contribution moves the computed rate to **≈52.4 fps**, i.e. the **≥ 50 fps**
  threshold is met with a margin. At `S=4` the CPU frame is 66.38 ms (15.1 fps) —
  the CPU is the bottleneck, AA adds 0.16 ms (≈15.0 fps), so the mode stays
  CPU-bound, as recorded in R0.
- `frame ms` in the table is the **output path** (upload + AA + submit), not the
  game frame: `frame fps` is the ceiling of the output path itself, not of the
  game.
- The pixel-by-pixel check of the pass (the edges are smoothed, the flat areas
  byte-for-byte): `gpu_aa --aa off|fxaa|smaa --dump <file.ppm>` dumps the AA
  target; comparing the dumps at `S=2` gives 0.10 % changed pixels with FXAA and
  1.10 % with SMAA, the flat blocks — **byte-for-byte**, no frame offset (the best
  alignment is `(0,0)`).

### Bloom bench (measurement 2026-12-05, extended masks)

The bloom (`bloom-design.md`) — seven additional passes: two mask chains
(fire+teal+fuel and the flashes), four blurs and the composite
(`gpu_aa --bench`, the second section of the table). Cells: `off + bloom`,
`fxaa + bloom`, `smaa + bloom`, the worst case of the base (`radius 4`,
`intensity 100 %`) and the worst case of flash/fuel (`flash radius 4`,
`flash intensity 100 %`, `fuel 100 %`). The measurement method differs from the
AA table: the chain is repeated 64 times in one `present_offscreen`, and the cost
of one chain is `(t₆₄ − t₁)/63`, so the expensive frame upload (the same in both
measurements) cancels out, and the GPU frequency drift between cells does not
enter the number (in the AA table the difference of two cells with the upload at
this time scale drowns in noise: the spread between runs reached 1.8×).

Measurement on the reference machine (RTX 3080 Ti, release, 20 frames/cell):

| S | cell | base radius/strength | flash radius/strength | fuel, % | bloom chain, ms | one pass, ms | of the 0.5 ms budget |
|---|---|---|---|---|---|---|---|
| 2 | off + bloom | 2 / 50 % | 3 / 80 % | 30 % | 0.0606 | 0.0087 | 12.1 % |
| 2 | fxaa + bloom | 2 / 50 % | 3 / 80 % | 30 % | 0.0629 | 0.0090 | 12.6 % |
| 2 | smaa + bloom | 2 / 50 % | 3 / 80 % | 30 % | 0.0648 | 0.0093 | 13.0 % |
| 2 | smaa + bloom (base, worst case) | 4 / 100 % | 3 / 80 % | 30 % | 0.0636 | 0.0091 | 12.7 % |
| 2 | smaa + bloom (flash/fuel, worst case) | 2 / 50 % | 4 / 100 % | 100 % | 0.0647 | 0.0092 | 12.9 % |
| 4 | off + bloom | 2 / 50 % | 3 / 80 % | 30 % | 0.1770 | 0.0253 | 35.4 % |
| 4 | fxaa + bloom | 2 / 50 % | 3 / 80 % | 30 % | 0.1754 | 0.0251 | 35.1 % |
| 4 | smaa + bloom | 2 / 50 % | 3 / 80 % | 30 % | 0.1756 | 0.0251 | 35.1 % |
| 4 | smaa + bloom (base, worst case) | 4 / 100 % | 3 / 80 % | 30 % | **0.1893** | 0.0270 | **37.9 %** |
| 4 | smaa + bloom (flash/fuel, worst case) | 2 / 50 % | 4 / 100 % | 100 % | 0.1820 | 0.0260 | 36.4 % |

Conclusions:

- **The gate ≤ 0.5 ms at `S = 4` is met with a 2.6× margin** (the worst case —
  0.189 ms; the defaults — 0.175 ms). At 200 fps the limiter gives
  200 × 0.189 ms = 3.8 % of a second of GPU at `S = 4` and 1.3 % at `S = 2` — the
  CPU frame budget and `hd_frame_bench` do not change (bloom is GPU passes only).
- Two chains cost ~1.7× one: the bright pass of the flashes and its pair of blurs
  were added to the four old passes; the composite got more expensive by one mask
  sampler.
- The cost depends little on the AA mode and on the strength (50 % versus 100 %,
  30 % versus 100 %): the number of taps 7→25 is compensated by the ¼ resolution —
  the cost is determined by the passes, not by user settings. VRAM — +5.86 MiB
  (`S = 2`) / +23.44 MiB (`S = 4`) of transient targets (the log line
  `SDL: bloom: targets …`).
- The pixel-by-pixel check (`--dump`, `S = 2`, `aa = off`): the bloom adds a soft
  halo only to the emissive blocks (base/flash/fuel), the grey smoke blocks, the
  flat areas, the background and the interior of the shapes — **byte-for-byte**;
  not a single pixel darkens (an additive composite). The halo of one fire
  occupies ~1 % of the frame and is the same in size and in peak at `S = 2` and
  `S = 4` (+13/255 at 50 %).

### The 200 fps limit

The main loop (`max_app::presentation`) contains two independent waits:
`FramePacer::at_60hz()` (the drawing cadence) and `FrameLimiter::at_max_fps()`
(`MAX_RENDER_FPS = 200`) — a hard ceiling: two drawn frames cannot be closer than
5 ms, regardless of the loop path. The limiter does not touch the simulation: the
steps come from `FixedStepClock`, so `snapshot`/CRC do not depend on the ceiling.

Measurement: `maxgame.exe --ui --hd --aa smaa --fps` prints once per 60 frames

```text
UI: PRESENT: frames=420 avg=17.56ms max=399.41ms over_16.67ms=195 fps=60.1 max_fps=81.2 over_200fps=0 …
```

`fps` is the measured rate (the average over the intervals), `max_fps` is the
fastest interval, `over_200fps` is the number of frames above the ceiling (the
gate: **0**). The first frame of a run and the first frame after the focus returns
are not included in the statistics: they have no real interval (`last_frame` is
reset there).

## Network session frame profile (`MAX_NET_PROFILE`)

A windowed lockstep session is not covered by `PRESENT` (that line belongs to the
menu/local loop): its frames are drawn by the session sink, one frame and one
tick per `FRAME_INTERVAL` (60 Hz). `MAX_NET_PROFILE=1` enables the probe of
`max_app/src/net/perf.rs`:

* **pump** — the transport drain plus the wait for the frame deadline
  (`wait_next_frame`; mostly idle);
* **tick** — the simulation step (`App::session_tick`);
* **render** — input poll, `render_frame`, `present`;
* **present** — the upload/blit inside `render` (so `render − present` is the
  drawing cost);
* **send** — the outgoing command broadcast and the packet-01 frame barrier.

The probe writes one cumulative line every 300 frames and a final line when the
session ends:

```text
NETPROF: frames=<n> elapsed=<s>s fps=<f> frame_avg=<ms>ms work_avg=<ms>ms pump_avg=<ns> tick_avg=<ns> render_avg=<ns> present_avg=<ns> send_avg=<ns> tick_max=<ns> render_max=<ns>
```

`frame_avg` is the wall period, `work_avg` the measured work of the frame
(`tick + render + send`; the small input/order stage is folded out), and `fps` is
the real drawing rate. Because the driver sends exactly one packet `01` per drawn
frame, `fps` is also the `01` packet rate; the barrier packets (00/45/52/53/54)
are counted by `PacketHistogram` in the `network:` report line of the same run.
`cicd/scripts/net-ui.ps1 -FpsStats` sets the variable for both clients and keeps
`maxgame.log`, so the breakdown of a real UI match is reproducible.

The probe follows the profiling rule above: it reads `Instant` around the
existing calls, never branches on the values and costs one `OnceLock` read per
hook when disabled.

## GPU load of the presentation (measurement 2026-11-30)

The owner reported an **excessive GPU load** (RTX 3080 Ti) at `aa = Off` (the
default path). The measurement below is the answer to «where from», the fix and
before/after numbers.

### What can and cannot be zoned (API limitation)

- **SDL3 GPU has no timestamp queries.** `SDL_gpu.h` has neither `SDL_GPUQuery`
  nor `SDL_GetGPUTimestamp` (only `SDL_GPUFence`), and the Vulkan device and its
  queue are created and held by SDL (`SDL_ClaimWindowForGPUDevice`); the
  application does not see them. Therefore `TracyVkCtxScope`/`new_gpu_context`
  with real GPU timestamps **cannot** be recorded at all: `tracy-client` (0.19,
  `src/gpu.rs`) accepts only ready `gpu_timestamp` values from the API. Fake CPU
  timestamps are not sent into the Tracy GPU context — that would be a
  falsification of the measurement.
- **The Canvas path (SDL_Renderer → D3D11 on Windows) gives neither passes nor
  queries** — its GPU cost is measured only in total, from outside.
- Therefore the Tracy zones in the presentation (`canvas.*`, `gpu.*` in the
  «Zones» table) are the **CPU side** of recording and submitting each pass (what
  it costs to record a pass and submit, where the frame waits for the compositor),
  while the **GPU time** is measured in two independent ways:
  1. **`gpu_aa --bench`** — submit + fence wait, offscreen: the time of the frame
     and of the AA chain (the method of the section above; `pass ms` = one pass);
  2. the **external Windows counters
     `GPU Engine(pid_…engtype_3D)\Utilization
     Percentage`** (1 Hz) on a live client + `nvidia-smi` (utilization, power):
     the share of time the 3D engine is busy with the process's work. Both
     methods give consistent numbers (upload 4.9 MB ≈ 1.5–1.7 ms in both).

### GPU time of the passes (release, RTX 3080 Ti, fence-waited)

| pass | `S=2` (1280×960) | `S=4` (2560×1920) |
|---|---|---|
| frame upload (4.9 / 19.7 MiB) + submit | **1.47–1.66 ms** | **5.06–5.81 ms** |
| FXAA (1 pass) | 0.015–0.018 ms | 0.032–0.039 ms |
| SMAA (chain of 3 passes) | 0.069–0.073 ms (0.023–0.024/pass) | 0.162–0.166 ms (0.054–0.055/pass) |
| blit + swapchain present, Canvas 2560×1440 (PixelArt) | ~0.18 ms (1.08 % of the engine) | — |
| blit of the FXAA/SMAA target into the swapchain 2560×1440 | part of the 6.3–6.7 % below | — |

Conclusion: **~90 % of the presentation GPU time is the frame upload**, not the AA
passes and not the blit.

### The source found

Ablation (the upload temporarily disabled, everything else in place), Canvas,
60 fps, the average over 8 s by the 3D engine counter:

| configuration | 3D engine |
|---|---|
| `1280×960`, upload every frame (as it was) | **10.90 %** (~1.8 ms/frame) |
| `1280×960`, upload disabled | **1.13 %** (~0.19 ms/frame) |
| `2560×1440` fullscreen, upload every frame | 11.67 % |
| `1280×960`, window 1920×1440 (blit into 2.25× more pixels) | 10.52 % |

The numbers do not depend on the window/blit size and drop 9.6× when the upload is
disabled — the source is exactly the upload. The reason is in the backend: the
D3D11 renderer's `SDL_UpdateTexture` **always** creates an intermediate staging
texture the size of the frame, writes into it and does `CopySubresourceRegion` of
the whole texture (`vendor/SDL/src/render/direct3d11/SDL_render_d3d11.c:1517`,
`D3D11_UpdateTextureInternal`); per frame this is a staging allocation + a full GPU
copy of the frame. The frame texture was also recreated in every `present`
(`create_texture_streaming`), i.e. the frame was uploaded in full 60 times per
second.

What is **not** the source (verified):

- **blit/scale**: the 1280×960 and 1920×1440 windows with one and the same frame —
  10.90 % versus 10.52 %; fullscreen 2560×1440 — 11.67 %;
- **vsync/present mode**: the Canvas is created with `SDL_RENDERER_VSYNC_DISABLED`
  (the SDL3 default), the client runs exactly 60 fps, `over_200fps=0` — there is
  no throttling;
- **frame rate**: 60 fps (the pacer), the 200 fps ceiling is not reached;
- **AA at the wrong resolution**: AA runs at the frame resolution (`S`), not the
  window's; the passes cost 0.02–0.07 ms (see the table above);
- **texture reuse by itself**: the «one texture, `UpdateTexture` every frame»
  variant turned out **worse** — 18.54 % versus 10.90 %: writing into a texture
  that the previous frame's blit still reads is a WAR hazard on discard, the
  driver waits. Recreating the texture creates no hazard.

### The fix

In both presentation paths the **re-upload of a byte-for-byte identical frame** is
skipped — the previously uploaded pixels already give exactly the same picture:

- `SdlWindow::present_canvas` (aa = Off): two persistent frame textures (ping-pong,
  so that the upload does not land in the texture the previous frame's blit reads)
  + a comparison of the frame with the already uploaded one (`uploaded_frame`).
  `clear` + `copy` + `present` run **every** frame, so the swapchain, the
  letterbox, window restore/overlap behave as before; only the redundant upload
  disappears. A frame size change recreates the Canvas backend, so the texture pair
  does not accumulate per resolution (`S=4` — 19.7 MiB each). This requires the
  `unsafe_textures` feature of `sdl3` (in the vendor fork): it removes the
  `Texture<'creator>` lifetime so that a texture can be stored next to its
  creator; SDL destroys it together with the renderer, `Texture::destroy` is not
  called (`unsafe` is forbidden in the crate).
- `GpuPresenter::present_frame` (aa = FXAA/SMAA): the same comparison before the
  upload + AA passes; the AA target already holds the result for the same pixels,
  so the blit + submit are repeated without a change of the picture.

### Before/after numbers (one and the same run: `--ui`, intro, 60 fps, 8 s, average)

| configuration | before, 3D engine | after | Δ |
|---|---|---|---|
| `1280×960`, `aa off` (Canvas) | 10.90 % (~1.82 ms/frame) | **5.0–5.5 %** (~0.83–0.91 ms/frame) | −50…−54 % |
| `2560×1440` fullscreen, `aa off` | 11.67 % (~1.95 ms/frame) | **6.9–7.1 %** (~1.14–1.18 ms/frame) | −39…−41 % |
| `2560×1440` fullscreen, `aa fxaa` | 8.02 % | **6.30 %** | −21 % |
| `2560×1440` fullscreen, `aa smaa` | 8.99 % | **6.69 %** | −26 % |
| static screen (menu), `1280×960` | — | **0.76 %** | — |
| static screen (menu), `2560×1440` | — | **1.08 %** | — |

The share of identical frames (the `canvas.skip` counter against `canvas.upload`)
depends on the screen: 80 % in the intro, 98–100 % in a static menu; the gain lies
in this share. The check «the changed-frame path has not become slower»: with a
forced upload of every frame the ping-pong gives **10.62 %** versus 10.90 % for the
old create-per-frame — there is no regression, and the texture recreation (an
extra ~120 MiB of deferred VRAM allocations) is gone.

The picture does not change by construction: only the upload of the very same bytes
is skipped, the pixels in the texture and the blit are the same (verified by a
window screenshot and by the golden 1:1, which does not touch the presentation at
all).

### How to reproduce

```sh
# 1. per-pass GPU time (upload / FXAA / SMAA): offscreen, fence wait
cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- --bench

# 2. live client: occupy the window and sample the process load (PowerShell, 1 Hz)
#    the Windows GPU Engine counter by the client pid; before/after from this CSV
typeperf "\GPU Engine(pid_<PID>*)\Utilization Percentage" -sc 8 -si 1 -o gpu.csv -y

# 3. Tracy: the frame composition and the share of skipped uploads (`canvas.skip` count)
maxgame.exe --ui --fps --tracy
```

## RenderDoc: per-frame analysis of the presentation

RenderDoc is needed where Tracy shows only the wall-clock time of `present`:
formats, draw calls, passes, the letterbox and the real GPU work.

### The two output paths (`max_render::sdl_window`)

| Mode | Backend | What is in the frame |
|---|---|---|
| `--aa off` (and always at `S=1`) | SDL3 **Canvas** (`SDL_Renderer`) | upload of the frame into a streaming texture + `copy` into the window with nearest; the API is chosen by SDL (usually D3D11 on Windows) |
| `--aa fxaa` / `smaa` (only `S>1`) | SDL3 **GPU API**, the device created for SPIR-V → **Vulkan** | copy pass (upload), FXAA render pass (fullscreen triangle), blit into the swapchain `content_rect` with the bars cleared, submit |

`aa` is a parameter of the output layer, not of rendering: the `640·S × 480·S`
frame is one and the same, only the last pass differs. At `S=1` the mode is forced
to `off` (`settings::resolve`), so the 1:1 path does not enter the GPU. If there is
no device/shader, the line
`SDL: GPU-сглаживание недоступно (…) — сглаживание переключено
на off` (quoted log, RU) is printed and the frame goes through Canvas.

### How to capture a frame

1. Build the GUI (`cargo build -p max_app`, release for an honest frame).
2. In RenderDoc: **Launch Application** → Executable `maxgame.exe`, Working
   Directory — the repository root/`game-client` (so that `origins/max-original` and
   `settings.jsonc` are found), Command line:
   `--ui --hd --aa fxaa` (the Vulkan path) or `--ui --aa off` (the Canvas path).
   Launch **from RenderDoc**: SDL loads `vulkan-1.dll`/`d3d11.dll` dynamically,
   injection works at process start, attaching to an already running window is
   unreliable for Vulkan.
3. Let the game reach a game frame, press **F12** (or *Capture Frame(s)
   Immediately*). For a specific frame — *Capture Frame N* / a capture delay.
4. Open the capture: **Event Browser** → find `vkQueuePresentKHR` (Vulkan) or the
   present of the Canvas backend, expand the command buffer.

### What to look at (Vulkan / SDL_gpu)

- **Passes.** In one command buffer `GpuPresenter::present`: copy pass (upload
  `RgbaBuffer` → source texture `R8G8B8A8_UNORM`), a render pass with `fxaa.frag`
  (one fullscreen-triangle draw), blit into the swapchain by `content_rect`
  (`B8g8r8a8Unorm`) with the bars cleared (letterbox). The FXAA pass **must not**
  be there at `aa=off`.
- **Textures.** The source/aa texture is the `640·S × 480·S` frame; the swapchain
  image is the same frame in `content_rect` and black bars at the edges. Look at
  the Texture Viewer: the colour, the absence of a vertical flip, the integer
  nearest upscale.
- **Pipeline.** The SPIR-V shaders (`fxaa.vert/frag`), the SDL3 GPU resource layout
  for SPIR-V (`set 2` — samplers, `set 3` — the uniform block), the 16-byte uniform
  (`FXAA_LUMA_THRESHOLD = 1/32`). The shader takes the texel step from
  `textureSize()`, not from the uniform.
- **Orientation.** The SDL3 GPU viewport is flipped (`y=+1` is the top,
  `gpu-aa-design.md`); if the Texture Viewer shows the frame upside down, that is
  the viewport state, not a frame bug.
- **What the capture does not contain.** The HD layers (tiles/sprites/fonts) are
  decoded on the CPU in `max_assets`/`max_app::hd`; only the frame textures and the
  swapchain lie in VRAM. Looking for «HD asset loading» in a GPU capture is
  pointless — it is a CPU path.

### What to look at (Canvas)

- The SDL_Renderer backend: one frame upload and a `copy` into the window, without
  an FXAA pass; the frame is byte-for-byte equal to the output of
  `App::render_frame` (or `hd_buffer` in HD).
- Useful as a reference: `aa=off` in HD and `S=1` is the historical path; any
  divergence from it in the GPU path at `aa=off` is a regression (the gate
  `the_hd_frame_is_the_current_hd_frame`).

## Relation to `hd_frame_bench.rs`

`hd_frame_bench` (`crates/max_app/examples/hd_frame_bench.rs`) is a headless
measurement of the remaster **CPU frame**: `App::render_frame_hd` in a loop,
median/mean/fps/the 60 Hz budget and the `HdStats` VRAM quota (`HD-BENCH …`). It
does **not** call `present`, does not create a window and does not depend on `aa` —
so the GPU pass and the blit are not visible in it (this is recorded in
`remaster-hd.md` §R7 and `gpu-aa-design.md`).

| Tool | Answers the question |
|---|---|
| `hd_frame_bench` | what the CPU frame `S` costs (median/average/fps/budget) and whether the VRAM fits the quota |
| `hd_sdf_bench` | what 100+ unit silhouettes cost through the SDF coverage path versus the ordinary HD silhouette path at the same scale |
| `gpu_aa --bench` | what the GPU AA chain (`Off`/FXAA/SMAA) costs at `S=2/4` and what fps the output path gives |
| Tracy | what the frame consists of: the shares of `render_frame_hd`/`render_frame_1_1`, `update_visual_units`, `App::tick`, `GameState::tick` |
| RenderDoc | what the GPU does in `present`: passes, formats, draw calls, letterbox |

The commands (one and the same frame, four answers):

```sh
# the number: the CPU frame S=2, without a window
cargo run -p max_app --no-default-features --release --example hd_frame_bench -- \
    --scale 2 --frames 30

# the AA cost: the FPU chain Off/FXAA/SMAA at S=2 and S=4 (a GPU is needed)
cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- --bench

# the attribution: the same frames as `render_frame_hd` zones + frame markers
MAXBRH_TRACY=1 cargo run -p max_app --no-default-features --release \
    --features profile-tracy --example hd_frame_bench -- --scale 2 --frames 30

# GPU: live client, `aa=fxaa`, a frame from RenderDoc
cargo run -p max_app --release -- --ui --hd --aa fxaa --tracy
```

The order of analysing a typical problem: first `hd_frame_bench` (whether the CPU
frame fits the budget), then Tracy (which zone eats the time), then RenderDoc (if
the GPU pass of `present` is to blame, not the CPU frame). A debug build of the
bench is an order of magnitude slower — the R0 numbers (`~21 ms` at `S=2`,
`~83 ms` at `S=4` in the CPU path) were obtained with a release build.

## SDF silhouette bench (`hd_sdf_bench`, measurement 2026-12-14)

`hd_sdf_bench` (`crates/max_app/examples/hd_sdf_bench.rs`) is the R7-style
measurement of the SDF seam (`docs/graphics/sdf-pipeline.md` §6): the field of
`sdf_sprite_TANK_000_x1` is resolved from the staged runtime root, the ×S index
map is built from the same hard coverage, and 108 unit sprites are drawn into a
1152×882 (`S=2`) or 2208×1692 (`S=4`) frame through (a) the existing HD
index-map silhouette draw and (b) the SDF hard-threshold silhouette reference.
The two buffers are asserted pixel-identical before timing; the SDF path only
uploads/samples the 1-byte field instead of the ×S RGBA8 recolored texture.

```sh
(cd qa/tools/sdfgen && cargo run --release -- stage)
cd game-client
cargo run -p max_app --no-default-features --release --example hd_sdf_bench -- \
    --scale 2 --units 108 --frames 30
cargo run -p max_app --no-default-features --release --example hd_sdf_bench -- \
    --scale 4 --units 108 --frames 30
```

Measured on an Intel Core i9-9900K (16 logical CPUs), Windows 10 x64, release,
30 frames, median (mean in parentheses):

| Scale | Units | Ordinary silhouette | SDF silhouette | Ratio (SDF/ordinary) |
|---|---:|---:|---:|---:|
| `S = 2` | 108 | 7.39 ms (7.59) | 4.95 ms (5.02) | 0.670 |
| `S = 4` | 108 | 28.73 ms (28.71) | 19.32 ms (19.28) | 0.672 |

The SDF silhouette is not slower than the ordinary HD silhouette: the ratio is
0.67 at both scales with `pixels_equal=true` (802 656 drawn pixels at `S = 2`,
3 210 624 at `S = 4`). The benchmark measures the CPU reference of the seam, not
a GPU pass; the raw-GPU fractional sprite pass remains a post-R7 phase
(`docs/graphics/sdf-pipeline-design.md` §4.3).

## GPU sprite pass bench (`gpu_sprites --bench`, measurement 2026-12-14)

`gpu_sprites` (`crates/max_render/examples/gpu_sprites.rs`) is the P7 gate of
`docs/graphics/gpu-sprite-pass-design.md`: 108 units of the committed `TANK`
fixture (24 gate frames, 216 draws at the bench — shadows included) at the HD
camera zoom, rendered at `S = 2` and `S = 4`. The `cpu` cell times the CPU frame
composition (`under` copy + `HdSpriteRenderer` unit draws + opaque `over`); the
`gpu` cell times the full `present_sprites` route with a fence wait in bench
mode (upload of frame/under/over, the sprite pass with per-shadow compute
passes, the map blit, AA/bloom off). Both cells use the same scene and the same
palette LUT state. Release build, 10 warm-up frames, 30 measured frames,
alternating the cell order, median (mean in parentheses):

```sh
cd game-client
cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- \
    --scale 2 --bench --samples 30
cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- \
    --scale 4 --bench --samples 30
```

Measured on an Intel Core i9-9900K (16 logical CPUs), Windows 10 x64, NVIDIA
GeForce RTX 3080 Ti, release:

| Scale | Units | CPU frame composition | GPU sprite pass | Ratio (GPU/CPU) |
|---|---:|---:|---:|---:|
| `S = 2` | 108 | 19.92 ms (19.96) | 10.47 ms (10.28) | 0.526 |
| `S = 4` | 108 | 77.61 ms (77.74) | 29.33 ms (25.04) | 0.378 |

The GPU path is not slower than the CPU path at either scale: the ratio is
0.526 at `S = 2` and 0.378 at `S = 4`. Across repeated runs the GPU median
varied from 10.22 to 11.50 ms at `S = 2` (ratio 0.514–0.577) and from 18.90 to
29.33 ms at `S = 4` (ratio 0.243–0.378); every run stayed below the CPU
composition. The CPU cell is the CPU draw work of the
reference path, while the GPU cell includes the frame-layer uploads and the
swapchain present; that makes the comparison conservative towards the GPU. The
resident GPU sprite caches were 166 880 B at `S = 2` and 664 448 B at `S = 4`
(index maps + LUTs; the decoded R8 fields are counted separately in the SDF
bytes).

The same example is the P5/P6 manual gate: at the integer zooms the CPU and GPU
frames are byte-identical (1 228 800 pixels at `S = 2`, 4 915 200 at `S = 4`);
at fractional zoom (`zoom = 160`, ×2.5) the GPU SDF frame differs from the
ordinary nearest draw only inside the one-source-texel band (859 changed pixels
at `S = 2`, all inside the 2 256-pixel band mask; the interior is identical and
the area delta is 97.055 of 1 572 partial pixels).

## ScaleFX sprite upscaler bench (`gpu_sprites --bench --upscale scalefx`, measurement 2026-12-14)

The P4 measurement of `docs/graphics/pixelart-upscaling.md`: the same 108-unit
`TANK` scene, bench mode and 30 samples as the GPU sprite pass bench above,
with the presentation upscaler `none` (the byte-exact default) against
`scalefx` (the index-domain corner chamfer). The scene renders the SDF body
frame through the 1:1 source index map when `scalefx` is selected, so the GPU
`scalefx` cell includes the corner test and the extra index taps while the
`none` cell keeps the nearest sample of the HD `×S` map. The CPU cell is the
same `HdSpriteRenderer` composition of the corresponding scene.

```sh
cd game-client
cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- \
    --scale 2 --bench --samples 30
cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- \
    --scale 2 --bench --samples 30 --upscale scalefx
cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- \
    --scale 4 --bench --samples 30
cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- \
    --scale 4 --bench --samples 30 --upscale scalefx
```

Measured on the same Intel Core i9-9900K (16 logical CPUs), Windows 10 x64,
NVIDIA GeForce RTX 3080 Ti, release build. The GPU median is the middle of
three release runs (the range is in parentheses); the CPU value is the recorded
single run of the same scene.

| Scale | Upscale | GPU median (3 runs) | CPU frame composition | Ratio (GPU/CPU) | Cache bytes |
|---|---|---:|---:|---:|---:|
| `S = 2` | `none` | 10.38 ms (10.23–10.86) | 19.86 ms | 0.52 | 166 880 |
| `S = 2` | `scalefx` | 10.39 ms (10.25–12.29) | 19.94 ms | 0.52 | 143 120 |
| `S = 4` | `none` | 19.64 ms (19.29–20.84) | 77.60 ms | 0.25 | 664 448 |
| `S = 4` | `scalefx` | 19.00 ms (18.89–19.90) | 77.78 ms | 0.24 | 545 648 |

The run-to-run spread is larger than the difference between the two modes, so
the upscaler adds no measurable frame-time penalty; the GPU cell stays faster
than the CPU frame composition at both scales. The cache is smaller with
`scalefx` because the GPU binds the 1:1 source index map instead of the `×S`
map (the CPU reference bank still holds the upscaled map, not the GPU cache).
The CPU reference cells remain far above the 60 fps budget at `S = 4`; the
bench compares the paths, it is not a live-frame timing.

The same example is the P2/P3 gate. With `scalefx` the GPU frame equals the CPU
`scalefx_index` reference byte-for-byte at both integer scales (0 differing
pixels; 1 897 and 5 653 pixels differ from the ordinary nearest frame at
`S = 2` and `S = 4`), the frame alpha equals the ordinary nearest reference
(0 mismatches, silhouette unchanged), and at fractional zoom the
upscaler-selected frame equals the upscaler-off frame byte-for-byte (0 differing
pixels at `S = 2`, `zoom = 160` and `zoom = 96`, and `S = 4`, `zoom = 160`;
the P6 band gate still reports 0 pixels outside the one-source-texel band).
The A/B PNGs are in `qa/out/gpu-sprites-ab/scalefx-s2` and `scalefx-s4`
(`ordinary.png`, `scalefx.png`, `diff.png`).

Soak with the upscaler selected, display-synced present, stable resident cache:

| Scale | Frames | Wall | Rate | Cache before | Cache after | Stable |
|---|---:|---:|---:|---:|---:|---|
| `S = 2` | 1 000 | 16.657 s | 60.0 fps | 143 120 B | 143 120 B | yes |
| `S = 4` | 500 | 8.330 s | 60.0 fps | 545 648 B | 545 648 B | yes |

The 60 fps figure is the display refresh limit of the soak path. The full
implementation notes are in `docs/graphics/pixelart-upscaling-implementation.md`.

## Widescreen W1 frame bench (`widescreen_bench`, measurement 2026-12-14)

The HR-5.3 measurement of `docs/graphics/widescreen-and-filter-design.md` §F1
(risk 4: a wider map window draws more tiles per frame). The example renders
the real in-game frame (`App::render_frame_with_stats`) of a local match with
the real game data — the same 1:1 frame the client presents — at the native
640×480 frame and at the W1 wide frames, 30 warm-up frames and 200 timed frames
per layout, release build:

```sh
cd game-client
cargo run --release -p max_app --example widescreen_bench
```

Measured on the Intel Core i9-9900K (16 logical CPUs), Windows 10 x64, NVIDIA
GeForce RTX 3080 Ti, release build (one run per layout; the per-frame spread is
the min–max of the 200 samples):

| Layout | Frame | Map window | Tiles drawn (avg) | Avg frame | Median | Min–max | Rate |
|---|---|---:|---:|---:|---:|---:|---:|
| native 4:3 | 640×480 | 448×448 | 49 | **4.224 ms** | 4.194 ms | 4.122–5.475 ms | 236.7 fps |
| W1 16:9 | 854×480 | 662×448 | 77 | **4.546 ms** | 4.475 ms | 4.361–12.351 ms | 220.0 fps |
| W1 21:9 | 1120×480 | 928×448 | 105 | **5.653 ms** | 5.645 ms | 5.511–6.071 ms | 176.9 fps |

The wide frames cost +7.6 % (16:9) and +33.8 % (21:9) CPU frame time over the
native 4:3 frame — more map tiles, not a larger render buffer (the frame keeps
the 480 rows). The worst sample of the 16:9 cell (12.351 ms) is the first
timed frame after the warm-up, not a steady-state value; the medians are the
comparison. All three layouts stay well inside the 16.67 ms 60 fps budget
(21:9 at 5.6 ms = 34 % of the budget). The swapchain blit and the presentation
filter are outside this measurement; the filter only changes the final blit
filter (`Filter::Linear` versus `Filter::Nearest`), not the frame bytes.

## Behavior-tree driver tick (`bt_tick_bench`, measurement 2026-12-17)

The HR-5.3 measurement of `playact-adoption.md` phase 6: the cost of one
`BtDriver::tick` after the playact migration, against the hand-rolled engine. The
example `game-client/crates/max_drivers/examples/bt_tick_bench.rs` builds a fixed
mid-game training world (23 RED units, 8 spotted enemies, visible resources; the
honest `FogOfWar` projection) and times `BtDriver::tick` alone: the `AiBlackboard`
is rebuilt and observed outside the timed region, so the number is the tree tick,
not the `PlayerView` projection or the observation clone. 200 warm-up ticks,
50 000 timed ticks per driver, release build, Intel Core i9-9900K (16 logical
CPUs), Windows 10 x64. The same example was linked against three revisions: the
last hand-rolled engine, the playact engine swap, and the final tree.

```sh
cd game-client
cargo run --release -p max_drivers --example bt_tick_bench
BT_TICK_BENCH_ITERS=50000 cargo run --release -p max_drivers --example bt_tick_bench
```

Three runs per revision; the median is the median over the three per-run medians,
the mean is the mean over the three per-run means (the per-run medians varied by
at most 0.1 µs):

| Revision | Reference median | Reference mean | Training median | Training mean |
|---|---:|---:|---:|---:|
| `698924b8` — hand-rolled engine | 2.3 µs | 2.43 µs | 3.9 µs | 4.02 µs |
| `4417e343` — playact engine swap | 2.5 µs | 2.67 µs | 4.1 µs | 4.13 µs |
| `029087c8` — playact final | 2.6 µs | 2.70 µs | 4.4 µs | 4.48 µs |

The engine swap itself costs +0.2 µs on the reference tree (+0.1 µs on training,
within the run spread); the complete migration (typed blackboard, event queues,
utility/value ranking) adds +0.3 µs and +0.5 µs, about +13 % in both trees. A
tick stays below 5 µs: less than 0.03 % of a 16.67 ms frame, and 10 000 ticks
would fit in a 50 ms slice of the 20 s turn budget. The playact overhead is
accepted as negligible at the game scale; the measurement is committed as the
HR-5.3 evidence for the migration.

## Checks

```sh
# the normal build: without the feature, the behavior as before
cargo check --workspace

# the profiling build
cargo check -p max_core -p max_app --features profile-tracy
# the same for the presentation crate (the canvas.*/gpu.* zones)
cargo check -p max_render --features sdl-from-source,profile-tracy

# determinism/golden without the feature (a mandatory gate)
cargo nextest run -p max_core -p max_app --no-default-features

# smoke: the client starts without a server and does not crash; the digest is the
# same as without --tracy (both commands — on the profiling build)
maxgame.exe --demo origins/max-original/SAVE1.CAM --turns 2 --tracy
maxgame.exe --demo origins/max-original/SAVE1.CAM --turns 2
```

Wrapper gates: unit — `game-client/crates/max_core/src/tracy_tests.rs` (without the
feature `is_compiled() == false`, the zone does not change the wrapped code,
including an early `return`, the client is not started before `start()`);
integration — `game-client/crates/max_core/tests/profile_tracy.rs` (the same scenario
before and after `start()` gives the same `state_digest` and `snapshot_bytes`).

## References

- `game-client/crates/max_core/src/tracy.rs` — the wrappers and macros; `Cargo.toml` —
  the optional dependency and the feature.
- `game-client/crates/max_app/src/main.rs` — `--tracy`/`MAXBRH_TRACY`, the `present`
  zone, the main-loop frame marker.
- `game-client/crates/max_app/src/render.rs`, `game-client/crates/max_app/src/lib.rs` —
  the frame and application-frame zones.
- `game-client/crates/max_render/src/{sdl_window,gpu_present}.rs` — the Canvas/GPU
  presentation paths; `shaders/fxaa.*`.
- `development/remaster-hd.md` §R7, `development/gpu-aa-design.md` — the HD
  pipeline and GPU AA; `development/r0-measurements.md` — the R0 numbers.
- `crates/max_app/examples/hd_frame_bench.rs` — the CPU bench.
