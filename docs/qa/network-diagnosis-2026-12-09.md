# Network playtest diagnosis — two clients, 2026-12-09

- **Role:** Developer (DeepSeek v4 Flash), diagnosis only — no gameplay fix was applied.
- **HEAD:** `9cf9762c` — `fix(network): align the lockstep positions and the observer's End Turn` (2026-12-09).
- **Diagnostic build:** `maxgame.exe`, release, `--features telemetry`, plus a local
  env-gated `diag` instrumentation (frame stages, same-turn frame/scene dump, cursor
  probe). The instrumentation is observation only and is not part of the product
  build; the exact patch is `build/net-diag/diagnosis-instrumentation.patch`.
- **Harness:** `build/net-ui.ps1` (two real windows, host + guest), extended with
  `-DiagDir`, `-DiagTurn`, `-SettleFrames`, `-Camera`, `-Survey`, `-KeepSelection`,
  `-Hd`, `-Aa`, `-Bloom`, `-FpsStats`, `-Telemetry`, `-RunTag`,
  `-SkipGuestPlay`, `-SkipHostPlay`.
- **Scope:** a live two-client match over the real P2P host/join path, the 1:1 and
  HD presentation paths, per-stage frame timing, per-process CPU/RAM, packet counts,
  same-turn pixel diffs of both 1:1 frames, sprite/marker geometry, and the window
  cursor state.

## 1. Executive summary

**The simulation did not desync in the two-turn runs measured here: every closed
turn passed CRC 45, every `unit-positions` line matched, and all 14 unit
cells/pixels were equal on the two clients. The defects found by this diagnosis are
in presentation and in the cursor path. A longer live match did desync at turn 20;
see §1.1 for the command-ordering cause and its fix.**

| ID | Finding | Severity | Evidence |
|---|---|---|---|
| **NET-DIAG-01** | The match window never changes the OS cursor: it stays `HANDPTR` (index 1) for the whole session while the game state asks for `FRND_PTR`/`UNIT_GO`/`UNIT_NGO`. 58/66 host and 50/67 guest cursor samples disagree with the computed cursor. | **High** (visible, every session) | §6, `qa/out/net-diag/run7-cursor1x/diag/*-cursor.csv` |
| **NET-DIAG-02** | Resource markers are drawn at **half the original size** at 1:1: `GOLDMK*`/`FUELMK*`/`RAWMSK*` are 62×62 in `MAX.RES` but 31×31 on screen; empty `RAWMSK0` is 38×38 → 19×19. At HD the same cap draws 31×31 in a 128 px cell (quarter cell). | **High** (owner-reported “small sprites”) | §5, scene JSON |
| **NET-DIAG-03** | HD runs at ~22 fps, not because rendering alone is slow: the HD frame costs 27.6 ms, then the frame clock adds a full 16.7 ms period after the overrun, so the period is 45.6 ms. Removing the extra period would give ~36 fps at the same render cost. | **High** (owner-reported “lag”) | §3, `net/frame.rs:47-52` |
| **NET-DIAG-04** | The two clients do not share a presentation clock. Palette cycles (water, mine drill/beacon) advance by local frame time; at the same turn the same water view differs on 96 % of map pixels, and the same mine differs on ~190 px. | **High** (visible “render differs”) | §4 |
| **NET-DIAG-05** | The first frame of a turn is rendered from different local simulation states: the host has ticked more than the guest, the guest’s `54` state has no `angle`/`image_index`, and the game’s CRC 45 deliberately hashes neither `orders`/`state` nor `angle`. Three host units therefore show different sprite frames/angles at the same turn (6,124 map px). After 60 frames the geometry converges; the palette phase does not. | **Medium–High** (transient at every turn boundary; latent desync risk) | §4, §7 |
| **NET-DIAG-06** | The minimap differs between the clients (12,480 panel px) and the observer’s End Turn button is painted in the acting team’s colour. Both are **expected**: own-team minimap, observer gate. | Info | §4.5 |
| **NET-DIAG-07** | AA/bloom cost could not be measured on this host: `SDL3 GPU (device): No supported SDL_GPU backend found`, so `--aa fxaa --bloom on` fell back to Canvas with both off; `gpu_frame_duration_seconds` has no series. | Info / limitation | §3.5 |

### 1.1 Update — the live turn-20 desync

A longer live match (20 turns, two windows, real move orders) desynced at the
packet-45 barrier of turn 20: `own crc45 0x960B` vs `peer 0xB84D`, with units
15/16/17 missing on the guest (`desync-turn20.txt`). The two-turn runs above were
too short to reach the condition.

