# Network match performance — measurements (2026-12-10)

Owner task: find what else affects the performance of a network match, now that HD
is no longer the default. Two real two-client UI matches were profiled — 1:1 and
HD — with the per-frame probe of `max_app::net::perf` (`MAX_NET_PROFILE=1`,
`profiling.md` §"Network session frame profile"), one client per side, CPU/RAM
sampled once per second.

## Setup

| Item | Value |
|---|---|
| Client | `maxgame.exe`, release, Windows x86_64 (Rust 1.94.0) |
| Script | `cicd/scripts/net-ui.ps1 -FpsStats -Turns 2` (2 clients, 2 Turn Based rounds) |
| Presentations | 1:1 (`--scale 1`), HD (`--resolution 1280x960`, the `×2` render frame) |
| Desktop | 2560×1440, 100 % DPI; the two client areas side by side |
| GPU | NVIDIA GeForce RTX 3080 Ti (the Canvas path is used: `aa = off`, `bloom = off`) |
| Data | `origins/max-original` (SNOW_1) |
| Packet trace | the driver logs one `01` per drawn frame (`net/barrier.rs::send_frame_barrier`) |
| Artifacts | `qa/out/perf2-1to1/`, `qa/out/perf2-hd/` (frames, `run.log`, `maxgame.log`) |

The reported line is the final `NETPROF:` of each client. `frame` is the wall
period, `work = tick + render + send` (the measured frame work), `render`
includes `present`, and `present` is the final upload/blit nested inside it.

## Results — 1:1 vs HD (the same match, the same machine)

| Metric | 1:1 host | 1:1 guest | HD host | HD guest |
|---|---:|---:|---:|---:|
| fps (drawn frames/s) | **60.0** | 60.0 | **30.4** | 31.8 |
| frame wall period | 16.67 ms | 16.68 ms | 32.85 ms | 31.49 ms |
| measured work/frame | 13.19 ms | 14.01 ms | 30.14 ms | 28.79 ms |
| pump (wait + transport) | 3.39 ms | 2.57 ms | 2.54 ms | 2.51 ms |
| **simulation tick** | **22 µs** | 21 µs | **24 µs** | 24 µs |
| **render + present** | **13.15 ms** | 13.98 ms | **30.11 ms** | 28.75 ms |
| — of which present | 8.33 ms | 9.30 ms | 2.23 ms | 2.44 ms |
| — of which drawing | **4.82 ms** | 4.68 ms | **27.88 ms** | 26.31 ms |
| send (orders + packet 01) | 11 µs | 9 µs | 10 µs | 9 µs |
| tick max | 0.30 ms | 0.31 ms | 0.32 ms | 0.38 ms |
| render max | 16.9 ms | 15.4 ms | 56.7 ms | 70.1 ms |
| CPU, % of one core (run window) | 38.4 % | 36.7 % | 87.9 % | 88.1 % |
| working set, avg / max | 205 / 222 MB | 211 / 229 MB | 360 / 391 MB | 367 / 397 MB |

The CPU figure is the whole process window (menus + match). During the match the
1:1 client is busy ~5 ms per 16.67 ms frame (≈ 30 % of a core) and **blocked**
~8.3 ms in `SDL_RenderPresent` (the compositor/vsync wait) plus the pump idle;
the HD client is busy ~28 ms per 32.9 ms frame (≈ 85 % of a core), which is why
its rate drops to ~30 fps.

Render-only reference (`hd_frame_bench --scale 2`, release): **median 18.38 ms,
mean 19.15 ms, 54.4 fps ceiling** for the HD frame build alone — already over the
16.67 ms budget. The live HD session adds the in-session UI/animation work and
lands at ~28 ms of drawing. At `S = 4` the documented CPU frame is ~67 ms
(~15 fps, `adaptive-scale.md`), so `×4` stays explicit-only.

## Breakdown: what is (and is not) the bottleneck

1. **Drawing, not the network.** The simulation costs **22–24 µs** per frame, the
   outgoing broadcast + packet 01 **~10 µs**, and the transport pump is 2.5–3.4 ms
   of mostly idle wait on the frame deadline. The whole frame is dominated by
   `Screen::render` + the HD compose (`adaptive-scale.md` R7).
2. **HD doubles the frame time and halves the simulation rate.** The session is
   presentation-paced: one frame and one tick per `FRAME_INTERVAL` (60 Hz,
   `net/frame.rs`). At HD the drawing (27.9 ms) exceeds the period, so the rate
   is ~30 fps and the simulation advances ~30 ticks/s; a turn therefore takes
   about twice the wall time of 1:1. Nothing in the protocol compensates for it.
3. **1:1 has CPU headroom.** Drawing 4.8 ms + simulation/network ~0, with 8.3 ms
   spent waiting for vsync and 3.4 ms idle before the next frame deadline: about
   30 % of one core. The 1:1 default therefore sits well inside the 60 Hz budget,
   including AI ticks (the tick max is 0.3 ms).
4. **RAM is dominated by the HD layers**: ~205 MB at 1:1 versus ~360 MB at HD
   (working set, release; +150 MB per client).
