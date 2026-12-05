# max-resources-exporter — module map

> Convention: [`conventions.md` §2.7](../../../docs/conventions.md). Every
> non-test module under `src/` is listed below with its path, module path and
> one line of purpose; the test modules are listed separately. A new module or
> a change of a module's responsibility updates this file in the same commit.

A module that was split under HR-2.2 keeps its public path: the parent module
declares the child modules and re-exports the moved public items, so
`crate::<module>::<item>` did not change. The source of truth for the split
policy is [`hard-requirements.md` §2 and §8](../../../docs/development/hard-requirements.md).

`src/lib.rs` is the library root (`crate` for the `max-resources-exporter`
library) and `src/main.rs` is the root of the binary (`crate` for the binary);
both are listed as `crate`.

## Modules

| File | Module | Purpose |
|---|---|---|
| `src/export/animations.rs` | `crate::export::animations` | FLC animation export: PNG frames, the GIF89a stream and a copy of the source `.FLC`. |
| `src/export/files.rs` | `crate::export::files` | Writing and syncing the per-type directory: stale files, retries and the class-root cleanup. |
| `src/export/reports.rs` | `crate::export::reports` | `manifest.csv`, the class `README.md` and the stdout summary. |
| `src/export/units.rs` | `crate::export::units` | Export of one unit type: the frame ranges, the sprites, the shadow, the portrait and the JSON. |
| `src/export.rs` | `crate::export` | Walks all 93 unit types and writes the `units/<TAG>/` and `effects/<TAG>/` directories. |
| `src/gif.rs` | `crate::gif` | A minimal GIF89a encoder (LZW, per-frame local palettes). |
| `src/lib.rs` | `crate` | `max-resources-exporter` — the per-unit-type export library: the type walk, the codecs and the reports. |
| `src/main.rs` | `crate` | `max-resources-exporter` CLI: the paths, the `--only` filter and the summary output. |
| `src/names.rs` | `crate::names` | English unit names by `UnitType` index. |
| `src/png/compress.rs` | `crate::png::compress` | Fixed-Huffman deflate and the stored/fixed-Huffman inflate of the zlib stream. |
| `src/png/decode.rs` | `crate::png::decode` | PNG decoding with the row filters, the file wrappers and the frame comparison. |
| `src/png/encode.rs` | `crate::png::encode` | PNG encoding: chunks, color types and palette indices. |
| `src/png.rs` | `crate::png` | PNG codec of the export: no external dependencies (std only). |
| `src/render.rs` | `crate::render` | Rasterization of resources into RGBA: palettes, transparency and frame strips. |
| `src/units.rs` | `crate::units` | The "unit type → resources" mapping: `cargo_unit_data.json` plus the check against `SC_UNITS`. |

## Tests

Unit tests live inline in `src/` next to the code (`#[cfg(test)] mod tests`:
`src/gif.rs`, `src/png.rs`, `src/render.rs`, `src/units.rs`) and do not count
toward HR-2.2, so they get no row above.

`tests/export.rs` — the integration export over the real `MAX.RES`: the 93 type
directories, the frame counts, `sprite.json` against `D_*` and the byte-identical
repeated run. Integration tests are exempt from HR-2.2 and get no row above.
