# Pixel-art upscaling for unit sprites (runtime GPU filter)

Version 0.1 (Graphics Programmer, design) · 2026-12-14. The **design** for the
Developer (v4 Flash) of a runtime, purely algorithmic upscaler for the DOS
pixel-art unit sprites (62×62-class source frames), embedded in the existing GPU
sprite pass. The owner wants better sprite quality **when enlarged** without
redrawing HD art — processing only.

This document compares the candidate techniques, designs the integration into
the shipped instanced `sdf_sprite.frag` pass (index map + palette LUT), assesses
the realistic gain, and fixes the v1 recommendation with a phased plan.

---

## 1. Objective and scope

- **Target:** the remaster's integer zoom `S = 2/4` (`zoom = 64·S`), where each
  source texel of a 62×62 frame becomes an `S×S` block of identical colour — a
  "raw nearest" blow-up with blocky stair-step diagonals inside the sprite body.
- **Means:** an algorithmic pixel-art scaler that rounds stair-step contours and
  diagonals at draw time, on the GPU, from the source index map.
- **Explicitly out of scope:** redrawing/authoring HD art, neural networks at
  runtime, and changing the palette model (team colour / brightness / cycles).

## 2. Context — what already exists (constraints the design must not break)

The GPU sprite pass is implemented (`docs/graphics/gpu-sprite-pass-design.md` +
`gpu-sprite-pass-implementation.md`). Facts that shape this design:

1. **Sampling contract.** `sdf_sprite.frag` binds three textures: `u_sdf` (R8
   UNORM signed distance, `0.5` = contour) for the **alpha/silhouette**;
   `u_index` (RGBA8, `R` = palette index, `A` = coverage) for the **colour
   source**; `u_lut` (256×1 RGBA8) = `palette[brightness[team[index]]]` with
   cycles applied. Colour is sampled at the **nearest index texel, never
   filtered** — filtering the index would blend palette indices, filtering RGB
   would bleed team colours.
2. **Integer-zoom invariant.** Hard mode reproduces `source_coordinate`
   bit-for-bit, so at `zoom = 64·S` the GPU frame equals the `×S` nearest
   upscale of the 1:1 frame. This is a golden guardrail, not a preference.
3. **The SDF solves only the edge (outline).** It anti-aliases the silhouette at
   fractional zoom and hard-thresholds it exactly at integer zoom, but it does
   **not** touch interior colour: the colour of every `S×S` block is a single
   nearest index. The SDF and an upscaler are therefore complementary — SDF =
   outline alpha, upscaler = interior colour structure.
4. **The offline art bank already ships algorithmic scalers** — xBRZ 1.8, EPX/
   Scale2x, ScaleFX, HQx (`qa/tools/art-bank/src/scale/`) — quantized into the
   index domain to produce the *shipped* HD `×S` index maps. The runtime
   upscaler is a **separate path**: it improves the **1:1 source index map** at
   draw time (the per-asset fallback, or a future "no HD art" mode), not the
   already-upscaled HD assets.

Consequence that fixes the whole design: the runtime upscaler must operate on
the **palette-index channel** (`u_index.R`), keep the **SDF for alpha**, and let
the LUT run **after** it. That is the only arrangement that preserves
team/brightness/cycles and determinism.

## 3. Technique comparison (for M.A.X. pixel-art)

All classic scalers are **integer-factor** (one `S×S` output block per source
texel); only the SDF and the neural path are continuous. "CPU/GPU" below is the
cost of one sprite draw, not the offline bank.