5. **Packet rate is the frame rate.** The driver sends exactly one packet `01`
   per drawn frame, so the session carries **~60 packets/s per client at 1:1 and
   ~30 packets/s at HD**, plus one packet `06`/`52`/`54`/`45`/`53` per round and
   the player's order packets (a handful per turn). The network is not saturating
   anything; the 01 stream is what paces both peers.
6. **AA and bloom are not part of this path by default.** `S = 1` forces both off
   (`resolve`), and the HD runs here used `aa = off`, `bloom = off`, so the
   Canvas path had no GPU post-processing. When enabled at HD, the documented
   GPU chain costs are FXAA 0.03 ms / SMAA 0.14 ms / bloom 0.18–0.19 ms at
   `S = 4` (`profiling.md`); they are GPU-only and do not reduce the CPU drawing
   cost that limits the session. The GPU bench could not be re-run on this
   desktop (`No supported SDL_GPU backend found`), so the AA/bloom numbers are
   the documented reference-machine measurements.

## What else can move the numbers

Ranked by the measured cost:

1. **Keep the default 1:1 (done).** It removes ~23 ms of drawing per frame and
   ~150 MB of RSS and keeps the session at 60 fps / ~30 % CPU. HD stays an
   explicit choice for the visual pass.
2. **Optimize the in-session drawing path** — this is the only large lever left:
   cache the static map/terrain layer and repaint only dirty rectangles, and
   avoid recomposing the whole HD frame when nothing changed. At 1:1 drawing is
   4.8 ms; the HD compose is ~28 ms, more than the `hd_frame_bench` 18.4 ms,
   because the session adds the UI/panel/animation pass on top.
3. **Do not chase the protocol for frame rate.** Simulation (22 µs), sends
   (10 µs) and transport waits (idle) are two orders of magnitude below the
   drawing. The lockstep barriers are only relevant for turn wall time at scale
   (packet `54` grows with the unit count), not for the frame rate.
4. **Do not decouple the tick from the frame** without an owner decision: the
   one-tick-per-frame contract is the oracle's `GameManager_ProcessTick` cadence
   and the lockstep/CRC gates depend on it.
5. **Bloom/AA off by default (done)** keeps the GPU idle in a match; enabling
   them at HD adds GPU work without taking anything off the CPU-drawing critical
   path.
6. **RAM**: a 1:1 client is ~205–229 MB; an HD client ~360–397 MB. Any memory
   regression should be checked against the HD layer count (`HdStats`), not the
   protocol queues.

## Gates of the profiled matches

Both runs: 0 desyncs, 2/2 CRC rounds, 0 position mismatches between the host and
the guest (`unit-positions turn=`), the observer's End Turn button pressed in the
acting team's colour in every captured turn (6/6 in the earlier 3-round run), and
the landing/start-phase gates green. The HD run of the first series hit the
harness's *first match frame* HUD-presence gate (the panel-open animation is not
finished 0 ms after the match screen appears); the same frame is correct 250 ms
later (596 caption pixels), and the second HD run passed it, so it is a harness
timing race, not a game regression.

Logs: `qa/out/perf2-1to1/{host,join}/maxgame.log`,
`qa/out/perf2-hd/{host,join}/maxgame.log`; the `NETPROF:` lines are cumulative
and were taken at 60 s and 69–76 s of the sessions.

## Unification (2026-12-10)

Owner task: unify the SP/MP **driving layer** (`docs/analysis/sp-mp-render-audit.md`
§5, phases 1–4 and 6–7: one `session_step`, one `SessionFrame` contract, one
start-phase path, one game-over path, an explicit palette clock policy and a
compile-time boundary lock) and measure the effect **through the log only**:
`MAX_NET_PROFILE=1` → `NETPROF:`, no OpenTelemetry (the telemetry feature stays
off; no exporter, no sampler thread, no `--debug-trace`).

Method: one release binary (`maxgame.exe`, Rust 1.94.0, Windows x86_64) of the
code before and after the driving-layer unification, the same data
(`origins/max-original`), the same scripts, one run each:

| Run | Script | Setup |
|---|---|---|
| local 1:1 | `build/unif-perf-sp.ps1 -Scale 1 -Seconds 25` | one client, SP vs one computer, 25 s in the player's turn |
| local HD | `build/unif-perf-sp.ps1 -Scale 2 -Seconds 25` | the same at `--resolution 1280x960` (`S = 2`) |
| network 1:1 | `cicd/scripts/net-ui.ps1 -Turns 2 -FpsStats` | two clients, 2 Turn Based rounds |
| network HD | `cicd/scripts/net-ui.ps1 -Turns 2 -FpsStats -Hd` | the same at `S = 2` |

The reported line is the final cumulative `NETPROF:` of each client. `frames`
counts drawn frames (`note_frame`), `frame_avg` is the wall period, `work_avg =
tick + render + send`, `render` includes `present`, `cpu_avg` is the process CPU
over the counted frames, `ram` is the process RSS at the summary. The local run
writes the same line as the network session (`mode=local`); the phase layout is
the one of the drivers, not of the session type.

