# R0 — measurements and the choice of transcoder (HD remaster)

Version 1.0 · 2026-11-26 · Developer · the `development/remaster-hd.md` track §R0.

Gate R0: the measurement report (renderer memory, asset volume, transcoder) +
`cargo test` + golden 1:1 green. **The production code was not changed** — only the
measurement tool (`max-brh-qa-tools/r0-measure/`) and this report were added.

Measurement machine: Intel Core i9-9900K (8 cores / 16 threads, 3.6 GHz), 128 GB
RAM, NVIDIA RTX 3080 Ti (12 GB), Windows 10 Pro, rustc 1.94.0
(x86_64-pc-windows-msvc), MSVC 14.51, CMake 4.5.1. All numbers come from one and
the same `max-original/MAX.RES` (1828 entries) and 24 `*.WRL` maps.

Reproduction:

```sh
cd max-brh-qa-tools/r0-measure
cargo run --release -- vram      --root ../..
cargo run --release -- inventory --root ../..
cargo run --release -- transcode --root ../.. --iterations 30
```

---

## 1. VRAM of the current 640×480 mode

### 1.1 The frame path (per frame)

| buffer | size |
|---|---:|
| RGBA frame 640×480 (`RgbaBuffer`, `max_render`) | **1 228 800 B = 1.17 MiB** |
| SDL texture (RGBA32 640×480, `create_texture_streaming` on every `present`) | **1 228 800 B** (GPU) |
| window drawable (output pixels × 4 B) | 640×480 → 1.17 MiB; 1280×960 → 4.69; 1920×1080 → 7.91; 2560×1920 → 18.75; 3840×2160 → 31.64 MiB |

The render pass **does not allocate** (0 B per frame): the frame buffer is reused,
the drawing goes by writing into it. The texture is recreated in
`SdlWindow::present` on every frame, so exactly one 640×480 RGBA is resident.

Total GPU at a 1:1 window — **2.34 MiB** (drawable + texture); at a 1920×1080
window — **9.08 MiB**; at 4K — **32.81 MiB**.

### 1.2 The render working set (CPU, heap measurement)

The `Assets::load` measurement — the same call the client makes (headless):
**75.17 MiB**, 0.11 s, peak +75.18 MiB.

| component | size | share |
|---|---:|---:|
| `MAX.RES` + `PATCHES.RES` + `.WRL` resident in memory | 19.12 MiB | 25 % |
| unit sprite sheets (92 units, 1530 frames, RLE runs) | 32.64 MiB | 43 % |
| terrain atlas (`SNOW_1`: 337 tiles + 12 544 ids + palette) | 1.34 MiB | 2 % |
| UI/menu/HUD pictures, cursors, portrait FLCs, audio hooks (the remainder) | 22.06 MiB | 29 % |
| **total working set** | **75.17 MiB** | 100 % |

The sprites cost 32.64 MiB at a frame area of 3.9 Mpix (14.89 MiB in RGBA): a
frame is stored as RLE runs (`SpriteRow`/`SpriteRun`), not as a full plane.

The UI picture library in full (all 801 `simple` + `big` entries, decoded):
**65.47 MiB in RGBA** against a 16.53 MiB indexed heap — this is the upper bound
for the interface's HD cache, not the set of a single screen.

### 1.3 The cost of a frame at S = 1, 2, 4 (the current CPU renderer)

The same scene (map tiles + 92 sprites) is drawn into a logical frame
`640·S × 480·S` with `zoom = 64·S` — that is, exactly what the HD mode will
do if the current per-pixel path is kept:

| S | logical frame | frame RGBA | median | minimum | fps (min.) | vs 1:1 |
|---:|---|---:|---:|---:|---:|---:|
| 1 | 640×480 | 1.17 MiB | 5.49 ms | 5.46 ms | 183 | 1.0× |
| 2 | 1280×960 | 4.69 MiB | 21.41 ms | 21.22 ms | 47 | 3.9× |
| 4 | 2560×1920 | 18.75 MiB | 83.37 ms | 83.04 ms | 12 | 15.2× |

Median/minimum over 20 frames; run to run ±3 % (in an adjacent run 5.6 / 22.0 /
85.1 ms), the ratios to 1:1 are stable.