| Technique | What it gives | Pros | Cons | CPU / GPU | Integer vs fractional |
|---|---|---|---|---|---|
| **xBRZ (2x–6x)** | Best-quality classical scaler; edge-directed rotation + blend on a 3×3 neighbourhood; excellent 45° diagonals and rounded contours. | Top visual quality; factors 2–6. | Blends colours (emits intermediate colours → must be re-quantized into indices **offline**); large rule set; the most complex GLSL port; overkill for a 2×2/4×4 block. | CPU: heavy; GPU: feasible but the largest shader. | Integer only. |
| **ScaleFX** | EPX/Scale2x corner rule generalised to a 45° chamfer of the `S×S` block (one pass at any factor). | Cheapest; deterministic; native to the index domain (compares indices); exactly the v1 goal (stair-step → 45° cut); 2x/4x in one pass; CPU reference already in the repo. | Coarser than xBRZ — rounds only single-pixel-scale edges, invents no interior detail. | GPU: trivial (4–5 index taps + a corner test). | Integer only. |
| **HQ2x/3x/4x** | Rule-table edge-directed scaler; good diagonal/interior smoothing; unique 3x. | Good quality; 3x support. | **Interpolates colours** — a blend of two palette indices is meaningless in the index domain, so it needs offline re-quantization; heavier than ScaleFX. | CPU/GPU: moderate. | Integer only (2/3/4x). |
| **SuperEagle / 2xSaI** | 1990s diagonal smoothers. | Historical; cheap. | 2x-only; known artifacts (2xSaI single-pixel smear, SuperEagle stair-step side effects); inferior to Scale2x/xBRZ. | GPU: cheap, not worth it. | Integer only (2x). |
| **EPX / Scale2x** | The 2x corner rule (AdvMAME2x); the basis of ScaleFX. | Simplest; deterministic; index-native. | 2x-only; 4x needs two passes ("Scale4x") and the second pass re-evaluates the rule on the upscaled image (can over-cut). | GPU: trivial. | Integer only (2x native). |
| **SDF (shipped — outline only)** | Signed distance of the silhouette; smooth AA band at fractional zoom, exact threshold at integer zoom. | Edge AA without touching colour; already in the pass. | Does not reshape interior/diagonal colour; a spread-8 field cannot "round" a corner in the colour channel. | GPU: one linear tap. | Continuous (both). |
| **Neural (Real-ESRGAN)** | Photoreal high-detail upscale. | Highest apparent detail. | **Offline only**; non-deterministic; 3-channel model ignores alpha; per-frame palette instability → flicker; silhouette drift; breaks the index domain and recolor/cycles; cannot run at 60 fps. | Offline GPU, not runtime. | Continuous, but not runtime. |

