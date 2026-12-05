# art-bank — the remaster art bank (Phases 0–5)

The tool of the `docs/development/hd-art-production.md` track: **a bank
of HD-art sources** + a run through the encoder + gates.

Phase 0 assembled the identity bank of all classes (exact nearest `×S`) and
verified on it the final transport, the encoder and the VRAM accounting.
**Phase 1** replaced the unit sprite placeholders with xBRZ in the index domain
and put the ×2 index maps through the lossless path (variant b: RGBA8 + zstd),
not through UASTC. **Phase 2** moved the map tiles to xBRZ with quantization
into the **map palette** (`.WRL`), added **seam control** (checking all
neighboring tile pairs of the 24 maps) and **sheets with context** for the
external AI (3×3 neighboring tiles per sheet, the center cut out after the
upscale). **Phase 3** returned the unit sprites to exact nearest (identity —
the original look) and moved **all** the `MAX.RES` interface pictures (536
entries: buttons/fields/lists `SimpleImage` and menu/dialog backgrounds
`BigImage`, including `FRAMEPIC`/`PANELTOP`/`PANELBTM`) to identity → xBRZ
×2/×4 → quantization into the **picture's own palette** (the window palette for
`SimpleImage`, its own palette for `BigImage`) with exact nearest coverage.
Shadows, fonts and the procedural `ui_*` slots stay an exact nearest upscale.
**Phase 4** — the owner's decision after the algorithmic-scaler sweep: the unit
sprites are **accepted on xBRZ 1.8** (preview → index quantization → exact
coverage, `--sprite-mode xbrz` is now the default `extract` mode; `identity`
remains the reference). **Phase 5** — the owner's 2026-12-01 decision:
**hybrid UI** — the large interface pictures (all `BigImage` + `SimpleImage`
≥ 6400 px², 81 of 536) take the accepted AI render ×4, the small ones (455)
stay on xBRZ; the `extract --ui-mode hybrid` mode, the recipe pins the
threshold and the list. Separately extracted are **portraits** (their own
directory, a manual remaster) and the **interface AI experiment**
(`preview-ui`/`quantize-ui`, see below) — its artifact is the Phase-5 input.

A standalone Cargo project (its own `Cargo.lock`), like `remaster-encode`: not
part of the `game-client` workspace, contains no game code, reads `origins/max-original/`
through the client decoders (`max_assets`/`max_render`) and the client tables
(`max_app::assets::{UNIT_SPRITES, WORLD_ASSETS}`), and does the VRAM accounting
with the `max_app::hd::HdStats` types — the same ones as `HdPresenter::stats`.

## Commands

```sh
cd qa/tools/art-bank

# 1. Bank: max-brh-assets/hd/sources_x2|sources_x4/*.png + meta/
#    (tiles — xBRZ + map palette + seam lock; interface pictures — hybrid:
#     large ones from the AI artifact, small ones xBRZ (Phase 5); unit sprites — xBRZ 1.8 +
#     index quantization (Phase 4); shadows, fonts and ui_* — nearest)
cargo run --release -- extract                 # ×2 and ×4, the mode from recipe.json
cargo run --release -- extract --scales 2      # only ×2
cargo run --release -- extract --ui-mode hybrid   # hybrid UI (large ones — AI)
cargo run --release -- extract --ui-mode xbrz     # reference: the whole interface on xBRZ
cargo run --release -- extract --sprite-mode identity   # reference: exact nearest
cargo run --release -- extract --tile-mode identity   # comparison: exact nearest

# 2. Sheets for the external AI (tiles, see the section below)
cargo run --release -- preview-tiles           # <repo>/target/ai-tiles/{singles,sheets,manifest.json}
cargo run --release -- preview-tiles --world GREEN_1 --grid 3
cargo run --release -- quantize-tiles --in ../../../target/ai-tiles-upscaled \
    --manifest ../../../target/ai-tiles/manifest.json --scales 2

# 3. Seams: a report over all neighboring pairs of the 24 maps (the bank or a mode)
cargo run --release -- seams                   # the bank on disk
cargo run --release -- seams --mode xbrz-locked --scales 2,4
cargo run --release -- seams --mode xbrz       # raw xBRZ-one-by-one (an experiment)

# 3a. Portraits: a separate directory (not the bank), see the section below
cargo run --release -- portraits               # max-brh-assets/hd/portraits/ + manifest.json

# 4. External AI (sprites, the owner's experiment)
#    preview by default puts the sprite on opaque MAGENTA (255,0,255):
#    Real-ESRGAN is a three-channel model and reads a transparent background as black.
cargo run --release -- preview                 # target/ai-preview/sources_x2|x4
cargo run --release -- preview --background NONE          # direct RGBA export
cargo run --release -- preview --only BOMBER --scales 4   # one resource for a run
cargo run --release -- quantize --in target/ai-upscaled \
    --out target/art-bank-quantized            # error diffusion off
# 4a. Per-frame palette stability: AI vs the identity bank
cargo run --release -- stability --in target/art-bank-quantized --scales 4 --only BOMBER
cargo run --release -- freeze                  # accept the PNGs on disk into the freeze list

# 4b. Preview of the bank's index maps: R=index, A=coverage → RGBA (the identity palette,
#     full brightness) to eyeball the extract/quantize result
cargo run --release -- render --out ../../../build/review/bank
cargo run --release -- render --in ../../../target/art-bank-quantized \
    --out ../../../build/review/quantized --only unit_sprite_BOMBER --scales 4
cargo run --release -- render --in ../../../target/art-bank-quantized --background MAGENTA \
    --out ../../../build/review/quantized-magenta --only BOMBER --scales 4

# 4c. External AI (interface): identity source-size preview on magenta → AI ×4 →
#     quantization into the picture's own palette with the original's mask
cargo run --release -- preview-ui --scales 4 --out target/ai-ui/preview  # 536
cargo run --release -- quantize-ui --in target/ai-ui/ai-x4
#     → target/art-bank-ui-quantized/sources_x4 + ui-quantize-report.json

# 5. Encoding: target/remaster/*.ktx2 + remaster-manifest.json
cargo run --release -- encode                  # per-tag transport, see below
cargo run --release -- encode --verify         # + the determinism self-check
cargo run --release -- encode --out ../../../target/remaster-run2

# 6. Gates: cross-check the PNGs and the decoded .ktx2 against the source, check the
#    lossless transport, the tile palette, the seams and reproduce ×4
cargo run --release -- check                   # fail on G0/G1/G2/G2'''/G2'/G2''/tile-G2/G3/G5 violations
cargo run --release -- check --strict          # + the picture-class gate
```

`--root DIR` — the repository root (the directory with `origins/max-original/MAX.RES`);
without it, the search goes up from the current directory.

## Bank layout

