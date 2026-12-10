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