**Verdict.** For v1 the winner is **ScaleFX**: it is the only candidate that
rounds the diagonals the owner wants, is native to the palette-index domain
(no colour blending → no LUT breakage), is trivially GPU-cheap, deterministic,
and already has a unit-tested CPU reference in the repository. xBRZ is the v2
"fuller rounding" tier (and is already the offline art-bank scaler); HQx and
SuperEagle/2xSaI are rejected for the index domain / artifacts; Real-ESRGAN is
offline-only by the owner's earlier decisions (`docs/development/
ai-experiment-upscayl.md`).

## 4. Integration into the GPU sprite pass

### 4.1 Principle — an index operator between the map and the LUT

The upscaler changes only **how the colour index is chosen**; the SDF alpha is
untouched. The data flow for one fragment at integer zoom `k = S`:

```text
src  = p / k                 # the S×S block's source texel (exact integer divide)
sub  = p % k                 # sub-texel offset 0..S-1
c    = u_index[src].r        # centre index
N    = the 4-neighbour indices, gated by coverage (u_index[..].a)
idx  = scalefx_rule(sub, c, N)   # chosen index ∈ {c, one covered neighbour}
rgb  = u_lut[idx]            # LUT AFTER the upscale (cycles/team/brightness intact)
a    = coverage()            # SDF, unchanged
o_color = vec4(rgb, a)
```

This answers the two questions the owner posed:

- **"Shader on the sprite texture before or instead of SDF sampling?"** —
  *Before the LUT, alongside the SDF.* The SDF keeps producing `coverage()`
  (alpha); the upscaler produces the **colour index**. They compose as
  `vec4(lut[idx], coverage())`. The upscaler does **not** replace the SDF — the
  SDF is what keeps edges byte-exact at integer zoom and anti-aliased at
  fractional zoom.
- **"How does it interact with the palette LUT and the index map?"** — the index
  map (`u_index.R`) is the upscaler's *input*; `u_index.A` is the *coverage gate*
  for corner cuts; `u_lut` is applied *after* (`lut[idx]`), so
  `palette[brightness[team[index]]]` and the colour cycles are untouched.

### 4.2 Three invariants the shader must enforce

1. **Index domain, not RGB.** The corner rule compares palette indices, never
   post-LUT colours. Two texels with the same index always upscale identically
   regardless of the team/brightness/cycle frame → the upscaled **structure** is
   cycle-invariant, so the sprite does not flicker when a palette cycle
   advances.
2. **Coverage-gated corners (the silhouette guard).** A corner cut must never
   copy a neighbour's index into a subtexel whose source texel was transparent,
   and must never paint an opaque colour onto a transparent subtexel. Gate each
   corner on the neighbour *and* the centre being covered (`u_index.A` at the
   source texel ≥ threshold). The silhouette stays the SDF alpha exactly; only
   the colour of opaque subtexels may change to another *opaque* texel's index.
   This mirrors the art-bank contract "coverage = exact nearest of the source
   silhouette" (`docs/development/hd-art-production.md` §3).
3. **Hard (integer) mode only.** The `S×S` block/chamfer geometry assumes an
   integer divisor. At fractional zoom (`zoom % 64 != 0`) the sub-texel offset
   is not an integer and the rule is undefined → fall back to the current
   nearest colour; the SDF already provides the fractional AA band.

### 4.3 Shader and uniform plumbing

- The upscale mode is a **presentation uniform**, not a per-instance flag: it is
  uniform across the frame (like the AA mode), so the 64-byte `SpriteInstance`
  and the vertex layout stay unchanged. Pack it into an unused `.zw` lane of the
  existing `SpriteFrame` uniform block (`u_frame.field.z`/`.w` or `index.z`/`.w`
  are free) or append one `vec4` — no instance growth.
- In `sdf_sprite.frag::color()`, when `v_mode.y == EDGE_HARD` **and** the
  upscale uniform is on **and** the draw binds a **1:1 source index map**
  (`v_mode.z == 1`), replace the single `nearest_index_texel()` sample with the
  ScaleFX block rule. Otherwise keep the current nearest sample.
- The emitter (`max_app` `SpriteDraw`/`SpriteSource`) already distinguishes a 1:1
  source index map from an HD `×S` map (`v_mode.z`); the upscaler must target
  **only** the 1:1 source. An HD `×S` map is already xBRZ-upscaled offline —
  applying ScaleFX to it would double-round.

### 4.4 The ScaleFX rule on the index channel

Per fragment, after computing `src` and `sub`:

- `cut = max(S/2, 1)` texels of chamfer per corner.
- For the corner the fragment falls in (TL/TR/BL/BR by `sub`), apply the EPX
  corner test on indices: e.g. TL corner — if `left == up` and `left != down`
  and `up != right` (all four covered), the chamfered subtexels take `up`;
  otherwise the centre index `c`. (The exact four-case rule is the existing
  `scalefx_block` in `qa/tools/art-bank/src/scale/algorithm.rs`, §`scalefx_block`,
  re-expressed over `u8` indices with the coverage gate.)
- The result is a single texture tap at the chosen source texel + `u_lut` lookup
  — no blending, no multi-tap resolve, no output texture.

## 5. Realistic visual gain (62×62, zoom 2x–4x)

- **`S = 2` (≈124×124 block per sprite):** modest but clearly visible — stair-step
  diagonals become single-texel 45° cuts; slanted hulls, tank barrels and
  aircraft wings lose their "blocky" outline. Flat team-colour areas are
  unchanged.
- **`S = 4` (≈248×248):** the strongest gain — a 4×4 block chamfer visibly rounds
  long diagonals and the hull outline; without it the 4×4 blocks read as heavy
  staircases. A cheap chamfer earns the most here.
- The gain is **structural (sharper diagonals, cleaner contour), not detail**:
  ScaleFX invents no interior texture (no pixels beyond neighbour indices), so
  1-px hull details and flat areas are preserved exactly — no blur, no colour
  drift. This is the correct v1 trade: sharpness without redraw.
- **Honest caveat.** ScaleFX is not xBRZ/AI: it will not make a 62×62 sprite look
  hand-remastered, only a cleanly integer-scaled pixel-art asset instead of a raw
  nearest blow-up. The SDF already handles fractional-edge AA; ScaleFX adds the
  integer-zoom interior/diagonal polish the SDF cannot. For fuller rounding,
  xBRZ is the v2 tier (already available offline; runtime optional).

## 6. Recommendation (v1)

**Ship ScaleFX on the palette-index channel, hard (integer) mode only, opt-in;
keep the nearest/SDF path as the byte-exact golden default.**

Rationale: it is the only candidate that (a) targets the v1 goal directly,
(b) is native to the index domain so palette cycles/team/brightness survive by
construction, (c) is trivially GPU-cheap and deterministic, and (d) already has
a unit-tested CPU reference (`scalefx_block`) for a byte-exact A/B gate.

Not for v1: **xBRZ** (blends colours → needs offline index re-quantization; its
offline HD maps already exist for the "full quality" path), **HQx** (blends
colours → breaks the index domain), **SuperEagle/2xSaI** (artifacts, 2x-only),
**EPX/Scale2x** (2x-only, over-cuts at 4x), **Real-ESRGAN** (offline, breaks
recolor/cycles and determinism).

## 7. Plan for the Developer (one commit per phase)

1. **P0 — CPU golden + shader.** Add `max_render::gpu_sprites::scalefx_index`
   (index-domain ScaleFX with the coverage gate), unit-tested against
   `art-bank`'s RGBA `scalefx_block` on the class-A fixture. Add the upscale
   uniform and the `scalefx` branch in `sdf_sprite.frag::color()` (hard mode,
   `v_mode.z == 1` only); recompile SPIR-V per `shaders/README.md`.
2. **P1 — flag plumbing.** A presentation flag (e.g. `--gpu-sprites-upscale
   none|scalefx`, default `none`) propagated to the uniform. No instance-layout
   change.
3. **P2 — A/B gate.** Extend `max_render/examples/gpu_sprites.rs`
   (`--upscale scalefx`) to compare the GPU upscaled frame against the CPU
   `scalefx_index` reference **byte-for-byte** at `S = 2/4`, and assert the
   **alpha channel equals the nearest reference** (silhouette unchanged).
4. **P3 — fractional guard.** Confirm the upscaler is a no-op at fractional zoom
   (falls back to nearest colour + SDF smooth alpha); add a `--fractional
   --upscale scalefx` case that stays within the one-source-texel band.
5. **P4 — perf + soak.** `--bench` before/after (HR-5.3, a performance change
   requires a measurement); record in `docs/development/profiling.md`; visual
   A/B by the User agent (`qa/out/gpu-sprites-ab`).

## 8. Fallback (ordered, per-frame, per-asset)

1. **Fractional zoom** → nearest colour + SDF smooth alpha (upscaler disabled by
   construction).
2. **HD `×S` index map present** → nearest (asset already upscaled; no
   double-round).
3. **No GPU / no index map / upload failure** → the existing CPU path.
4. **`S = 1` (PixelPerfect)** → never enters the module (unchanged).

## 9. Risks

1. **Silhouette drift (highest).** A corner cut that copies a transparent
   neighbour's index, or paints an opaque index onto a transparent subtexel,
   would change the sprite outline. Mitigated by the coverage gate (§4.2) and
   the P2 alpha-equality assertion.
2. **The integer-zoom byte-exactness invariant.** The upscaler intentionally
   breaks "HD frame == ×S nearest upscale" — it must be a **distinct opt-in
   mode** with its own golden ("upscaled == CPU `scalefx_index` reference"),
   never the default. The default nearest/SDF path must stay byte-exact.
3. **Palette cycles (lowest here, but the framing is the whole point).** Because
   the rule compares indices and the LUT runs after, a cycle advances the
   *colours* but not the *upscaled index structure* → no per-cycle re-derivation
   and no flicker. Residual risk: a future change that makes the rule compare
   post-LUT RGB would make corner cuts jump as the cycle rotates — locked by a
   unit test that the chosen index is identical under two different LUTs.
4. **Performance.** ScaleFX is ~5 index taps + a corner test per fragment —
   negligible next to the existing pass, but HR-5.3 still requires a
   measurement (`--bench`). xBRZ, if ever added, needs its own measurement.
5. **Presentation determinism.** The rule uses integer index equality (no float
   blending), so the result is adapter-deterministic. The golden stays the CPU
   frame; the GPU upscaled frame is presentation-only and is not fed into any
   CRC. The A/B gate runs on the reference adapter, not in headless CI.
6. **Double-rounding.** Applying ScaleFX to an already-xBRZ HD index map would
   over-round; gated by `v_mode.z` (only 1:1 sources upscale).

## 10. Tests and gates (by type, per `docs/development/test-organization.md`)

- **Unit (`#[cfg(test)]`):** `scalefx_index` vs the RGBA `scalefx_block`
  (index-domain equivalence); the coverage gate (a transparent neighbour is
  never chosen); cycle-invariance (chosen index independent of the LUT).
