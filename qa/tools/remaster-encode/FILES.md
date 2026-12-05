# remaster-encode — module map

> Convention: [`conventions.md` §2.7](../../../docs/conventions.md). Every
> non-test module under `src/` is listed below with its path, module path and
> one line of purpose; the test modules are listed separately. A new module or
> a change of a module's responsibility updates this file in the same commit.

A module that was split under HR-2.2 keeps its path: the parent module declares
the child modules and re-exports the moved public items, so
`crate::<module>::<item>` did not change. The source of truth for the split
policy is [`hard-requirements.md` §2 and §8](../../../docs/development/hard-requirements.md).

`src/lib.rs` is the library root (`crate` for the `remaster-encode` library) and
`src/main.rs` is the root of the `remaster-encode` binary (`crate` for the
binary); both are listed as `crate`.

## Modules

| File | Module | Purpose |
|---|---|---|
| `src/encode.rs` | `crate::encode` | RGBA8 → `.ktx2` through `ktx-rs`, and the directory-level encoding driver. |
| `src/hash.rs` | `crate::hash` | SHA-256 helpers shared by the manifest and the encoder. |
| `src/lib.rs` | `crate` | Build-time `.ktx2` encoder for the HD remaster (R2 of `remaster-hd.md`). |
| `src/main.rs` | `crate` | CLI of the R2 build-time KTX2 encoder (the binary root). |
| `src/manifest.rs` | `crate::manifest` | `remaster-manifest.json`: the schema the R1 loader reads, plus the R2 build-time detail. |
| `src/sample.rs` | `crate::sample` | Lossless sample sources generated from the original game data. |
| `src/sources.rs` | `crate::sources` | Lossless source discovery: a flat directory of PNG files and raw RGBA8 dumps. |

## Tests

The crate has no `src/*_tests.rs` files: its checks live in the integration
suite `tests/remaster_pipeline.rs`, which drives the public API through the
sample sources and the encoded `.ktx2` files. The integration tests do not
count toward HR-2.2 and get no row above.
