# Widescreen map and presentation filter — implementation

Version 0.1 (Developer, v4 Flash) · 2026-12-14. The implementation of
`docs/graphics/widescreen-and-filter-design.md` (the design) for the two
presentation-only features: **(1)** the widescreen tactical map, model **W1
(aspect-fit)**, and **(2)** the user-selectable `nearest`/`linear` presentation
filter of the final swapchain blit.

Both features are opt-in. A launch with no `--widescreen` and with the default
`filter = nearest` still renders the byte-for-byte 640×480 pixel-perfect frame:
the simulation, `snapshot_bytes`, `state_digest`, the CRC and the golden 1:1 set
do not change. W2 (full-area) is documented as a follow-up (§3); it is not wired
into the application.

---

## 1. Widescreen tactical map — W1

### 1.1 Model

The logical frame is `(W, H)` instead of the fixed `640×480`:

- W1 keeps `H = 480` and widens only:
  `W = ceil(480 · Ww / Hw)` for a window target `Ww × Hw`, never below 640 (the
  design table: 4:3 → 640, 16:10 → 768, 16:9 → 854, 21:9 → 1120).
- The map window is the Klei leftover `(180, 18) … (W − 13, H − 15)` — inclusive
  `(W − 13, 465)` for `H = 480`, width `W − 192`, height `448`
  (`WindowManager_ScaleWindows` at `scale = 1`, `window_manager.cpp:209-230`).
- The camera keeps the same world↔screen math; only `Viewport::set_view_size`
  receives the wide map window, and `Viewport::set_screen` replaces the frame
  size, so `visible_tiles()` returns more cells at the same 64 px/cell zoom. No
  zoom constant changes.
- `ScreenGeometry::frame_size()` returns the resolved `(W, H)`; the render frame
  is `W·S × H·S` and `S` stays orthogonal (`S = 1` is the default).

The model lives in `max_render::widescreen::WideLayout`:

- `WideLayout::native()` — the 640×480 identity of every accessor (the default);
- `WideLayout::for_aspect(ww, hh)` — the W1 aspect-fit rule;
- `WideLayout::for_frame(w, h)` — the explicit-frame formula (already the W2 map
  rect, §3);
- `frame_size()`, `map_rect()`, `full_tiles()` (the §F1.2 table count),
  `end_turn_button()`, `turn_counter()`, `turn_timer()`,
  `modal_turn_timer()`, `coordinates()`, `unit_description()`,
  `left_panel()`, `top_strip_source()/dest()`,
  `right_strip_source()/dest()`, and the top/bottom background tile rects.

### 1.2 Chrome re-placement (per element, 1:1, no stretch)

`Chrome::draw_wide` (in `max_app::chrome`) composes the wide `FRAMEPIC` from the
original 1:1 pieces:

| Element | Native anchor | Wide anchor |
|---|---|---|
| Left panel (`FRAMEPIC` x 0..178) | (0,0) | unchanged (0,0) |
| Map | (180,18) 448×448 | (180,18) .. (W−13, H−15) |
| Right cluster: End Turn, turn counter, timer | x 390..595 | right edge, shift `W − 640` |
| Top instruments strip (`FRAMEPIC` 384..639, rows 0..23) | right-aligned | right edge (`W − 256`) |
| Bottom band: coordinates + unit description | x 242..559 | centered under the wide map, shift `(map_width − 448)/2` |
| Right scroll strip (`FRAMEPIC` 628..639) | frame right edge | right edge (`W − 12`) |
| Top/bottom background gaps | plain `FRAMEPIC` | tiled 1:1 from the plain background (no stretch) |
| Minimap, 2x/TNT, zoom, toggles | left panel | unchanged |

`Panels::draw` draws the moved controls from the resolved layout
(`App::wide_layout()`), including the shifted End Turn caption; the modal turn
timer is drawn in the anchored `modal_turn_timer()` box. The panel hit tests
(`App::panel_button_at`, `App::panel_button_rect`), the map conversion
(`App::screen_to_map`) and the map camera (`App::map_viewport`) use the same
resolved map rect, so input follows the wide frame. The scroll strips are
derived from the frame edges (`ScrollZone::rect_in`, `App::update_scroll` uses
the resolved frame size) and the right cluster keeps its click priority.

