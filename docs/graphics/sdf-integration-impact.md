# SDF integration impact

Version 0.1 (SDF initiative) · 2026-12-14. How a signed-distance-field layer
interacts with the four rendering concerns that a naive SDF would break: palette
cycles, destruction, shadows/outlines and the smoothing threshold. The facts are
verified against `max_render` and `max_app`.

## 1. The framing guardrail

The SDF is an **additive presentation layer**. `S = 1` (PixelPerfect) and the
integer `×S` HD path never sample the SDF — the byte-for-byte golden and the
"HD frame == ×S nearest upscale of the 1:1 frame" invariant
(`docs/development/remaster-hd.md` §"Gates") are unchanged. The SDF is consumed
only by a future raw-GPU path at fractional scale and by the team-color
silhouette mode. This guardrail is what keeps the four concerns below from
regressing.

## 2. Palette cycles — pass color as a uniform or a second texture

**Current model.** A sprite texel is a palette index, recolored at draw time as
`color = palette[brightness[team[index]]]` (`IndexPaletteLut` in
`game-client/crates/max_render/src/hd_sprites/recolor.rs`). Palette cycles rotate
the DAC slots 9–31 (beacons, drill indicator) and 96–127 (water) every
100–500 ms (`COLOR_CYCLES` in `game-client/crates/max_render/src/palette/cycles.rs`);
team slots 32–39/48–63 map through `ColorLut`.

**SDF carries no color.** The field is only the distance to the silhouette. Color
must therefore arrive separately, in one of two ways:

1. **Uniform** — a single per-draw color. This is exactly right for the
   `zoom < 8` solid silhouette mode (`SILHOUETTE_ZOOM`,
   `game-client/crates/max_render/src/hd_sprites.rs`), which already paints every
   covered texel in the team color without consulting the palette.
2. **Second texture** — the existing index map, for the full per-texel recolor
   (team + brightness + cycles).

**Decision.** The SDF replaces only the **coverage**, never the color. The index
channel (`R`, [`PAYLOAD_CHANNEL`]) and its recolor pipeline stay exactly as today;
the SDF is an additional single channel sampled alongside the index map. Palette
cycles and team/brightness recolor are therefore unaffected — they read the index
channel, not the field. Only the silhouette mode may drop the index map and pass
the team color as a single uniform.

## 3. Destruction — no runtime hole mask

**Current model.** Destruction is a **sprite swap**, not a mask. A destroyed
building is removed from the map and replaced by rubble/debris sprites
(`LRGRUBLE`/`SMLRUBLE`, slabs, cones), cleared later by a bulldozer
(`Access_GetRemovableRubble`, `game-client/crates/max_app/src/unitmenu/orders.rs`;
the swap is covered by `game-client/crates/max_app/tests/death_sprite.rs`). There
is no "punch a hole in the sprite" step in the original.

**Decision.** The SDF must not introduce runtime boolean operations (SDF
subtraction for holes). If a damaged/destroyed visual is ever wanted, it is a
**pre-baked damaged SDF frame** swapped in like any other animation frame — never
a runtime CSG cut, which would break the simulation determinism (HR-3.4) and the
1:1 golden. v1 ships no hole mask: destruction stays the sprite swap, and the SDF
of the rubble frames (§A of the classification) covers the debris visual.

## 4. Shadows and outlines — not needed

- **Shadows** are binary darkening masks (`S_*`), applied by
  `Rgba::darken(SHADOW_BRIGHTNESS_LEVEL)` through the mask
  (`draw_shadow_scaled` in `game-client/crates/max_render/src/hd_sprites.rs`).
  They need no SDF and stay masks.
- **Outlines** do not exist in the original art and must not be added: the
  remaster keeps the pixel look, and an outline would break the byte-for-byte
  HD-golden. The SDF spread is sized for edge anti-aliasing only, not for
  outlines or glow (`docs/graphics/sdf-asset-spec.md` §2). If an outline is ever
  requested, the field's distance would supply its width — that is a future,
  explicitly non-pixel-faithful feature, out of scope for v1.

## 5. Smoothing threshold — keep the pixel style

The threshold decides where the contour falls; it must reproduce the exact
binary silhouette at integer zoom and only smooth at fractional zoom.

- **Integer zoom (shipped `×1`/`×2`/`×4`).** Sample the field at the texel
  centers with a hard threshold `sd ≥ 0.5` (no `smoothstep`, no `fwidth`). The
  result is byte-for-byte the existing coverage draw, so the pixel style and the
  HD-golden hold.
- **Fractional zoom (future raw-GPU path).** Anti-alias over a band clamped to
  one source texel, so the smooth edge never rounds off a 1-px feature:

  ```glsl
  float sd   = texture(sdf, uv).r;      // monochrome field, 0.5 = contour
  float edge = 0.5;
  float width = max(fwidth(sd), 1.0/255.0);  // screen-space texel, ≥ 1 field step
  float alpha = clamp((sd - edge + 0.5 * width) / width, 0.0, 1.0);
  ```

  `width` is capped by the caller to ≤ 1 source texel (≈ `spread / 8` in distance
  units for an 8 px spread), so the smoothing band is sub-pixel and the pixel
  silhouette stays square.

- **No `median()`.** The median step is MSDF-only; the v1 field is monochrome, so
  the shader reads a single channel.

The net effect: the SDF never "softens" the shipped picture. The nearest/`PixelArt`
filtering decision and the byte-for-byte PixelPerfect gate
(`docs/development/remaster-hd.md` §R7) are untouched; the field only unlocks
smooth non-integer rendering if and when the raw-GPU path is enabled.
