# sdfgen — module map

> Convention: [`conventions.md` §2.7](../../../docs/conventions.md). Every
> non-test module under `src/` is listed below with its path, module path and
> one line of purpose; the test modules are listed separately. A new module or
> a change of a module's responsibility updates this file in the same commit.

`src/lib.rs` is the library root (`crate` for the `sdfgen` library) and
`src/main.rs` is the root of the `sdfgen` binary (`crate` for the binary);
both are listed as `crate`.

## Modules

| File | Module | Purpose |
|---|---|---|
| `src/check.rs` | `crate::check` | The `check` gates: freeze list, re-derive vs manifest, transport round-trip, tag inventory; report and bank comparison. |
| `src/encode.rs` | `crate::encode` | PNG coverage codec and the R8 UNORM KTX2 + Zstandard transport (encode, decode, SHA-256). |
| `src/field.rs` | `crate::field` | Two-pass 8SSEDT (Felzenszwalb–Huttenlocher) signed-distance transform, `f64`, spread 8, `round_ties_even`. |
| `src/freeze.rs` | `crate::freeze` | `meta/sdf-sources.sha256`: freeze-list writer and reader. |
| `src/generate.rs` | `crate::generate` | `generate`: coverage PNGs → field bank + `sdf-manifest.json`, stale-file cleanup, `--verify`. |
| `src/golden.rs` | `crate::golden` | `golden`: render the committed SDF golden frames (integer-zoom hard A/B, fractional smooth A/B), check invariants and compare/update `qa/golden/sdf`. |
| `src/lib.rs` | `crate` | `sdfgen` library root: tags, class-A inventory, checkout layout and root discovery. |
| `src/main.rs` | `crate` | CLI of the build-time SDF generator (the binary root). |
| `src/manifest.rs` | `crate::manifest` | `sdf-manifest.json` schema, encoder identity, payload derivation and source/bank inventories. |
| `src/reproduce.rs` | `crate::reproduce` | `reproduce`: re-derive the whole bank into a scratch directory and compare every file. |
| `src/sample.rs` | `crate::sample` | `sample`: the class-A `SC_UNITS`/`D_*` frame ranges from `MAX.RES` → coverage masks in `game-assets/hd/sdf-sources` + `sdf-recipe.json`. |
| `src/stage.rs` | `crate::stage` | `stage`: copy the field bank into the runtime remaster root and merge the `sdf_sprite_*` entries into `remaster-manifest.json`. |

## Tests

The unit tests live in `#[cfg(test)]` modules of `src/field.rs`, `src/encode.rs`,
`src/manifest.rs`, `src/freeze.rs`, `src/stage.rs` and `src/lib.rs`. The golden
determinism test of the committed bank is `tests/reproduce.rs`; it re-derives
the fixed class-A frames and compares them with the manifest and the bank files.
`tests/sdf_golden.rs` checks the committed coverage golden frames and the
integer/fractional invariants; `tests/sdf_stage.rs` stages the bank into a
temporary root and resolves the field through the runtime loader.
