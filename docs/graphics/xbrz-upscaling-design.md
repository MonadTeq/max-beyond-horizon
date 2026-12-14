# xBRZ v2 — offline xBRZ + requantization sprite upscale (design)

Version 0.1 (Graphics Programmer, design) · 2026-12-14. The **design** for the
Developer (v4 Flash) of the xBRZ tier of the runtime sprite upscaler
(`--gpu-sprites-upscale`), the v2 that follows the ScaleFX v1 documented in
`docs/graphics/pixelart-upscaling.md`. xBRZ blends colours, so it **cannot run
in the fragment shader**: the upscale is produced **offline** (already shipped —
see §2) and the GPU sprite pass merely samples the pre-requantized index maps.
This document fixes the offline pipeline, the exact relationship to the existing
`remaster-encode`/HD bank, the runtime consumption, the flag, and the risks.

The honest bottom line is stated up front: **the offline half of xBRZ v2 already
exists and ships** in `target/remaster`, and the runtime half is largely already
present as the pass's default ×S-map binding. The genuinely new work is a named,
opt-in `xbrz` mode and its documentation, not a new upscaler. The visual gain is
bounded — smoother contours, no new detail — because every xBRZ blend is mapped
back to an existing source index (§9).

---

## 1. Objective and scope

- **Target:** integer zoom `S = 2/4` of the class-A unit sprites
  (`docs/graphics/sdf-sprite-classification.md`, 81 types / 80 with a body
  resource). At `zoom = 64·S` the source texel of a 62×62-class frame becomes an
  `S×S` block; the goal is a fuller rounding of stair-step contours and 45°
  diagonals than the v1 ScaleFX chamfer gives.
- **Means:** the **offline** xBRZ 1.8 upscale + nearest-index requantization that
  already produces the shipped HD ×S index maps, consumed by the GPU sprite pass
  as the colour source at integer zoom, with the palette LUT applied after and
  the SDF silhouette untouched.
