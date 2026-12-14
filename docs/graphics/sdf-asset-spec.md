# SDF asset specification

Version 0.1 (SDF initiative) · 2026-12-14. The parameter contract for the v1
signed-distance-field assets of class A sprites
(`sdf-sprite-classification.md` §3). It mirrors the existing remaster transport
and determinism posture (`docs/development/remaster-hd.md`,
`docs/development/hd-art-production.md`) so the SDF layer stays additive and
removable.

## 1. What the field encodes

The SDF is a **single-channel distance field of the sprite silhouette** (the
coverage/alpha channel). It carries no color: color stays in the palette-index
channel, recolored at draw time exactly as today
(`docs/graphics/sdf-integration-impact.md` §2). The field is generated from the
coverage mask of the 1:1 source frame — the same `A` channel that
`max_render::hd_sprites` reads as [`COVERAGE_CHANNEL`]
(`game-client/crates/max_render/src/hd_sprites.rs`).

## 2. Parameters

| Parameter | v1 value | Rationale |
|---|---|---|
| Field type | monochrome SDF (1 channel) | pixel art needs no MSDF (`sdf-tooling-analysis.md` §3) |
| Resolution | **1:1 source resolution**, one texel per source pixel | a half-resolution field (e.g. 64×64 for 128×128) erodes the 1-px pixel-art features; the field only adds shape, so upscaling it adds no information |
| Spread | **8 px** (normalized `[−8, +8]` → `[0,1]`, `0.5` = silhouette); upper bound 16 px | 8 px covers sub-pixel anti-aliasing and a ±0.5-texel smoothing band; 32 px is reserved for outlines/glow, which v1 excludes |
| Storage format | **R8 UNORM** (unsigned 8-bit, `0.5` = the contour) | one byte per texel; 8-bit gives ≈ 0.06 px distance resolution at spread 8, far above the needed precision |
| Encoding | KTX2 `R8_UNORM` + Zstandard supercompression (lossless) | the same lossless transport as the font coverage atlas (`docs/development/remaster-hd.md` §R6); a lossy ETC1S/UASTC pass would shift distances |
| Channels | `R` = signed distance; `G`/`B`/`A` unused | mirrors the single-payload convention of the index map |

The `64×64 for 128×128` example is **rejected** for this project: it is a
vector-glyph convention (smooth shapes tolerate downsampling), not a pixel-art
one. For pixel art the crisp 1-px features are the signal, and they live exactly
at the source resolution.

## 3. Tag convention and storage

- **Tag** — `sdf_sprite_<RES>_<FRAME:03>_x<S>`, extending the existing
  `unit_sprite_<RES>_<FRAME:03>_x<S>` family
  (`max_assets::remaster::sprite_frame_tag`). `<RES>` is the `SC_UNITS` token
  (`TANK`, `MININGST`, …), `<FRAME>` the zero-based frame index, `<S>` the
  presentation scale suffix `1`/`2`/`4` kept for a uniform namespace even though
  the field is authored at 1:1.
- **Location** — a dedicated bank **separate from the originals**
  (`game-assets/hd/sdf/`, flat by tag, like `hd/sources_x*`). The original index
  maps and RGBA tiles are never modified; the fallback and the recolor path stay
  byte-for-byte. A missing SDF asset is a per-asset fallback — the sprite draws
  through the existing path, exactly like an absent `unit_sprite_*`.
- **Scope** — one field per class-A **animation frame**: hull, turret, firing and
  connector frames (the frame inventory is `game-assets/units/README.md` §"The
  last export statistics": 805 hull + 118 turret + 224 firing + 188 connector,
  plus the class-A ground-cover frames in `game-assets/effects/README.md`).
  Shadows are excluded — they are binary masks, not SDF
  (`sdf-sprite-classification.md` §4.3).

## 4. Atlas packing

- **Fixed-size cells, no runtime bin-packing.** Each frame occupies a
  deterministic cell; the cell is the field size plus `spread` pixels of padding
  on every side so the distance range never bleeds across cells. A bin-packer
  (Skyline/MaxRects) depends on input order and internal state and risks
  non-deterministic layouts — forbidden by the remaster guardrail 7.
- **Deterministic order** — cells are laid out by a stable key (`<RES>`, then
  frame index), so two runs produce the same atlas bytes.
- **Optional texture-array alternative** — a KTX2 layer per frame avoids padding
  entirely and keeps per-frame hashes trivial; both are deterministic, and the
  array form is preferred if the runtime sampler supports array indexing.

## 5. Determinism

- The generator is a deterministic raster distance transform (two-pass 8SSEDT /
  Felzenszwalb–Huttenlocher), pinned in `qa/tools/` via `Cargo.lock`
  (`docs/graphics/sdf-tooling-analysis.md` §5).
- The `8-bit` quantization of the field is a deterministic round-to-nearest of
  `(distance + spread) / (2 × spread)`, clamped to `[0, 255]`.
- Freeze + SHA-256 of every produced field, and a `check`/`reproduce` gate that
  re-derives the bank and compares hashes — the same gate as
  `qa/tools/art-bank` (`docs/development/hd-art-production.md` §"Gates"). One
  machine, one pinned toolchain.

## 6. Non-goals for v1

- No MSDF/RGB fields (`sdf-tooling-analysis.md` §3).
- No 32 px spreads, outlines or glow — the spread is for edge anti-aliasing only.
- No SDF for class B (tiles, explosions, smoke, shadows) or class C (UI/icons)
  (`sdf-sprite-classification.md` §4, §5).
- No runtime SDF boolean operations (destruction holes)
  (`docs/graphics/sdf-integration-impact.md` §3).