**Root cause.** The guest pressed End Turn first and waited at the 52 barrier
while the host kept playing. The host confirmed a construction site; its `08/P4`
build order raises the site's cones/tape/slab synchronously in
`apply_packet_08` (`max_core/src/events/packets_order.rs:140-157`). The guest
received the order after its own play phase had ended and only queued it for the
next tick (`GameUniverse::submit_remote`,
`max_core/src/universe/universe_lifecycle.rs:288-293`), so its 54/45 state had
three units fewer. Packet 54 updates existing units only (`apply_unit_state`
returns `UnknownUnit` for a missing unit), and CRC 45 hashed different unit
lists.

**Fix.** `App::barrier_sync`/`App::barrier_crc`
(`max_app/src/net/barrier.rs:29-58`) drain the receive-order queue before the
54/45 pair: every command the peer sent before its 52 is applied on both clients
before the state is synchronized and hashed. Regression:
`max_app::net::tests::order_received_after_the_own_turn_ends_reaches_the_state_sync_and_crc`
(three site units missing when the flush is removed).

The 1:1 path itself is healthy at 60 fps: frame median 16.66 ms, p99 16.74 ms,
simulation tick 0.11 ms, and the largest stage is `present` (7.60 ms), not a
busy-wait. The lag appears on the HD/adaptive-large-window path, where the frame
clock penalty applies.

## 2. Method and artifacts

### 2.1 What was measured

- **Frame stages** (per drawn frame, CSV): `net_wait`, `input`, `order`, `tick`,
  `render_1x1`, `render_hd`, `present`, `net_send`, `frame_gap`, `sleep`.
  A frame row is written by the session sink; `net_wait` is the tokio wait until
  the frame deadline (not a CPU spin).
- **Same-turn frames**: both clients forced to the same camera cell
  (`MAXBRH_DIAG_CAMERA`), fog off (`--no-fow`), SURVEY on with the `MAXSURVEY`
  presentation cheat, selection cleared. The dump happens on a chosen turn after
  a chosen number of settled frames; both clients write the exact `RgbaBuffer`
  the window presented (PPM) plus a scene JSON.
- **Scene facts**: unit id/team/type/grid/simulation pixel/visual anchor, the
  actual sprite frame rectangle (body and turret), resource-marker source size,
  drawn size, hotspot and rectangle, HUD selection, and the computed vs actual
  cursor.
- **Process CPU/RAM**: an external 1 Hz `Get-Process` sampler for the 1:1 run
  (the OTLP guest series was intermittent); OTLP for the HD run.
- **Packets**: `net_packets_total`/`net_bytes_total` from the telemetry build,
  split per client by a unique `service.instance.id` (`host-<run>`, `join-<run>`).

### 2.2 Runs

| Run | Purpose | Presentation | Key setting |
|---|---|---|---|
| `run1` | static turn 0 baseline | 1:1 | camera (21,21), `--no-fow`, SURVEY, settle 100 |
| `run2` | turn 2 after a real move order | 1:1 | camera (21,21), settle 0 |
| `run3` | water palette view, no orders | 1:1 | camera (58,2), settle 60 |
| `run4` | gold/fuel/raw marker sizes | 1:1 | camera `gold`, settle 60 |
| `run7-cursor1x` | cursor table + 1:1 perf + telemetry | 1:1 | no dump, 2 turns |
| `run8-hd2x` | HD perf + telemetry | HD 2×, `--aa fxaa --bloom on` | 2 turns |
| `run9-sync60` | settled turn-2 state | 1:1 | camera (21,21), settle 60, no orders |
| `run11-sample1x` | external CPU/RAM sampler | 1:1 | 1 turn |

Artifacts (not tracked): `qa/out/net-diag/<run>/` (frames, scene JSON, frame CSV,
cursor CSV, `run.log`, per-client logs), analysis scripts under
`build/net-diag/`, and the run logs `build/net-diag-run*.log`.

The build command was:

```powershell
cd game-client
cargo build --release -p max_app --features telemetry
```

The diagnostic patch must be applied first; without it `MAXBRH_DIAG_*` is ignored
and the run still plays normally. The patch adds only the env-gated `diag` module
and its call sites — it does not change gameplay. The matching harness version is
saved as `build/net-diag/net-ui-diag.ps1`; `build/net-ui.ps1` itself is a local,
git-ignored file, so the patch deliberately does not depend on it.

## 3. Performance

### 3.1 Frame-stage breakdown — 1:1 (run 7, host, 6,426 play frames)

| Stage | Median | p90 | p99 | Max |
|---|---:|---:|---:|---:|
| **Frame total** | **16.66 ms** | **16.68 ms** | **16.74 ms** | 35.13 ms |
| `net_wait` (deadline sleep incl. packet apply) | 4.06 | 6.27 | 9.63 | 23.38 |
| `input` | 0.03 | 0.04 | 0.13 | 6.08 |
| `order` | 0.00 | 0.00 | 0.00 | 0.04 |
| `tick` (`GameState::tick`) | 0.11 | 0.17 | 0.24 | 0.47 |
| `render_1x1` | 4.61 | 5.16 | 8.10 | 13.01 |
| `render_hd` | 0.00 | 0.00 | 0.00 | 0.02 |
| `present` (Canvas upload/blit/present) | 7.60 | 9.23 | 11.79 | 12.10 |
| `net_send` (orders + packet 01) | 0.04 | 0.06 | 0.08 | 1.86 |