The growth is ~S²: the renderer writes every pixel of every tile and sprite
separately. **The conclusion for fork 3:** at S=4 the current CPU path yields
12 fps — that is not playable; S=2 (47 fps) is the upper bound without GPU/atlas
work.

---

## 2. Assets and the HD volume

The HD volume: `pixels × S² × 4 B` (RGBA8). «×1» is the source 640×480
resolution.

| class | entries | frames | pixels | src. MiB | RGBA ×1 | RGBA ×2 | RGBA ×4 |
|---|---:|---:|---:|---:|---:|---:|---:|
| tiles (`.WRL`, unique) | 2567 | 2567 | 10 514 432 | 27.99 | 40.11 | 160.44 | 641.75 |
| unit/building sprites | 92 | 1530 | 3 903 699 | 2.44 | 14.89 | 59.57 | 238.26 |
| shadows `S_*` (masks) | 78 | 1360 | 3 733 740 | 0.47 | 14.24 | 56.97 | 227.89 |
| window chrome (`FRAMEPIC`/`PANELTOP`/`PANELBTM`) | 3 | 3 | 389 280 | 0.28 | 1.48 | 5.94 | 23.76 |
| UI panels/buttons/fields | 491 | 491 | 1 152 719 | 1.10 | 4.40 | 17.59 | 70.36 |
| menu/dialog backgrounds (640×480) | 38 | 38 | 9 370 685 | 7.03 | 35.75 | 142.99 | 571.94 |
| pictures (planets, logos) | 113 | 113 | 5 799 808 | 4.81 | 22.12 | 88.50 | 353.99 |
| `I_*` icons | 70 | 81 | 345 514 | 0.27 | 1.32 | 5.27 | 21.09 |
| markers/cursors/portraits | 185 | 194 | 471 447 | 0.45 | 1.80 | 7.19 | 28.77 |
| fonts (GNW rasters, 3 × 255 glyphs) | 3 | 768 | 58 995 | — | 0.23 | 0.90 | 3.60 |
| non-pictures (references/data) | 758 | — | 0 | 0.12 | — | — | — |
| **total** | | | **35 740 319** | **44.97** | **136.34** | **545.35** | **2181.42** |

Clarifications by class:

- **Tiles.** The «~337» from the technical specification is the bank of a single
  map (`SNOW_1` = 337 tiles). The banks of the 24 maps are 154…411 tiles; unique
  pairs **(map palette, tile pixels)** — **2567**: the same indices under a
  different palette give different textures. One tile is 64×64 = 16 KiB in
  RGBA.
- **`S_*`** are not colour textures but 1-bit darkening masks (3.73 Mpix ≈
  456 KiB of mask); in HD they need not be upscaled but can be
  stretched/generated. The RGBA column for them is an upper estimate by
  bounding box.
- **`D_*`** (32 entries of 8/24 bytes) are frame tables of the tower/animations
  (`GetFrameInfo`), **not frames** and not pictures: there is no pixel volume.
- **29 images of 640×480** (menu backgrounds, `FRAMEPIC`, `FACBUILD`,
  `CARGOPIC`, …). One such image in RGBA: 1.17 MiB at ×1, **4.69 MiB at ×2,
  18.75 MiB at ×4**. Keeping all 29 at ×4 at once (543 MiB) is impossible —
  streaming/decoding per screen is needed.

### 2.1 What this means for the quota

The full set of all assets (136 / 545 / 2181 MiB) does not fit into VRAM at any
S — nor is it needed: the working set of a match is what lives at once. An
estimate by the measured classes (the tiles of *one* map + all sprites + chrome +
panels/HUD + fonts):

| set | S=1 | S=2 | S=4 |
|---|---:|---:|---:|
| tiles of one map (337 × 64×64) | 5.27 MiB | 21.1 MiB | 84.4 MiB |
| unit sprites (all frames) | 14.89 | 59.6 | 238.3 |
| window chrome | 1.48 | 5.9 | 23.8 |
| panels/buttons/fields | 4.40 | 17.6 | 70.4 |
| fonts | 0.23 | 0.9 | 3.6 |
| **the working set of a match** | **≈26 MiB** | **≈104 MiB** | **≈401 MiB** |

