# ScaleFX v1 — implementation notes (P0–P4)

Developer notes for `docs/graphics/pixelart-upscaling.md`. The design stays the
source of the decisions (index domain, coverage gate, hard mode only, opt-in);
this page records what was implemented, the evidence of the gates, and the
performance measurements. Presentation only: the simulation, the snapshot and
the 1:1 golden are untouched.

## What landed

| Phase | Content |
|---|---|
| P0 | `max_render::gpu_sprites::scalefx_index` — the CPU golden of the index-domain corner chamfer with the coverage gate (`gpu_sprites/scalefx.rs`, unit tests in `gpu_sprites/scalefx_tests.rs`); the `scalefx` branch in `sdf_sprite.frag::color()`; the presentation uniform lane `SpriteFrame.index.z`; recompiled `sdf_sprite.frag.spv`. The art-bank cross-check is `scale::tests::the_runtime_scalefx_index_matches_the_art_bank_rgba_rule_on_an_opaque_fixture`, comparing `scalefx_index` with the RGBA `scalefx_upscale` of the class-A `TANK` fixture and of an opaque 3×3 corner frame. |
| P1 | `--gpu-sprites-upscale none\|scalefx` in `max_app`: default `none`, GUI-only, and `scalefx` requires `--gpu-sprites`. `GpuPresenter::set_sprite_upscale` → `SdlWindow::set_sprite_upscale` → `SpriteFrameUniform.index.z`; the 64-byte `SpriteInstance` layout is unchanged. |
| P2 | `max_render/examples/gpu_sprites.rs --upscale scalefx`: the GPU frame against the CPU `scalefx_index` reference byte-for-byte at `S = 2/4`, plus the alpha channel against the ordinary nearest reference and a non-vanishing difference against the ordinary frame. |
| P3 | The fractional guard of the same example: at a fractional zoom the GPU frame with the upscaler selected equals the GPU frame of the same scene with the upscaler off (byte-for-byte), while the existing one-source-texel SDF band gate still runs. |
| P4 | `--bench` and `--soak` with the upscaler selected (`upscale=` in the log), the before/after numbers in `docs/development/profiling.md`, and the ordinary/ScaleFX PNG A/B frames. |

## Algorithm and invariants

