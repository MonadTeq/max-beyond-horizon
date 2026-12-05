# r0-measure — R0 measurements (HD remaster)

The tool for the **R0** gate of the `docs/development/remaster-hd.md`
track: it measures the render memory of the current 640×480, the asset
inventory with the HD volume (×2/×4) and the KTX2 → RGBA8 transcoder speed. The
report with the numbers — `docs/development/r0-measurements.md`.

A standalone Cargo project (its own `Cargo.lock`), **not part** of the
`game-client` workspace and does not change prod code: it only reads
`MAX.RES`/`COLOR.PAL`/`*.WRL` through `max_assets`/`max_render` and loads the
working set through `max_app::assets::Assets::load` (headless, no SDL, no
sound).

## Commands

```sh
cd qa/tools/r0-measure

# 1. Render memory of the current mode (heap measurements + frame cost at S=1/2/4)
cargo run --release -- vram --root ../../..

# 2. Asset inventory and HD volume (×1/×2/×4), with CSV
cargo run --release -- inventory --root ../../.. --csv ../../../build/r0-inventory.csv

# 3. Transcoder: basisu (pure Rust) vs ktx-rs (the libktx port) on real graphics
cargo run --release -- transcode --root ../../.. --iterations 30 --dump ../../../build/r0-ktx2
```

`--root` — the repository root (the directory with `origins/max-original/MAX.RES`);
without it, the search goes up from the current directory.

## What and how is measured

### `vram`

Three groups, so the numbers do not mix:

1. **the frame path** — the 640×480 `RgbaBuffer` is allocated and measured with
   a tracking allocator (`src/alloc.rs`); the SDL texture and the drawable are
   computed analytically from the exact `SdlWindow::present` calls
   (`create_texture_streaming(RGBA32, w, h)` and the `Canvas` drawable) — a
   headless GPU cannot be queried, so there it is a formula, not a measurement;
2. **the working set** — `Assets::load` with the same call the client makes;
3. **isolated components** — sprite sheets, the terrain atlas and the UI-image
   library are decoded again with the same `max_assets` functions, so their
   volume is visible without access to private fields.

Additionally, the same frame is drawn by the current (per-pixel CPU) renderer
at `S ∈ {1,2,4}` into a logical `640·S × 480·S` frame with `zoom = 64·S` — that
is a frame-cost measurement, not an estimate.

Time measurements — the median and the minimum of 20 frames (the machine is
noisy).

### `inventory`

- Images are classified by the common classifier
  `max-resources-viewer::model::classify_archive` — the same classes as the PNG
  exporter, so the inventory does not diverge from the class directories of
  `game-assets/`.
- Tiles are taken from all 24 `*.WRL`; uniqueness — by the pair
  `(map palette, tile pixels)`: the same indices under a different palette give
  a different texture.
- Fonts — the built-in GNW rasters (`max_render::text::gnw`, 255 glyphs × 3
  fonts), the very bytes the renderer draws with.
- Volume: `bytes = pixels × S² × 4` (RGBA8, each source pixel becomes S×S).

### `transcode`

1. Test images are assembled from real graphics: a 64×64 tile, its ×4 variant
   256×256, `FRAMEPIC` 640×480 (the window) and a `TANK` frame 44×45.
2. They are encoded in-process by the `ktx-rs` encoder (the KTX-Software port)
   into ETC1S (BasisLZ) and UASTC LDR 4×4 — both codecs the pipeline chooses
   between.
3. They are decoded by two runtime candidates; each iteration is the whole load
   path (container parsing + transcode), as the asset loader calls it.
4. The output is hashed with FNV-1a 64: the hashes match for both Rust decoders
   and for the C reference (see the report), so «faster» is not bought at the
   price of «different pixels».

`--dump DIR` saves the generated `.ktx2` — the C reference runs on them
(upstream `basisu_transcoder`, the code embedded in libktx; the harness
`build/r0-cbench/bench.cpp`, not in the repository).

## Reproducibility

- All numbers come from the same `origins/max-original/MAX.RES` (1828 entries) and the
  24 `*.WRL`; the crate versions are pinned in `Cargo.lock`.
- Heap measurements do not depend on struct layout: actual allocations are
  counted.
- Time: the median of N runs, N is chosen from the pixel count (`--iterations`
  overrides). Absolute ms depend on the machine, the ratios (×1:1,
  basisu/ktx-rs) are stable; the report states which machine it was measured on.