Conclusion: **S=2 fits into a reasonable quota (~0.1 GiB), S=4 — ~0.4 GiB** and
requires either a selection of «what to load» or a GPU path.

**A clarification after R3 (water).** Tiles whose indices fall into the cyclic
ranges of the palette (96–127 — water/ice, and also 9–31 — beacons/building
indicators) additionally keep an **index map** in HD — 1 byte per HD texel: only
from it does `HdTerrainAtlas` repaint the surface from the palette snapshot and
the water animates (see `remaster-hd.md`, R3). On the heaviest world of the bank
(SNOW_5: 411 tiles, of which 144 are cyclic) this is **+2.3 MiB at `S=2`** and
**+9.0 MiB at `S=4`**. The actual `HdStats` accounting on the Phase 3–4 bank
(and the same calculation in the G5 gate `art-bank check`): **104.3 MiB at
`S=2`** (quota 105 MiB, headroom 0.7) and **401.0 MiB at `S=4`** (quota
420 MiB, headroom 19.0). The index maps are included in `tiles_bytes`; static
tiles still cost 4 bytes per texel.

### 2.2 The delivery volume (`.ktx2`)

By the measured bitrates (see §3): ETC1S on this graphics is 0.33…5.29
bits/pixel (typically 1.5–2), UASTC — 8.0…9.4. An estimate for the full HD set:

| S | pixels | `.ktx2` ETC1S @2 bpp | `.ktx2` UASTC @8 bpp |
|---:|---:|---:|---:|
| 1 | 35.74 Mpix | 8.5 MiB | 34.1 MiB |
| 2 | 142.96 Mpix | **34.1 MiB** | 136.4 MiB |
| 4 | 571.85 Mpix | **136.4 MiB** | 545.4 MiB |

---

## 3. The KTX2 → RGBA8 transcoder

### 3.1 What is available on this machine

| option | availability | dependencies | build (clean, release) | `unsafe` |
|---|---|---|---:|---:|
| **(a) `basisu` 0.1** — a pure-Rust port of the Basis Universal transcoder, bit-for-bit with C++ | available on crates.io, builds | **1** (`ruzstd`), 12 MB of sources | **9.0 s** | 7 |
| **(b) `ktx-rs` 4.4.4** — a pure-Rust port of KTX-Software/libktx | available on crates.io, builds | **9** without Vulkan/OpenGL (13 with them: +`ash`, `libloading`), 6.9 MB | **31.4 s** | 139 |
| **(b′) C libktx / KTX-Software** | **not present** either in the system or in vcpkg; a CMake+MSVC build of the native library and FFI are needed | a C/C++ library + a build on every platform | the reference was built: **10 s** (`cl /O2`, without zstd) | — |

It matters that `ktx-rs` is already **not a C wrapper** but a port of
KTX-Software to Rust (its description «Rust port of Khronos KTX-Software»); the
C wrapper is the obsolete `libktx-rs` 0.3.3 (2021). The actual C reference is
`basisu_transcoder` from upstream Basis Universal (the same one embedded in
libktx). It is built here with MSVC 14.51 (`/O2`,
`/DBASISD_SUPPORT_KTX2_ZSTD=0`) and used as a **third decoder** for the
byte-for-byte check and for the speed comparison.

### 3.2 Method

The test pictures come from real graphics: a 64×64 tile, its ×4 variant
256×256, `FRAMEPIC` 640×480 (a window), a `TANK` frame 44×45. The encoding is
done by the in-process `ktx-rs` encoder into **ETC1S** (BasisLZ) and
**UASTC LDR 4×4**. Every iteration is the whole load path (container parsing +
transcode) as the asset loader calls it; `--iterations 30`, the table shows the
median. The output is hashed with FNV-1a 64.

### 3.3 Result (median, ms per file)

