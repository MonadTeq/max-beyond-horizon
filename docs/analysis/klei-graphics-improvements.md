# Klei port graphics: what it does beyond the DOS original (and what we do not port)

**Owner question:** "How did Klei improve the graphics *without* a sprite remaster?"
**Answer in one line:** it did not re-draw or true-colorize a single asset — every
"improvement" is **presentation-level** (resolution scaling, an optional linear
filter on the final frame, and a hardware cursor). The art pipeline stays the
original 256-color, 6-bit-per-channel palette.

**Scope:** the Klei oracle `origins/max-cpp-port/` (read-only). All claims are
cited as `file:line`. "We" = the BRH Rust client, whose renderer is documented in
`docs/analysis/visual-1to1-status.md` §2.7 (item F) and
`docs/analysis/render-modern-systems.md`.

---

## 1. Resolution / window — arbitrary logical resolution, not native 640×480

Klei does **not** keep the DOS 640×480 framebuffer. It renders into a back buffer
of an arbitrary "logical resolution" (`window_width` × `window_height`), drives
the OS window through SDL3, and lets SDL scale the whole frame to the physical
window.

- The classic constants survive only as defaults: `SVGA_DEFAULT_WIDTH (640)` /
  `SVGA_DEFAULT_HEIGHT (480)` — `origins/max-cpp-port/src/svga.cpp:30-31`.
- The real back-buffer size comes from settings `window_width` / `window_height`
  (`svga.cpp:111-112`), defaults 640×480 — `origins/max-cpp-port/src/settings.cpp:157-158`.
- **Aspect-ratio correction (the widescreen change):** `Svga_CorrectAspectRatio`
  clamps height to ≥480 and, unless `disable_ar_correction` is set, forces the
  buffer's aspect ratio to the display's — `svga.cpp:149-167`. On a 16:9 display
  with the default height this yields ~853×480; on a 1920×1080 desktop → the full
  Full HD logical resolution. This is what widens the tactical map (more tiles
  visible), see §6.
- The SDL3 logical presentation is letterboxed:
  `SDL_SetRenderLogicalPresentation(..., SDL_LOGICAL_PRESENTATION_LETTERBOX)` —
  `svga.cpp:191-192`.
- The renderer is created with the desktop pixel format
  (`Svga_DisplayPixelFormat`), VSync is disabled, and the frame is presented from a
  background process — `svga.cpp:182-189`, `svga.cpp:409-426`.

**Result:** native resolution is gone; Klei scales the authored 640×480 UI to any
desktop size (see §6 for the per-element scaling that fills the extra space).

## 2. Sprite / map scaling at zoom — nearest neighbour, fixed-point, no bilinear

The game's **own rasterizer never smooths**. Zooming is done in software with
fixed-point integer math and nearest-neighbour sampling. The only place a bilinear
filter can ever appear is the *final* SDL present upscale (§4).

- Scaling is 16.16 fixed point: `GFX_SCALE_BASE (16)`, `GFX_SCALE_DENOMINATOR`,
  `GFX_SCALE_NUMERATOR` — `origins/max-cpp-port/src/gfx.hpp:30-34`.
- Map tiles (`Gfx_DecodeMapTile`): every destination pixel samples one source pixel
  by `(offset + i * map_tile_zoom_factor) >> GFX_SCALE_BASE` — a nearest lookup,
  no interpolation — `origins/max-cpp-port/src/gfx.cpp:125-210` (the sampling at
  `gfx.cpp:196`).
- Unit/buildings sprites (`Gfx_DecodeSprite`): same nearest sampling
  `row_address[ebp >> GFX_SCALE_BASE]` — `origins/max-cpp-port/src/gfx.cpp:212-344`
  (the sampling at `gfx.cpp:331-335`). `Gfx_DecodeSpriteSetup` derives the
  per-axis step from the scaled bounds — `gfx.cpp:66-123`.
- Zoom is a uniform scale factor, not a filter: `Gfx_ZoomLevel` clamped to
  `[MainmapZoomLimit .. 64]`, `Gfx_MapScalingFactor = GFX_SCALE_NUMERATOR / Gfx_ZoomLevel`
  — `origins/max-cpp-port/src/game_manager.cpp:1700-1707`.
- Simple UI images are rescaled the same way
  (`WindowManager_RescaleSimpleImage`, nearest at `window_manager.cpp:860-862`), and
  big images / video frames / minimap go through `cscale` — a pixel-replication
  nearest scaler — `origins/max-cpp-port/src/grbuf.c:142-183`.

**Verdict:** there is no `RenderSprite` bilinear path, no smooth zoom, no
`SDL_SCALEMODE_LINEAR` applied to sprites. Sprites at zoom stay pixelated exactly
as in DOS.