### Results — before → after

Local single-player (the whole process window, menus included):

| Metric | 1:1 before | 1:1 after | HD before | HD after |
|---|---:|---:|---:|---:|
| fps | 60.0 | 60.0 | 48.2 | 48.0 |
| frame wall period | 16.68 ms | 16.67 ms | 20.74 ms | 20.83 ms |
| measured work/frame | 16.62 ms | 16.63 ms | 20.70 ms | 20.80 ms |
| simulation tick phase | 33 µs | 57 µs¹ | 59 µs | 54 µs¹ |
| render + present | 16.58 ms | 16.57 ms | 20.65 ms | 20.74 ms |
| — of which present | 13.02 ms | 12.77 ms | 2.67 ms | 2.61 ms |
| CPU, % of one core | 34.0 % | 34.3 % | 98.4 % | 98.5 % |
| RSS avg / peak, MB | 155 / 208 | 155 / 207 | 317 / 359 | 317 / 360 |

¹ The tick phase now times **one frame's tick plan** (1–4 fixed steps) instead of
one `local_update` call, so its average per sample is not a per-tick figure any
more; the total work per frame (`work_avg`) is the comparable number and it did
not move.

Network, host and guest of the same two-client match:

| Metric | 1:1 host | 1:1 guest | HD host | HD guest |
|---|---:|---:|---:|---:|
| fps before → after | 54.5 → 54.5 | 53.7 → 53.6 | 31.0 → 31.1 | 32.7 → 32.8 |
| frame wall period | 18.36 → 18.36 ms | 18.62 → 18.66 ms | 32.28 → 32.11 ms | 30.59 → 30.51 ms |
| measured work/frame | 14.18 → 14.07 ms | 14.56 → 14.17 ms | 26.72 → 26.54 ms | 25.27 → 25.20 ms |
| pump | 2.07 → 2.17 ms | 2.03 → 2.42 ms | 1.77 → 1.78 ms | 1.81 → 1.81 ms |
| simulation tick | 18.7 → 17.0 µs | 17.2 → 20.7 µs | 22.8 → 22.4 µs | 22.9 → 22.7 µs |
| render + present | 14.15 → 14.05 ms | 14.53 → 14.14 ms | 26.69 → 26.51 ms | 25.23 → 25.17 ms |
| — of which present | 9.48 → 9.32 ms | 10.33 → 9.92 ms | 2.32 → 2.31 ms | 2.45 → 2.44 ms |
| send (orders + 01) | 8.0 → 7.5 µs | 8.3 → 9.4 µs | 8.8 → 9.0 µs | 9.1 → 9.4 µs |
| CPU, % of one core | 37.6 → 38.1 % | 34.9 → 35.8 % | 88.1 → 87.4 % | 86.9 → 87.8 % |
| RSS avg / peak, MB | 244 / 245 | 251 / 252 | 407 / 416 | 414 / 424 |

The 1:1 network rate here is ~54 fps rather than the 60.0 fps of the earlier
series: both clients, the capture of both windows and the desktop share the same
machine during these runs. The before and after runs were made the same way, one
after the other, so the comparison is valid; the absolute figures of this table
are not a replacement for the 60 fps reference above.

### What the unification changed (and what it did not)

The driving-layer phases change **who owns the frame and the loop**, not the work
inside a frame:

* the local match runs the one `session_step` (the frame carries its fixed-step
  plan) instead of a loop of `App::local_update`; the simulation, the drawing
  and the presented pixels are the same;
* the network sink is a `SessionFrame`, the local menu frame is a `SessionFrame`,
  and a headless run is `Option<&mut dyn SessionFrame<D>>` — one contract, no
  `FrameSink`/`SinkFrame` bridge;
* the start phases draw through `pregame::draw_stage` and take input through
  `pregame::apply_input` for both drivers (the network keeps its packet-12 wait
  overlay);
* the result screen paints `winloss::ResultRecord` through `Screen::GameOver`
  for both drivers (one `draw_result`);
* the palette clock is an explicit `PaletteClockPolicy::{Frame,Turn}` set once
  per session, and the presentation/business-logic boundary is locked by
  `tests/render_boundary.rs` and `cicd/scripts/check_render_boundary.py`.

The measured cost of a frame is therefore unchanged: the differences above are
run-to-run noise (fps of the shared-desktop network runs, a few MB of RSS, a
handful of µs of tick/send). The frame gates agree: the start-phase and result
screens are **byte-identical** to the golden bank (`mobilize.png`, `landing.png`,
`winloss.png` — 0 pixels of drift in the visual-screens run), the local/network
scenarios pass with 0 desyncs and 2/2 CRC rounds, and no phase changed the
snapshot/CRC path.

Logs: `build/unif-perf/base-*` and `build/unif-perf/after-*` (local, with
`maxgame.log`), `qa/out/unif-base-net-*` and `qa/out/unif-after-net-*` (network,
`{host,join}/maxgame.log`).