| file | codec | `.ktx2` | bits/pixel | encode, ms | **basisu (Rust)** | **ktx-rs** | **C reference** | FNV matched |
|---|---|---:|---:|---:|---:|---:|---:|---|
| tile 64×64 | ETC1S | 1.1 KiB | 2.29 | 4.1 | 0.03 | 0.03 | 0.035 | yes |
| tile 64×64 | UASTC | 4.2 KiB | 8.41 | 35.3 | 0.05 | 0.04 | 0.036 | yes |
| tile ×4 256×256 | ETC1S | 2.6 KiB | 0.33 | 17.1 | 0.31 | 0.44 | 0.192 | yes |
| tile ×4 256×256 | UASTC | 64.2 KiB | 8.03 | 2.0 | 0.33 | 0.39 | 0.117 | yes |
| `FRAMEPIC` 640×480 | ETC1S | 33.5 KiB | 0.89 | 106.8 | 1.41 | 1.74 | 1.239 | yes |
| `FRAMEPIC` 640×480 | UASTC | 300.2 KiB | 8.01 | 903.1 | 3.53 | 2.96 | 1.941 | yes |
| `TANK` 44×45 | ETC1S | 1.3 KiB | 5.29 | 4.1 | 0.03 | 0.04 | 0.037 | yes |
| `TANK` 44×45 | UASTC | 2.3 KiB | 9.37 | 9.7 | 0.03 | 0.02 | 0.018 | yes |

The spread between runs on this machine is ±10–15 % (for example, the ETC1S sum
for `basisu` is 1.65 ms in an adjacent run instead of 1.79), the ratios between
the decoders are stable; the table shows one documented run.

Throughput (the sum over the four files = 378 812 pix):

| decoder | ETC1S, ms | ETC1S, Mpix/s | UASTC, ms | UASTC, Mpix/s |
|---|---:|---:|---:|---:|
| `basisu` (pure Rust) | 1.79 | **212** | 3.94 | 96 |
| `ktx-rs` (a libktx port) | 2.26 | 168 | 3.41 | 111 |
| C reference (`basisu_transcoder`) | 1.50 | **252** | 2.11 | 179 |

**All three decoders produce byte-identical RGBA8** on all 8 files
(FNV-1a 64 matched: `959e7da5fdd4b62d`, `981a030dbd13bfb7`, `5cf08787d1b69745`,
`7b7d46aefb73e765`, `60c0c5743ada499d`, `56848f0c1ce8cb17`, `b7dde56f12a2083e`,
`a6559997a04c20d7`). Hence «faster» is not bought at the price of other pixels —
when moving to another decoder the golden hashes of the decode do not change.

The «encode» column is the speed of the `ktx-rs` encoder (a KTX-Software port),
with which the test files were produced; for R2 the `basisu` CLI (C++) is
planned, which is a separate build-time tool, not a runtime.

### 3.4 Recommendation

**The runtime transcoder is `basisu` 0.1 (pure Rust), pinned as `=0.1.0`.**

The rationale in numbers:

1. **Accuracy.** Bit-for-byte with the C reference on our corpus (8 files, three
   decoders) — the requirement «HD is presentation only» is met: the decode
   introduces no drift.
2. **Speed.** 212 Mpix/s (ETC1S) and 96 Mpix/s (UASTC — the main path here is
   slower, the C reference gives 179). The whole HD set: **×2 — 0.68 s** (ETC1S)
   or 1.49 s (UASTC); **×4 — 2.70 s** or 5.95 s. This is a one-time load, not
   frame time: one 640×480 texture is 1.4 ms (ETC1S), 3.5 ms (UASTC).
3. **Dependency.** 1 transitive crate (`ruzstd`), 9.0 s of a clean build,
   7 `unsafe`, no C/C++/CMake and no native library in the delivery. `ktx-rs`
   has 9 crates, 31.4 s, 139 `unsafe`; the C variant has a native build for
   every platform and FFI.
4. **The price of the C variant.** The C reference is faster by 1.2× (ETC1S) and
   1.9× (UASTC) in aggregate, up to 2.8× on individual files; in absolute
   numbers — up to 1.6 ms per texture and 0.1–3.7 s for the whole set at load.
   This does not pay for a native build, a native library in the delivery and an
   FFI boundary.

Limitations and what to do:

- Both Rust implementations are young (`basisu` 0.1.0 — 2026-07, `ktx-rs` 4.4.4 —
  2026-11). Mitigation: pinning the exact version **and** decode hashes in
  golden (R2): the FNV/SHA hash of the decoded RGBA over a representative set —
  a discrepancy is a blocker.
