# HD asset production (the remaster art bank) — plan

Version 0.1 (Graphics Programmer) · 2026-11-29. The code layer is ready (R0–R7); this plan is about the ART ITSELF.

## Scope (the code contract)

R3-R6 tags (remaster.rs), R4 transport (R=index, A=coverage, lossless UASTC), R2 encoder (deterministic bit for bit), VRAM 105/420 MiB, Nearest/PixelArt filters (linear excluded).

## Art bank structure

```
max-brh-assets/hd/
  sources_x2/  sources_x4/   — PNG, name = tag (terrain_tile_*, unit_sprite_*, unit_shadow_*, chrome_*, ui_*, font_*)
  meta/recipe.json           — model+weights SHA-256, parameters, acceptance date
  meta/sources.sha256        — freeze list of the SHA-256 of every PNG (both scales)
```

**Source freeze:** AI is non-deterministic → the output is "frozen" once (PNG + SHA-256 in the manifest); CI does not run the neural networks. The artist edits only the PNG, not the .ktx2.

## Per-class pipeline

- **Upscalers:** xBRZ ×2/×4 — the baseline deterministic layer (sprites/UI/shadows); the Real-ESRGAN anime branch (4x_AnimeSharp and the like) — tiles (as sheets with context, not one by one), backgrounds, chrome, portraits; BSRGAN/Real-ESRGAN general — rejected (soap).
- **Sprite index domain:** AI works on the preview (identity LUT + full brightness); quantization — the nearest index, and the **index set is limited to the indices of the source frame** (team slots will not "creep apart"); coverage A — an exact nearest upscale (silhouette without drift by construction); error diffusion is off by default.
- **Classes:** tiles (AI per map, ETC1S), sprites/shadows/fonts (xBRZ/UASTC), chrome/backgrounds (AI + manual refinement, ETC1S), UI/icons (by hand/xBRZ, AI forbidden), fonts (identity atlas, 0 h).

## Sequence (estimate)

| Phase | What | Costs |
|---|---|---|
| 0 | the `art-bank` tool + an identity bank of ALL classes (nearest ×S, 0 artistic cost) | 3–5 person-days Developer + 1 day owner |
| 1 | units (92/1530 + shadows): xBRZ → quantization → AI experiment on the heroes → batch | 0.5–1 GPU-day + 60–120 h by hand |
| 2 | tiles (2567): AI per map + seam control | 0.5 GPU-day + 30–60 h |
| 3 | chrome + backgrounds (3+38): AI + acceptance | 1 h GPU + 15–30 h |
| 4 | UI/icons/markers (491+70+185): by hand | 40–70 h |
| 5 | fonts: identity | 0 h (+opt. 8–16 h) |

Total: 5–7 person-days of the developer + 150–280 h of the owner, 4–6 weeks part-time; automation ~85%.

## Filtering

**Keep PixelArt, do not bring linear back** (after quantization the art stays pixel; the filter is global; the fractional k are small; FXAA already provides softness). A/B PixelArt vs Linear — after Phase 3, at the owner's wish.

## Gates

G1 silhouette without drift · G2 palette (indices ⊆ source) · G3 the recolor invariant of R4 (8×8×3) · G4 encoder determinism · G5 VRAM quota · G6 PixelPerfect byte for byte · G7 owner acceptance per the RECIPE of a class (not of every asset).

## Owner decisions (2026-11-29)

1. **×2 index sprites (`unit_sprite_*_x2`) are not supplied.** *(Superseded by
   item 5: since Phase 1 they are supplied via lossless zstd/RGBA; below is the
   historical decision and the reason the UASTC path was rejected.)* The art
   bank stores the ×2 PNGs (source and freeze), but `art-bank encode` **skips**
   them — no `.ktx2` is produced. Reason: a UASTC 4×4 block at ×2 covers four
   source texels, the quantized endpoints do not represent all four palette
   indices, and `R` drifts (measured: 7.2 % of texels, delta up to 10). The
   manifest marks them as an **allowlisted gap** with the reason "x2 index
   sprites not supplied: UASTC 4x4 block is lossy on the index channel at x2;
   fallback to x1 identity (0 bytes)"; for these tags the client stays on the
   per-asset fallback (a ×1 frame drawn by `SpriteRenderer` — that is the
   ×2-nearest identity). **×2 shadows (`unit_shadow_*_x2`) stay**: the mask is
   binary, UASTC encodes it exactly.
2. **Git.** The repository takes `max-brh-assets/hd/sources_x2` + `meta/`
   (~100 MiB); `max-brh-assets/hd/sources_x4/` (~120 MiB) is in `.gitignore` —
   restored with the single command `art-bank extract --scales 4`.