- **Out of scope:** redrawing/authoring HD art, neural networks, changing the
  palette model (team colour / brightness / cycles), and a ×3 bank (`S = 3` is
  not a presentation mode — `remaster-hd.md` R7 rejects ×3/×8 and there is no
  `_x3` tag; xBRZ's 3x factor is therefore unused).

## 2. The key finding — xBRZ is already offline and already ships

The task asks "is xBRZ already in `remaster-encode`/`target/remaster`?". The
answer, read from the code:

1. **`qa/tools/remaster-encode` does not contain xBRZ.** It is the R2 build-time
   KTX2 encoder only: lossless PNG/RGBA sources → ETC1S/UASTC `.ktx2` (and the
   lossless RGBA8+zstd transport) + `remaster-manifest.json`
   (`remaster-encode/src/encode.rs`, `Codec::Rgba` / `TagPlan::RgbaZstd`).
2. **The offline xBRZ + requantization lives in `qa/tools/art-bank`** and is the
   production default for unit sprites:
   - `art-bank/src/sprites.rs` — `SpriteMode::Xbrz` (the `#[default]`), the
     `frame_index_map` dispatch;
   - `art-bank/src/scale/quantize.rs` — `xbrz_index_map` =
     `preview_rgba` → `xbrz_upscale` (`xbrz-rs 0.1`, xBRZ 1.8) →
     `quantize_rgba` (nearest index over the source frame's own index set,
     exact-nearest coverage);
   - `art-bank/src/scale.rs` — the module contract ("xBRZ runs on a preview …
     mapped back to an index with nearest-neighbour quantization").
3. **The result ships as the HD ×S index maps** `unit_sprite_<RES>_<FRAME>_x2` /
   `_x4` in `target/remaster`, transported **losslessly** (RGBA8 + zstd KTX2)
   because a UASTC 4×4 block is lossy on the index channel
   (`hd-art-production.md` owner decision 5: 279 746 texels outside the set at
   ×4 before the lossless path; Phase 4 bank `unit_sprite` 6.9 MiB ×2 / 16.2 MiB
   ×4).

Consequence: **xBRZ v2 is not new image processing.** It is the runtime tier
that consumes the already-produced offline xBRZ maps, exposed as an explicit
mode. §4 documents the offline pipeline for completeness and as the contract the
runtime tier depends on; §5 specifies the runtime consumption.

## 3. Layers this design touches (and does not)

- **Offline (R4 + art bank):** unchanged. The ×S xBRZ index maps and their
  lossless transport are shipped; this design adds no offline step.
- **Runtime (GPU sprite pass):** a new third value on the existing
  `--gpu-sprites-upscale` axis. The shader needs **no new fragment logic** — the
  xBRZ mode is the pass's default nearest ×S-map sampling, made explicit.
- **Not touched:** `max_core`, `snapshot_bytes`/`state_digest`/CRC, the 1:1
  golden, the CPU `SpriteRenderer`/`HdSpriteRenderer` fallback.

## 4. Offline pipeline (already shipped — the contract)

For each class-A sprite frame `f` (source index map, 62×62-class, palette index
in `R`, coverage in `A`) and each shipped scale `S ∈ {2, 4}`:

1. **Expand to a preview** through `PreviewPalette` (identity LUT, full
   brightness): one opaque RGBA texel per painted index, transparent elsewhere
   (`scale::preview_rgba`). xBRZ runs on this picture, never on the raw index
   channel.
2. **xBRZ 1.8 upscale** by `S` (`xbrz::scale_rgba`, `scale::xbrz_upscale`). It is
   a pure function of the pixels and the factor — deterministic, no clock/RNG.
3. **Requantize into the index domain** (`scale::quantize_rgba`):
   - the candidate set is the **source frame's own index set** (`frame_index_set`)
     — no new palette indices, so team slots cannot creep apart;
   - nearest RGB index, tie-break by the texel **anchor's palette class** (static
     vs animated cycle slot), then the smaller index inside a class — this keeps
     a static building body from landing in the smoke cycles
     (`analysis/glow-clan-landing.md` §1);
   - **coverage is the exact nearest upscale of the source silhouette**, never the
     xBRZ alpha — the cutout cannot drift.
4. **Store** as `unit_sprite_<RES>_<FRAME>_x<S>` (`R` = index, `G`/`B` = 0,
   `A` = coverage) → `qa/tools/art-bank`.
5. **Transport** via `remaster-encode` with `TagPlan::RgbaZstd` (RGBA8 + zstd,
   lossless; no Basis codec) → `target/remaster/<tag>.rgba.ktx2` +
   `remaster-manifest.json`. Determinism: pinned `xbrz-rs`/`Cargo.lock`,
   `THREAD_COUNT = 1`, sorted manifest, SHA-256 of every artifact.

**×3 is out of scope.** xBRZ supports 3x, but the remaster has no `S = 3`
presentation (`remaster-hd.md` R7), no `_x3` tag, and no ×3 transport; adding it
would multiply the bank for a mode that does not exist.

Gates already covering this pipeline: G1 (silhouette without drift), G2 (indices
⊆ source), G2' (lossless transport), G4 (determinism), G6 (PixelPerfect
byte-for-byte) — `hd-art-production.md` §Gates.

## 5. Runtime — xBRZ maps in the GPU sprite pass

### 5.1 The existing data flow (this is the xBRZ path)

The SDF sprite shader already samples the ×S index map as its colour source when
one is bound. For one fragment at integer zoom `k = S`:

```text
src  = nearest_index_texel()          # floor(rel * index_scale / k) = floor(rel)
idx  = texture(u_index, (src+0.5)/size).r   # the offline xBRZ-requantized index
rgb  = u_lut[idx]                     # LUT AFTER the map: team/brightness/cycles
a    = coverage()                     # SDF alpha, untouched
o_color = vec4(rgb, a)
```

