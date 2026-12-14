# SDF tooling analysis — sdfgen vs msdfgen

Version 0.1 (SDF initiative) · 2026-12-14. Compares two signed-distance-field
generators for the M.A.X. sprite pipeline and records the recommendation for v1.
The pipeline facts are verified against the existing remaster tooling
(`qa/tools/art-bank`, `qa/tools/remaster-encode`) and
`docs/development/remaster-hd.md`.

## 1. The tools

### 1.1 msdfgen (C++)

[msdfgen](https://github.com/Chlumsky/msdfgen) (Viktor Chlumský, MIT) is the
de-facto standard multi-channel SDF generator. Its primary input is **vector
shapes**: SVG paths, font glyphs (FreeType) and text shape descriptions; it
outputs a floating-point field per channel. Modes: `sdf` (monochrome true SDF),
`psdf` (perpendicular), `msdf` (multi-channel, the default) and `mtsdf` (MSDF +
true SDF in the alpha channel). The library builds with CMake and resolves its
dependencies through vcpkg (FreeType, TinyXML2, libpng; Skia optional); a Windows
console binary is published. Rendering uses the **median of the RGB channels**
in the fragment shader.

### 1.2 sdfgen (Rust)

[sdfgen](https://github.com/ConnyOnny/sdfgen) is a signed-distance-field
generator written in pure Rust. Its input is a **raster bitmap** (inside/outside
pixel mask); it produces a single-channel field
(`sqrt(dist_to_outside) − sqrt(dist_to_inside)`, positive outside, negative
inside). It is a low-activity crate (≈ 41 stars, last release ~2 years ago). The
CLI wrapper is published as `sdfgen-cli` on crates.io.

### 1.3 Adjacent option

`bymsdfgen` (`bymsdfgen-core`) is a pure-Rust MSDF generator positioned as an
msdfgen alternative without the C++ toolchain and FFI. It is listed here for
completeness only: MSDF is not needed for v1 (§3), so it is not evaluated in
depth.

## 2. Comparison

| Dimension | msdfgen (C++) | sdfgen (Rust) |
|---|---|---|
| Input model | vector shapes: SVG, glyphs, shape text | raster bitmap (pixel mask) |
| Output | `sdf`/`psdf`/`msdf`/`mtsdf` (1 or 3 channels) | monochrome SDF (1 channel) |
| Build / CI | CMake + vcpkg (FreeType, TinyXML2, libpng, Skia optional) | `cargo build` (same workspace, `Cargo.lock` pin) |
| Toolchain fit | a second native C++/vcpkg toolchain next to the Rust workspace | pure Rust, fits `qa/tools/*` |
| Maturity | mature, widely used (fonts/vector) | low activity, small community |
| Determinism | deterministic algorithm, but a pinned native binary | deterministic algorithm, reproducible from `Cargo.lock` |
| Corner fidelity | MSDF preserves smooth **vector** corners | monochrome SDF rounds all corners |

## 3. Does v1 need MSDF for tanks/turrets?

No. The M.A.X. sprites are **pixel art** — the source is a raster index map, not a
vector shape, and the "corners" are 90° pixel steps that a multi-channel field
does not preserve better than a monochrome field. MSDF exists to keep smooth
vector corners sharp under magnification; for pixel art the silhouette is already
square, and the goal is to keep it square, not to smooth it. Two consequences:

1. **Input mismatch.** msdfgen needs a vector contour. Feeding it pixel art
   requires a bitmap→contour trace, which replaces exact pixel steps with curves
   and breaks the 1-px features (antennae, track links). sdfgen consumes the
   bitmap (the sprite coverage channel) directly — no lossy conversion.
2. **Output mismatch.** The multi-channel (RGB) field and its `median()` shader
   exist to reconstruct smooth vector corners. For pixel art a single-channel
   field is sufficient and cheaper in both texture memory and shader cost.

The fonts are also out of scope: the remaster deliberately keeps the raster GNW
fonts (`FONT1/FONT2/FONT5`) and does not use TrueType
(`docs/development/remaster-hd.md` §R6), so the classic MSDF-for-glyphs use case
does not apply.

## 4. CI/CD

- **msdfgen** enters the pipeline as a pinned native binary or a
  CMake+vcpkg build step: an extra toolchain, a separate dependency resolution
  (`vcpkg install msdfgen`) and a Windows binary to pin. It is reproducible only
  if the binary and its transitive native dependencies are pinned and hashed.
- **sdfgen** enters as a `cargo` dependency (or a vendored source), pinned by
  `Cargo.lock` like the rest of `qa/tools/*`. The existing determinism posture —
  freeze + SHA-256 + `check`/`reproduce` (`docs/development/hd-art-production.md`,
  §"Gates") — applies unchanged: CI runs only the deterministic generator, never
  a neural network.

The project's remaster guardrail 7 is "the encoder is deterministic (pin basisu +
one machine + hash)". A `cargo`-pinned Rust generator extends that guardrail
naturally; a second C++/vcpkg toolchain does not.

## 5. Recommendation

**Use sdfgen (Rust, monochrome SDF) for v1**, vendored and pinned in `qa/tools/`
with the same freeze + SHA-256 + `check`/`reproduce` gates as the `art-bank`
pipeline. MSDF (msdfgen) is rejected for v1 because its vector-first input does
not fit raster pixel art, its multi-channel corner preservation is not needed for
90° pixel steps, and its CMake/vcpkg toolchain conflicts with the pure-Rust
deterministic pipeline.

If sdfgen's low maintenance becomes a blocker, the fallback is a small in-repo
Rust distance transform (a two-pass 8SSEDT/Felzenszwalb–Huttenlocher pass over the
coverage mask) in `qa/tools/`, not msdfgen: the algorithm is a few dozen lines,
fully deterministic, and testable against golden SDF vectors. MSDF is revisited
only if a future requirement adds vector glyphs or curved vector art — which the
current remaster plan excludes.