The minimap view rectangle and the zoom anchor already read the camera through
`App::map_viewport` / `App::screen_to_map`, so they follow the wider visible
area. The in-game dialogs that the design names (help, chat, transfer, research,
self-destruct, pause, exit, desync) take the resolved map rect as their
centering area; their hit tests use the same centered rectangle. The full-screen
modals (allocation, setup/preferences, the full-screen reports/stats) keep their
native 640×480 layout anchored at the top-left in a wide frame.

### 1.3 Flags and settings

- CLI: `--widescreen` (bare flag = on), `--widescreen auto|on|off`.
- `settings.jsonc`: `display.widescreen` — `false` (default), `true`, `"auto"`
  (`"auto"` = on when the window target is wider than 4:3, i.e.
  `TargetResolution::is_wide()`; without a named target the desktop fit is
  assumed wide).
- Priority: **CLI > settings.jsonc > default Off** (`settings::resolve`).
- A `Resolution` choice in the main-menu `Setup` dialog re-resolves the wide
  frame from the launch switch and the selected target
  (`WidescreenSetting::layout_for`): the frame follows the new target, `On` keeps
  the wide frame for a 16:9 target, `Auto` follows the new aspect, and `Off`
  stays native.
- `--width/--height` (the legacy custom full-screen frame) keeps its old frame
  when widescreen is off; widescreen explicitly replaces the frame with W1.
- Widescreen is presentation only and never reaches `max_core`.

### 1.4 Application plumbing

`App` carries the resolved `WideLayout` (`App::wide_layout`, `App::set_wide_layout`,
`App::map_rect`). `WideLayout::native()` is the default, so every existing
call site and test sees the original `layout::MAIN_MAP`. The concrete seam:

- `max_render::widescreen` — the pure layout and the aspect/tile tables;
- `max_app::world` — `chrome_active` (frame size = resolved frame),
  `set_wide_layout`, `map_viewport`, `screen_to_map`, `panel_button_at/_rect`;
- `max_app::render::screen` / `render::sprite_layers` — the frame size, the map
  buffer and the map blit use the resolved rect; the HD frame composes the wide
  chrome and upscales it by the nearest `×S` rule;
- `max_app::panels` — the moved controls and their captions;
- `max_app::chrome` — `draw_wide`, `blit_map_at`;
- `max_app::scroll` — edge strips and the right-cluster priority derive from
  the frame size;
- the in-game dialogs — an optional centering area, defaulting to `MAIN_MAP`;
- `max_app::ui_loop` / `window` — W1 frame selection, the wide HD buffer and
  the centered nearest upscale of native menu frames;
- `WindowPresentation::sync_widescreen` — re-resolves the wide frame from the
  launch switch and the window's named target and installs it on the active
  application. The menu loop runs it after every input batch (a fullscreen
  transition, session start, resolution change or rebuilt window cannot leave
  the application on the native frame), the Setup video handler runs it after
  every choice, and the network session sink runs it on the match application
  (`App<NetworkDispatcher>` is a fresh application, so the wide frame travels
  with the settings instead of falling back to 640×480);
- `max_render::presentation` / `sdl_window` — the window's resolved logical
  frame (`base_size`) is never replaced by a native menu buffer. Pixel-perfect
  menus re-lay the window out for their native 640×480 buffer (`present_size`);
  in HD the wide render frame stays (wide·S), and a native 640×480 menu/dialog
  centered inside it maps the mouse into its own coordinates
  (`ScreenGeometry::window_to_centered_frame`, `input_frame`).
  Map and panel hit testing therefore keep the wide coordinates; the native
  640×480 path is the identity mapping.

---

## 2. Presentation filter (nearest / linear)

`max_render::render_scale::PresentationFilter { Nearest, Linear }` (default
`Nearest`, `parse_flag`, `label`) is the user choice of the final swapchain
blit at `k >= 1`:

- `nearest` (default) — the historical crisp path (`Nearest` at `S = 1`,
  `PixelArt` in HD);
- `linear` — the opt-in whole-frame bilinear blit (Klei `scale_quality = 1`);
- a downscale (`k < 1`, the adaptive super-sampling path) stays `Linear`
  regardless of the choice (`D7` of the design).

`FilterMode::for_presentation(render_scale, downscales, presentation_filter)` is
the single mapping for both the Canvas path (`SdlWindow::present_canvas`) and the
GPU presenter (`GpuPresenter::blit`). The user choice only changes the blit
filter (`BlitInfo::with_filter` on the GPU route; the texture scale mode on the
Canvas route). The uploaded render frame, the simulation, the snapshot/CRC and
the golden 1:1 frame are untouched.