`nearest_index_texel` in `sdf_sprite.frag` divides by `v_mode.z` (the index-map
texel scale) and `k`; at integer HD zoom `k == S` and `index_scale == S`, so the
map is sampled at its own texel resolution — exactly the offline xBRZ result, no
resampling. The emitter (`max_app/src/render/sprite_emit.rs`, `push_body`) already
binds `index_scale = S` when an HD ×S map resolves, and `S` when the ×S map is
the offline xBRZ map (`bank.hd_frame(index)`).

### 5.2 The two invariants xBRZ mode must keep (unchanged from v1)

1. **Index domain, LUT after.** The shader reads `u_index.R` and resolves colour
   through `u_lut`. The xBRZ map carries palette indices, not colours, so team
   colour / brightness / palette cycles keep their exact semantics and the
   upscaled **structure** is cycle-invariant.
2. **Silhouette from the SDF, not from the map.** `coverage()` samples the R8
   field; the xBRZ map's own `A` is only the index-coverage gate for the v1
   ScaleFX branch and is irrelevant here. The xBRZ map's `A` is, in any case, the
   exact nearest of the source silhouette, so the outline cannot drift even if it
   were consulted.

### 5.3 Why xBRZ is offline and ScaleFX is in-shader

ScaleFX only copies an existing neighbour index, so it is a local, cheap fragment
rule. xBRZ **blends** colours (an `S×S` output texel is generally a weighted mix
of several source colours), and a blend of two palette indices is meaningless —
it must be mapped back to one source index, which is a nearest-colour search over
the frame's index set. That search is a global, per-frame operation, not a
fragment tap, so it is done offline and the result is shipped as an index map.
This is the whole reason xBRZ v2 is a **bank-consuming** mode rather than a
shader mode.

## 6. The flag `--gpu-sprites-upscale xbrz`

### 6.1 Enum, constant, parsing

- `max_render::gpu_sprites::SpriteUpscale` gains `Xbrz`:
  - `label() == "xbrz"`, `parse_flag` accepts `xbrz` (case-insensitive);
  - `shader_value() == UPSCALE_XBRZ = 2.0` (new `pub const`, next to
    `UPSCALE_NONE = 0.0` / `UPSCALE_SCALEFX = 1.0`).
- `max_app/src/parse_cli.rs`:
  - the `--gpu-sprites-upscale` arm's error message becomes
    `none | scalefx | xbrz`;
  - the guard at line 595 (`== SpriteUpscale::ScaleFx`) becomes a check over the
    non-`None` modes (or a separate `xbrz` arm): **`xbrz` requires
    `--gpu-sprites`** exactly like `scalefx`. It stays GUI-only (the existing
    `mode != Mode::Ui` guard already covers it).
- `max_app/src/main_tests.rs`: the assertion
  `parse(&["--gpu-sprites", "--gpu-sprites-upscale", "xbrz"]).is_err()` is
  replaced by the success case and the missing-`--gpu-sprites` failure case.

### 6.2 Semantics (the honest part)

- **With the HD bank present (the shipped configuration), `xbrz` and `none` emit
  byte-identical frames.** Both bind the ×S map when it resolves, and the ×S map
  *is* the offline xBRZ map. `xbrz` is therefore an **explicit, named selection**
  of what `none` already does by default — it exists to make the offline-xBRZ
  choice first-class on the upscale axis and to give it a stable fallback
  contract, not to change pixels.
- **With the ×S maps absent** (a future "no HD art" build, or a frame whose map
  failed to resolve), `xbrz` falls back to the 1:1 nearest stretch — the same
  bytes `none` would emit — and logs the downgrade once. It does **not** run
  ScaleFX (the modes are exclusive).
- **`xbrz` and `scalefx` are mutually exclusive and differ.** `scalefx` forces
  the 1:1 source map (`index_scale = 1`) and chamfers it in the shader; `xbrz`
  binds the ×S map (`index_scale = S`) and does no in-shader work. No
  double-rounding is possible: the enum has one value, and the shader's
  `scalefx_enabled()` already gates on `v_mode.z == 1` (false for the ×S map).