## 3. True-color vs 256-colour palette — still 256-colour, 6-bit, indexed

The game is **not** true-colour. It keeps the DOS indexed pipeline end-to-end and
only converts to RGB at the very last blit.

- `PALETTE_SIZE 256`, `PALETTE_STRIDE 3` (RGB), `typedef uint8_t ColorIndex` —
  `origins/max-cpp-port/src/color.h:33-46`.
- The palette is the original `COLOR.PAL`, read as-is — `origins/max-cpp-port/src/color.cpp:94-120`.
- Channels are 6-bit (0–63) and are expanded to 8-bit SDL colours by `×4`:
  `color.r = r * 4;` — `origins/max-cpp-port/src/color.cpp:80-87`. (VGA DAC also
  used 6-bit, so this is effectively DOS-identical, no dithering change.)
- The draw buffer is an **indexed** surface
  (`SDL_CreateSurface(..., SDL_PIXELFORMAT_INDEX8)`) — `svga.cpp:197-203`.
- The blit chain is literally: indexed buffer → INDEX8 palette surface → RGB
  surface (palette→RGB via `SDL_BlitSurfaceUnchecked`) → streaming texture →
  present — `svga.cpp:287-310`, `svga.cpp:312-339`, `svga.cpp:344-356`.
- The output pixel format is the display's (e.g. `XRGB8888`), not a fixed depth —
  `svga.cpp:107`, `svga.cpp:196`.

**Verdict:** the art, the palette and the in-game colour model are unchanged from
DOS; only the *output surface* is RGB888.

## 4. Filters / anti-aliasing — one switch, one texture, no AA, no MSAA

There is exactly **one** filtering knob, applied once to the final present texture.

- `scale_quality` selects the texture scale mode: `0 → SDL_SCALEMODE_NEAREST`,
  `1 → SDL_SCALEMODE_LINEAR`, `2 →` (the `SDL_SCALEMODE_PIXELART` line is commented
  out) — `origins/max-cpp-port/src/svga.cpp:208-224`. Default `scale_quality = 1`
  (LINEAR) — `origins/max-cpp-port/src/settings.cpp:156`.
- No `SDL_HINT_RENDER_SCALE_QUALITY`, no `SDL_SetHint`, no blend mode, no MSAA —
  the only `SDL_SetTextureScaleMode` calls are those three in `svga.cpp` (grep across
  the whole `src/` returned nothing else).

**Verdict:** the only "anti-aliasing" is a whole-frame bilinear upscale (optional,
on by default); there is no per-sprite AA and no shader/post-processing. The
`scale_quality` semantics are also described in the port's own blog —
`origins/max-cpp-port-docs/_posts/2023-03-13-Full-hd-game-play.md:34-37`.

## 5. Shadows / transparency / effects — palette-based, no alpha

Nothing here is a Klei "upgrade"; it is the DOS technique preserved.

- **Shadows** are not alpha-blended. `Gfx_DecodeShadow` darkens existing pixels by
  remapping them through a brightness colour-index table
  (`ResourceManager_BrightnessColorIndexTable[5 * PALETTE_SIZE]`) —
  `origins/max-cpp-port/src/gfx.cpp:346-440` (the remap at `gfx.cpp:426-433`).
  Shadows are separate `S_*` resources drawn first — `unitinfo.cpp:3050-3081`.
- **Transparency** is a transparent *index* (RLE transparent runs for sprites;
  `transparent_color` for simple images) — `window_manager.cpp:755-818`
  (index-skip at `window_manager.cpp:802-807`). No alpha channel in the map
  renderer.
- **RGBA** appears only in two presentation paths, never in game art: the movie
  subtitle overlay (`Svga_BlitRGBA`, alpha-tested copy, not blended) —
  `origins/max-cpp-port/src/movie.cpp:104-110` + `svga.cpp:370-399`; and the
  hardware cursor surface (ARGB8888 with true transparency) —
  `origins/max-cpp-port/src/cursor.cpp:83-144`.
- **Colour effects** (water animation, team colours, brightness) are all palette
  remaps / index tables, not per-pixel lighting: colour cycles
  `ColorCycleData` — `origins/max-cpp-port/src/world.hpp:44-50`; brightness tables
  applied in `Gfx_DecodeSprite`/`Gfx_DecodeMapTile` — `gfx.cpp:130`, `gfx.cpp:213`;
  team-colour substitution by `Gfx_TeamColorIndexBase` — `gfx.cpp:321-325`.

**Verdict:** shadows/transparency/effects are byte-for-byte the DOS behaviour; no
dynamic lighting, no alpha shadows, no particle post-FX were added.

## 6. What visually distinguishes the Klei port from DOS at identical art