```
max-brh-assets/hd/
  sources_x2/<tag>.png      presentation scale 2
  sources_x4/<tag>.png      presentation scale 4 (not in git: reproducible)
  meta/recipe.json          how the sources were obtained (method, counters, model=null)
  meta/sources.sha256       the freeze list: the SHA-256 of every PNG (sha256sum format)
```

`sources_x2/` and `meta/` are committed; `sources_x4/` is an artifact
(`.gitignore`): the owner's 2026-11-29 decision, restoration with one command
`cargo run --release -- extract --scales 4` (it takes the mode from
`meta/recipe.json`, i.e. it repeats the Phase-5 hybrid UI too).
`meta/sources.sha256` nevertheless contains both scales — that is the ×4
reproducibility contract.

The AI-experiment artifacts (not in git, `target/`):

```
target/ai-tiles/
  singles/<base>.png                     one 64×64 tile per unique texture
  sheets/<base>_sheet3x3.png             a 192×192 sheet: the center — the target tile, around it the 8 real map neighbors
  manifest.json                          grid, tile_side, center, world, tags (all texture tags)
target/ai-tiles-upscaled/                the AI output (the same file names, ×S)
target/art-bank-quantized-tiles/         sources_x<S>/<tag>_x<S>.png after cutting/quantization
target/ai-ui/quantized/sources_x4/       the accepted AI ×4 chrome — the hybrid bank input (Phase 5):
                                         `chrome_<RES>_x4.png`, 536 files, quantization + mask
```

**The file name = the manifest tag** (`max_assets::remaster`), no mapping table:
the encoder reads the directory and gets exactly the tags the client resolves.

| class | tag | payload | transport |
|---|---|---|---|
| map tiles | `terrain_tile_<WORLD>_<ID:03>_x<S>` | RGBA, the `.WRL` palette baked (except the cyclic slots 96–127: water/indicators, the runtime keeps an HD index map for them); xBRZ + quantization into the map palette + seam lock | ETC1S |
| ×2 sprites | `unit_sprite_<RES>_<FRAME:03>_x2` | an index map: `R` = index, `A` = coverage; xBRZ 1.8 + index quantization (Phase 4) | **RGBA8 + zstd (lossless)** |
| ×4 sprites | `unit_sprite_<RES>_<FRAME:03>_x4` | an index map; xBRZ 1.8 + index quantization | **RGBA8 + zstd (lossless)** |
| shadows | `unit_shadow_<RES>_<FRAME:03>_x<S>` | a mask: `R` = darkening level, `A` = 255 | UASTC |
| chrome | `chrome_<RES>_x<S>` | RGBA, the picture palette baked, `A = 0` — the cutout; the large ones (81) — the accepted AI ×4 (×2 — its nearest half), the small ones (455) — xBRZ (Phase 5) | ETC1S |
| UI slots | `ui_<SLOT>_x<S>` | the RGBA prototype of the procedural `max_render::ui` frame | ETC1S |
| fonts | `font_<FONT>_x<S>` | a coverage atlas: `A` = «ink» | UASTC |

`<RES>` of a shadow is the **body** resource name, not the shadow's:
`HdSpriteBank::load` asks `sprite_shadow_tag(<sprite_name>, …)`, so the bytes
of `S_TANK` lie under the tag `unit_shadow_TANK_000_x2` (not `…_S_TANK_…`).

`meta/sources.sha256` — the freeze contract: `extract` writes it, `check`
verifies both the files and the list itself (an unfrozen source = a failure).
`freeze` rewrites the list from the actual PNGs on disk — that is the
**acceptance** step of an artist/AI edit, not a generator.

### UI slots

The six `UiBox::ALL` slots are drawn **by the client itself** — `render_ui` with
the default theme on the nominal logical field `64×16` — and upscaled `×S`:
`ui_background`, `ui_panel`, `ui_button`, `ui_button_hover`,
`ui_button_disabled`, `ui_selection`. This is a base prototype for Phase 4, not
a «drawn imitation»: `HdUiSkin::paint_box` stretches the texture to the widget
rectangle, the geometry stays logical.

## The index domain: xBRZ + quantization (Phase 1)

A sprite is not a picture: `R` — the palette index, `A` — the coverage; the
index is repainted at runtime (teams, brightness, cycles). So the upscale goes
in three steps (`art-bank::scale`):

1. **Preview.** The frame is expanded through the **game's system palette** —
   `FRAMEPIC`'s own palette for slots `0..64`/`160..256` (the same one the
   runtime paints indices with: `max_app::assets::system_palette`, the 6-bit DAC
   truncation) — into ordinary RGBA; transparent texels stay `A = 0`. This is
   the only representation xBRZ (and the external AI) sees. `COLOR.PAL` is **no
   good** for the quantizer: in slots `9..32` and `64..160` it has the
   placeholder magenta `(53, 1, 63) · 4`, so all shades of smoke and lights got
   the same RGB, and the «smaller index» tie-break collapsed factory smoke to
   slot 9 (light blue) or 15 (red) — the «blue smoke»/«red steam» defects
   (`docs/analysis/tape-factory-anims.md` §2). Slots `64..160` in the
   file are magenta too (the original replaces them with the planet's `.WRL`
   palette when loading the map); choosing the canonical planet for the
   quantizer distances is the Graphics Programmer's decision, smoke lives in
   `17..31`.
2. **xBRZ ×2/×4** over the preview (the `xbrz-rs` crate, an xBRZ 1.8 port).
   xBRZ is a directed-edge algorithm: it preserves the block structure of pixel
   art but **blends** corner pixels. Therefore a naive upscale of the `R`
   channel would invent new indices.
3. **Quantization.** Each preview texel maps to the **nearest index of the
   source frame's index set** (not the whole palette): team slots cannot
   «spread». On an equal RGB distance the **smaller index** wins — a
   deterministic tie-break. `G`/`B` = 0.
4. **Coverage** — not from xBRZ: it is the exact `×S` nearest of the source
   frame's coverage, so the silhouette cannot drift by construction (G1).

`unit_sprite_*_x2/x4` in the bank — the result of exactly this path;
`png::index_set` is no longer the G2 reference, the reference is the index set
of the **original** frame (`Asset::origin_indices`).

### Phase 5: hybrid UI (large ones — AI, small ones — xBRZ)