`scalefx_index(&map, factor)` expands each source texel into a `factor × factor`
block. The corner triangle is `cut = max(factor / 2, 1)` texels per side; it
takes the agreed neighbour index when the four rotations of the EPX corner rule
hold. Palette indices are compared as integers, never as RGB. A corner is cut
only when the centre texel and the copied neighbour are covered
(`coverage >= 128`, the same boundary as the shader's `u_index.A >= 0.5`). A
transparent neighbour's payload is therefore never chosen, and the output
coverage is the exact nearest upscale of the source coverage — the upscaler
changes the colour structure, not the silhouette. Out-of-map neighbours
replicate the map edge, matching the clamp-to-edge point sampler.

The shader applies the same rule in `sdf_sprite.frag::color()` only when all of
these hold: edge mode is `EDGE_HARD`, `u_frame.index.z` requests ScaleFX, the
draw binds a 1:1 source index map (`v_mode.z == 1`), the zoom is a multiple of
64 and `zoom / 64 >= 2`. The chosen index is then looked up in `u_lut`, so
team colours, brightness and palette cycles keep the existing semantics. The
SDF still produces alpha; the index-map coverage is only the corner gate. A
fractional zoom (smooth mode), an HD `×S` map and `S = 1` never take the branch.

The action path is `maxgame --hd --gpu-sprites --gpu-sprites-upscale scalefx`;
the default (`none`) remains the byte-exact nearest/SDF frame of the P5 gate.

## Evidence

Reference environment: Intel Core i9-9900K, 16 logical CPUs, Windows 10 x64,
NVIDIA GeForce RTX 3080 Ti, release build.

### P2 — integer-zoom A/B

```sh
cd game-client
cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- --scale 2 --upscale scalefx
cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- --scale 4 --upscale scalefx
```

| Scale | Pixels | GPU vs CPU scalefx | Changed vs ordinary | Alpha mismatches |
|---|---:|---:|---:|---:|
| `S = 2` | 1 228 800 | 0 differing (byte-exact) | 1 897 | 0 |
| `S = 4` | 4 915 200 | 0 differing (byte-exact) | 5 653 | 0 |

The CPU reference is built by `scalefx_index` upstream of the palette LUT and
the SDF field; the alpha gate renders the same scene over a transparent `under`
layer and compares the frame alpha with the ordinary nearest reference. Both
scales pass with `silhouette_equal=true`.

### P3 — fractional guard

```sh
cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- \
    --scale 2 --fractional --upscale scalefx
cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- \
    --scale 2 --zoom 96 --fractional --upscale scalefx
cargo run -p max_render --features sdl-from-source --release --example gpu_sprites -- \
    --scale 4 --fractional --upscale scalefx
```

| Case | P6 changed pixels | Band pixels | Outside band | P3 no-op differing |
|---|---:|---:|---:|---:|
| `S = 2`, `zoom = 160` | 859 | 2 256 | 0 | 0 |
| `S = 2`, `zoom = 96` | 428 | 468 | 0 | 0 |
| `S = 4`, `zoom = 160` | 860 | 2 256 | 0 | 0 |

The upscaler-selected frame equals the upscaler-off frame byte-for-byte at every
fractional case (`noop=true`), and the SDF smoothing band still passes.

### A/B frames

The P2 run writes the frames through `--png-dir` (the default is the repository
`qa/out/gpu-sprites-ab`):

* `qa/out/gpu-sprites-ab/scalefx-s2/{ordinary.png, scalefx.png, diff.png}`;
* `qa/out/gpu-sprites-ab/scalefx-s4/{ordinary.png, scalefx.png, diff.png}`.

`ordinary.png` is the CPU nearest reference with the same `under`/`over` layers,
`scalefx.png` is the GPU frame, and `diff.png` is the amplified per-channel
difference against the ordinary frame. The fractional P3 runs write their
`sdf.png`/`ordinary.png`/`diff.png` into the `--png-dir` passed on the command
line (`qa/out/gpu-sprites-ab/scalefx-fractional-s2`,
`scalefx-fractional-s4`, `scalefx-fractional-zoom96` for the recorded runs).
`qa/out/` is a local output directory and is not tracked.

### P4 — performance and soak

The measurements, commands and the full table are in
`docs/development/profiling.md` § "ScaleFX sprite upscaler bench". Summary:
three release runs of 108 units and 30 samples per cell show GPU medians of
10.38 ms (`none`) and 10.39 ms (`scalefx`) at `S = 2`, and 19.64 ms (`none`) and
19.00 ms (`scalefx`) at `S = 4`; the run-to-run spread is larger than the
difference, so no measurable penalty is introduced. The GPU cell stays faster
than the CPU frame composition at both scales (ratios 0.52 and 0.24). The
resident cache is smaller with `scalefx` because the GPU binds the 1:1 source
map: 143 120 B vs 166 880 B at `S = 2`, 545 648 B vs 664 448 B at `S = 4`.

The soak with the upscaler selected reports stable caches: 1 000 frames at
`S = 2` (16.657 s, 60.0 fps, 143 120 B before and after) and 500 frames at
`S = 4` (8.330 s, 60.0 fps, 545 648 B before and after). The soak presents
through the display-synced path, so the 60 fps figure is the refresh limit, not
a GPU throughput ceiling.

## Gates

```sh
cd game-client
cargo nextest run --profile ci
cargo test --doc
cargo clippy --workspace --all-targets -- -D warnings \
    -A clippy::field_reassign_with_default -A clippy::needless_range_loop \
    -A clippy::drop_non_drop -A clippy::too_many_arguments \
    -A clippy::type_complexity -A clippy::neg_cmp_op_on_partial_ord \
    -A clippy::large_enum_variant
cargo fmt --check
```

* `cargo nextest run --profile ci`: 3 831 passed, 28 skipped.
* `sdfgen golden`: 50/50 frames matched, integer pairs 20/20 identical, 0 px
  drift; the default nearest/SDF golden is unchanged.
* The P5 integer A/B remains byte-exact at both scales with the upscaler off
  (0 differing pixels at `S = 2` and `S = 4`).
* The art-bank cross-test and the unit tests of the CPU golden are green; the
  repository locks (comments language, UTF-8/BOM, test placement, property ids,
  insta, file sizes, unsafe, saves manifest) are green.
* The visual acceptance of the ordinary vs ScaleFX frames is the User agent's
  review; the frames and the amplified diff are ready at the paths above.

## References

- `docs/graphics/pixelart-upscaling.md` — the design (technique comparison,
  coverage gate, fallback order).
- `game-client/crates/max_render/src/gpu_sprites/scalefx.rs` — the CPU golden;
  `gpu_sprites/scalefx_tests.rs` — its unit tests.
- `game-client/crates/max_render/shaders/sdf_sprite.frag` —
  `scalefx_enabled()` / `scalefx_index()` and the LUT-after-upscale branch.
- `game-client/crates/max_render/src/gpu_present/sprite_present.rs` — the
  `SpriteFrameUniform.index.z` lane; `sprite_pass.rs` — the SPIR-V include.
- `game-client/crates/max_render/examples/gpu_sprites/` — the P2/P3/P4 gates.
- `game-client/crates/max_app/src/parse_cli.rs` — the flag and its guards.
- `docs/development/profiling.md` — the bench and soak numbers.
