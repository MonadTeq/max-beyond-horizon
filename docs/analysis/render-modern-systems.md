# Rendering on modern systems — plan item 1.4.2

Snapshot date: **2026-11-24**. Branch: the working directory `max-port-debug`
(no commit). Tool: Developer (DeepSeek v4 Flash).

The plan item 1.4.2 task: debugging rendering on modern systems — window
scaling, DPI/Retina, fullscreen, alt-tab, 60 Hz stability. The key rule:
**render is presentation**; `snapshot_bytes`, `state_digest` and golden frames
must not depend on the scale, DPI or render frequency.

The document records: what was in the code, what was fixed, which gates were
introduced, which configurations were verified on this machine, and which are
"not verified, risk".

## 1. Audit of the current code (before the fixes)

| Place | What was there | How it broke |
|---|---|---|
| `max_render/src/frame_scale.rs` | Integer nearest-neighbour scaling of the 640×480 frame into the window, letterbox, inverse mouse mapping `window_to_frame`; `upscale` — the reference for tests. | Everything was computed from `Window::size()` — **screen coordinates (points)**, not from the pixel drawable. At 150 % DPI points and pixels diverge 1.5×. |
| `max_render/src/sdl_window.rs` | A `resizable` window, no `SDL_WINDOW_HIGH_PIXEL_DENSITY`; `present` created a streaming texture every frame and stretched it into `content_rect`; focus/minimize/occlusion were ignored; there was no fullscreen mode (Alt+Enter went to the UI as a regular Enter). | At non-100 % DPI the OS stretched the 640×480 backbuffer bilinearly (blur), and mouse coordinates arrived in points — a menu click could shift. A minimized window kept feeding frames to `present`. |
| `max_app/src/main.rs` (the UI loop) | `screen.render(&mut buffer)` always into the 640×480 frame; a local match: **one simulation tick per frame** (`local_update(frame_dt)`, "ticks go one per frame, as `GameManager_ProcessTick`"); frame pause — `thread::sleep(16 ms)`; dt — only for the visuals/turn timer. | On a 144 Hz monitor the simulation would run ~2.4× faster than on 60 Hz: the same match would give a different `snapshot_bytes`. The 16.67 ms frame budget was not measured in the UI. |
| `max_app` network loop (`net.rs`) | `SESSION_FRAME_DT = 1/60`, `tick_interval = 20 ms`, barriers/timeouts — on `tokio::time::Instant`. | Correct by itself (dt fixed, barriers independent of focus); no change was needed — the point was not to introduce a presentation dependency. |

There were no "snapshot does not depend on DPI/frequency" and "alt-tab does not
reset the state" gates in the tests; the golden set covered only the 640×480
frame, and this was not recorded anywhere as an invariant.

## 2. What was fixed

### 2.1 Window scale and DPI

A new clean module `max_render/src/presentation.rs`:

* `ScreenGeometry` — three spaces made explicit: **window points** (what
  `SDL_GetWindowSize` and mouse events return), **output pixels**
  (`SDL_GetRenderOutputSize`, the real drawable) and the **logical frame**
  640×480. The integer scale and letterbox are computed in pixels;
* `point_to_output` and `window_to_frame`: a mouse point is first mapped
  points → pixels (by the actual size ratio, not by a separate DPI call), then
  through the same `FrameScale`. A click on the black field still gives `None`
  → the UI receives `(-1, -1)`;
* `PresentationState` — focus/minimize/occlusion, drawing decisions only
  (see 2.3).

`SdlWindow` (`max_render/src/sdl_window.rs`):

* the window is created with `.high_pixel_density()` — at 150 % DPI the drawable
  is really 960×720 for a 640×480-point window; the frame is not interpolated
  but laid out in whole blocks;
* `present` draws into the pixel `content_rect`; `window_to_frame` — through
  `ScreenGeometry` (points → pixels → frame);
* `Resized`, `PixelSizeChanged`, `DisplayChanged` (moving to another monitor),
  `Enter/LeaveFullscreen` recompute the geometry and only that;
* `output_size()`, `dpi_scale()`, `display_refresh_rate()`, `geometry()` —
  for the log and diagnostics. The UI startup line now prints
  "window … points / … pixels (DPI×…, scale …, display … Hz, fullscreen=…)"
  (the Russian log text is kept verbatim from the app).

Result: at 150 % DPI the picture stays pixel-for-pixel (whole scale, letterbox),
and the click is mapped correctly. Limitation: 1.5× cannot be represented by a
whole scale, so at 150 % DPI the frame occupies 640×480 physical pixels in the
center of the drawable (borders) instead of being stretched with blur. This is
a deliberate choice in favor of the "pixel-for-pixel" criterion; for 1440p/4K a
whole scale of 3/4 is achieved normally.