Frame work (total minus `net_wait`) is **12.6 ms**, so the 60 Hz budget fits.
Measured active rate: **60.1 fps** (6,451 frames / 107.4 s of traced match).
The simulation is negligible (0.11 ms/tick, 0.13 ms mean); there is **no
busy-wait**: `net_wait` is a timer wait and the process uses ~38 % of one core
(§3.3).

The largest stage is `present`, not the map render. At 1:1 this is the SDL Canvas
upload + `SDL_RenderPresent`; part of the 7.6 ms can be compositor/vsync waiting,
not CPU work (the 38 % CPU per client is consistent with ~6 ms CPU per 16.7 ms
frame).

### 3.2 Frame-stage breakdown — HD 2× (run 8, host, 2,405 play frames)

| Stage | Median | p90 | p99 | Max |
|---|---:|---:|---:|---:|
| **Frame total** | **45.63 ms** | **50.30 ms** | **58.45 ms** | 76.74 ms |
| `net_wait` | 17.99 | 18.88 | 19.39 | 19.75 |
| `tick` | 0.13 | 0.19 | 0.31 | 5.91 |
| `render_1x1` | 4.64 | 5.40 | 8.08 | 9.27 |
| `render_hd` | **20.56** | **24.43** | **30.79** | 45.18 |
| `present` | 1.68 | 3.26 | 5.11 | 16.79 |
| `net_send` | 0.04 | 0.06 | 0.09 | 0.16 |

Frame work is **27.6 ms**, but the measured rate is **22.1 fps**
(2,424 frames / 109.7 s). At 27.6 ms of work the expected rate without an extra
wait is **36.2 fps**. The 18 ms `net_wait` is the culprit: after a frame that
overran the 16.7 ms deadline, `FrameClock::advance` sets the next deadline to
`now + period` instead of `now` (`game-client/crates/max_app/src/net/frame.rs:47-52`):

```rust
let next = self.deadline + self.period;
self.deadline = if next > now { next } else { now + self.period };
```

For a frame longer than the period this adds a full period of sleep after the
late frame, so the period becomes `work + period`. The same pattern exists in
the menu-loop `FramePacer` (`game-client/crates/max_app/src/presentation.rs:300-304`).
At 1:1 the work is below the period, so the branch is not taken and the cadence
stays 60 Hz; the defect only surfaces when a frame is late — exactly the HD path.

The HD `render_hd` cost (20.6 ms median) is the software 1280×960 frame build;
`present` is small because this host runs the Canvas fallback and one of the two
overlapping HD windows is partly occluded. The owner-reported “lag” is therefore
a combination of (a) the software HD build and (b) the late-frame penalty that
halves the rate rather than merely missing the 60 Hz target.

### 3.3 CPU and RAM per client

| Path | Client | CPU over run | RSS median / max | Private max |
|---|---|---:|---:|---:|
| 1:1 (external sampler, run 11) | host | **37.9 %** of one core | 219.2 / 220.7 MiB | 236.1 MiB |
| 1:1 (external sampler, run 11) | guest | **38.9 %** of one core | 226.3 / 227.5 MiB | 242.6 MiB |
| HD 2× (OTLP, run 8) | host | **63.7 %** of one core | 384.7 MiB | — (virtual 407.8) |
| HD 2× (OTLP, run 8) | guest | **61.5 %** of one core | 395.5 MiB | — (virtual 418.3) |

The 1:1 sampler span was 106.5 s; the HD span was 137.4 s. With telemetry enabled
the 1:1 host measured 41.2 % instead of 37.9 % (the OTLP exporter and 1 Hz
sampler add ~3 pp). Two 1:1 clients use ~77 % of one core; two HD clients use
~125 %, i.e. more than one core on the test machine.

### 3.4 Network traffic

| Path | Client | rx packets | tx packets | rx / tx rate | Bytes |
|---|---|---:|---:|---:|---:|
| 1:1 (run 7, 132 s) | host | 6,435 | 6,519 | 48.8 / 49.5 per s | 27,156 / 34,542 |
| HD 2× (run 8, 137 s) | host | 2,360 | 2,527 | 17.2 / 18.4 per s | 10,864 / 18,744 |
| HD 2× (run 8, 137 s) | guest | 2,525 | 2,359 | 18.4 / 17.2 per s | 18,738 / 10,848 |