### 6.3 Shader hardening (tiny, optional)

`scalefx_enabled()` currently tests `u_frame.index.z >= 0.5`. With a third
constant this should be the exact `u_frame.index.z == UPSCALE_SCALEFX` (a
compile-time `const float UPSCALE_SCALEFX = 1.0;` already exists in the shader)
so a future value can never be misread as ScaleFX. No other shader change.

### 6.4 Fallback (ordered, per-frame, per-asset)

1. **Fractional zoom** → the ×S map is still the colour source, the SDF provides
   the smooth alpha band; no upscale branch runs (xBRZ is integer-zoom-relevant).
2. **×S map absent / failed to resolve** → 1:1 nearest stretch (= `none`), one
   logged downgrade.
3. **No GPU device / no index map / upload failure** → the existing CPU path.
4. **`S = 1` (PixelPerfect)** → never enters the module (unchanged).

## 7. Plan for the Developer (one commit per phase)

Each phase is one Conventional Commit, EN imperative (HR-4.4/HR-5.4). The shader
and the offline pipeline are already in place; the work is plumbing + gates.

1. **P0 — enum + constant.** Add `SpriteUpscale::Xbrz` (`label`, `parse_flag`,
   `shader_value` → `UPSCALE_XBRZ = 2.0`) and the `UPSCALE_XBRZ` shader constant;
   unit-test `label`/`parse_flag`/`shader_value` (extend `gpu_sprites.rs` §tests,
   replacing the `parse_flag("xbrz") == None` assertion).
2. **P1 — flag plumbing.** Extend `parse_cli.rs` (`none | scalefx | xbrz`), widen
   the `--gpu-sprites` guard to `xbrz`, update `main_tests.rs`
   (`gpu_sprites_upscale_flag_is_opt_in_and_gui_only`). Tighten
   `scalefx_enabled()` to `== UPSCALE_SCALEFX`.
3. **P2 — emitter selection (explicit, no behavior change).** In
   `sprite_emit.rs::push_body` (and the `gpu_sprites` example `scene.rs`), make
   the `xbrz` choice explicit: `index_scale = S` (the ×S map), never `1`; add a
   comment that `xbrz` == the default ×S-map binding by construction.
4. **P3 — A/B gate.** Extend `max_render/examples/gpu_sprites.rs` with
   `--upscale xbrz`: at `S = 2/4` assert the `xbrz` GPU frame equals the
   `none` frame **byte-for-byte** (both bind the ×S map), assert it **differs
   from** the `scalefx` frame on the class-A fixture, and assert the alpha
   channel equals the nearest reference (silhouette unchanged).
5. **P4 — fallback gate.** A bank-absent fixture: with the ×S maps removed,
   `--upscale xbrz` must equal the 1:1 nearest reference (= `none`) byte-for-byte,
   with the downgrade logged. Confirms §6.4 item 2.
6. **P5 — docs + perf.** Record that `xbrz` is a no-cost mode (no shader change,
   no extra uploads) — no new `--bench` number is required, but re-run the
   existing `gpu_sprites --bench` with `--upscale xbrz` once to confirm parity
   with `none` and note it in `docs/development/profiling.md` (HR-5.3). Visual
   A/B (User agent) of `ordinary` vs `xbrz` vs `scalefx` at `S = 4`.

## 8. Tests and gates (by type, per `docs/development/test-organization.md`)

- **Unit (`#[cfg(test)]`):** `SpriteUpscale::Xbrz` label/parse/shader-value; the
  `scalefx_enabled()` exact-match (if the shader is unit-tested, else the
  SPIR-V-adjacent constant check).
- **Integration (`tests/`, GPU required, skipped headless):** the P3 A/B
  (`xbrz == none`, `xbrz != scalefx`, alpha == nearest) and the P4 bank-absent
  fallback.