- If UASTC is needed for quality, the decode slows down by ~2.2× (96 Mpix/s),
  and the delivery volume grows from 34 to 136 MiB at ×2 — a decision by
  quality, not by speed.
- The **encoder** remains build-time C++ (`basisu` CLI, R2): the runtime crate
  only decodes, it has no encoder. This is consistent with the plan (one CI
  machine, pin, hash).

For fork 2 («SDL3 Canvas + KTX2→RGBA8 transcoding now»): the measured decode
confirms the path — a full load of the HD set takes from 0.68 s (×2, ETC1S) to
~6 s (×4, UASTC, the worst case), which is load time, not frame time; BC7/ASTC
on the GPU are still not needed.

---

## 4. Gate R0

| check | result |
|---|---|
| `cargo nextest run --profile ci --no-default-features` (headless) | **2264 passed, 0 failed, 6 skipped** |
| `cargo test --doc --no-default-features` | **2 passed, 0 failed** |
| `qa_run` — 22 scenarios (`sp-full`, `hs-2`, `visual-screens`, `victory`, `production`, `save-load`, `upgrade`, `research`, `edge-cases`, `cargo-full`, `move-input`, `research-help`, `unit-menu`, `allocate`, `preferences`, `xfer`, `ai-turn`, `sp-tb`, `combat-tb`, `missile-line`, `build-cancel`, `panels`) | **22/22 exit 0** |
| `qa_golden_check` — 17 golden frame sets | **17/17 `ok`** (138 frames, max. deviation **0.84 %** at a 1 % threshold) |
| the production code was not changed | `git status`: only the new `max-brh-qa-tools/r0-measure/` and `max-brh-docs/development/r0-measurements.md`; the oracle `max-original/` was restored after the QA autosaves |

The golden check is the project's standard threshold (`drivers/`, 1 %); the
strict «byte-for-byte» 1:1 is provided by the tests in
`max_app/tests/presentation_gate.rs` (snapshots/`state_digest`/frames do not
depend on the presentation profile) — they are part of the nextest run above
and are green.

The run log: `build/r0-golden.log` (not committed, generated by
`build/run-golden.ps1`).

---

## 5. What R0 fixes for the plan

1. **Fork 3 (multiplier):** by default **S=2** — 47 fps in the current CPU
   renderer and ~104 MiB of the working set (with the water index maps, §2.1);
   **S=4** — 12 fps and ~401 MiB, that is, only after the GPU path (or with an
   explicit quota and asset selection).
2. **Fork 2 (backend):** confirmed — the KTX2→RGBA8 transcode on the CPU costs
   0.7–1.5 s for the whole set at ×2 (a one-time load), GPU formats are not
   needed.
3. **Transcoder:** `basisu` pure-Rust, the C reference — only an oracle for the
   golden hashes of the decode.
4. **Cache/streaming:** 29 full-screen 640×480 pictures at ×4 — 543 MiB; the
   interface is loaded per screen, not wholesale (otherwise the quota does not
   add up).
5. **A performance risk:** the current renderer scales ~S²; the HD mode requires
   atlases/the GPU path regardless of the transcoder choice.

---

## Appendix: artifacts and how to re-check

| what | where |
|---|---|
| the measurement tool (3 subcommands, a README with the method) | `max-brh-qa-tools/r0-measure/` |
| the raw run outputs (generated, not committed) | `build/r0-inventory.txt`, `build/r0-vram.txt`, `build/r0-transcode.txt` |
| the golden run log | `build/r0-golden.log` (`build/run-golden.ps1`) |
| the test `.ktx2` for the C reference | `build/r0-ktx2/` (`--dump`) |
| the C reference (upstream `basisu_transcoder`) | `build/r0-cbench/bench.cpp`, outside the repository |
| the full per-entry asset list | `max-brh-assets/images/manifest.csv` (generated by the exporter) |

Re-checking with a single command:

```sh
cd max-brh-qa-tools/r0-measure
cargo run --release -- vram      --root ../..
cargo run --release -- inventory --root ../..
cargo run --release -- transcode --root ../.. --iterations 30
```