The traffic is ~1 packet per drawn frame in each direction — the per-frame packet
01 (`send_frame_barrier`) dominates. At 22 fps that is ~18/s, at 60 fps ~49/s.
No packet flood, retransmit storm, or barrier timeout appeared in the logs.

### 3.5 AA/bloom: not measured on this host

The HD run requested `--aa fxaa --bloom on`; the client logged:

```text
SDL: GPU-путь презентации недоступен (SDL3 GPU (device): No supported SDL_GPU
backend found!) — сглаживание/свечение переключено на off, кадр выводится через
Canvas
```

`gpu_frame_duration_seconds` has no series for the run (no GPU passes ran), and
the presentation spent only 1.7 ms in `present`. AA/bloom cost therefore remains
unmeasured. At 1:1 both are forced off by design (`ui_loop.rs:105-122`), so the
only measurable AA/bloom path on this machine is unavailable. A GPU-capable host
must repeat run 8 and read the `gpu_frame_duration_seconds` stages
`present/upload/fxaa/bloom/blit`.

## 4. Synchronous rendering at the same turn

### 4.1 What “the same tick” means here

The two clients do **not** share a local simulation tick. Each client runs its
own `App::ticks()` counter; a client that is waiting at a barrier does not tick,
and the two players’ turns have different wall-clock lengths. Same-turn dumps
therefore have different tick numbers. The comparison below is by **turn** (the
lockstep unit) with the state already synchronized by packet 54/45. The tick gap
is reported in §4.6 because it is itself part of the render divergence.

### 4.2 Pixel diffs

Both frames are 640×480; the map area is `MAIN_MAP` = (180,18) 448×448; the panel
is the left 180 px. “Changed” counts any RGB difference.

| Run | Capture | Changed / total | Map area | Panel | Dominant cause |
|---|---|---:|---:|---:|---|
| run 1 | turn 0, settle 100 | 12,480 / 307,200 (4.06 %) | **0** | 12,480 | minimap only |
| run 2 | turn 2, settle 0, real moves | 18,599 (6.05 %) | **6,124** | 12,475 | units 5/6/7 sprite frames |
| run 9 | turn 2, settle 60, no orders | 12,671 (4.12 %) | **191** | 12,480 | mine palette + 3 px minimap |
| run 3 | turn 2, water view, settle 60 | 205,360 (66.8 %) | **192,893** | 12,467 | water palette phase |
| run 4 | turn 2, gold view, settle 60 | 201,967 (65.7 %) | **189,500** | 12,467 | water palette phase |

The whole minimap rectangle (15,356)–(126,467) is the panel component in every
run (12,467–12,480 px); the rest of the HUD is identical in the clean captures.

### 4.3 The turn-2 divergence (run 2, settle 0)

All 14 units had identical `grid` **and** simulation `pixel` on both clients:
the position parity is real. The diffs are sprite frames and angles:

| Unit | Type | Grid / pixel (both) | Host state / angle | Guest state / angle | Host sprite frame → rect | Guest sprite frame → rect | Diff |
|---|---|---|---|---|---|---:|---:|
| 5 | Constructor | (22,21) / (1440,1376) | `Move/Init`, angle 3 | `Move/NewOrder`, angle 0 | idx 3, 54×54 → (439,213) | idx 0, 26×61 → (455,212) | 1,926 px |
| 6 | Engineer | (18,19) / (1184,1248) | `Await`, angle 6 | `Await`, angle 0 | idx 6, 49×29 → (187,99) | idx 0, 28×52 → (197,88) | 2,268 px |
| 7 | Surveyor | (19,19) / (1248,1248) | `Await`, angle 6 | `Await`, angle 0 | idx 6, 51×39 → (251,96) | idx 0, 39×51 → (255,89) | 423 px |

The remaining 11 units, all 49 resource markers, the terrain and the HUD
(except the minimap) were identical. The three diff blobs match these sprite
rectangles; no other map pixels changed.

The host had ticked 7,267 times, the guest 4,112 (gap 3,155) at the capture. The
host’s order-state transition (`Move/NewOrder` → `Move/Init`) and the idle
angles had advanced on the host; the guest still showed the synced pre-tick
state. After 60 settled frames without orders (run 9), the **geometry and state
converge**: all sprite records are byte-identical, and the only map diff is 191
px on the mine’s palette/drill indicator (plus 3 px on the minimap). This
separates a transient turn-boundary divergence from a persistent one.

### 4.4 Palette phase is persistent (run 3 / run 4)

The water view is the strongest evidence. The two frames show the same tiles,
the same 49 marker cells, the same marker rectangles and the same HUD, but the
whole water surface has a different palette phase: **192,893 of 200,704 map
pixels differ** in run 3 (96.1 %) and 189,500 in run 4 (94.4 %). The marker
records in the two scene JSONs are equal (`marker cell set equal: true`, no
drawn-size difference), so this is colour, not geometry.

