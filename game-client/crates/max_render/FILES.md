# max_render — module map

> Convention: [`conventions.md` §2.7](../../../docs/conventions.md). Every
> non-test module under `src/` is listed below with its path, module path and
> one line of purpose; the test modules are listed separately. A new module or
> a change of a module's responsibility updates this file in the same commit.

A module that was split under HR-2.2 keeps its public path: the parent module
declares the child modules and re-exports the moved public items, so
`crate::<module>::<item>` did not change. The source of truth for the split
policy is [`hard-requirements.md` §2 and §8](../../../docs/development/hard-requirements.md).

`src/lib.rs` is the library root (`crate` for the `max_render` library). The
`sdl_window` and `gpu_present` modules (and the `sdl` feature as a whole) build
only with `--features sdl`; everything else is pure and testable headless. The
`examples/` tree (`window`, `terrain`, `gpu_aa`) is not part of this map.

## Modules

| File | Module | Purpose |
|---|---|---|
| `src/adaptive_scale.rs` | `crate::adaptive_scale` | Adaptive render scale `S` of the automatic window mode. |
| `src/bloom.rs` | `crate::bloom` | Pure part of the factory-light glow: emissive sets, settings and the Gaussian/composite parameters. |
| `src/buffer.rs` | `crate::buffer` | The frame RGBA buffer — the only format in which the finished picture leaves the crate. |
| `src/frame_scale.rs` | `crate::frame_scale` | Scaling of the fixed 640×480 frame to a window of any size (integer nearest-neighbour fit and letterbox). |
| `src/gpu_aa.rs` | `crate::gpu_aa` | Pure geometry and parameters of the GPU anti-aliasing layer: blit regions, FXAA/SMAA parameters, LUT sizes. |
| `src/gpu_adapter.rs` | `crate::gpu_adapter` | GPU adapter classes of the presentation device and their resolution (`display.gpu_adapter`). |
| `src/gpu_present/device.rs` | `crate::gpu_present::device` | The SPIR-V device of the presentation, the adapter probe and the fullscreen pipeline builders. |
| `src/gpu_present/glow.rs` | `crate::gpu_present::glow` | The factory-light glow chain of the presenter: its pipelines, the two mask chains and the composite. |
| `src/gpu_present/present.rs` | `crate::gpu_present::present` | The presentation paths: AA/glow frame, reference and offscreen frames, read-back, upload, blit, submit. |
| `src/gpu_present/smaa.rs` | `crate::gpu_present::smaa` | The SMAA chain of the presenter: three pipelines, the two LUT textures and the three render passes. |
| `src/gpu_present.rs` | `crate::gpu_present` | SDL3 GPU presentation: the anti-aliasing and glow chains and the swapchain blit. |
| `src/hd_chrome/bank.rs` | `crate::hd_chrome::bank` | The HD chrome bank of one presentation scale: frame, panels and named images with per-asset fallback. |
| `src/hd_chrome/image.rs` | `crate::hd_chrome::image` | HD chrome images, the logical → render-pixel rectangles and the equal-block stretch. |
| `src/hd_chrome/source.rs` | `crate::hd_chrome::source` | The original palette chrome of `MAX.RES`: the panel halves and the fallback source of the HD layer. |
| `src/hd_chrome.rs` | `crate::hd_chrome` | HD window chrome and UI box skins (R5): the HD frame, panels, named images and the skin loader. |
| `src/hd_sprites/bank.rs` | `crate::hd_sprites::bank` | The HD sprite bank of one `MAX.RES` resource with the original sheet as the per-asset fallback. |
| `src/hd_sprites/index.rs` | `crate::hd_sprites::index` | HD index maps: the palette-index texture, the body frame with its hot spot and the shadow mask. |
| `src/hd_sprites/recolor.rs` | `crate::hd_sprites::recolor` | The CPU recolor of HD sprites: the palette LUT, the recolored RGBA8 texture and its bounded cache. |
| `src/hd_sprites.rs` | `crate::hd_sprites` | HD unit sprites (R4): index-domain textures recolored by a CPU palette LUT, and the drawer. |
| `src/hd_terrain.rs` | `crate::hd_terrain` | HD map tiles (R3): decoded RGBA8 tiles drawn with the equal-block mapping. |
| `src/hd_text.rs` | `crate::hd_text` | HD raster fonts (R6): GNW font atlases and the scaled `Text_TextLine` relief. |
| `src/hd_ui.rs` | `crate::hd_ui` | Substitution of the interface pictures of `MAX.RES` in the HD frame (R5 capture/registry). |
| `src/layout.rs` | `crate::layout` | Game window layout of the original: the 640×480 panel, map and button rectangles. |
| `src/lib.rs` | `crate` | `max_render` — rendering of the M.A.X. world: palette, sprites, map tiles, camera and the SDL presentation. |
| `src/map_render.rs` | `crate::map_render` | Drawing of a map tile into RGBA: surface and resources. |
| `src/palette/cycles.rs` | `crate::palette::cycles` | Palette cycles: the rotating slot ranges of `World::InitColorCycles`, the clock and the rotated snapshots. |
| `src/palette/team.rs` | `crate::palette::team` | Team colors: the slot tables, the recolor LUT and the command-slot assignment. |
| `src/palette.rs` | `crate::palette` | The M.A.X. palette and recolor tables: `COLOR.PAL`, the brightness LUTs and the nearest-color match. |
| `src/presentation.rs` | `crate::presentation` | Presentation geometry: window points, output pixels and the logical frame (task 1.4.2). |
| `src/render_scale.rs` | `crate::render_scale` | Presentation scale `S`, the presentation modes and the anti-aliasing mode (`remaster-hd.md` §2.2). |
| `src/sdl_window/input.rs` | `crate::sdl_window::input` | The input queue of the window: the SDL-free key/event types and the poll loop. |
| `src/sdl_window/open.rs` | `crate::sdl_window::open` | Window creation and re-opening, the layout refresh, the title and the mouse transform. |
| `src/sdl_window/present.rs` | `crate::sdl_window::present` | The presentation paths of the window: the filter policy, the Canvas upload and the GPU chain. |
| `src/sdl_window/state.rs` | `crate::sdl_window::state` | The window presentation state: focus/visibility, fullscreen, title, cursor and the AA/glow/adapter settings. |
| `src/sdl_window.rs` | `crate::sdl_window` | Thin SDL3 layer: window, frame texture, event queue and the Canvas/GPU presentation. |
| `src/sprite_atlas.rs` | `crate::sprite_atlas` | Drawing sprites into an RGBA buffer: palette, team colors, brightness, shadows. |
| `src/terrain.rs` | `crate::terrain` | Real surface tiles from `.WRL`: the palettes and the terrain atlas. |
| `src/text/gnw.rs` | `crate::text::gnw` | GNW fonts of the original: `FONT1/2/5.FON` decoding, metrics and `Text_TextLine` drawing. |
| `src/text.rs` | `crate::text` | UI text: the built-in 8×8 ASCII bitmap font and the original GNW raster fonts. |
| `src/ui/render.rs` | `crate::ui::render` | UI rendering: the box skin slots, the procedural theme drawing and the HD skin path. |
| `src/ui/widget.rs` | `crate::ui::widget` | Screen widgets: points, rectangles, buttons, input fields, lists and labels. |
| `src/ui.rs` | `crate::ui` | Pure UI primitives: widgets, the UI state, the theme and the vertical layout. |
| `src/viewport.rs` | `crate::viewport` | Camera and visible selection: the map → screen coordinate transform and the draw order. |
| `src/window_resolution.rs` | `crate::window_resolution` | Standard window resolutions and their render scale (`window-resolutions.md`). |