- **Integration (`tests/`, GPU required, headless-skipped):** the byte-exact
  CPU-vs-GPU A/B + the alpha==nearest assertion at `S = 2/4`; the fractional
  no-op within the one-source-texel band.
- **Golden/CRC (`qa/`):** unchanged — the upscaler is presentation and does not
  touch `snapshot_bytes`/`state_digest`/the 1:1 golden.
- **Perf:** `gpu_sprites --bench`, recorded in `docs/development/profiling.md`.

## 11. Commit

Conventional Commits, EN imperative (HR-4.4/HR-5.4), one task per commit:

```
feat(graphics): add ScaleFX index-domain sprite upscaler design
feat(gpu-sprites): add ScaleFX index upscaler to the SDF sprite shader
feat(gpu-sprites): gate the sprite upscaler behind an opt-in flag
```

## 12. Reference summary

`docs/graphics/gpu-sprite-pass-design.md` + `gpu-sprite-pass-implementation.md`
(the pass, `sdf_sprite.frag`, the index map + LUT contract);
`docs/graphics/sdf-pipeline-design.md` (the field and the SDF alpha);
`docs/development/remaster-hd.md` (R4, fork 1, the integer-zoom invariant);
`docs/development/hd-art-production.md` (the offline xBRZ/EPX/ScaleFX/HQx bank);
`docs/development/ai-experiment-upscayl.md` (Real-ESRGAN is offline-only);
`qa/tools/art-bank/src/scale/algorithm.rs` (`scalefx_block`, the CPU reference);
`max_render/src/gpu_sprites*.rs`, `max_render/shaders/sdf_sprite.frag`,
`max_app/src/render/sprite_emit.rs`.