3. **CI gate of ×4 reproducibility.** `meta/sources.sha256` (the freeze list)
   already holds both scales. `art-bank check` and the `tests/reproduce.rs` test
   re-derive `extract --scales 4` into `target/art-bank-reproduce` and compare
   the SHA-256 of every file with the freeze list. This is insurance against
   encoder version drift (`Cargo.lock` is pinned). CI does not run the neural
   networks and does not have `max-original/`; `extract` is a deterministic
   nearest, so the gate is runnable locally and in any job with the licensed
   data (documented in `max-brh-qa-tools/art-bank/README.md`).
4. **The manifest** stays textual JSON; its compaction is moved to the backlog (b).
5. **Phase 1 (2026-11-29): sprites are supplied per variant (b).** The decision
   of item 1 referred to the UASTC transport; with the lossless path in place it
   is superseded. R2 (`remaster-encode`) writes for `unit_sprite_*` (×2 and ×4)
   a single KTX2 with the RGBA8 format and Zstandard supercompression
   (`Codec::Rgba`, `TagPlan::RgbaZstd`) instead of two Basis variants; R1
   (`max_assets::remaster`) recognizes such a container by
   `vkFormat = R8G8B8A8_UNORM` + `KTX_SS_ZSTD` and inflates the levels directly,
   without invoking the Basis transcoder. The reason for extending to ×4: after
   xBRZ the output is no longer block-constant, and UASTC 4×4 again mixes four
   different indices (measured 279 746 texels outside the set at ×4). The
   decoded `R`/`A` match the PNG bit for bit, so G2 is green at both scales
   without a fallback. The manifest no longer contains the `gaps` section;
   `check` gained a separate hard gate "G2′ lossless transport". Shadows and
   fonts stay on UASTC (binary channels — exact).
   The batch: 92 units / 1530 frames ×2 and ×4 were run through xBRZ in the
   index domain (preview per palette → xBRZ → the nearest index from the set of
   the source frame, coverage — an exact nearest). The units' `sources_x2` grew
   from 4.2 to 6.9 MiB, `sources_x4` — from 5.7 to 16.2 MiB.

## Phase 2 (tiles): engineering part (2026-11-29)

The `art-bank` tool is extended for tiles (details — `max-brh-qa-tools/art-bank/README.md`,
the "Tiles" section):

- **Pipeline.** `extract --tile-mode xbrz-locked` (default): xBRZ over the
  pre-baked RGBA → the nearest color **of the `.WRL` palette of its own map**
  (tie-break — the lower index) → seam lock: the outer 2 output px of each edge
  = an exact nearest of the source edge. The
  `identity`/`xbrz`/`sheet`/`sheet-locked` modes are for comparisons. The tiles'
  `sources_x2` grew from 94.2 to 164.1 MiB, `sources_x4` — from 111.1 to
  404.1 MiB (the bank 595.8 MiB).
- **Seams.** `art-bank seams` checks all **65591** unique adjacent pairs of the 24
  maps (32034 horizontal + 33557 vertical) in a 1–2 px band; the metric
  `drift` (edge color changed) + `relation` (a solid edge became ragged or vice
  versa). Measurement: raw xBRZ one-by-one tears **65591/65591** pairs (85.3 % of
  the boundary rows at ×2, 70.7 % at ×4); a 3×3 sheet without a lock —
  87.8 %/86.2 % (independent centers do not guarantee a junction); `xbrz-locked`
  — **0** at both scales. Gate G3 in `check` is hard (0 pairs), the tile palette
  is the tiles' gate G2.
- **AI sheets.** `preview-tiles` exports 2567 unique `(palette, pixels)`
  textures (6 stock palettes for 24 maps, covering 6939 tags) as single
  previews and 3×3 sheets with the map's real surroundings + `manifest.json`.
  `quantize-tiles` cuts the center after the upscale, quantizes into the map's
  palette and applies the lock, so AI cannot tear a seam.

**Open owner decisions:** (1) accept the `xbrz-locked` tiles into the bank — that
is +70 MiB in the committable `sources_x2`; (2) whether to run the AI experiment
per map (sheets → Real-ESRGAN anime → cutout → acceptance → freeze); (3)
acceptance is performed by gates G1/G2 of tiles/G3 — G0 and `reproduce ×4` relate
to the deterministic bank and by design do not confirm an AI replacement.

## Phase 3 (UI + sprite rollback): engineering part (2026-11-30)

- **Sprites — identity.** By default `art-bank extract` writes `unit_sprite_*`
  as an exact nearest `×S` again (the original look; the RGBA8 + zstd transport
  does not change, G2′ stays bit for bit). The Phase 1 experiment is kept behind
  an explicit `--sprite-mode xbrz` and is recorded in `meta/recipe.json`.