- CLI: `--filter nearest|linear`.
- `settings.jsonc`: `display.filter` — `"nearest"` (default) / `"linear"`.
- Priority: **CLI > settings.jsonc > default Nearest**. The main-menu `Setup`
  dialog's `Filter` row (a cyclic `nearest`/`linear` button) changes the running
  filter on the fly; `Cancel` does not undo it (presentation only). A filter-only
  choice does not rebuild the window: the `Setup` video handler re-applies only
  when the resolution target changes, so a fullscreen window keeps its state
  (and the wide `base_size`) while the filter switch changes.
- `SdlWindow` stores the resolved filter (`set_presentation_filter`) and forwards
  it to a running or lazily created `GpuPresenter`.
- Validation: `display.filter`/`--filter` values outside the two names are
  visible launch errors (`SettingsError::UnsupportedFilter`).

---

## 3. W2 — full-area (follow-up, not wired)

Model W2 (full-area, Klei-faithful) lets `H` grow with the window at `S = 1` and
stretches the map window in both dimensions; it needs an explicit owner decision
on the chrome fill (dead band below the 480-row chrome versus re-authored taller
art). The map rect formula is already available:

```text
WideLayout::for_frame(W, H).map_rect() = (180, 18, W − 192, H − 32)
```

`WideLayout::for_frame(1280, 720)` gives the design's W2 map window `1088×688`
and tile count `17×10` (pure test `w2_frame_formula_is_available_but_not_wired`).
The application wires only W1; the chrome-fill fork, the W2 frame selection and
the HD + W2 rule remain follow-up work.

---

## 4. Gates and tests

- **Default byte-for-byte.** `WideLayout::native()` is the default; the
  rendered 640×480 path is unchanged and the golden set is not re-pinned.
- **W1 geometry.** `max_render` `widescreen_tests` (aspect table, Klei map
  rect, identity, anchored chrome, viewport tile growth); `max_app` `world::tests`
  (App map rect, panel hit tests, `visible_tiles` growth); the integration frame
  test in `tests/presentation_gate.rs` compares the left panel, right strip and
  top strip of the wide frame with the native frame byte for byte.
- **Mouse mapping.** `max_render` `presentation::tests`
  (`widescreen_geometry_maps_clicks_to_the_wide_frame_and_its_centered_native_screen`)
  keeps the wide-frame click mapping and the centered native sub-frame of HD
  menus; `max_app` `world::tests` (`a_wide_window_click_hits_the_cell_and_the_panel`)
  clicks a cell and the right-anchored End Turn button through the wide window
  geometry, and checks the native 640×480 mapping is unchanged.
- **Determinism.** `presentation_gate::widescreen_does_not_change_the_snapshot_or_digest`
  and `presentation_gate::filter_does_not_change_the_snapshot_or_digest`.
- **Filter.** `render_scale_tests` (default nearest, parse/label, user-linear
  opt-in, downscale always linear); `SdlWindow::presentation_scale_mode` maps
  the resolved filter to the SDL scale mode; `GpuPresenter::blit` applies it to
  the swapchain blit.
- **Perf.** `max_app` example `widescreen_bench` renders the real in-game frame
  at 640×480, 854×480 and 1120×480; the measurement is recorded in
  `docs/development/profiling.md` ("Widescreen W1 frame bench").
- **Settings.** `settings_tests` cover the CLI > file > default resolution and
  the launch errors for `display.filter` and `display.widescreen`.
- **Session start.** `net_tests::a_network_match_keeps_the_wide_menu_layout`
  checks that a network match inherits the wide logical frame, the viewport
  screen and the map rect from the menu application (the fresh
  `App<NetworkDispatcher>` must not fall back to 640×480).
- **Live GUI chain.** `cicd/scripts/ui-test-widescreen.ps1` drives the real
  window through `Setup` (1600×900 + linear) → `Done` → `Alt+Enter` →
  `Setup` filter-only change while fullscreen → start a local match and captures
  `qa/out/widescreen-repro/*.png`. It asserts that a filter-only click does not
  rebuild the fullscreen window and that the session frame is the wide 16:9
  frame (content width > 90% of the window, aspect > 1.6).

### Running

```sh
cd game-client
cargo nextest run --profile ci
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo run --release -p max_app --example widescreen_bench
```