| # | Klei port behaviour | file:line | We have it? |
|---|---|---|---|
| 1 | Logical resolution is arbitrary and **aspect-corrected to the display** (widescreen / Full HD), not fixed 640×480 | `svga.cpp:149-167`, `svga.cpp:191-192` | **No** — we keep a fixed 640×480 frame |
| 2 | The tactical map window **widens** with the resolution → more tiles on screen (7×7 → up to 23×15) | `window_manager.cpp:200-451` (`WindowManager_ScaleWindows`), blog `…Full-hd-game-play.md:42-48` | **No** — our map viewport is fixed 448×448 |
| 3 | Per-element UI scaling: window rects are re-placed and panel art is stretched (`cscale`/`RescaleSimpleImage`) to fill the larger buffer | `window_manager.cpp:200-451`, `window_manager.cpp:455-491`, `grbuf.c:142-183` | **No** — we draw the 640×480 layout 1:1 |
| 4 | Whole-frame present upscale with **linear (bilinear) filter by default** (`scale_quality=1`), nearest optional (`0`) | `svga.cpp:208-224`, `settings.cpp:156` | **Partially** — nearest only (Klei's `0`); we reject the linear path for the pixel-perfect criterion |
| 5 | **Hardware OS cursor**, ARGB8888, re-scaled to match the letterbox scale | `cursor.cpp:83-144`, `cursor.cpp:360-385` | **Yes** — SDL `Cursor::from_surface` |
| 6 | 256-colour **indexed** pipeline, palette→RGB only at the last blit; output surface is the display format | `svga.cpp:287-356`, `color.cpp:80-87` | **Yes** — same indexed→RGBA conversion |
| 7 | Sprite/unit/tile zoom = fixed-point **nearest neighbour** (no smoothing) | `gfx.cpp:125-344`, `grbuf.c:142-183` | **Yes** — nearest |
| 8 | Shadows/transparency/effects = palette remap, transparent index, colour cycles | `gfx.cpp:346-440`, `window_manager.cpp:802-807` | **Yes** — ported 1:1 |
| 9 | Optional `enhanced_graphics` toggle: 64×64 tiles (default) vs 32×32 downsampled tiles | `settings.cpp:104`, `world.cpp:431-491`, `drawmap.cpp:914-919` | **N/A** — a fidelity toggle, not a Klei "improvement" (we always use 64×64) |
| 10 | Movie subtitles as an RGBA overlay | `movie.cpp:104-110` | N/A (presentation nicety) |

## 7. Conclusion — what we do **not** port, and is it a free quality win?

**What we do not port (the only real differences from Klei):**

1. **Arbitrary / aspect-corrected resolution + a wider tactical map** (rows 1–2 of
   the table). This is the only substantive visual change over DOS: it shows *more
   map*, it does not make the art look better.
2. **Per-element UI stretching** (row 3). Klei scales and stretches the chrome to
   fill any window; we draw the 640×480 chrome 1:1 and integer-scale the finished
   frame.
3. **A linear (bilinear) present filter option** (row 4). Klei defaults to
   `scale_quality=1` (linear), which softens the pixel art; we ship nearest only.

**Can any of this be brought over as "quality improvement without re-drawing"?**

- **No, for art quality.** Klei re-draws *nothing* and true-colourizes *nothing*:
  the art stays 256-colour 6-bit (`color.h:33-46`, `color.cpp:80-87`), sprite zoom
  stays nearest-neighbour (`gfx.cpp:212-344`), and shadows stay palette-darkening
  (`gfx.cpp:346-440`). There is **no hidden "HD" path** to lift: the blog that
  announced Full HD still calls it a *software renderer* and lists TrueType fonts
  and shader post-FX as future work, not as shipped —
  `origins/max-cpp-port-docs/_posts/2023-03-13-Full-hd-game-play.md:10,69`. So there
  is nothing in the Klei oracle that would upgrade our art without a real remaster.
- **Yes, for presentation (if the owner wants it, it is a deliberate trade-off,
  not a bug):**
  - a widescreen/Full-HD viewport that widens the map (more tiles) and re-places
    the chrome — this is the one genuinely new *capability* Klei added over DOS;
  - a user-selectable linear/nearest present filter — we already have the nearest
    half; adding linear is trivial but it *blurs* pixel art, which contradicts our
    current pixel-for-pixel criterion
    (`docs/analysis/render-modern-systems.md` §2.1, §5).
  - The hardware cursor (row 5) we already have.

**Recommendation:** treat Klei's "graphics improvements" as a **presentation-layer
feature set (resolution + filter + cursor), not an art upgrade**. The only item
worth a design decision is the widescreen map viewport; everything else Klei does
is either already ours (palette pipeline, nearest zoom, palette shadows, hardware
cursor) or a filter we intentionally reject. A "quality improvement without
re-drawing" is therefore **not available** from the Klei oracle beyond these
presentation toggles.