- **All interface images are the HD class `chrome_*`.** The shared classifier
  `max_assets::interface` enumerates **536** `ui` records (497 `SimpleImage`:
  buttons/fields/lists/bars; 39 `BigImage`: menu and dialog backgrounds, including
  `FRAMEPIC`/`PANELTOP`/`PANELBTM`). Pipeline: identity RGBA (the window palette
  for `SimpleImage`, its own for `BigImage`) → xBRZ ×2/×4 → quantization into
  **this image's palette** (tie — the lower index) → coverage by an exact nearest
  (the transparent index = `A = 0`). The tag is `chrome_<RES>_x<S>` verbatim
  (contract R5). Batch: **1072** tags (536 × 2), chrome `sources_x2` 29.2 MiB,
  `sources_x4` 66.4 MiB.
- **Substitution in the render.** `max_render::hd_ui` builds a "content key →
  `MAX.RES` name" registry, records the 1:1 images that the panel/menu primitives
  draw (`Panels::blit`, `menu::blit_simple`, `menu::draw_big_image`), and after
  the layer's nearest upscale draws the HD texture by tag, restoring the pixels
  drawn **on top of** the image (captions/counters) from the 1:1 layer. The cache
  is lazy and bounded (12 MiB ×2 / 32 MiB ×4): only the drawn images are loaded
  for the screen, G5 counts 3 chrome images + the cache budget.
- **Gates.** `check`/`reproduce` rebuild the whole bank (including the 536
  images), `check` verify-freeze; `PixelPerfect`/`S = 1` does not start the
  capture and stays byte for byte; the 1:1 golden does not change.

## Phase 4 (xBRZ sprites, portraits, AI for the UI): engineering part (2026-11-30)

- **Sprites — xBRZ 1.8 (owner decision after the sweep).** By default `extract`
  (`--sprite-mode xbrz`) writes `unit_sprite_*` through the preview again → xBRZ
  ×2/×4 → the nearest index of **the source frame's index set** → coverage by an
  exact nearest of the original. `--sprite-mode identity` stays the reference,
  `epx`/`scalefx`/`hqx` — the sweep candidates; the mode is recorded in
  `meta/recipe.json`, `reproduce ×4` re-derives the bank in the same mode. The
  RGBA8 + zstd transport does not change (G2′). Bank: `sources_x2` 201.2 MiB,
  `sources_x4` 488.8 MiB; `unit_sprite` 6.9/16.2 MiB.
- **Portraits — a separate directory, not the bank.** `art-bank portraits` exports
  identity RGBA (the `FRAMEPIC` window palette, full brightness) to
  `max-brh-assets/hd/portraits/<RES>/{portrait.png,frames/}` + `manifest.json`:
  **70** static `P_*` (300×240) and **70** FLC (1085 frames, 128×128); `MASTER`
  has no `P_MASTER`/`F_MASTER` resources. Tag contract:
  `unit_portrait_<RES>_x<S>` / `unit_portrait_<RES>_f<NNN>_x<S>`; the substitution
  is **not wired** into the client (the R5 extension in `remaster-hd.md`), the
  files are a blank for the owner's manual remaster.
- **AI for the interface — an experiment, not the bank.** `preview-ui` dumps the
  536 source-size images (identity RGBA on magenta), `quantize-ui` takes an
  external x4 output of Real-ESRGAN and quantizes every texel into **the image's
  own palette** with the original's mask (`coverage_mismatch = 0`,
  `palette_escapes = 0`); the A/B sheets and the report are `build/`/`target/`
  artifacts. The AI output does not enter the bank: `encode`/`check` will see it
  only after a `freeze` by a deliberate decision.



- **(a) Index sprites: closed in Phase 1.** Variant b is implemented — zstd/RGBA
  for the index domain: exact `R` without UASTC drift. R2 writes an RGBA8 KTX2
  with `KTX_SS_ZSTD` (all `unit_sprite_*`, ×2 and ×4), R1 inflates it without the
  Basis transcoder; `encode`/`check` are switched to a per-tag transport
  (`TagPlan`), gate G2′ checks bit for bit. The VRAM cost is measured in
  `art-bank/README.md` (×2 sprites +23.4 MiB of `HdStats`; the decoded RGBA
  buffer ~+47 MiB per the plan's conservative estimate, but the resident
  accounting is 2 bytes/texel).
- **(b) Manifest compaction.** `remaster-manifest.json` — 15.9 MiB before the
  decision (with ×2 sprites), **14.6 MiB** after skipping the ×2 index sprites
  (≈846 bytes per tag: `source` + two variants with hashes), and it is parsed in
  full on every HD launch (`RemasterManifest::load`). Options: a binary format
  (bincode/postcard), a zstd wrapper, lazy sections (per-class/per-scale shards +
  a small index) — with a measurement of the startup time and memory. Do it
  after the pipeline stabilizes (Phases 1–3), not in Phase 0.

## Risks

animation flicker (AI for statics only / a heroes experiment; beacons/drills —
— forbidden), tile seams (sheets + edge checking), VRAM ×4 (lazy backgrounds,
default S=2), team slot drift (the index set limitation), editors spoil the
R channel (indexed Aseprite).