The owner's 2026-12-01 decision: the interface is split by source area. **Large
ones** — all `BigImage` (39 menu/dialog backgrounds) plus all `SimpleImage`
with an area ≥ **6400 px²** (42 panels/frames/bars) — **81** pictures; **small
ones** — the remaining **455** (buttons, fields, lists, icons). The large ones
take the accepted `realesrgan-x4plus` AI render ×4 (quantization into the
picture's own palette, coverage — the exact nearest of the source alpha), their
×2 is the same AI ×4, reduced by a **2:1 nearest** (even texels): the palette
and the silhouette are preserved exactly, without resampling. The small ones
stay on xBRZ ×2/×4.

```sh
# 1b. Hybrid: large ones from the accepted AI artifact, small ones xBRZ
cargo run --release -- extract --ui-mode hybrid
#     without --ui-mode, extract repeats the mode from meta/recipe.json (the accepted bank);
#     --ui-mode xbrz — the reference without AI
```

The recipe pins `ui_mode`, `ui_large_ai: true`, `ui_large_min_area_px2: 6400`,
the `ui_split` counters and the `ui_hybrid.large_names` list. The AI artifact
(`target/ai-ui/quantized/sources_x4`, outside git) is a reproduction **input**
on par with `origins/max-original/`: `extract` refuses to build hybrid without it, and
every file is checked for the «canonical» form (`AiSource::x4`: the size exactly
×4, the colors ⊆ the picture palette, the alpha = the exact nearest of the
source — re-quantizing the artifact must be an identity). `check` additionally
cross-checks the threshold and the large list recorded in the recipe against
the data.

### External AI (`quantize`)

`preview` exports the preview, `quantize` takes the AI's RGBA picture and does
steps 3–4: restricting the index set to the source frame, the nearest index by
the preview palette, the deterministic tie-break, coverage = the nearest of the
original. **Error diffusion is off by default**; `--error-diffusion` enables
Floyd–Steinberg (inside the silhouette only) for the experiment — the index set
and the coverage do not change. The AI picture size must be exactly `×S`: a
resize would move the silhouette, and the coverage is taken from the original
anyway.

**Preview background (`--background`).** Real-ESRGAN is a three-channel model:
a direct RGBA export with transparent texels reaches the network as a black
rectangle around the sprite, and the model paints a dark halo and invented
colors (the first run's result). Therefore `preview` by default **composites
the frame on opaque magenta `(255, 0, 255)`**: the layer is put only under
`A = 0` texels, the palette colors and their alpha are untouched, the file is
fully opaque. `--background NONE` restores the former transparent export. The
alpha is not lost where it matters: `quantize` takes the coverage from the
**original** frame (exact nearest), and texels outside the silhouette are
skipped before the index search, so the magenta field can become neither an
index nor coverage. The «no background leak» check is part of the review run
(`verify.py`: `alpha_mismatch = 0`, `payload_leaks = 0`).

**Per-frame palette stability (`stability`).** The AI works frame by frame, and
quantization does not stop neighboring frames from «jumping» over index
fractions even with an almost unchanged picture — in the game that is
flickering. `stability` computes per frame the index histogram over the painted
texels, per neighboring pair — the total variation distance (`0` — the same
mix, `1` — disjoint), and compares the AI against the identity bank of the same
resource. The pair tolerance:
`factor × max(the pair's identity drift, the average identity drift) + floor`;
by default `--factor 2.0`, `--floor 0.01`. An excess → `FAIL` and exit code 1.
This is a separate command, not a `check` gate: the AI candidate lives in its
own directory until the owner accepts it.

### Result preview (`render`)

`render` is a visual control, not a bank step. The on-disk index map stores
`R` = palette index and `A` = coverage, so in a viewer it looks like a «red
mask». The command substitutes the palette color for every painted texel
(identity LUT, **full brightness** — the same rule as `scale::preview_rgba`)
and leaves the unpainted texels fully transparent:

```sh
cargo run --release -- render --out DIR           # the bank: sources_x2 and sources_x4
cargo run --release -- render --in DIR --out DIR  # any directory with <tag>.png (AI/quantization)
cargo run --release -- render --only unit_sprite_BOMBER --scales 4 --in ... --out ...
cargo run --release -- render --background MAGENTA ...   # a background under transparent texels
```

Only `unit_sprite_*` are written (the bank's only palette-index class; shadows
and fonts are not palette maps and are counted skipped). `--only PATTERN` — a
repeatable case-insensitive tag-substring filter. The output is flat:
`<out>/<tag>.png`, the tag already contains the scale. `--background MAGENTA`
(default `NONE`) puts opaque magenta under `A = 0` — so the identity and the
AI-quantized frame can be compared on one field, without confusing
«transparency» and «black».

## Tiles: xBRZ, map palette, seams and sheets (Phase 2)

A tile is not an index map: the `.WRL` palette is already **baked** into RGBA,
and the renderer draws the finished picture with nearest sampling. So the
pipeline is different (`art-bank::tile_scale`):

1. **xBRZ ×2/×4** over the RGBA tile (or over a `3×3` sheet, see below). No
   preview is needed: a tile is an ordinary picture. xBRZ blends colors,
   including at the edge.
2. **Quantization into the map palette.** Every output texel maps to the
   nearest color of **this map's** `.WRL` palette (not the tile's index set and
   not the sprite palette). On an equal RGB distance the **smaller palette
   index** wins — a deterministic tie-break. The result is pre-baked RGBA
   again, so the R3 contract, the ETC1S transport and the loader do not change.
3. **Seam lock.** xBRZ processes a tile in isolation and blends a transparent
   OOB pixel into the outer edge; two independent tiles no longer meet the way
   they did in the original. The lock overwrites the outer strip of
   `SEAM_BAND = 2` output texels of each edge with the exact nearest expansion
   of the source edge. Neighboring tiles meet with exactly the colors of the
   source map, **by construction**. This discards 1–2 output AI/xBRZ pixels
   along the perimeter — exactly the strip the seam gate checks.

**The exception — the cyclic slots 96–127 (water).** The bank still stores one
RGBA per tag: the palette is baked and the ETC1S transport is unchanged. But
the original rotates the system-palette slots 96–127
(`World::UpdateColorAnimations`), so water/ice animate. The client builds for
such a tile an **HD index map** (1 B per HD texel,
`max_render::hd_terrain::HdTile`) and repaints it per frame from an 8-bit
palette snapshot; static tiles are drawn with the pre-baked pixels. This is a
runtime layer, it is not part of the bank and the manifest; `check` counts its
bytes in the G5 VRAM gate.

The `extract --tile-mode` modes:

| mode | what it does | seams |
|---|---|---|
| `xbrz-locked` (default) | xBRZ per tile + quantization + lock | **0** |
| `identity` | exact nearest (Phase 0) | 0 |
| `xbrz` | raw xBRZ per tile + quantization | drift (see below) |
| `sheet` | xBRZ over a `3×3` sheet, cutting the center + quantization | drift |
| `sheet-locked` | the same + lock | **0** |

### Seam control

The gate compares **every unique neighboring pair** of tiles of all 24 maps
(horizontal and vertical, dedup `(world, axis, first id, second id)`) in the
1–2 px strip after scaling/quantization. The metric over the boundary row:

* **drift** — the color of one of the pair's two edges differs from the source
  (i.e. «the same relative colors» are not preserved);
* **relation** — the pair's equality/inequality changed (a solid source edge
  became ragged or vice versa).