The same effect appears on a smaller scale on the mine in run 9: identical
sprite rectangles, but 191 px differ on the mine body (the palette-driven drill
indicator/beacon).

The mechanism is `App::update_color_cycles` (`anim.rs:278-297`), called from
`update_visual_units` (`visuals.rs:241`) with the **local frame dt**. The
terrain is drawn with `terrain_palette()` (a rotated `.WRL` palette,
`anim.rs:252-266`), and units use the rotated system palette. The phase is a
function of how many frames each client has drawn, not of the simulation turn.

### 4.5 Expected differences, not defects

- **Minimap**: each player’s minimap draws that player’s own units/vision and
  team marker; 12,480 panel px is exactly the 112×112 minimap rectangle. This is
  the only panel difference in the clean captures.
- **End Turn button**: the observer’s button is painted in the acting team’s
  colour (the 149 px RED caption in the script’s checks). This is the intended
  observer gate of the previous fix.

### 4.6 Tick counts, packet 54 and CRC coverage

| Run | Host tick | Guest tick | Gap | Turn cells | CRC 45 |
|---|---:|---:|---:|---|---|
| run 1 (turn 0) | 92 | 98 | 6 | equal | pass |
| run 2 (turn 2, settle 0) | 7,267 | 4,112 | 3,155 | equal, 0 mismatches | pass, 0 desync |
| run 3 (turn 2, no orders) | 705 | 475 | 230 | equal | pass, 0 desync |
| run 9 (turn 2, no orders) | 704 | 476 | 228 | equal | pass, 0 desync |

The gap exists even with no orders (228 ticks): the host starts its loop first
and the two clients tick whenever they are the playing side, not on a shared
clock. A 3,155-tick gap in normal play is simply the difference between the two
players’ turn lengths.

Packet 54 (`UnitStatePacket`, `max_types/src/events.rs:24-85`) carries orders,
state, prior orders/state, parent/enemy, hits/speed/shots/storage/ammo, grid and
economy — but **no `angle`, `image_index` or `turret_angle`**.
`apply_unit_state` (`max_core/src/events/packets_state.rs:14-100`) writes the
synced fields and relocates the pixel with the grid, but leaves `unit.angle`
untouched. The receiver’s first frame of a turn therefore uses its pre-turn
angle and image index until its next tick recomputes them.

CRC 45 (`max_core/src/crc.rs:129-199`) hashes team, type, id, grid, hits,
speed, shots, storage and ammo only. It intentionally does **not** hash
`orders`, `state` or `angle` (the oracle CRC has the same field list). A client
pair can therefore disagree on order state and facing while the CRC says “no
desync” — which is exactly what run 2 shows. The game is not broken in the
oracle-CRC sense, but the render and any angle-dependent behaviour are not
covered by that gate.

## 5. Resource markers — the “small sprites”

**Unit sprites are not affected.** At zoom 64 the unit renderer uses `zoom/64`
and draws the source frame at full size (the scene dump shows 127×127 for the
mining station, 63×63 for the slabs, 54×54 for the constructor, and so on).
The size defect is specific to the **map resource markers**. In normal play the
markers appear for surveyed cells when the panel SURVEY button is on or a
surveyor is selected (`draw_resource_icons`); the diagnosis forced SURVEY and
`MAXSURVEY` to make both teams’ markers comparable, which changes *which* cells
show a marker, not the marker size.

### 5.1 Measured on the map (run 4, turn 2, camera on a gold deposit)

The scene JSON records the actual marker image and the rectangle the renderer
blitted:

| Marker | Cell | Source size | Drawn size | Scale | Hotspot | Expected at zoom 64 | Ratio |
|---|---|---:|---:|---:|---:|---:|---:|
| `GOLDMK1` | (57,4) | 62×62 | **31×31** | 32/64 | (16,16) | 62×62 | 0.50 |
| `GOLDMK2` | (57,6) | 62×62 | **31×31** | 32/64 | (16,16) | 62×62 | 0.50 |
| `FUELMK3` | (57,3) | 62×62 | **31×31** | 32/64 | (16,16) | 62×62 | 0.50 |
| `RAWMSK5` | (56,4) | 62×62 | **31×31** | 32/64 | (16,16) | 62×62 | 0.50 |
| `RAWMSK0` (empty surveyed) | (18,18) | 38×38 | **19×19** | 32/64 | (10,10) | 38×38 | 0.50 |

Both clients produced identical marker rectangles; this is not a per-client
divergence. The source sizes are pinned by the asset test
(`max_assets/src/markers_tests.rs`): large markers 62×62 with hotspot (31,31),
empty `*MK0` 38×38, small `SM*MK` 14×16 with hotspot (7,8).

### 5.2 The scale rule is wrong above zoom 32

