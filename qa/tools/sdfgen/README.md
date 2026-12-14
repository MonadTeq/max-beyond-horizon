# sdfgen — the build-time SDF generator (G1)

The generator of `docs/graphics/sdf-pipeline-design.md` §1: class-A sprite
coverage → a signed-distance field → R8 UNORM KTX2 + Zstandard. A standalone
Cargo project with its own `Cargo.lock`, outside `game-client`, like
`art-bank` and `remaster-encode`.

## Defaults (overridable)

| Item | Default | Override |
|---|---|---|
| Field emission (D5) | one field per frame at `x1`, tag `sdf_sprite_<RES>_<FRAME:03>_x1`; no `x2`/`x4` duplicates | tag grammar keeps the `<S>` slot reserved for a future per-scale field |
| Frozen coverage sources | `game-assets/hd/sdf-sources/*.png` (255 = covered, 0 = transparent) | `sample --out DIR`, `generate --sources DIR` |
| Field bank | `game-assets/hd/sdf/*.ktx2` + `sdf-manifest.json` | `generate --out DIR`, `reproduce --out DIR` |
| Metadata | `game-assets/hd/meta/sdf-sources.sha256`, `sdf-recipe.json` | `--root DIR` selects the checkout |
| Runtime staging | `target/remaster/*.ktx2` + the `sdf_sprite_*` entries merged into its `remaster-manifest.json` | `stage --bank DIR --remaster DIR` |
| SDF golden frames | `qa/golden/sdf/*.png` (×1/×2/×3/×4 hard A/B + fractional ×2.5 smooth A/B) | `golden --update` |
| Algorithm | two-pass 8SSEDT (Felzenszwalb–Huttenlocher), single-threaded, `f64`, spread 8 px, `inside > 0`, `round_ties_even` | constants in `src/field.rs` |
| Transport | R8 UNORM KTX2, Zstandard level 19, lossless | constants in `src/encode.rs` |
| Class-A inventory | the 80 body-resource `UnitType`s of `sdf-sprite-classification.md` §3 and the hull/turret/firing/connector frame ranges of the client's own `SC_UNITS`/`D_*` table (1354 frames: 805 hull + 118 turret + 224 firing + 188 connector + 19 ground-cover; extra unreferenced frames are excluded) | `is_class_a` in `src/lib.rs`, `frame_range` in `src/sample.rs` |

## Commands

```sh
cd qa/tools/sdfgen

# 1. Local/dev: decode the class-A masks from the licensed MAX.RES and write
#    game-assets/hd/sdf-sources/*.png + meta/sdf-recipe.json.
cargo run --release -- sample

# 2. Freeze the PNGs on disk (accepts a hand edit without re-running sample).
cargo run --release -- freeze

# 3. Derive the whole field bank with the in-process determinism re-encode.
cargo run --release -- generate --verify

# 4. The gates: freeze + re-derive + transport + inventory; non-zero on failure.
cargo run --release -- check

# 5. Re-derive into target/sdfgen-reproduce and compare every file byte-for-byte.
cargo run --release -- reproduce

# 6. Check the committed SDF golden frames (integer zoom A/B, fractional smooth).
#    `--update` rewrites qa/golden/sdf from the committed sources and bank.
cargo run --release -- golden
cargo run --release -- golden --update

# 7. Stage the field bank into the runtime remaster root and merge the
#    sdf_sprite_* tags into its single remaster-manifest.json.
cargo run --release -- stage

# 8. Unit and golden tests (field, encode, stage merge, golden, reproduce).
cargo test --release
```

`sample` is the only command that needs `origins/max-original/MAX.RES`. `check`,
`reproduce` and `golden` read only the committed coverage PNGs and fields, so CI
runs them without the licensed data. The runtime companion is
[`docs/graphics/sdf-pipeline.md`](../../../docs/graphics/sdf-pipeline.md).

## Determinism contract

* `Cargo.lock` is committed; `ktx-rs = 4.4.4` is pinned exactly.
* The distance transform is single-threaded `f64`; the quantization is
  `round_ties_even`, so a `.5` boundary has one answer on every platform.
* The PNG encoder writes no timestamps, the manifest is a `BTreeMap`
  (`serde_json` pretty + trailing newline), and the zstd transport uses one
  thread at a fixed level.
* `generate --verify` encodes every field twice in-process and fails on any byte
  difference; `check` re-derives every field and compares the SHA-256 against
  the manifest; `reproduce` compares the fresh bank with the committed bank
  file by file.

## Layout

```text
game-assets/hd/sdf-sources/     # frozen 8-bit grayscale coverage PNGs
game-assets/hd/sdf/             # generated R8 UNORM KTX2 fields + sdf-manifest.json
game-assets/hd/meta/
  sdf-recipe.json               # spread, resolution, algorithm, tool versions
  sdf-sources.sha256            # freeze list of every coverage PNG
qa/golden/sdf/                  # committed golden frames (SDF vs ordinary, ×1..×4 + ×2.5)
target/remaster/                # runtime root (generated, gitignored): fields + merged manifest
```

The shadow/darkening masks, class-B effects and class-C UI are out of scope
(`sdf-sprite-classification.md`). A missing field is a per-asset fallback at
runtime (G3); this tool never touches the oracles.