`seams` prints the report and exits 1 on drift; `check` does the same for the
bank on disk (gate G3). Measurements (65591 unique pairs = 32034 horizontal +
33557 vertical; 4 197 824 boundary rows per scale):

| mode | ×2: pairs / rows drift | ×2: relation | ×4: rows drift | ×4: relation | max Δ |
|---|---:|---:|---:|---:|---:|
| `identity` | 0 / 0 | 0 | 0 | 0 | 0 |
| `xbrz` | **65591 / 3 579 899 (85.3 %)** | 65569 pairs, 924 349 rows | **2 965 840 (70.7 %)** | 65564 pairs, 849 216 rows | 196 / 255 |
| `sheet` | **65591 / 3 683 953 (87.8 %)** | 65580 pairs, 1 043 091 | **3 619 363 (86.2 %)** | 65586 pairs, 1 478 056 | 203 / 255 |
| `xbrz-locked` | **0 / 0** | 0 | **0** | 0 | 0 |
| `sheet-locked` | **0 / 0** | 0 | **0** | 0 | 0 |

Conclusion: **xBRZ-one-by-one rips the seam on all 65591 pairs** (70–88 % of
the boundary rows drift). A context sheet alone does not heal it: each tile is
cut from its own sheet (its own center), and two independent upscales give
different colors at the joint — at `×4` the relation drift is even worse (35 %
of rows). Therefore `xbrz-locked` goes into the bank: xBRZ gives detail inside
the tile, while the edge stays the original's edge. For AI the same principle:
the sheet gives context, the lock guarantees the seam.

### Context sheets for AI (`preview-tiles`)

`preview-tiles` writes per **unique texture** `(map palette, tile pixels)`:
`singles/<base>.png` (64×64, for the xBRZ comparison) and
`sheets/<base>_sheet3x3.png` (192×192: the center — the target tile, around it
8 real map neighbors) plus `manifest.json` (grid, the center tag, `world`, all
texture tags). There are **2567** unique textures (matches the plan), they
cover **6939** tags: 6 stock palettes are shared by 24 maps, so one AI sheet
serves the tags of several maps with the same palette; quantization for them is
one and the same palette.

`quantize-tiles` takes the AI output by file name, cuts the center
(`offset = (grid/2)·64·S`), quantizes into the map palette and **always**
applies the seam lock, then writes `sources_x<S>/<tag>_x<S>.png` for all the
group's tags. The AI picture must be exactly `64·grid·S` (192·2 = 384 or
192·4 = 768); any other size — a skip. The same output can be processed with
`--scales 2` or `--scales 4` (the scale is derived from the size).

## Phase 3: all interface pictures; Phase 4: sprites on xBRZ

