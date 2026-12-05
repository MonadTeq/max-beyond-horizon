# Asset storage and loading (with the future remaster in mind)

Version 0.1 · 2026-11-25. Status: discussion (not an ADR), after measurements — to the Architect.

## Current state

- `MAX.RES` ≈ **17 MB** (sprites/palettes/WRL/text), `PATCHES.RES` (`SC_*` descriptors);
  media separately: `MAXINT.MVE` **68 MB**, music `*.MSC` at ~16 MB each.
- `ResArchive::open()` reads the whole `.RES` into `Vec<u8>` (owned), `read(name)` → `&[u8]`;
  decoding is lazy (a sprite/palette on first access).

## Principles

1. **The oracle is immutable.** `.RES`/`PATCHES.RES` are the oracle; they are not modified
   and not embedded. Any derived artifact (index/cache/remaster textures) is a
   **disposable cache** in `target/`/`build/`, not in the repository, not a replacement of
   the oracle.
2. **Measurements before optimization.** Statements about performance only with numbers or
   a reference to the oracle, otherwise "hypothesis" (analyst-rules.md Rule 3).
   Specifically: "mmap is faster than `Vec` for 17 MB" is a **hypothesis until measured**
   (Vec is faster below 2 MB, mmap above 32 MB, 17 MB lies between them).
3. **Media is streaming.** 68 MB of MVE and ~16 MB of MSC must not be loaded whole; they
   are read as a stream.
4. **Do not build infrastructure for a hypothetical problem.** A build-time index only if
   the profile shows that startup is actually slow.

## Phase 0 — measurements (as the first step)

Measure: the time of `ResArchive::open()` on 17 MB; the memory peak; the time of the first
sprite decode; the time/memory of loading MVE and MSC. From the results, decide whether
optimization of the `.RES` core is needed or streaming of the media suffices.

### Phase 0: measurement results (2026-11-25)

The tool is `game-client/crates/max_assets/examples/bench_assets.rs` (read-only; the production
code was not changed). Build `--release`, Windows x86_64, data from `origins/max-original/`, file
cache warm, 3 runs per scenario in two independent processes (the table shows the mean).
The memory peak is the high-water mark of logically live bytes (a counting global
allocator); RSS is the peak working set of the process (`K32GetProcessMemoryInfo`).

| Scenario | Data | Time, ms | Peak heap, MiB | Remaining in RAM, MiB | RSS peak, MiB |
|---|---|---:|---:|---:|---:|
| `ResArchive::open(MAX.RES)` | 17 836 096 B (17.01 MiB) | 5.6–5.8 | 17.20 | 17.20 | 20.3 |
| `fs::read(MAX.RES)` — I/O only | 17.01 MiB | 5.2–5.7 | 17.01 | 0 | 20.0 |
| first sprite: `decode_sprite(TANK)` | 35 211 B, 24 frames | 0.22–0.23 (the first in the process 0.3–0.7) | +0.27 | +0.27 | 20.6 |
| palette: `BigImage::decode(FRAMEPIC)` | 213 527 B (640×480 RLE) | 0.21–0.33 | +0.30 | +0.30 | 20.5 |
| copy of 768 B of the palette from the header | — | ~0.001 | 0 | 0 | — |
| `Mve::open(MAXINT.MVE)` | 71 325 284 B (68.02 MiB) | 37–39 | **136.04** | 69.15 | 140.2 |
| first MVE frame (`next_frame`) | — | 0.28–0.30 | +0.35 | — | 140.2 |
| `WavClip::open(MAIN_MSC.MSC)` | 17 699 272 B (16.88 MiB) | 18.2 | **33.76** | 16.88 | 36.8 |

`+N` — the increment over the already open archive (17.20 MiB).

Conclusions:

1. **The `.RES` core is cheap and needs no optimization.** Reading 17 MiB takes 5.2–5.7 ms
   (≈3 GB/s with a warm cache), parsing 1828 records adds ~0.4 ms and ~0.19 MiB;
   `read()` returns a slice without copying — ~0.03–0.07 µs per access. mmap would have
   saved no more than ~5 ms and ~17 MiB of heap; by the measurements it is not justified.