### 2.2 Fullscreen

* `SdlWindow::set_fullscreen(bool)` — borderless desktop fullscreen: the window
  first gets the display dimensions, then `SDL_SetWindowFullscreen(true)`;
  leaving returns the windowed mode (`Svga_ToggleFullscreen` in the C++ oracle,
  `input.cpp:565-646` — the same order);
* `Alt+Enter` (including `KpEnter`) toggles fullscreen in `poll_input` and does
  **not** go to the UI as Enter (`is_toggle_fullscreen_shortcut`);
* CLI `--fullscreen` opens the GUI directly in fullscreen; it also works in the
  legacy path `--connect --sdl`;
* after the toggle and on `enter/leave fullscreen` only the geometry is
  recomputed (whole scale and borders), the logical frame does not change.

### 2.3 Alt-tab: focus loss/return

* `PresentationState` records `FocusLost/FocusGained`, `Minimized/Restored`,
  `Occluded/Exposed`. No method touches the simulation, pause or network — it is
  a separate type that simply has no such API;
* `present` skips the GPU upload while the window is minimized/occluded, but
  `poll_input` keeps returning `running = true` and the loop keeps ticking. In a
  network session `UiSessionSink::render` in this case also skips only
  `present`: barriers, `turn_wait` and timeouts live on their own `tokio` time
  and do not see the focus;
* on focus return the accumulated `FixedStepClock` time and the `FramePacer`
  deadline are reset — the time spent outside the window does not turn into a
  burst "catch-up" of ticks (and does not shift the barriers);
* an explicit pause (`Alt+P`, `PauseMenu`) is the only pause flag: alt-tab does
  not change it, and while paused `local_update` does not tick (checked by a
  test);
* focus/minimize events are logged with the `SDL: …` lines (kept verbatim,
  Russian log text) — the log shows the loop is alive.

### 2.4 60 Hz stability

A new module `max_app/src/presentation.rs`:

* `SIMULATION_HZ = 60`, `SIMULATION_DT`, `SIMULATION_STEP_SECS`;
* `FixedStepClock` — a wall-clock accumulator → a whole number of 1/60 s steps.
  A 144 Hz frame gives 0/1 step, 60 Hz — 1 step; over a second both give 60
  steps. A frame can run at most `MAX_STEPS_PER_FRAME = 4` steps (protection
  against the "death spiral"), the excess time is discarded and counted in
  `dropped_steps()`; `reset()` clears the accumulation (alt-tab);
* `FramePacer` — a deadline at 60 Hz, `wait()` sleeps until the deadline, the
  next deadline is counted from the wake-up moment (no drift accumulation);
  `resync()` — after focus return;
* `FrameStats` — frames/average/max/`over_16.67ms`; with `MAX_TICK_PROFILE=1`
  or the `--fps` flag a `PRESENT: …` line is printed (`--fps` — once a second
  for a manual run, env — once per 600 frames);
* the UI loop: `frame_seconds = elapsed` (clamp 0.25), `steps = clock.plan(...)`,
  then `steps` calls of `local_update(SIMULATION_DT)` (the `LocalUpdate` flags
  are merged), one `screen.render` + `present` per frame, then `pacer.wait()`.
  The headless/QA path is unchanged: there it is still one tick per frame —
  golden and soak stay deterministic by the frame count.

## 3. Gates

### 3.1 The snapshot_bytes/state_digest gate

`max-brh/crates/max_app/tests/presentation_gate.rs`:

`snapshot_bytes_and_digest_do_not_depend_on_the_presentation_profile` —
the same local match start (RED human vs GREEN AI, planet 5, seed 7), then 300
simulation steps under four profiles:

| Profile | Frames per 300 steps | `snapshot_bytes` | `state_digest` |
|---|---|---|---|
| 100 % DPI, 1920×1080, 60 Hz | ~300 | reference | reference |
| 150 % DPI, 960×720, 60 Hz | ~300 | matched | matched |
| 100 % DPI, 1920×1080, 144 Hz | ≥700 | matched | matched |
| 100 % DPI, 3840×2160, 60 Hz | ~300 | matched | matched |

It checks exactly the byte-for-byte equality (`assert_same_snapshot` prints the
length and the first divergence, not megabytes), not just the CRC.

### 3.2 The alt-tab gate

* `alt_tab_does_not_reset_or_unpause_the_match` — pause, alt-tab
  (FocusLost → Minimized → FocusGained → Exposed): 120 `local_update` calls on
  the minimized window do not change `ticks` and `snapshot_bytes`; the pause
  flag is preserved; a repeated `Alt+P` resumes exactly from the same state and
  the next step gives +1 tick;
* `focus_events_never_call_into_the_simulation` — `PresentationState` has no
  API into the simulation (the type shape is part of the gate);
