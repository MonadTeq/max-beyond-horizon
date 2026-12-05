# High-definition (HD) remaster plan

Version 0.1 (Architect's draft) · 2026-11-26. A separate track.

## Key principle

**HD is presentation only.** The simulation (`max_core`), the network model,
`snapshot_bytes`/
`state_digest`/CRC and the 1:1 golden sets **do not change by a single byte**. The
remaster is an optional texture-substitution layer over the 1:1 render, with
per-asset fallback. Since 2026-11-30 **the default mode is HD ×2** (`S = 2`, frame
`1280×960`): a fresh install is not pixelated in a large window/fullscreen.
Pixel-perfect `S = 1` remains the byte-for-byte golden reference and is enabled
explicitly (`--hd-scale 1`, `--resolution
640x480`, `display.scale = 1`).

## Assessment outcome

- The renderer is already split into a pure layer (`max_render`) + an SDL layer
  (`sdl_window`); presentation is separated from determinism (`presentation_gate`).
  A ready embedding point for HD without touching the core.
- **The main barrier is the palette model**: sprites/tiles/UI are palette indices;
  team colors (`ColorLut`), brightness (`BrightnessLut`) and cycles (`ColorCycles`)
  are applied to the index at draw time. KTX2/Basis is RGBA, so direct "baking"
  breaks the recolor.
- **The second barrier is the backend**: `SdlWindow::present` is the SDL3 `Canvas`
  (2D, RGBA32) and does not load BC7/ASTC. Two-phase: KTX2→RGBA8 transcode on the
  CPU, then (optionally) raw GPU.

## Presentation modes (`RenderScale`)

- `S=1` → **PixelPerfect** (today's 1:1), byte-for-byte unchanged.
- `S∈{2,4}` → **Hd**: logical frame `640·S × 480·S`, HD textures; tile sampling is
  nearest (as in the oracle), the final blit is `PixelArt` (even blocks at a
  fractional k). UI coordinates/clicks/camera/simulation stay in 640×480 (the same
  `ScreenGeometry` pattern, one more link `window→render→/S→logical`).

## Forks (owner decision 2026-11-26)

1. **Recolor model**: **index-domain HD + a palette LUT on the GPU** (team slots
   32–39/48–63 keep their semantics, `ColorLut`/`BrightnessLut`/cycles = LUT rewrite).
   Baked variants are a reserve path, not the primary one.
2. **GPU backend**: **SDL3 Canvas + KTX2→RGBA8 transcode now**, raw GPU (wgpu/glow)
   — as a separate phase after R7.
3. **Multiplicity**: **×2 and ×4**; the default `S` and the VRAM quota — per the R0
   measurements.

## Asset pipeline

`lossless → basisu (pin, one CI machine) → .ktx2 + manifest(content-hash) → target/remaster/
→ run-time pure-Rust transcoder → substitution in sdl_window → fallback to MAX.RES`.

Mapping: `.WRL` tiles (no team → RGBA; tiles of cyclic slots 96–127 — RGBA + an
index map for animation), unit sprites (system+team+brightness+cycles), UI chrome,
menus/buttons, markers, cursors, fonts. Fallback — `resolve(tag) -> Option<...>`; the
absence of an HD asset does not break startup.

Map tiles (R3): the manifest tag `terrain_tile_<WORLD>_<ID:03>_x<S>` (for example,
`terrain_tile_GREEN_1_000_x2`); one tag is one pre-baked RGBA texture, the record's
`scale` matches `S`, and the tag is built by `max_assets::remaster::terrain_tile_tag`.
Sampling uses the same formula `Gfx_DecodeMapTile`/`render_tile_into`, but from the
size of the HD texture. With no record in the manifest, no file or no decode, the
tile is drawn from `.WRL` (per-asset fallback); `S=1` takes the previous path and does
not enter this layer.

The terrain layer **follows the loaded map**. The tag carries the planet's resource
name, and the tile identifiers come from its `.WRL`; the map itself is match data, so
loading V70 (campaign 1 — `SAVE1.CAM`) swaps the planet through
`install_save_planet` (`saveload.cpp:796`). After the swap the atlas re-resolves:
`HdPresenter::sync_terrain` (called from `App::render_frame_hd` when
`Assets::world_name`/the tile count change) builds the tags of the same map that the
1:1 path draws. Without this, `S=2` would draw the tiles of the starting planet
(`SNOW_1`) with the identifiers of the mission planet (`GREEN_5`) — every cell would
show a foreign tile. Presenters built by `with_layers` do not re-resolve: they have
no remaster root.

**R3 exception — water.** The `.WRL` palette is baked into RGBA **except for the
cyclic slots 96–127**: `World::UpdateColorAnimations` rotates them every 100–166 ms,
and water in the original is animated. Therefore an `HdTile` whose source pixels fall
into any `COLOR_CYCLES` range (96–127 — water, 9–31 — building beacons/indicators)
additionally stores an **index map of HD texels** (1 B per texel,
`HdTile::index_bytes`). `HdTerrainAtlas::render_into_with_palette` /
`render_tile_into*_with_palette` recolor those texels from the 8-bit palette
snapshot (`App::terrain_palette`, `rotate_palette_rgba`); static tiles are drawn
with pre-baked pixels at no overhead. `dt = 0` (QA/golden) yields no snapshot — the
HD frame is byte-for-byte as before. Index maps count toward the VRAM quota
(see `r0-measurements.md` §2.1).

Unit sprites (R4, fork 1 — index-domain HD): the `.ktx2` carries not an image but an
**index map** of the high-resolution palette — `R` = palette index (for a shadow, the
darkening-mask level), `A` = texel coverage (`0` — transparency, `255` — opacity),
`G`/`B` are unused; the payload is encoded **losslessly** (UASTC/no compression) — a
lossy ETC1S would shift the indices and therefore the colors. Owner decision
2026-11-29: **×2 index sprites are not shipped** — a UASTC 4×4 block at ×2 covers four
source texels, the quantized endpoints do not represent all four indices, and `R`
drifts. The manifest marks `unit_sprite_*_x2` as an allowlisted gap (`gaps[]`), and
the client draws the source frame through the per-asset fallback (×1 + `SpriteRenderer`
with the same `zoom` — this is exactly the ×2-nearest identity). ×2 shadows are
shipped: the mask is binary, UASTC is exact.
Tags: `unit_sprite_<RES>_<FRAME:03>_x<S>` and `unit_shadow_<RES>_<FRAME:03>_x<S>`
(`max_assets::remaster::sprite_frame_tag`/`sprite_shadow_tag`). Recolor is on the
CPU: `palette[brightness[team[index]]]` (`IndexPaletteLut`, 256 `Rgba` entries),
cycling is `rotate_palette`/`ColorCycles` first, then the same LUT, that is exactly
the semantics of `SpriteRenderer::color_for` (team slots, levels 0..7,
beacons/drill). The recolored RGBA8 is cached by
`(sprite, frame, team, brightness, cycle frame)`, the cache is bounded and evicts
the oldest entry. Geometry: `zoom` is render-frame pixels per 64-texel tile; an HD
frame occupies `L·zoom/(64·S)` pixels, the hotspot is scaled in proportion to the
asset resolution (`×S` for a correct asset). The shadow is a mask: level `0..255`
blends `Rgba::darken(5)`, so `255` is exactly the original darkening. The silhouette
(`zoom_level < 8`, `Gfx_TeamColorIndexBase`) is drawn from the coverage of the index
map without accessing the palette. Fallback is per-asset: a frame without an HD asset
is drawn by `SpriteRenderer` with the same `zoom`, which yields a `×S` upscale of the
1:1 source image; `S=1` does not enter the R4 layer (byte-for-byte as before).
Module: `max_render::hd_sprites` (`HdSpriteBank`, `HdSpriteRenderer`,
`HdSpriteCache`, `HdIndexMap`/`HdIndexFrame`/`HdShadowFrame`, `IndexPaletteLut`).

UI chrome (R5): `FRAMEPIC` (640×480, its own palette), `PANELTOP`/`PANELBTM`,
buttons/menus/fields/lists — `MAX.RES` images; team colors, brightness and cycles do
not apply to them, so the HD asset is a pre-baked RGBA8, one per image.
Tags: `chrome_<RES>_x<S>` (`chrome_FRAMEPIC_x2`, `chrome_PANELTOP_x4`,
`chrome_ENDTRN_U_x2` — the `MAX.RES` resource name verbatim; buttons
and menu backgrounds are addressed the same way) and `ui_<SLOT>_x<S>` (`ui_button_x2`,
`ui_button_hover_x2`, `ui_panel_x2`, …) for the procedural frames of `max_render::ui`;
the builders are `max_assets::remaster::chrome_image_tag`/`ui_skin_tag`. Alpha is the
source image's transparency: the `SimpleImage` transparency index is baked as `A = 0`,
such texels are not written, so the button/panel is composited over the chrome.
Layout uses the `max_render::layout` constants (640×480); `S` enters only at
output (`HdChrome::render_rect`/`scaled_rect`), while hit-testing and clicks remain in
logical coordinates (the `ScreenGeometry::window_to_frame` chain divides by `S`).
Fallback is per-asset: `draw_frame`/`draw_panel`/`draw_image` return `None`, and the
caller draws the source palette image; the `draw_*_with_fallback` variant does this
itself from `ChromeSource` — the source `BigImage`/`SimpleImage` from `MAX.RES` over
the `FRAMEPIC` window palette (at `S=1` — the byte-for-byte image of
`max_app::chrome`/`panels`, at `S>1` — its nearest upscale `×S`). A `UiBox` slot
without an HD skin is drawn procedurally by the theme (hover/disabled fall back to the
base `ui_button`, so that one texture holds the HD buttons). `S=1`
(`RenderScale::PixelPerfect`) does not enter the layer: `load` loads nothing, and
rendering is byte-for-byte as before.
Module: `max_render::hd_chrome` (`HdChrome`, `ChromeSource`, `HdImage`,
`HdUiSkin`, `ChromePanel`, `stretch_into`); the UI-frame substitution point is
`max_render::ui::render_ui_with_skin` (`UiBox`, `UiBoxPainter`).
All **536** UI images of `MAX.RES` (497 `SimpleImage`, 39 `BigImage`,
including three chrome images) go into the bank under the same tags and are resolved
lazily by the `max_render::hd_ui` module: the substitution position is the
panel/menu primitives (`Panels::blit`, `menu::blit_simple`, `menu::draw_big_image`),
which write the 1:1 layer; `HdUiBank` draws the HD texture by `chrome_<RES>_x<S>` and
restores the pixels drawn over the image from that layer. The cache is bounded
(12 MiB ×2 / 32 MiB ×4), so only the images of the current screen live in VRAM at a
time, not the whole bank.

**Phase 5 — hybrid UI (owner decision 2026-12-01).** The `chrome_*` class is split by
source area: **large** — all `BigImage` (39 menu and dialog backgrounds) **plus** all
`SimpleImage` with an area ≥ **6400 px²** (80×80; 42
panels/frames/bars/tables) — **81** images in total; **small** — the remaining **455**
(buttons, fields, lists, icons, digits). The rule is a pure function of the
classified image (`art_bank::hybrid::is_large`), so `extract`,
`check` and the recipe cannot diverge on what counts as large.

A large image: **×4** — the accepted external AI render (`realesrgan-x4plus`),
re-quantized into the image's own palette (equal distance — the lower
index) with coverage — an exact nearest of the source alpha (the cutout stays `A = 0`);
**×2** — the same AI ×4, downscaled **2:1 nearest** (even texels are taken). This is
not resampling: the chosen texel is the first in the `2×2` block that would give the
exact nearest ×4 of the same source texel, so the palette and the silhouette are
preserved **by construction**. A small image stays on xBRZ ×2/×4 with quantization
into its own palette (the deterministic Phase 3 bank).

The mode is `extract --ui-mode hybrid` (by default `extract` takes the mode from
`meta/recipe.json`, that is, it repeats the accepted bank; `--ui-mode xbrz` is the
golden). The recipe records `ui_mode: hybrid`, `ui_large_ai: true`,
`ui_large_min_area_px2: 6400`, the `ui_split` counters (536 / 81 / 455, 39 big + 42
simple) and the `ui_hybrid.large_names` list; `check` compares the threshold and the
list against the data (a discrepancy is a failure, even if all files matched their
hashes).

The AI artifact (`target/ai-ui/quantized/sources_x4`, outside git) is a **build
input** on a par with `origins/max-original/`: `extract --ui-mode hybrid` assembles the bank
from the two, `check`/`reproduce ×4` repeat the same assembly. Every artifact file is
verified: the size is exactly ×4, every opaque texel is a color of the image's palette,
the alpha is the exact nearest of the source silhouette; the check is "the
re-quantization of the artifact is the identity", otherwise an error rather than a
silent fallback to xBRZ. The model and the SHA-256 of the weights are recorded in the
recipe (`ui_hybrid.model`, `model_weights_sha256`).

Large `BigImage` (39): `ALLOCFRM`, `BDIVE2`, `CARGOPIC`, `CHATWNDO`, `CHOSPLYR`,
`CLANSEL`, `CONBUILD`, `CREDITS`, `DEPOTFRM`, `DIALGPIC`, `ENDGAME1`…`ENDGAME9`,
`FACBUILD`, `FRAMEPIC`, `HANGRFRM`, `HELPFRAM`, `LOADPIC`, `MAINPIC`, `MLOGO`,
`MULTGAME`, `OPTNFRM`, `PLANETSE`, `PREFSPIC`, `QWKBUILD`, `REPORTS`, `REP_FRME`,
`RSRCHPIC`, `SELFDSTR`, `SETUPPIC`, `STATS`, `UPGRADE`, `XFERPIC`.

Large `SimpleImage` (42): `BARFUEL`, `BARGOLD`, `BARRAW`, `BARTAPE`, `BARTAPE2`,
`BARTAPE3`, `BARUNUS`, `BGRSCRNL`, `BGRSCRNR`, `BIGSCRNL`, `BIGSCRNR`, `BPNLSQ_1`…`4`,
`CLOSED`, `FILE1_DN`…`FILE9_UP` (18 file buttons), `FILE10DN`, `FILE10UP`,
`FILE_BDN`, `FILE_BUP`, `M_CLAN_D`, `M_CLAN_U`, `PANELTOP`, `PANELBTM`.

The gates are not weakened: G0 for large images — the PNG on disk == the accepted
(re-verified) AI ×4 (and its nearest half for ×2), G1 — the coverage = an exact
nearest of the source, `freeze` — file hashes, `reproduce ×4` — a byte-for-byte
repeat of the assembly. The transport did not change (ETC1S), the VRAM quota does not
change: the texture sizes are the same, and large images are loaded lazily through
`HdUiBank`, only the cache budget counts toward the quota. A/B of the final bank:
`build/ai-ui/review/hybrid-ab/` (6 large + 6 small, `_contact.png`, 1:1 crops of the
large ones).

**The interface substitution layer is menu screens, not the match (owner review
2026-12-01).** The hybrid bank is accepted for **menu/dialog screens** (there the
whole screen is one interface image, and the `HdUiBank` substitution yields HD art).
In the **game frame** the interface follows the documented §R5 rule — the exact
nearest `×S` upscale of the 1:1 layer:

- button captions in the original are **baked into the button image**
  (`Button::SetCaption`, `button.cpp:412-449`), so a filtered upscale of the image =
  a filtered upscale of the caption: xBRZ rounds the glyph relief, and the large AI
  class redraws it; restoring "pixels over the image" (`restore_overlays`) does not
  help here — there is nothing to compare, the caption is the image itself;
- re-quantization into the image's own palette shifts every flat texel by 1–4 levels,
  and the AI adds bright fringes on the bevels. Measurement on the frame
  `build/cap-ingame-real-s1.png` (1:1) ↔ `cap-ingame-real-s2.png` (`×2`):
  the panel border `#736753` → `#968E75` (**+35**), exact `×2` pixels in the frame
  **21 %**; with palette chrome and no image substitution — **100 %** in all
  interface areas (buttons, panels, minimap, bottom row, captions).

Implementation: `HdPresenter::draw_chrome_frame_identity_at` (palette `FRAMEPIC`,
`ChromeSource::draw_frame_at` — even-block nearest `×S`) and
`App::composite_foreground` — the 1:1 layer of panels/dialogs is composited with
nearest `×S` without `HdUiBank::apply`. Outside the match the substitution path does
not change (`WindowPresentation::
render_hd` → `apply_ui_capture`). In the game frame HD remains with the map content
(R3 tiles, R4 sprites) and with the native `×S` message window (R6). The gate is
`in_session_interface_stays_the_exact_nearest_upscale`
(`max_app/tests/hd_presentation.rs`): the game-interface frame is byte-for-byte equal
to the nearest-`×2` of the 1:1 frame, and the interface bank is not resolved
(`hd_ui == 0`).

Run totals (release, Windows): the bank — **20742 PNG / 711.7 MiB** (×2 chrome
29.3 MiB, ×4 88.0 MiB); 81 large images changed at both scales, 455 small ones
matched Phase 4 byte-for-byte (`REPORTS` is a solid black filler, so the AI and xBRZ
matched on it too); `encode` — **38424 `.ktx2` / 936.3 MiB**, manifest 16.1 MiB,
`sha256 232b828a…e2`, two independent runs byte-for-byte identical; `check` — **9/9**
(G0 in hybrid mode, G3 0/65591, freeze 20742, reproduce ×4 10371/10371); VRAM —
**104.3 / 401.0 MiB** against quotas of 105/420; `cargo test` — 137 tests, 0 failed.

**R5 extension: portraits (a catalog, not substitution).** Unit portraits are moved
into a **separate directory** `max-brh-assets/hd/portraits/` and do not enter the
bank/manifest: the owner remasters them himself. The catalog is an identity preview
at the source resolution (RGBA, the `FRAMEPIC` window palette, full brightness,
`A = 255`), one folder per unit: `<RES>/portrait.png` (static `P_*`, 300×240) and
`<RES>/frames/<NNN>.png` (frames of `F_*` → `*.FLC`, 128×128; the frame number is
zero-based, three digits), plus `manifest.json` (`RES` → tags, sizes, SHA-256, source
resources) and a `README.md` with the contract. The tag contract (R5-compatible but
not yet **hooked up** to `max_assets::remaster`/the loaders):

| class | tag | source |
|---|---|---|
| static portrait | `unit_portrait_<RES>_x<S>` | `P_*` from `MAX.RES` |
| FLC frame | `unit_portrait_<RES>_f<NNN>_x<S>` | frame `F_*` → `*.FLC` |

`<RES>` is the `SC_UNITS` token (the body resource name for 92 of 93 types; `MASTER`
has no body resource), `<S>` is the presentation scale `2`/`4` (the same suffix as
in the bank), `<NNN>` is the FLC frame number zero-based (`000`). One palette serves
both classes: the indices are expanded by the `FRAMEPIC` palette (the system/window
one), because the game draws `P_*` with `palette_from_image = false` and FLC with
`load_flic_palette = 0`; the `P_*` own palette (`P_TANK` has magenta at index 19) and
the FLC palette chunks are not applied. Data in the original: **70** static `P_*` and
**70** FLC (70 unique files, **1085** frames, 35 of them animated); `P_MASTER`/
`F_MASTER` are absent from the archives (as are `MASTER`/`S_MASTER`), 22 non-units
have no portraits. The substitution is not hooked up: to enable it later, tags must
be added to `max_assets::remaster` and to the menu/HUD loader, and the images to
`encode`. For now the catalog is a scaffold for manual remastering: a remastered file
is placed under the same name and later encoded under the same tag without changing
the contract.

Fonts (R6): the game text is drawn with the **raster** GNW fonts `FONT1.FON`/
`FONT2.FON`/`FONT5.FON`, and the remaster keeps them raster (TTF is not
used): only this way are the pixel look, the metrics and the relief of
`Text_TextLine` preserved. The HD asset is one pre-baked RGBA8 atlas per font and
scale, the tag `font_<FONT>_x<S>` (`font_FONT1_x2`; `<FONT>` is the stem of the
source file, `FONT1`/`FONT2`/`FONT5`), the builder — `max_assets::remaster::font_tag`.
The atlas layout is derived from the `.FON` metrics: glyphs `0…255` in a row,
cell `advance·S × height·S`, offset — the prefix sum of `advance·S`; `A` is the
coverage ("ink" at `A ≥ 128`), `R`/`G`/`B` are unused, so one
atlas serves any text color, outline and shadow; encode losslessly
(UASTC), padding the texture to a multiple of 4 on the right/bottom is allowed. The
metrics in the render pixels of the frame `640·S × 480·S` are scaled **exactly by S**:
`advance`, the cell height, the line spacing `(height+1)·S` and the line width
(`Text_GetWidth`); the logical layout stays 640×480 (`render_point`).
The relief is preserved: `Text_TextLine` — fill, then a shift down-right by `S`
render pixels (the outline on the stroke diagonal, the shadow outside), the margin
`+S` instead of `+1`; `Text_Blit` with `GNW_TEXT_OUTLINE` — a copy shifted by `S`.
Consequence: if the HD atlas is an exact nearest upscale of the source bitmap, the HD
text is byte-for-byte equal to the `×S` upscale of the 1:1 text (the R6 golden
invariant). Fallback is per-font: no tag, file, decode or alpha channel, or the atlas
sizes are smaller than the metrics (including a ×1 atlas at `S > 1`) — the source GNW
is drawn with a nearest upscale `×S`; the 8×8 service font — `draw_text_line_hd`.
`S=1` does not enter the layer: `load` resolves nothing, and rendering is
byte-for-byte as before. Module: `max_render::hd_text`
(`HdGlyphAtlas`, `HdFontAtlas`, `HdFonts`, `draw_text_hd`,
`draw_text_hd_shadowed`, `draw_text_hd_outlined`, `draw_text_line_hd`).

## Step-by-step specification (R0–R7)

- **R0** — measurements (VRAM, HD volume, transcoder choice) + fork decisions.
- **R1** — loader/manifest (`max_assets::remaster`) + fallback.
- **R2** — build-time `basisu`→`.ktx2` in CI (determinism: one machine, hash).
- **R3** — HD map tiles (pre-baked RGBA; cyclic slots 96–127 —
  index map of HD texels and animation from the palette snapshot, everything else baked).
- **R4** — HD unit sprites (recolor/brightness/cycles per fork 1).
- **R5** — HD UI chrome (FRAMEPIC/panels/buttons/menus).
- **R6** — HD fonts (raster GNW bitmap atlas ×2/×4; TTF is not used).
- **R7** — mode switch, determinism, DoD (golden 1:1 byte-for-byte, HD-golden, soak).

## R7 integration: the switch and the HD frame

R3–R6 are substitution layers; R7 assembles them into one frame and enables them
with a mode.

**Mode.** `max_render::render_scale::PresentationMode::{PixelPerfect, Hd}` +
`RenderScale` (`S = 2/4`); CLI — `--hd` (by default `S = 2` — the R0 recommendation),
`--hd-scale N` (`N ∈ {1,2,4}`, `N = 1` — pixel-perfect through the same
switch; `×3`/`×8` are rejected when the arguments are parsed, there is no asset tag
for them), `--remaster-dir DIR` (by default `game-client/target/remaster`).
`PresentationMode::from_flags` is the only normalization of the flags;
**the launch mode without flags is HD ×2** (`settings::DEFAULT_RENDER_SCALE =
RenderScale::Hd2`, the target `VideoChoice::default()` — `1280×960`), pixel-perfect
is enabled explicitly and in it `HdPresenter::load` **resolves nothing**.

**Auto mode (2026-11-30).** `DEFAULT_RENDER_SCALE` is only the starting
multiplier: a launch without presentation switches (`--hd`/`--hd-scale`,
`--resolution`, `--scale N`, `display.*`, `window.scale`, a Setup choice) enables the
adaptive `S` (`adaptive-scale.md`): at startup, on resize and in fullscreen
the largest `S ∈ {1,2}` is chosen whose frame `640·S × 480·S` covers
the window's content area (`k <= 1`, 1:1 or a downscale), and the HD layers are
reloaded on the fly. Auto-S is limited to `×2`: a CPU frame at `×4` is ~67 ms
(~15 fps), so `S = 4` remains an explicit choice (`--hd-scale 4`, `display.scale: 4`),
and a window larger than the `×2` frame stretches it. An explicit switch or a choice
in `Setup` disables the rule.

**Owner of the layers.** `max_app::hd::HdPresenter` builds once per launch
`HdTerrainAtlas` (tags `terrain_tile_<WORLD>_<ID>_x<S>`), `HdChrome`
(`chrome_*_x<S>`, the fallback source — `ChromeSource` from `FRAMEPIC`),
`HdFonts` (`font_*_x<S>`) and one `HdSpriteBank` per loaded sprite
(`unit_sprite_*`/`unit_shadow_*`), plus a shared bounded `HdSpriteCache`.
The `RemasterCache::resolve` fallback is per-asset; `HdPresenter::stats()` counts
how many assets are actually substituted.

**Frame.** `App::render_frame_hd` (and `ui::render_session_hd` for the game screen)
draws `640·S × 480·S`:

1. the window background — HD `FRAMEPIC` (`draw_frame_with_fallback`: no asset — the
   source palette image with a nearest upscale `×S`);
2. the map in the `MAIN_MAP` area — with the `×S` camera (`Viewport::scaled`: the
   screen and `zoom` are multiplied, the world coordinates and the visible cells stay
   the same), so the tiles come from `HdTerrainAtlas`, the units from `HdSpriteBank`
   (`HdSpriteRenderer` with the same frame/team/brightness/cycle as in 1:1), and the
   overlays (grid, selector, path, markers) are scaled by the camera geometry itself;
3. the interface layers laid out in 640×480 (panels, modal windows) are drawn
   1:1 into an empty buffer and composited with a nearest upscale `×S` — this is the
   per-asset fallback for UI images (`A = 0` — "untouched", the HD frame
   remains visible);
4. the message frame (`MessageManager_DrawMessage`) is laid out and drawn directly
   at `×S` with the `Font5` HD atlas (`panels::draw_status_message_hd`);
   the rest of the interface text is the `×S` upscale of 1:1 (by the R6 invariant it
   matches the HD atlas if the atlas is an exact upscale).

`PixelPerfect` does not enter this layer: `render_frame` remains byte-for-byte
as before, the HD frame is built in HD mode (the default) or on an explicit
`--hd`; the pixel-perfect path is an explicit `--hd-scale 1`/`--resolution 640x480`.

**Presentation.** `SdlWindow::set_render_scale` (R3) enables the `×S` frame and the
final-upload filter: `Nearest` in `PixelPerfect` and `PixelArt` in HD
(`FilterMode`, owner decision 2026-11-28, `scaling-quality.md`). At
`k < 1` (adaptive supersampling) the final blit is linear — Canvas
`ScaleMode::Linear`, GPU `Filter::Linear` (decision 2026-11-30). `PixelArt`
exists since SDL 3.4, so on an older linked library the window
falls back to `Nearest` with one line in the log. The window is created with the size
of the render frame (`640·S × 480·S` dots) while keeping the integer
nearest scale; clicks/mouse remain in 640×480 (`ScreenGeometry::window_to_frame`
divides by `S`). The menus (not the game screen) in HD mode — a nearest upscale of
the 1:1 frame. `Alt+Enter` toggles fullscreen in both directions: the window
remembers the dot size before entering and restores it on exit (the chosen resolution
is preserved), and `S`/the target/the logical frame do not change.

**Standard window resolutions (`window-resolutions.md`).** A layer of the target
window resolution is added over the `×S` frame (owner decision 2026-11-28):

- `TargetResolution` (`max_render::window_resolution`) — 9 standard targets
  (640×480, 800×600, 1024×768, 1280×960, 1280×720, 1366×768, 1600×900,
  1920×1080, 1920×1440) and a hidden legacy alias 2560×1920. The target is the
  **window** size in dots, not the render frame; `S` is the largest `S ∈ {1,2,4}`
  with `fit ≥ 1` (`1280×960 → S=2`, `1920×1080 → S=2`, `1920×1440 → S=2`,
  2560×1920 → `S=4`).
- `FractionalFrameScale` (`max_render::frame_scale`) — an exact integer
  fractional layout of the render frame in the window: `content = ceil/floor` by the
  rational `k`, margins centered (16:9 — letterbox on the sides), `window_to_frame`/`
  frame_to_window` reversible at the frame level; in integer windows the layout
  **coincides** with the historical `FrameScale` (the golden 1:1 guarantee).
  `ScreenGeometry::fit` uses the fractional layout, the legacy accessors
  `scale()`/`frame_scale()` remain for diagnostics and `--scale`.
- `SdlWindow::new_with_resolution`/`reopen_with_resolution` — the window opens
  **exactly** `W×H` dots (not the render frame × window scale); a common helper with
  `reopen_with_render_scale`.
- Parameters: `--resolution WxH`, `settings.jsonc display.resolution` (the semantics
  — the target window size), `Setup → Resolution` — a cyclic cell over 9
  positions (click/Space/Left-Right). Priority CLI > jsonc > default; conflicts
  (`--resolution` + `--scale`, `S` mismatching `--hd-scale`, `display.scale ↔
  display.resolution`, `display.resolution` + `window.scale`) are visible errors.
- Presentation only: the target and `S` do not enter `App::render_frame`,
  `snapshot_bytes`/`state_digest` and golden 1:1 do not depend on the window; FXAA
  still works in the render frame, the blit scales it into `content_rect`
  (`gpu_aa::blit_regions` accounts for the fractional source).

**GPU AA (`--aa`).** Antialiasing is a parameter of the **output layer**, not of the
renderer (`development/gpu-aa-design.md`, owner decision 2026-11-27; CPU-SSAA
cancelled): the mode `aa ∈ {Off, Fxaa, Smaa}` (`AaMode`), the frame is always
`640·S × 480·S`, and `SdlWindow::present` chooses the path. The key points:

- `aa = Off` — the historical Canvas path (upload + copy), **byte-for-byte**;
  at `S = 1` the mode is **forced Off** (golden 1:1 byte-for-byte);
- `aa = Fxaa` — one FXAA pass **at the frame resolution** on the SDL3 GPU
  (Vulkan/SPIR-V, `max_render::gpu_present`), then a blit into the swapchain
  `content_rect` **always nearest**: antialiasing is applied before the upscale, not
  after, and there is no double filtering (FXAA + bilinear upscale);
- `aa = Smaa` — three passes **at the frame resolution** (edge detection → blend
  weights with the `AreaTex`/`SearchTex` LUTs → neighbor blending), then the same
  nearest blit. It is more expensive than FXAA by **0.10 ms at `S=2`** and **0.12 ms
  at `S=4`** (measured by `gpu_aa --bench`, `profiling.md`), so the mode is enabled as
  a regular `Setup → Antialiasing` choice;
- **uniform (whole-frame)**: the whole `640·S × 480·S` frame is antialiased (the
  window shows the game frame itself, without the menu bar), and the window is not
  reopened when the mode changes;
- `settings.jsonc` — `display.aa` (`"off"`/`"fxaa"`/`"smaa"`; the numbers of the
  former SSAA are a launch error), CLI — `--aa off|fxaa|smaa`, GUI — the main-menu
  `Setup` dialog (`Resolution`/`Antialiasing`/`GPU adapter`,
  `crate::preferences`); the launch priority is **CLI > jsonc > default Off**;
  the `Resolution`/`Antialiasing` choice lasts until exit, the **`GPU adapter`**
  choice is written to `settings.jsonc` (`display.gpu_adapter`) and survives a launch;
- GPU adapter: SDL 3.5 chooses the Vulkan adapter itself and exposes only the class
  (`high-performance`/`low-power`); the `GPU adapter` row shows the adapter **names**
  from the probe query (`SDL_PROP_GPU_DEVICE_NAME_STRING`), the choice
  recreates the AA device on that class, an unknown name is a visible fallback
  to the default adapter (`gpu-aa-design.md`);
- VRAM: the `HdStats` quota remains the `×S` layers (`64`-MiB order): FXAA textures —
  two per `640·S` frame, SMAA — four (+ `AreaTex` 160×560 RG8 ≈ 175 KiB and
  `SearchTex` 64×16 R8 = 1 KiB, once per device), the CPU frame does not grow;
- 60 fps: the GPU pass is not part of the frame's CPU budget; `hd_frame_bench`
  measures the CPU frame of `S` and does not depend on `aa`. AA cost measurement —
  `gpu_aa --bench` (release, `S=2`: FXAA 0.03 ms / SMAA 0.14 ms; `S=4`: FXAA ≤0.08 /
  SMAA 0.16 ms, `profiling.md` §"AA bench"); 200 fps is a hard limit of the main loop
  (`FrameLimiter`, `max_app::presentation`).
**Gates (DoD R7).**

- `PixelPerfect` — byte-for-byte: golden 1:1 and `presentation_gate` do not change;
  `--hd` does not enter the 1:1 path (neither in tests nor in code).
- HD-golden "by sources, not by window": the HD frame is a function of the source
  assets and `S`; with layers that are an exact nearest upscale of the sources, the HD
  frame is **byte-for-byte equal to the `×S` upscale of the 1:1 frame** (including
  sprites: `hd_unit_sprites_equal_the_upscaled_1to1_drawing`), and does not depend on
  the window/DPI.
- Determinism: `snapshot_bytes`/`state_digest` under HD rendering match the
  1:1 run (`presentation_gate::hd_presentation_does_not_change_the_snapshot_or_digest`).
- VRAM/soak: `HdStats::fits_quota` against the R0 quota (105 MiB at `S=2`, 420 MiB
  at `S=4`), a bounded recolor cache, a run of HD frames does not touch the state;
  `tiles_bytes` includes the index maps of cyclic tiles (1 B/HD texel: +2.3 MiB
  at `S=2` / +9.0 MiB at `S=4` for the heaviest world SNOW_5 — 104.3/401.0 MiB
  of 105/420); the frame measurement is `examples/hd_frame_bench` (`cargo run -p max_app
  --no-default-features --release --example hd_frame_bench -- --scale 2`).
- GPU AA: `aa = Off` — byte-for-byte the current HD frame
  (`the_hd_frame_is_the_current_hd_frame`), `snapshot_bytes`/`state_digest` do not
  depend on the mode
  (`presentation_gate::antialiasing_does_not_change_the_snapshot_or_digest`),
  `S = 1` is forced Off (`settings::resolve`), so golden 1:1 does not
  change. The synthetic FXAA/SMAA gate — `max_render/examples/gpu_aa.rs`
  (`--aa fxaa|smaa` antialiases the edges and does not change flat areas; `--dump`
  dumps the AA target as PPM for a pixel-by-pixel comparison; a GPU device is
  required, hence outside the headless `nextest`). The AA performance gate —
  `gpu_aa --bench` (`profiling.md`): the SMAA cost at `S=2` ≤ 0.2 ms, the resulting
  fps not below 50.
- GPU adapter: `display.gpu_adapter` (jsonc) + the `GPU adapter` row of the `Setup`
  dialog; the probe list — `GpuPresenter::probe_adapters`, the device class —
  `SDL_PROP_GPU_DEVICE_CREATE_PREFERLOWPOWER_BOOLEAN`, saving —
  `settings::save_gpu_adapter` (the file text with comments is preserved),
  pure tests — `max_render::gpu_adapter`, `max_app::settings`,
  `max_app::preferences`.
- Tests: `max_app/tests/hd_presentation.rs` (HD-golden/VRAM/soak),
  `max_app/tests/presentation_gate.rs` (+HD profile and AA determinism),
  `max_render::gpu_aa` (blit-region clipping, uniform block), unit tests of
  `max_render::render_scale`/`frame_scale`/`hd_text`/`viewport` and `max_app::hd`.
  `max_render::render_scale`/`frame_scale`/`hd_text`/`viewport` and `max_app::hd`.

**Phase limitation.** The interface (panels, menus, dialogs) remains 640×480 and
enters the HD frame through a nearest upscale: per-frame HD UI is a separate phase
(GPU/atlas layout), as is the raw GPU backend after R7. The live "60 fps" check
depends on the machine: R0 measured the CPU renderer at `×2` as ~21 ms (47 fps) and at
`×4` as ~83 ms (12 fps) on the reference machine, so `S=4` on the CPU path remains
unplayable until the GPU phase.

## Guardrails (summary)

1. The oracle is read-only; the remaster is a removable cache + a separate manifest.
2. HD does not import/mutate `max_core`.
3. `PixelPerfect` (S=1) byte-for-byte — a discrepancy = a blocker.
4. Per-asset fallback.
5. The filtering mode is global, not per-element: only `Nearest` (PixelPerfect)
   and `PixelArt` (HD); linear is excluded (owner decision 2026-11-28,
   `scaling-quality.md`).
6. The layers are unidirectional.
7. The encoder is deterministic (pin basisu + one machine + hash).
8. Tests by type; comments are English.

## Risks

Recolor/brightness/cycles vs RGBA (fork 1); the BC7/ASTC backend (SDL does not load
it); VRAM (HD sprites × frames); the filtering shift (`PixelArt` in Hd requires SDL
≥ 3.4, otherwise a `Nearest` fallback); palette slot semantics
(the artist's contract); off-by-one at S=2,3; shadow darkening; font metrics.

## Reference summary

`max_render/src/{buffer,frame_scale,presentation,sdl_window,palette,sprite_atlas,terrain,map_render,viewport,text,ui,layout}.rs`;
`max_assets/src/{res,sprite,image,wrl,markers,cursor}.rs`; `max_app/tests/presentation_gate.rs`;
`development/asset-storage.md` (§Remaster), `render-modern-systems.md`, `sdl-ui-integration.md`;
the oracle `origins/max-cpp-port/src/{gfx,window_manager,resource_manager,world,text}.cpp`.