The oracle (`origins/max-cpp-port/src/survey.cpp:52-66`) loads the 62×62 image
and rescales it **only when `Gfx_ZoomLevel != 64`**, by `Gfx_MapScalingFactor`.
At 1:1 (zoom 64) the original blits the full 62×62. The port
(`max_render/src/map_render.rs:400-411`) caps the scale factor at 32:

```rust
let (image, num, den) = if zoom > 16 {
    (markers.big(kind, amount), zoom.min(32), 64)
} else {
    (markers.small(kind, amount), zoom, 16)
};
```

Since `blit_marker` computes `width = image.width * num / den`, a 62×62 marker
is drawn at:

| Camera zoom | Cell px | Port num/den | Port size | Original size | Port / original |
|---:|---:|---:|---:|---:|---:|
| 32 | 32 | 32/64 | 31×31 | 31×31 | 1.00 |
| 64 | 64 | 32/64 | **31×31** | **62×62** | **0.50** |
| 128 (HD 2×) | 128 | 32/64 | **31×31** | **124×124** | **0.25** |

At HD the markers are therefore a quarter of the original relative size (31 px
in a 128 px cell), which reads as “tiny icons” even on a large screen. The cap
comment says it was an owner request to stop the 62×62 counter filling the whole
1:1 cell; the measurement shows it overshot: the original 1:1 marker is 62 px in
a 64 px cell, and the port draws 31 px.

The empty `RAWMSK0` follows the same rule (38 → 19 at 1:1, 38 → 9.5 at HD),
which is why surveyed-but-empty cells show small circles.

## 6. Cursors

### 6.1 Live cursor states (run 7, both clients, two turns)

The diagnostic computes the cursor the game state asks for
(`Friend`/`UnitGo`/`UnitNoGo`/`Hand`) and records the index the presentation
actually set on the window (`actual_index`). The actual value is **1
(`HANDPTR`) in every sample**:

| Computed cursor | Index | Host rows | Guest rows | Actual index observed | Computed ≠ actual |
|---|---:|---:|---:|---:|---:|
| `Hand` | 1 | 8 | 17 | 1 | 0 |
| `Friend` (`FRND_PTR`) | 17 | 38 | 16 | 1 | 54 |
| `UnitGo` (`UNIT_GO`) | 20 | 4 | 16 | 1 | 20 |
| `UnitNoGo` (`UNIT_NGO`) | 21 | 16 | 18 | 1 | 34 |
| `Enemy` / `FarTarget` | 18/19 | 0 | 0 | — | — |
| **Total** | | **66** | **67** | | **58 / 50** |

The host trace shows the full sequence over a selected unit: `Friend` over own
units, `UnitNoGo` over blocked cells, `UnitGo` over a passable cell, `Hand` over
the End Turn button. The guest trace shows the same classes over its own base.
The actual window cursor never leaves `HANDPTR`: it is the cursor the menu loop
set before the match, and nothing changes it during the session.

**Attack cursors were not exercised.** The two start bases are ~70 cells apart,
and the two-turn script never brings a selected armed unit adjacent to a visible
enemy. The code path exists (`cursor/mode.rs:371-453`, `military_cursor` →
`Enemy`/`FarTarget`), but no live sample exists. Because the session never calls
`set_cursor_rgba` at all, the actual cursor would also stay `HANDPTR` for an
attack.

### 6.2 Why the cursor is not updated

1. **No call site in the session.** `update_window_cursor`
   (`max_app/src/session_ops.rs:245-325`) is called only from the menu loop
   (`max_app/src/ui_loop.rs:614`). `UiSessionSink::poll_input`/`render`
   (`max_app/src/sinks.rs:106-245`) never calls it; its `ScreenView` passes
   `mouse: None`.
2. **The cursor API is monomorphic to the local dispatcher.**
   `update_window_cursor` takes `&App` (the default `App<LocalDispatcher>`), and
   `session_cursor` is declared as `&crate::App`
   (`max_app/src/cursor/window.rs:419`). A `UiSessionSink` holds
   `App<NetworkDispatcher>`, so it cannot call these functions without
   generalizing the cursor API to `App<D: Dispatcher>` (as `window_cursor`
   already is).
3. **The session has no mouse source.** `note_mouse_move` only updates the
   scroll pointer (`max_app/src/input.rs:9-14`); `HudState::mouse_position` is
   written only by the build menu. The network sink does not keep a mouse
   position of its own. The diagnostic added a sink-local `mouse` field to
   produce the table above.

The result is the owner-visible “cursors mixed up”: the hand pointer is shown
over units and map cells where the original shows the friend/unit-go/no-go
pointer.

## 7. Root hypotheses