* `session_step_is_not_gated_on_focus` — the shared session skeleton
  (`poll input → order → tick → render`) that the network lockstep loop also
  uses: 300 steps with an "invisible" frame give the same `ticks` and
  `snapshot_bytes` as with a visible one; `StepOutcome::Continue` does not
  change, so the barrier loop does not stop;
* the network timeouts/barriers are checked by the existing `max_app` tests
  (`net::tests::*`, `channel_equivalence`, `universe_app`) and by the native
  `host-smoke.ps1 -Clients 2 -Turns 5`: **PASS**, `barrier_timeouts=0`,
  `desyncs=0`, common `crc45=0xCB34`, `snapshot=747276B` at the host and the
  guest. A separate live run with alt-tab was not performed (see §5).

### 3.3 Golden

Golden frames are rendered by the QA headless driver into a **640×480** buffer;
scale, DPI and letterbox are a pure post-process of `FrameScale`/`ScreenGeometry`:
`upscale_does_not_touch_the_source_frame` proves the source does not change at
any scale (1280×960, 1920×1080, 2560×1440, 3840×2160). Therefore:

* the reference is the frame at 100 % DPI/scale 1 (as before);
* at other scales **no own golden is started**: the picture is an exact block
  expansion of the same frame, comparing only the source makes sense;
* `menu_frame_bytes_do_not_depend_on_the_window_geometry` — the same screen
  gives identical frame bytes regardless of the window profile.

## 4. Configuration matrix (this machine)

Machine: Windows 10 Pro 19045, Intel Core i9-9900K, GPU NVIDIA GeForce
RTX 3080 Ti (active) + Intel UHD Graphics 630 (the iGPU is present, output is
not on it); monitors: AOC2702 (1920×1080@60/74.97), SAM7058 (2560×1440@144),
SAM7099 (1920×1080@60); the current desktop is 1360×768@143–144 Hz
(SDL reports 144 Hz), `AppliedDPI = 96` (100 %).

| Configuration | Status | Evidence |
|---|---|---|
| 100 % DPI (96) | **verified** | `AppliedDPI=96`; live UI logs: `DPI×1.00`; `hundred_percent_dpi_is_the_identity_geometry` |
| 150 % DPI | **not verified, risk** | changing the system scale requires re-login; the math — `hundred_fifty_percent_dpi_maps_points_through_pixels` and the 150 % profile in the gate test |
| 1920×1080 | **partially** | the monitors support 1920×1080@60 (WMI), but the desktop is now 1360×768; windows 1280×960 (scale 2) and 1920×1440 (scale 3) were created and laid out correctly, the 1920×1080 fullscreen mode was not toggled |
| 3840×2160 | **not verified, risk** | the monitors have no 4K mode; a 3840×2880 window (scale 6, a 4K-class drawable) was created, the `scale 6` geometry is correct |
| 60 Hz | **verified** | release UI: `frames=1080 avg=16.5 ms`, `steps_now=1`, `dropped_steps=0`; fixed-step tests (60/144/30/240 Hz → 60 steps/s) |
| 144 Hz | **verified on the live display** | SDL: "display 144 Hz" (Russian log fragment kept verbatim); the UI loop drew 60 frames/s and made 1 simulation step per frame; the 144 Hz profile in the gate test gave the same snapshot |
| alt-tab (focus loss/return) | **verified automated** | a live release run: the `SDL:` focus lines (kept verbatim, Russian log text), the process alive, `PRESENT` continues; state/pause — `alt_tab_does_not_reset_or_unpause_the_match` on a real match |
| fullscreen | **verified** | `Alt+Enter`: `fullscreen=true` → `false`; `--fullscreen --scale 2`: a 1360×768 window, `scale 1`; geometry recomputed, frame 640×480 |
| integrated graphics (Intel UHD 630) | **not verified, risk** | the iGPU exists, but the video outputs are on the discrete NVIDIA; forced adapter selection was not performed |

### 4.1 Live runs (release UI, 2026-11-24)

Logs: `build/task142-ui-release.log`, `build/task142-ui-release-err.log`,
`build/task142-scale-*.log`, `build/task142-window-2x.png`.

* 100 % DPI, a 640×480 window, a 144 Hz display:
  `UI: кадр 640x480, окно 640x480 точек / 640x480 пикселей (DPI×1.00,
  масштаб 1, дисплей 144 Гц, fullscreen=false)` (the UI startup line, kept
  verbatim).
* `--scale 2/3/4/6`: windows 1280×960 / 1920×1440 / 2560×1920 / 3840×2880,
  scales 2/3/4/6, pixels equal points (100 % DPI) — the scale is computed from
  the drawable, not from the window in points.