- **Golden/CRC (`qa/`):** unchanged — xBRZ mode is presentation and does not
  touch `snapshot_bytes`/`state_digest`/the 1:1 golden.
- **Presentation gates (`max_app/tests/hd_presentation.rs`):** unchanged — the
  ×S-map binding and the integer-zoom byte-exactness are already covered; the
  new flag adds no path.

## 9. Risks

1. **Requantization colour artifacts (highest, already accepted).** xBRZ blends
   corner colours; the nearest-index search maps each blend to an existing source
   index, so a blend between two distinct indices can land on either of them or a
   third — occasional 1-level colour banding/noise on a contour. This is inherent
   to the shipped bank and bounded by G2 (indices ⊆ source); it is not a *new*
   risk introduced by the flag. Error diffusion is off by default and stays off
   for the deterministic tier.
2. **Palette cycles.** Because the map stores indices and the LUT runs after, the
   upscaled structure is cycle-invariant — no flicker. The residual risk is the
   static-body/cycle-slot colour tie, already fixed by the anchor-class tie-break
   (`nearest_index`, `glow-clan-landing.md` §1); the flag cannot reintroduce it
   because it only selects the already-produced map.
3. **Determinism.** Offline: `xbrz-rs` is pure, the quantizer is deterministic,
   `Cargo.lock` is pinned and `THREAD_COUNT = 1`. Runtime: integer `texelFetch`/
   `floor`, no float blending — adapter-deterministic. The golden remains the CPU
   frame; the GPU frame is presentation-only, not fed into any CRC.
4. **Bank volume.** The ×S index maps are already shipped and already counted in
   `HdStats`/`SpriteIndexCache`; the flag adds **zero** new bytes (it reuses the
   existing maps). The decoded ×S RGBA8 maps stay the largest resident cost and
   are unchanged by this design.
5. **Double-rounding.** `xbrz` must never combine with ScaleFX. Locked by the
   single-value enum + the `v_mode.z == 1` gate + the P3 `xbrz != scalefx`
   assertion.
6. **Honest limit.** xBRZ rounds contours and diagonals better than ScaleFX, but
   it is still processing: every output texel is an existing source index, so no
   new detail, shading or colour appears. Flat areas stay flat; the gain is a
   cleaner silhouette/diagonal, not a "hand-remastered" look.

## 10. Commit

Conventional Commits, EN imperative (HR-4.4/HR-5.4), one task per commit:

```
feat(graphics): add offline xBRZ + requantization sprite upscale design
feat(gpu-sprites): add the xbrz upscale mode to the sprite upscale axis
feat(gpu-sprites): gate the xbrz sprite upscale behind --gpu-sprites
```

The first line is this document; the second/third are the Developer's P0–P2
implementation. The actual commit of the doc is the Developer's step.

## 11. Reference summary

`docs/graphics/pixelart-upscaling.md` (v1, the runtime upscale axis),
`docs/graphics/gpu-sprite-pass-design.md` + `gpu-sprite-pass-implementation.md`
(the pass, `sdf_sprite.frag`, the ×S-map binding),
`docs/graphics/sdf-sprite-classification.md` (class A),
`docs/development/remaster-hd.md` (R4, fork 1, `S ∈ {1,2,4}`),
`docs/development/hd-art-production.md` (the art bank, Phase 1/4, the lossless
transport), `qa/tools/art-bank/src/scale.rs` + `scale/quantize.rs` +
`sprites.rs` (the offline xBRZ + requantization),
`qa/tools/remaster-encode/src/encode.rs` (the encoder; no xBRZ),
`max_render/src/gpu_sprites.rs` (`SpriteUpscale`), `max_render/src/gpu_sprites/scalefx.rs`,
`max_render/shaders/sdf_sprite.frag` (`nearest_index_texel`, `lut_color`,
`scalefx_enabled`), `max_app/src/render/sprite_emit.rs` (index-map selection),
`max_app/src/parse_cli.rs` (the flag and guards).