## Tests

Unit tests live in `src/` next to the code and are included with
`#[cfg(test)] #[path = "<name>_tests.rs"] mod tests;` — the `*_tests.rs` files
do not count toward HR-2.2 and get no row above:

`src/adaptive_scale_tests.rs`, `src/bloom_tests.rs`, `src/buffer_tests.rs`,
`src/frame_scale_tests.rs`, `src/gpu_aa_tests.rs`, `src/gpu_adapter_tests.rs`,
`src/hd_chrome_tests.rs`, `src/hd_sprites_tests.rs`, `src/hd_terrain_tests.rs`,
`src/hd_text_tests.rs`, `src/hd_ui_tests.rs`, `src/layout_tests.rs`,
`src/lib_tests.rs`, `src/map_render_tests.rs`, `src/palette_tests.rs`,
`src/presentation_tests.rs`, `src/render_scale_tests.rs`,
`src/sdl_window_tests.rs`, `src/sprite_atlas_tests.rs`, `src/terrain_tests.rs`,
`src/text/gnw_tests.rs`, `src/text_tests.rs`, `src/ui_tests.rs`,
`src/viewport_tests.rs`, `src/window_resolution_tests.rs`.

The integration tests of the crate live in `tests/` and go through the public
API only (`tests/render_pure.rs`, `tests/hd_chrome.rs`, `tests/hd_sprites.rs`,
`tests/hd_terrain.rs`, `tests/hd_text.rs`, `tests/hd_ui.rs`); they are not part
of this map.