* `Alt+Enter` and `--fullscreen`: `SDL: fullscreen=true, окно 1360x768 точек /
  1360x768 пикселей, масштаб 1` (kept verbatim); a repeated `Alt+Enter`
  returns the windowed mode.
* Focus: hovering over Notepad → `SDL: окно потеряло фокус…`, return →
  `SDL: фокус возвращён — кадр перерисовывается` (kept verbatim); the process
  and `PRESENT` continue.
* 60 Hz (release): `PRESENT: frames=1080 avg=16.5 ms max=47.7 ms
  over_16.67ms=258 dropped_steps=0 steps_now=1` — 1080 frames in ~18 s, the
  scheduler holds 60 Hz, the simulation makes exactly 1 step per frame.
  `max`/`over` include the vsync `present` blocking and the transition to
  fullscreen; in a debug build a menu frame costs ~48 ms (not a budget
  indicator — the release numbers are above).
* A screenshot of the `--scale 2` window (1280×960, the 640×480 frame ×2,
  nearest-neighbour): `build/task142-window-2x.png` — the menu reads left to
  right, no scaling artifacts (the lower part is cut by the 1360×768 screen —
  the window is larger than the desktop).

## 5. Not verified / risks

1. **150 % DPI on a live system.** The system scale was not changed (a re-login
   is needed); the formulas and windowless profiles were checked. Risk: SDL may
   return a `display_scale` not equal to the size ratio on exotic drivers; the
   code uses the actual pixels/points ratio, so the computation is stable, but
   a visual check must be done manually.
2. **4K and 1920×1080 as a video mode.** There is no 4K mode; the monitors
   support 1920×1080@60, but the current session is 1360×768@143/144. Windows
   of the corresponding sizes were checked; the 1920×1080/4K fullscreen modes
   were not.
3. **Integrated graphics.** The iGPU is present but does not drive the output;
   forced Intel adapter selection (MUX/driver) is not automated without
   changing the user's settings. Artifacts on different GPUs were not looked
   for.
4. **Multi-monitor.** The code handles `DisplayChanged`/DPI change and
   recomputes the geometry, but moving the window between monitors was not
   performed manually.
5. **Alt-tab in a live network match.** The shared `session_step` and the
   existing barrier tests were checked; a live Horizon stand with alt-tab was
   not started in this session. Risk: on Windows dragging/minimizing a window
   can block the message loop — that is an OS limitation, not the barrier
   logic.
6. **Exclusive fullscreen mode** is not used (only borderless desktop): a video
   mode change is not needed on modern systems, and the C++ oracle for
   `WINDOW_MODE_FULLSCREEN` does the same via `SDL_SetWindowFullscreen(true)`.

## 6. Validation

Commands (Windows, `rustc 1.94.0`, `max-brh`):

```text
cargo check --workspace                       → OK
cargo test -p max_core -p max_app            → 0 failed
cargo test -p max_render --lib presentation  → 7 passed
cargo test -p max_app --lib presentation     → 11 passed
cargo test -p max_app --test presentation_gate -- --test-threads=1
                                             → 8 passed
qa_run visual-screens.qa + qa_golden_check   → 17 frames, 0 violations
python max-brh-cicd/scripts/check_render_readonly.py
                                             → OK (6 modules, 0 violations)
python max-brh-cicd/scripts/check_comments_language.py
                                             → OK (549 files, 0 non-English comments)
```

### 6.1 Run results

* `cargo check --workspace` — green (0 errors).
* `cargo test -p max_core -p max_app` — **0 failed**, a total of **1596**
  tests in 92 binaries (`max_core` lib 459, `max_app` lib 481, the rest —
  integration suites, including `presentation_gate`: 8/8).
* Golden: `qa_golden_check` — "17 frames checked (1981 KiB of references),
  threshold Δ>30 / 1.0 %" (the Russian QA message kept verbatim), all frames
  `ok`; the maximum drift 0.734 % (`mine-selected.png`/`survey-button.png`,
  animation frames) — that is the golden set's existing behavior, unrelated to
  the window/DPI.
* `--fps` on the release build: `PRESENT: frames=1080 avg=16.5 ms …` —
  60 frames/s, `steps_now=1`, `dropped_steps=0`.
* `cargo test -p max_render --features sdl-from-source --lib sdl_window` —
  4 passed (including `alt_enter_is_the_fullscreen_shortcut_only_with_alt` and
  `focus_minimize_and_occlusion_change_drawing_only`).
* `host-smoke.ps1 -Clients 2 -Turns 5` — **PASS**, `barrier_timeouts=0`,
  `desyncs=0`, `crc45=0xCB34`, `snapshot=747276B` at the host and the guest
  (native Rust P2P, without Horizon/Docker).
* Live UI run: logs `build/task142-ui-release*.log`, `build/task142-scale-*.log`,
  screenshot `build/task142-window-2x.png` (see §4.1).