2. **The first decode of a sprite/palette is cheap.** 0.22–0.33 ms and +0.3 MiB: lazy
   decoding on first access is justified, no preloading is needed.
3. **MVE is expensive and doubly so in memory.** `Mve::open` = `fs::read` (68 MiB, ~19 ms) +
   `Arc::from(Vec)` (a copy of 68 MiB, +~19 ms) + a frame index (~1.1 MiB). During the
   open, `Vec` and `Arc` live simultaneously → a peak of 136 MiB for a 68 MiB file; after
   the open 69.15 MiB remain. Streaming MVE is the main candidate for Phase 1.
   An intermediate step without streaming: read straight into `Arc`/store `Arc<Vec<u8>>`,
   removing the copy (peak 136 → ~68 MiB, minus ~19 ms).
4. **MSC is expensive.** `WavClip::open` decodes the whole WAV into PCM: 18.2 ms, a peak of
   33.76 MiB (the file 16.88 + PCM 16.88), after loading — 16.88 MiB per track. During
   playback rodio copies the samples once more (`SamplesBuffer::new(...,
   clip.samples.clone())`), i.e. for the duration of the track ~+17 MiB; changing the track
   reads and decodes the file anew (`AudioPlayer::music_clip_for`). Streaming MSC is the
   second candidate for Phase 1.

Result: the bottleneck is not the `.RES` core but the media: 68 MiB of MVE and 16–18 MiB of
MSC are loaded whole with a double memory peak. The Phase 1 priority is streaming
MVE/MSC; mmap for `.RES` is not needed by the measurements.

Reproduction:

```sh
cd game-client
cargo run --release -p max_assets --example bench_assets -- --mode res
cargo run --release -p max_assets --example bench_assets -- --mode sprite
cargo run --release -p max_assets --example bench_assets -- --mode palette
cargo run --release -p max_assets --example bench_assets -- --mode msc
cargo run --release -p max_assets --example bench_assets -- --mode mve
```

## Phase 1 — based on the measurement results

- **Streaming MVE/MSC** — a real gain (68 MB + 16 MB not in RAM).
- **mmap for `.RES`** — only if a measurement confirms a gain; `memmap2` = `unsafe`, it
  requires the explicit invariant "the file does not change during operation" (the oracle
  is read-only).

## Phase 2 (conditional) — build-time index

Only if there is a problem it solves. A derived cache (manifest + offsets + decode hints)
in `target/`/`build/`, not in the repository.

## Remaster (future): KTX2 + Basis Universal

The goal is improved asset quality without a performance loss and without violating the
principle "the oracle is immutable".

- **Texture format:** `KTX2` + a **Basis Universal** payload (a Khronos standard).
  One `.ktx2` per texture → transcoded on the fly into the platform's native GPU format
  (BC7 on desktop, ASTC on mobile, ETC2 on older devices) — without triple builds.
- **Codecs:** **UASTC** (almost lossless when transcoded to BC7/ASTC) for heroes/UI/
  normal maps; **ETC1S** (more compact than JPEG) for backgrounds.
- **Pipeline (derived, the oracle untouched):**
  1. Artist sources — lossless (PNG/TGA/PSD), without prior JPEG compression
     (otherwise "layered" artifacts).
  2. A build-time tool: `basisu` → `.ktx2`, in CI.
  3. Run-time: a Rust crate (full `libktx` / the lightweight `basis_universal` transcoder)
     reads `.ktx2` and transcodes it for the GPU.
  4. The original `MAX.RES` stays on disk (reference/backward compatibility); the remaster
     substitutes texture paths in its own manifest (analogous to `PATCHES.RES`).
- **Audio (`.MSC`)** — stay on streaming (Opus/OGG), KTX2 is only about GPU textures.

## Forks (require a decision after Phase 0)

1. The scope of optimization of the `.RES` core — by the measurements.
2. Remaster: confirm KTX2+Basis as the target format; choose the Rust transcoding crate for
   the current render stack (SDL3/OpenGL/Vulkan).
3. Order: first Phase 0 (measurements), then the decision on Phase 1; the remaster pipeline
   is a separate track.