| ID | Hypothesis | Evidence | Confidence | Owner |
|---|---|---|---|---|
| **H1** | The network session never sets the window cursor; the API is typed to the local dispatcher and the sink has no mouse tracking. | §6; `sinks.rs`, `session_ops.rs:245-269`, `cursor/window.rs:419` | **High** | Developer |
| **H2** | The `zoom.min(32)` cap in `render_resource_icons_into` ignores the oracle’s `zoom/64` rule; 1:1 markers are half size, HD markers a quarter. | §5; `map_render.rs:400-411`; `survey.cpp:52-66` | **High** | Developer |
| **H3** | `FrameClock::advance` schedules a late frame at `now + period`; the HD frame (27.6 ms work) then costs 45.6 ms (22 fps) instead of 27.6 ms (36 fps). | §3.2; `net/frame.rs:47-52` | **High** | Developer |
| **H4** | Palette cycles and unit frame animations run on the local frame clock, not on the simulation turn; the clients’ frame counts differ, so the same scene has different water/mine colours and animation phases. | §4.4; `anim.rs:252-297`, `visuals.rs:241` | **High** | Developer (design question for Architect/Analyst) |
| **H5** | The receiver renders the first frame of a turn from a stale `angle`/`image_index`: packet 54 does not carry them and CRC 45 does not cover them; the host has advanced one or more ticks. Geometry converges after the receiver ticks, the turn-boundary flash does not. | §4.3, §4.6; `packets_state.rs:14-100`, `crc.rs:129-199` | **High** for the transient; **Medium** for a persistent angle risk | Developer + Analyst |
| **H6** | The minimap and the observer End Turn colour are intended per-player presentation, not sync defects. | §4.5 | **High** | — |
| **H7** | The per-client telemetry series reuse the same `instance` across runs and the guest’s OTLP series can stall; CPU/RAM for 1:1 had to be sampled externally. This is tooling, not game behaviour. | §3.3 | **High** | SRE |

## 8. What to fix, by priority

### P0 — user-visible and cheap to verify

1. **Cursor (H1).** Generalize the cursor entry points to `App<D: Dispatcher>`
   (`session_cursor`, `cursor_grid`, `attack_power_under_cursor`, and the
   non-generic helpers they call), keep a mouse position in `UiSessionSink`,
   call `update_window_cursor` once per session frame, and cover
   Hand/Friend/UnitGo/UnitNoGo plus an attack case in a two-client test.
   *Acceptance:* `actual_index == computed_index` for every sampled state; the
   cursor changes as the mouse crosses own units, blocked cells and passable
   cells on both clients.

2. **Marker scale (H2).** Replace the `zoom.min(32)` cap with the oracle rule
   `zoom/64` for the large set (and keep `zoom/16` for the small set). Do not
   change the marker family or the zoom threshold.
   *Acceptance:* at zoom 64 `GOLDMK*`/`FUELMK*`/`RAWMSK*` are 62×62, `RAWMSK0`
   38×38; at 32 they are 31×31/19×19; at 128 they are 124×124/76×76. Add a
   geometry test against the oracle formula.

3. **Late-frame pacing (H3).** When the next deadline is already in the past,
   start the next frame immediately (`deadline = now`) instead of `now +
   period`; apply the same correction to `FramePacer` and add a synthetic-clock
   test for a frame longer than the period. If HD still misses 60 fps after
   this, profile `render_hd` (20.6 ms) separately.
   *Acceptance:* HD frame total median follows `work` (≈28 ms, ≥35 fps) instead
   of `work + period`; 1:1 stays at 60 fps.

### P1 — visible divergence without a state desync

4. **Presentation clock (H4).** Drive palette cycles and unit frame animation
   from a deterministic turn/tick phase shared by the clients (or freeze them
   during barrier waits and advance on simulation ticks only). The water view
   should be colour-identical at the same turn; the mine indicator should not
   differ.
   *Acceptance:* run 3/4 become map-area-identical (0 px) at the same turn;
   run 9’s residual 191 px on the mine drop to 0.

5. **Turn-boundary state (H5).** Decide with the Analyst whether packet 54 must
   carry `angle`/`image_index`/`turret_angle`, or whether the receiver must
   recompute them from the synced order/path before the first frame. Do not add
   fields to the oracle CRC; if a stronger diagnostic gate is wanted, use the
   replay digest (`state_digest`), which includes paths/angles, as a QA-only
   check.
   *Acceptance:* the first frame of every turn has identical sprite frames and
   angles on both clients; a QA gate compares the replay digest of both clients
   at each turn close.

### P2 — tooling and clarity

6. **Telemetry instance tags (H7).** Keep the unique `host-<run>`/`join-<run>`
   `service.instance.id` in the harness; the reused `host`/`join` labels make
   counter deltas invalid across runs.
7. **Document the expected differences** (minimap, observer End Turn colour) in
   the QA playtest notes so they are not reported as desyncs.

## 9. Limitations

- **No GPU backend on the test host**: `--aa fxaa --bloom on` fell back to
  Canvas with both off; AA/bloom cost and `gpu_frame_duration_seconds` are
  unavailable. The HD numbers are the software HD frame + Canvas path.