**Sprites (Phase 4).** The owner's decision after the sweep: `extract` by
default (`--sprite-mode xbrz`) writes `unit_sprite_<RES>_<FRAME>_x<S>` as xBRZ
1.8 over the preview → the nearest index of the **source frame's index set** →
coverage by the exact nearest of the original. `--sprite-mode identity` remains
the reference (an exact nearest upscale of the index map), while
`epx`/`scalefx`/`hqx` are the sweep candidates. The mode is recorded in
`meta/recipe.json`, and `reproduce ×4` re-derives the bank with the same mode.
The transport did not change — RGBA8 + zstd, so `R`/`A` decode bit-for-bit
(G2').

**Interface.** The `chrome_*` class is extended from three pictures to **all
536** `MAX.RES` interface entries (536 per scale, 1072 tags in the bank):

* `497` `SimpleImage` — buttons, fields, lists, bars, dialog frames; drawn with
  the window palette (`FRAMEPIC`), the transparent index — the cutout (`A = 0`);
* `39` `BigImage` — menu and dialog backgrounds (`MAINPIC`, `PLANETSE`,
  `PREFSPIC`, `ENDGAME*`, …), each with **its own** palette;
* the enumeration — the common classifier `max_assets::interface` (the same as
  `max-resources-viewer`: `simple` of the exact size `8 + w·h`, `big` with a
  sane header, no cursors/shadows/`misc` icons).

Each picture's pipeline:

1. identity-RGBA: indices through the palette (the window's or its own), the
   transparent index → `A = 0`;
2. the cutouts are filled with the nearest opaque color, so xBRZ does not blend
   black into the edge; xBRZ ×2/×4;
3. quantization of every output texel into **this picture's palette** (equal
   distance — the smaller index; a deterministic tie-break);
4. coverage — the exact nearest of the source `A`, so the button silhouette
   does not drift and the cutout stays a cutout.

The client (`max_render::hd_ui`) resolves these tags **lazily by name** and
keeps the decoded textures in a bounded LRU cache (12 MiB at ×2, 32 MiB at ×4):
only the actually drawn pictures load to the screen, not all 536. Therefore the
G5 VRAM quota counts «3 chrome pictures + the UI cache budget», not the whole
bank.

## Variant (b): zstd/RGBA for the sprite index domain

The reason: a UASTC 4×4 block at ×2 covers four source texels; the quantized
endpoints do not represent all four palette indices, and `R` drifts (measured
in Phase 0: 7.2 % of texels, 1514 of 1530 frames, delta up to 10). After the
xBRZ switch the same effect appeared at ×4: the xBRZ output is no longer
block-constant, so a UASTC 4×4 block again represents four **different**
indices. The Phase-1 measurement: `unit_sprite_*_x4` through UASTC gives
279 746 texels with an index outside the source frame's set. Therefore the
lossless path is applied to **all** body frames (×2 and ×4), while UASTC stayed
for shadows and fonts (it encodes binary channels exactly).

* **R2 (`remaster-encode`).** `TagPlan::RgbaZstd` for `unit_sprite_*`:
  a `Texture2` is created in `VK_FORMAT_R8G8B8A8_UNORM`, then
  `deflate_zstd(19)` (the `ktx-rs` crate, pure-Rust `zstd-pure-rs`) and
  `write_to_memory` → `<tag>.rgba.ktx2` (one file instead of two Basis
  variants). The zstd level is the `ZSTD_LEVEL` constant, recorded in the
  manifest; the encoder is deterministic.
* **R1 (`max_assets::remaster`).** `decode_ktx2` recognizes the container by
  `vkFormat = R8G8B8A8_UNORM` (37) and the `KTX_SS_ZSTD` (2) or `NONE` (0)
  scheme, reads the level index and inflates the level through `ruzstd` (pure
  Rust), without invoking the Basis transcoder. The other tags go the old
  `basisu` way.
* **Gate.** `check` requires for these tags a **bit-for-bit** match of the
  decoded RGBA against the PNG (G2' lossless transport). The UASTC drift in the
  index domain no longer participates.

## Gates (`check`)

`check` re-derives the sources from the game data (xBRZ + map palette + seam
lock for tiles, xBRZ + index quantization for bodies (per `meta/recipe.json`),
the interface pictures per the recipe mode — xBRZ for the small ones and the
re-verified AI ×4 for the large ones, nearest for the rest) and compares them
against **two** things: the PNGs on disk and the `.ktx2` decoded through the R1
loader.

| gate | what it checks | strictness |
|---|---|---|
| G0 source identity | PNG == the re-derived `×S` source (xBRZ+palette+lock for tiles, the interface per the recipe mode — xBRZ for the small ones, the accepted AI ×4 for the large ones, xBRZ+index quantization for bodies per the recipe, nearest for the rest) | hard |
| G1 silhouette without drift | the `A` of the index-domain assets == the exact nearest of the original's coverage; tiles are opaque | hard |
| G2 indices ⊆ source | the decoded sprite `R` — only the indices of the **original** frame | hard |
| G2''' palette and cycle groups | the quantizer palette is the system `FRAMEPIC` (no `COLOR.PAL` placeholder), and every cycle group `9–31` of the source frame stays represented in the bank (smoke `17–31` does not ride into the lights `9–16`; a group may disappear only into the same color of another group — palette duplicates like `19/23/25`) | hard |
| tile G2 palette | every source tile texel is a color of its map's `.WRL` palette, `A = 255` (the PNG check, not ETC1S) | hard |
| G2' lossless transport | the RGBA8 + zstd sprites (×2 and ×4) decode bit-for-bit with the PNG | hard |
| G2'' shadows/fonts | the mask `R`/`A` and the atlas `A` match exactly | hard |
| G3 tile seams | all 65591 neighboring pairs meet with the original's colors in the 1–2 px strip | hard |
| G5 VRAM | the decoded match layers ≤ 105 MiB (×2) / 420 MiB (×4), including the cyclic-tile index maps; chrome — 3 pictures + the lazy UI-cache budget (12/32 MiB), not all 536 | hard |
| freeze | every bank file is in `meta/sources.sha256` and unchanged | hard |
| reproduce ×4 | a fresh `extract --scales 4` (the mode from the recipe, including hybrid) matches `meta/sources.sha256` byte-for-byte | hard |
| split recipe | `ui_large_min_area_px2` and `ui_hybrid.large_names` match the data (Phase 5) | hard |
| picture classes | the ETC1S difference of tiles/chrome/UI (the tile RGB drift — reported only); the UI palette and opacity are not gated | only with `--strict` |

### ×4 reproducibility (the CI gate)

`sources_x4` is not committed, so CI without `origins/max-original/` cannot rebuild it:
`extract` is deterministic (xBRZ + quantization into the map palette + seam
lock for tiles, xBRZ for the small interface pictures, xBRZ + index
quantization for bodies (the mode from `meta/recipe.json`), nearest for the
rest), but reads the original's licensed data. In the hybrid mode the second
reproduction **input** becomes the accepted AI artifact
`target/ai-ui/quantized/sources_x4` (also outside git): `extract` verifies each
of its files (`AiSource::x4`) and assembles the large pictures from it, so the
replay matches byte-for-byte when both inputs are present. The gate is
implemented in `check` and in the integration test `tests/reproduce.rs`; both
skip themselves without `origins/max-original/MAX.RES` and fail on any mismatch:

- `check` (when the data is present) puts a fresh ×4 extract into
  `target/art-bank-reproduce/sources_x4` and compares the SHA-256 of every file
  against the `sources_x4/…` lines of `meta/sources.sha256`; the report — the
  `reproduce x4` line, the verdict — in the Gates table;
- `cargo test --test reproduce` — the same replay as a test.

Insurance against encoder-version drift: `Cargo.lock` is pinned, and the
`image`/PNG encoder and `xbrz-rs` are part of the reproducible result. If the
bytes change for the same source, the gate fails — a signal to re-freeze
`meta/sources.sha256` by a conscious decision.

```sh
cargo run --release -- check               # the full run, including the ×4 replay
cargo test --test reproduce                # the standalone gate
cargo run --release -- extract --scales 4  # restore sources_x4
```

## The owner's AI experiment (sprites)

The portrait AI experiment is rejected by the owner. The current candidate is
**unit sprites** on the common Real-ESRGAN model (`realesrgan-x4plus`), but
with a fixed input. The first run's diagnosis: the model was fed an RGBA
preview with a transparent background; Real-ESRGAN is a three-channel network,
transparent texels with zero RGB read as a black rectangle, and the model
paints a dark halo and invented colors («sludge»). The second problem — an
unstable frame-to-frame palette (flickering).

The fixed pipeline (the example — BOMBER, ×4):

1. **Preview on an opaque background** — `MAGENTA` by default:

   ```sh
   cargo run --release -- preview --scales 4 --only BOMBER \
       --out ../../../build/ai-experiment/bomber-bg/preview
   # → <out>/sources_x4/unit_sprite_BOMBER_000_x4.png … 016  (source-size, opaque)
   ```

   `--background NONE` restores the direct RGBA export (for comparison).

2. **AI upscale exactly ×4** (file name = tag, PNG):

   ```sh
   & "C:\Program Files\Upscayl\resources\bin\upscayl-bin.exe" `
       -i build\ai-experiment\bomber-bg\preview\sources_x4 `
       -o build\ai-experiment\bomber-bg\ai-x4 `
       -n realesrgan-x4plus -s 4 -m tools\ai-upscale\engine\models -f png
   ```

3. **Quantization** into the index domain (the coverage and the index set — of
   the original):

   ```sh
   cargo run --release -- quantize --in ../../../build/ai-experiment/bomber-bg/ai-x4 \
       --out ../../../build/ai-experiment/bomber-bg/quantized --scales 4
   ```

4. **The per-frame stability gate** (flickering):

   ```sh
   cargo run --release -- stability --in ../../../build/ai-experiment/bomber-bg/quantized \
       --scales 4 --only BOMBER
   # tolerance: factor × max(identity pair drift, identity average) + floor; 2.0 / 0.01
   ```

5. **The review package**: `render` of the identity and the AI-quantized on one
   background (`--background MAGENTA`), plus a report with numbers (`stability`
   + an independent coverage/index check). The BOMBER run and its numbers — in
   `build/ai-experiment/bomber-bg/review/README.md` (an artifact, outside git).

Acceptance criteria: `stability` PASS; `alpha_mismatch = 0`,
`index_escapes = 0`, `payload_leaks = 0`; visually — a silhouette without
drift, colors from the original's palette, no colored halos/artifacts at the
edges. The final verdict is the owner's.

`check` hard-checks G1/G2/G2' on the accepted files. `reproduce ×4` re-derives
the **deterministic** bank; an AI-replaced ×4 file is not reproducible by this
path by design and is recorded in `recipe.json` (model, weights, acceptance
date).

## The owner's AI experiment (tiles, Phase 2)

The goal — to test the anime branch of Real-ESRGAN on the tiles **per map and
without ripping the seams**. The tool stays deterministic: the AI touches only
the sheets, while quantization/lock/acceptance are ours. The section's commands
run from `qa/tools/art-bank`; the AI directories lie in `<repo>/target`,
i.e. are written as `../../../target/...`. The full cycle:

1. **Sheet export** (the center — the target tile, around it 8 real map neighbors):

   ```sh
   cargo run --release -- preview-tiles
   # → <repo>/target/ai-tiles/sheets/<base>_sheet3x3.png   (2567 sheets 192×192)
   # → <repo>/target/ai-tiles/singles/<base>.png           (the same tiles one by one)
   # → <repo>/target/ai-tiles/manifest.json
   ```

   Start with one map (`--world GREEN_1`, 271 sheets) and a few sheets;
   `--grid 5` gives more context (320×320), but more AI work too.

2. **AI upscale.** The model — the anime branch (`RealESRGAN_x4plus_anime_6B`,
   `4x_AnimeSharp`, `realesr-animevideov3`); the general models (BSRGAN/Real-ESRGAN
   general) are rejected by the plan — «blur». Requirements:
   * the whole sheet, no crop/resize: the output exactly `192·S` (384 at
     `S = 2`, 768 at `S = 4`) — `quantize-tiles` derives the scale from the
     size;
   * the file name is kept (`terrain_tile_GREEN_1_000_sheet3x3.png`); writing to
     a flat directory is fine — the search is recursive by name;
   * PNG, RGBA/RGB; the alpha does not matter.

   ```sh
   realesrgan-ncnn-vulkan -i ../../../target/ai-tiles/sheets \
       -o ../../../target/ai-tiles-upscaled/sheets -n realesr-animevideov3 -s 4 -f png
   ```

3. **Cutting the center + quantization into the map palette + seam lock:**

   ```sh
   cargo run --release -- quantize-tiles --in ../../../target/ai-tiles-upscaled \
       --manifest ../../../target/ai-tiles/manifest.json \
       --out ../../../target/art-bank-quantized-tiles --scales 4
   # → <repo>/target/art-bank-quantized-tiles/sources_x4/<tag>_x4.png
   ```

   `--manifest` — the canonical `manifest.json` from `preview-tiles` (by
   default the tool searches for it in `--in`; the AI-output directory usually
   has none).

   The tool cuts the central `64·S` from the sheet, quantizes every texel to
   the nearest `.WRL` palette color (tie-break — the smaller index) and
   **overwrites the outer 2 px** with the exact nearest edge of the original:
   the AI cannot rip the seam. For a one-tile experiment there is
   `--mode singles` (no sheet needed), but the seams there hold only by the
   lock, and the AI sees no context — not recommended for acceptance.

4. **Visual acceptance.** Open the sheet, the AI output and
   `sources_x<S>/<tag>.png` side by side (Aseprite/Krita, RGBA). Check: no
   colored artifacts and no «blur», the palette did not ride off, no new lines
   at the neighboring-tile joint. The lock guarantees mathematically that the
   edge is the original; eyeball the tile interior.

5. **Acceptance into the bank** (after the visual OK; one map at a time is fine):

   ```sh
   cp ../../../target/art-bank-quantized-tiles/sources_x4/terrain_tile_GREEN_1_000_x4.png \
      ../../../max-brh-assets/hd/sources_x4/
   # record in meta/recipe.json: model, weights_sha256, parameters, acceptance date
   cargo run --release -- freeze --scales 4
   cargo run --release -- encode --scales 4
   cargo run --release -- check --scales 4
   ```

   `freeze` rewrites `meta/sources.sha256` from the actual files. `recipe.json`
   — by hand: `model`, `weights_sha256`, the date. **Important:** G0 and
   `reproduce ×4` check the **deterministic** bank; an accepted AI tile differs
   from the `extract` source by design (like the AI sprites in Phase 1). The
   tile acceptance gates: G1 (opacity), tile G2 (colors ⊆ the map palette), G3
   (seams = 0) — they are green on the AI file too, because `quantize-tiles`
   applies the quantization and the lock.

6. **Limitations.** `sources_x4` is not committed; after an AI replacement the
   ×4 file is restorable only from the freeze list (not `extract`), so the
   model and the weights must be in `recipe.json`. For ×2 the output must be
   exactly 384 px: use `-s 2` with a 2× model; downscaling the ×4 output is not
   recommended (it blends colors again, although the lock and the palette would
   survive it).

## Portraits: a separate directory (not the bank)

Unit portraits are **not part** of the bank and are not encoded: the owner
remasters them himself, and the client does not resolve these tags yet. The
`portraits` command writes identity previews into `max-brh-assets/hd/portraits/`
(files in git, `target/` not involved):

```
portraits/<RES>/portrait.png        the static P_* 300×240
portraits/<RES>/frames/<NNN>.png    the F_* → *.FLC frames 128×128
portraits/manifest.json             RES → tags, sizes, SHA-256, missing
portraits/README.md                 the tag contract
```

Tags: `unit_portrait_<RES>_x<S>` (static) and
`unit_portrait_<RES>_f<NNN>_x<S>` (frame), `<RES>` — the `SC_UNITS` token,
`<S>` — 2 or 4, `<NNN>` — the zero-based frame number. Indices are expanded
with the **window palette `FRAMEPIC`** (the game draws `P_*` with
`palette_from_image = false`, and FLC without a system-palette replacement),
full brightness, `A = 255`; the `P_*` own palette and the FLC palette chunks
are not applied. The original data: **70** `P_*` and **70** FLC (**1085**
frames, 35 animated); `P_MASTER`/`F_MASTER` are absent.

```sh
cargo run --release -- portraits            # re-export the directory + manifest
cargo run --release -- portraits --out DIR  # another directory
```

The directory is a scaffold: for the replacement to work, the tags must be
added to `max_assets::remaster` and the menu/HUD loader, and the files — to
`encode`; the tag contract does not change (see `portraits/README.md`,
`docs/development/remaster-hd.md`, the R5 extension).

## The owner's AI experiment (interface)

The interface is the third AI-experiment branch (after sprites and tiles) and,
like the tiles, the **picture** domain: each picture is quantized into **its
own** palette, not into the index domain. The full cycle:

1. **Source-size preview, composite on magenta** (Real-ESRGAN is a
   three-channel model, the transparent `SimpleImage` cutouts reach it as
   black):

   ```sh
   cargo run --release -- preview-ui --scales 4 --out target/ai-ui/preview
   # → target/ai-ui/preview/sources_x4/chrome_<RES>_x4.png  (536 files, source-size, opaque)
   ```

2. **External AI**: `upscayl-bin -n realesrgan-x4plus -s 4` over the directory.
   On this machine the directory mode loses the Vulkan device after a few dozen
   pictures (`vkQueueSubmit failed -4`) and leaves transparent/noisy PNGs, so
   the run goes **per file** (`tools/art-bank-sweep/run_ui_upscale.py`): a fresh
   process, `-t 128`, a size/MAE/mean-gradient check (the device-loss noise
   ~55 vs ≤22 for a real x4 output) and up to 6 retries. Pictures smaller than
   256×128 are padded with magenta (ncnn spoils the alpha on 29×7 and outputs
   noise on 130×19) and cropped afterwards.

   ```sh
   python tools/art-bank-sweep/run_ui_upscale.py \
     --in target/ai-ui/preview/sources_x4 --out target/ai-ui/ai-x4 \
     --bin "C:\Program Files\Upscayl\resources\bin\upscayl-bin.exe" \
     --models tools/ai-upscale/engine/models --tmp target/ai-ui/tmp-upscale
   ```

3. **Quantization into the own palette + the original's mask**:

   ```sh
   cargo run --release -- quantize-ui --in target/ai-ui/ai-x4
   # → target/art-bank-ui-quantized/sources_x4/chrome_<RES>_x4.png
   # → target/art-bank-ui-quantized/ui-quantize-report.json (per-picture numbers)
   ```

   Every texel of the AI picture maps to the nearest color of **this picture's
   palette** (its own for `BigImage`, the window `FRAMEPIC` for `SimpleImage`;
   equal distance — the smaller index), the coverage — the exact nearest `A` of
   the original, the cutout stays `A = 0`. The AI picture size must be exactly
   `×S`; otherwise a skip. «Drift/stability» for a static picture is not a
   per-frame metric: the report gives the exact-color share, the mean/max Δ per
   channel, the source and result index counts, and the hard zeros
   `coverage_mismatch` and `palette_escapes`.

4. **A/B sheets** (identity ×S nearest vs AI ×S → palette, both on magenta):

   ```sh
   python tools/art-bank-sweep/build_ui_ab.py \
     --preview target/ai-ui/preview/sources_x4 \
     --ai target/ai-ui/ai-x4 \
     --quantized target/art-bank-ui-quantized/sources_x4 \
     --report target/art-bank-ui-quantized/ui-quantize-report.json \
     --out build/ai-ui/review/ab
   ```

   The sample — 15 representatives (menu backgrounds, panels, a dialog,
   buttons, fields, small icons); each sheet is annotated with the report
   numbers. The experiment result is a **candidate**, it does not enter the
   bank: `encode`/`check` see it only after a `freeze` by the owner's conscious
   decision.

**The run result (×4, `realesrgan-x4plus`).** All **536** pictures passed
(536/536 after the per-file retries): **173 306 976** covered texels,
**54.960 %** kept exactly the identity color, the mean Δ **4.49** per channel,
max Δ **255** (point outliers). Hard zeros: `coverage_mismatch = 0` (the mask —
the exact nearest of the original) and `palette_escapes = 0` (every output
color is a palette entry of the picture). The median of the per-picture mean Δ
— **20.1**: on large backgrounds and panels the drift is small (47 pictures
≤ 5), the bulk is 10–50; worst are the **small 5–9 px icons** (`EI_HITSY`,
`EI_SPEED`, `EI_AMMO` — up to 121 mean Δ, the AI «eats» the text), that is an
honest limit of the method, not a failure. 23 pictures have a mean Δ ≥ 50.
A/B: `build/ai-ui/review/ab/` (15 sheets + `_contact.png`); the raw numbers —
`ui-quantize-report.json`.

## Bank size and measurements

A run on the reference machine (release, Windows):

| class | tags ×2 | tags ×4 | MiB ×2 | MiB ×4 |
|---|---:|---:|---:|---:|
| terrain_tile | 6939 | 6939 | 164.1 | 404.1 |
| unit_sprite | 1530 | 1530 | 6.9 | 16.2 |
| unit_shadow | 1357 | 1357 | 1.0 | 2.1 |
| chrome | 536 | 536 | 29.3 | 88.0 |
| ui | 6 | 6 | — | — |
| font | 3 | 3 | — | 0.1 |
| **total** | **10371** | **10371** | **201.2** | **510.4** |

The whole bank — **711.7 MiB** (20742 PNGs). The tile `sources_x2` grew from
94.2 to 164.1 MiB (xBRZ detail compresses worse than nearest blocks), `×4` —
from 111.1 to 404.1 MiB; Phase 3 added 536 interface pictures, Phase 4
returned the sprites to xBRZ (6.9/16.2 MiB instead of nearest 4.2/5.7), Phase 5
added AI art to the chrome (29.3/88.0 MiB instead of xBRZ 29.2/66.4: the AI
render is more detailed and compresses worse with the PNG encoder; ×2 barely
changed — it is the downscaled ×4). Only `sources_x2` + `meta/` go into git;
`sources_x4` is an artifact, the reproducibility is confirmed by the
`reproduce ×4` gate.

Important about the commit volume: **the file name = the tag**, so one texture
lies under several tags (6939 tile tags ↔ 2567 unique textures). Git stores
objects by content and deduplicates them: the working `sources_x2` is
201.2 MiB, but the unique blobs are **93.8 MiB** (5104 pcs.), and that is what
the commit adds. On disk, in the working tree, the files still occupy
201.2 MiB.

### Encoding

`encode`: 20742 staged → **20742 tags** (no gaps) → **38424 `.ktx2`**
(**936.3 MiB**) + `remaster-manifest.json` **16.1 MiB**. The `unit_sprite_*`
transport — one file per tag: **3060 zstd files**. The other classes — two
Basis variants each; for tiles, chrome and UI the primary path is ETC1S.
`manifest sha256 = 232b828a5c89020c4db2d205feefca4fb7671b808127d45668c7329284e218e2`
(Phase 5, hybrid chrome). The encoder is deterministic (one thread, `Cargo.lock`
pinned), so a repeated run gives the same manifest and the same SHA-256 of each
of the 38424 files — Phase 5 is verified by **two independent runs** (the
second in `target/remaster-b`): the manifest and all the `.ktx2` matched
byte-for-byte. One thread is the price of determinism; the run is ~44 min on
this machine.

### VRAM (`HdStats`)

| scale | tiles | sprites | shadows | chrome | UI-cache | fonts | VRAM | quota |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| ×2 | 411 (SNOW_5) | 1530 | 1357 | 3 | 12.0 MiB | 3 | **104.3 MiB** | 105 |
| ×4 | 411 (SNOW_5) | 1530 | 1357 | 3 | 32.0 MiB | 3 | **401.0 MiB** | 420 |

`HdStats` counts the sprite/shadow index map as 2 bytes/texel (index +
coverage), so the appearance of the ×2 sprites added **+29.8 MiB** of resident
data. The plan's conservative «+47 MiB» estimate refers to the **decoded RGBA
buffer** (4 bytes/texel): all 1530 ×2 maps in RGBA are ~59.6 MiB, but
`HdSpriteBank` converts the texture into an `HdIndexMap` right away (2
bytes/texel) and keeps no RGBA. The cyclic-slot tiles (water 96–127, 144 of 411
on SNOW_5) additionally keep an **index map of 1 byte/HD texel**: +2.3 MiB (×2)
/ +9.0 MiB (×4) — without it the water does not animate
(`HdTile::index_bytes`). `chrome` — three `HdChrome` pictures (5.9/23.8 MiB);
all 536 interface pictures live in the lazy `HdUiBank` cache, and its
**budget** (12 MiB ×2 / 32 MiB ×4) enters the quota, not the whole bank. The
headroom: ×2 — 0.7 MiB, ×4 — 19 MiB.

### Gates

`check` — **9/9 pass**: G0 (PNG == the re-derived xS source; for the chrome —
the mode from the recipe: 81 large pictures = the re-verified AI ×4 / its
nearest half, 455 small ones = xBRZ), G1 (coverage = exact nearest; tiles
opaque), G2 (indices ⊆ the source frame), tile G2 (the `.WRL` palette, 0
escapes), G2' (the lossless transport bit-for-bit), G3 (seams: **0** of 65591
pairs on both scales), G5 (VRAM; 104.3/401.0 MiB), freeze (20742 files),
reproduce ×4 (**10371/10371**). Additionally `check` cross-checks the
`ui_large_min_area_px2` threshold and the large list recorded in the recipe
against the data: a diverged recipe — a failure. `unit_sprite` on both scales —
**100.000 % exact texels**, 0 index escapes, max delta 0; shadows and fonts —
100 % (UASTC is exact on binary channels). Tiles — ETC1S: exact texels
0.188 % (×2) / 0.280 % (×4), max delta 140/144 — reported only, as before;
chrome/UI — ETC1S: **7.982 %/8.717 %** exact, max delta 255/238, also reported
only (the picture palette and opacity are not gated by the owner's decision;
the palette/coverage of the hybrid PNGs are checked in `AiSource::x4`). The
hard tile gates are the palette (G2), opacity (G1) and seams (G3), and they are
green.

### The live client (`hd_frame_bench`)

A map of 218 tiles, the full bank, release:

```sh
cargo run -p max_app --no-default-features --release --example hd_frame_bench -- \
    --scale 2 --frames 30 --steps 120 --remaster-dir <repo>/target/remaster
```

The numbers below were taken on the Phase-3 identity bank and were **not
re-run** for Phase 4: the transport and the index-map sizes are the same (only
the PNG content changes, while VRAM `HdStats` counts 2 bytes/texel and the
frame time is determined by the number of tiles/sprites), so the table remains
an orientation, not a measurement of the xBRZ bank.

| scale | tiles | sprites | shadows | chrome | fonts | VRAM | substituted | frame |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| ×2 (1280×960) | 218 | **1530** | 1357 | 3 | 3 | 80.5 MiB | 3138 | ~18.9 ms |
| ×4 (2560×1920) | 218 | 1530 | 1357 | 3 | 3 | 322.0 MiB | 3138 | ~66.7 ms |

At ×2 `HdSpriteBank` finds all `unit_sprite_*_x2` (through the zstd path) and
substitutes them; the `SpriteRenderer` fallback no longer participates. Tiles
go through `HdTerrainAtlas`/`HdTile` (RGBA, nearest sampling), so the xBRZ
sources do not change the render path — only the texture content. Panel
pictures go through `HdUiBank` (30 pictures in this run, 0.64/2.56 MiB of
cache). The new run: ×2 median **18.89 ms** (mean 19.10, 52.9 fps, VRAM
80.5 MiB, substituted 3138); ×4 median **66.72 ms** (mean 67.19, 15.0 fps, VRAM
322.0 MiB). VRAM grew by the water index maps: +1.5 MiB (×2) / +5.9 MiB (×4) on
this map; the frame time — within noise relative to Phase 3 (18.7 / 66.3 ms).

## Tests

`cargo test` — module unit tests (`src/*_tests.rs`) and the integration sets:
`tests/transport.rs` (the transport contract through the real R1 loader: UASTC
drifts `R`, zstd/RGBA — bit-for-bit, masks/fonts exact), `tests/full_bank.rs`
(the encoded bank resolves with the **client loaders**:
`HdChrome`/`HdFonts`/`HdUiSkin`/`HdTerrainAtlas`/`HdSpriteBank`; on both scales
1530 frames and 1357 shadows; the test skips itself if `target/remaster` is not
built) and `tests/reproduce.rs` (the ×4 replay against the freeze list). Phase
2 added `src/tile_scale_tests.rs` (palette, tie-break, quantization, seam lock,
the `compare_pair` metric, identity/locked = 0, a spoiled edge = drift, the
center crop) and `src/sheets_tests.rs` (tags, sheet sizes, self-sheet,
manifest). Phase 3 added `src/chrome_tests.rs` (xBRZ + own palette + the kept
cutout, the R5 tag, the 536-picture enumeration) and the common classifier
`max_assets::interface` with its own unit tests (the exact `SimpleImage` size,
the `misc` exclusions, tag dedup). Phase 4 added `src/portraits_tests.rs` (the
`unit_portrait_*` contract, the frame zero-pad, tag uniqueness, index
expansion) and `src/ui_tests.rs` (the `chrome_<RES>_x<S>` parsing,
quantization into the own palette, mask/cutout preservation, the report
aggregates). Phase 5 added `src/hybrid_tests.rs`: the 6400 px² threshold and
the «all `BigImage` + large `SimpleImage`» rule, the counters and the sorted
split list, the 2:1-nearest-reduction exactness (silhouette and cutout), the
`AiSource::x4` refusal on a foreign palette / a shifted mask / a wrong size, the
hybrid ×4/×2 asset, and on the real data — the **536 = 81 + 455** split (39 big
+ 42 simple) with a check of all 81 AI-artifact files. In release `cargo test`
— **137 tests** (129 unit + 1 full_bank + 1 reproduce hybrid ×4 + 6 transport),
0 failed. Some tests need the real data (`origins/max-original/`); without it they
print «skipped» and do not fail.

## The xBRZ dependency license

`xbrz-rs` (like the original xBRZ) is distributed under **GPL-3.0-only**; the
project itself since 2026-11-29 — under **GPL-3.0-or-later** (see the root
`LICENSE`), so the GPL dependency is compatible with the project license.
`art-bank` is a build-time QA tool, it does not enter the client shipment, but
the dependency is recorded in `Cargo.toml` consciously: the decision to use
xBRZ was made by the plan (`hd-art-production.md`). The distribution of a built
`art-bank` is nevertheless subject to the GPL-3.0-only terms of xBRZ itself.