- **Two HD windows overlap** on the desktop; one window is partly occluded, so
  the HD `present` figure is a lower bound and the HD captures are not used for
  pixel diffs.
- **No attack cursor sample**: the two-turn start positions never bring an armed
  unit adjacent to a visible enemy.
- **No shared local tick**: “same turn” is the lockstep unit; the tick counters
  differ by design (§4.6). A same-`ticks()` comparison would require a new
  lockstep clock, which is not present.
- **Random map per run**: the gold camera used the auto mode
  (`MAXBRH_DIAG_CAMERA=gold`) because each lobby generates a new map. The
  measured marker sizes are independent of the cell.
- **Guest OTLP series** did not report continuously on the 1:1 run; the CPU/RAM
  table uses the external sampler for that path.

## 10. Reproduction

Apply the instrumentation patch and the diagnostic harness, then build:

```powershell
cd D:\dev\max-port-debug
Copy-Item build\net-diag\net-ui-diag.ps1 build\net-ui.ps1
git apply build\net-diag\diagnosis-instrumentation.patch
cd game-client
cargo build --release -p max_app --features telemetry
```

Same-turn capture after a real move (run 2):

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File build\net-ui.ps1 `
  -OutDir qa\out\net-diag\run2 -Turns 2 `
  -DiagDir qa\out\net-diag\run2\diag -DiagTurn 2 -SettleFrames 0 `
  -Camera 21,21 -NoFow -Survey -Telemetry -FpsStats -RunTag turn2
```

Gold-marker capture with no orders (run 4):

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File build\net-ui.ps1 `
  -OutDir qa\out\net-diag\run4 -Turns 3 -SkipGuestPlay -SkipHostPlay `
  -DiagDir qa\out\net-diag\run4\diag -DiagTurn 2 -SettleFrames 60 `
  -Camera gold -NoFow -Survey -Telemetry -FpsStats -RunTag gold
```

1:1 cursor/perf run (run 7):

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File build\net-ui.ps1 `
  -OutDir qa\out\net-diag\run7-cursor1x -Turns 2 `
  -DiagDir qa\out\net-diag\run7-cursor1x\diag -DiagTurn -1 `
  -NoFow -Survey -Telemetry -FpsStats -RunTag cursor1x
```

HD run (run 8):

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File build\net-ui.ps1 `
  -OutDir qa\out\net-diag\run8-hd2x -Turns 2 `
  -DiagDir qa\out\net-diag\run8-hd2x\diag -DiagTurn -1 `
  -Hd -Aa fxaa -Bloom -Survey -Telemetry -FpsStats -RunTag hd2x
```

Analysis:

```powershell
python build\net-diag\compare_turn.py qa\out\net-diag\run2\diag 2
python build\net-diag\diff_components.py qa\out\net-diag\run2\diag 2
python build\net-diag\compare_turn.py qa\out\net-diag\run9-sync60\diag 2
python build\net-diag\analyze_frames.py qa\out\net-diag\run7-cursor1x\diag\host\host-frame.csv
python build\net-diag\cursor_summary.py qa\out\net-diag\run7-cursor1x\diag
python build\net-diag\prom_report.py qa\out\net-diag\run8-hd2x --instance host-hd2x join-hd2x
```

## Appendix A — file map

| Path | Content |
|---|---|
| `game-client/crates/max_app/src/net/frame.rs:47-52` | late-frame `FrameClock::advance` |
| `game-client/crates/max_app/src/presentation.rs:300-304` | the same pattern in the menu `FramePacer` |
| `game-client/crates/max_render/src/map_render.rs:400-411` | `zoom.min(32)` marker cap |
| `game-client/crates/max_app/src/cursor/window.rs:419` | `session_cursor` typed to `App<LocalDispatcher>` |
| `game-client/crates/max_app/src/session_ops.rs:245-325` | `update_window_cursor`, menu-only call path |
| `game-client/crates/max_app/src/sinks.rs:106-245` | network sink: no cursor update, `mouse: None` |
| `game-client/crates/max_app/src/anim.rs:252-297` | terrain/system palette cycles by frame dt |
| `game-client/crates/max_app/src/visuals.rs:241` | `update_color_cycles` call |
| `game-client/crates/max_core/src/events/packets_state.rs:14-100` | packet 54 apply; no `angle`/`image_index` |
| `game-client/crates/max_types/src/events.rs:24-85` | `UnitStatePacket` fields |
| `game-client/crates/max_core/src/crc.rs:129-199` | CRC 45 field list |
| `origins/max-cpp-port/src/survey.cpp:52-66` | oracle marker scaling |
| `qa/out/net-diag/<run>/` | raw frames, scene JSON, CSVs, logs |
| `build/net-diag/` | analysis scripts and the instrumentation patch |
