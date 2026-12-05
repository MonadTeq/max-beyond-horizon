# max-resources-viewer — module map

> Convention: [`conventions.md` §2.7](../../../docs/conventions.md). Every
> non-test module under `src/` is listed below with its path, module path and
> one line of purpose; the test modules are listed separately. A new module or
> a change of a module's responsibility updates this file in the same commit.

A module that was split under HR-2.2 keeps its public path: the parent module
declares the child modules and re-exports the moved public items, so
`crate::<module>::<item>` did not change. The source of truth for the split
policy is [`hard-requirements.md` §2 and §8](../../../docs/development/hard-requirements.md).

`src/lib.rs` is the library root (`crate` for the `max-resources-viewer`
library) and `src/main.rs` is the root of the binary (`crate` for the binary);
both are listed as `crate`. `src/dialog.rs` is a module of the binary only
(it is declared in `src/main.rs`).

## Modules

| File | Module | Purpose |
|---|---|---|
| `src/app.rs` | `crate::app` | SDL3 host of the editor: window, input and frame presentation. |
| `src/dialog.rs` | `crate::dialog` | The native `MAX.RES` selection dialog through SDL3. |
| `src/export.rs` | `crate::export` | Batch export of `MAX.RES` images to PNG plus `manifest.csv` and the report. |
| `src/lib.rs` | `crate` | `max-resources-viewer` — the resource classifier, rasterization and PNG export library. |
| `src/main.rs` | `crate` | `max-resources-viewer` CLI: `export`, `report` and the editor window. |
| `src/model/classify.rs` | `crate::model::classify` | Record probe: which decoder fits a `MAX.RES` record, its frames and its category. |
| `src/model/taxonomy.rs` | `crate::model::taxonomy` | Tag taxonomy: the unit/effect/misc sets, widget state pairs, non-image kinds and statistics. |
| `src/model.rs` | `crate::model` | Classification of `MAX.RES` records: kind, category, metadata and non-images. |
| `src/png/compress.rs` | `crate::png::compress` | Fixed-Huffman deflate and the stored/fixed-Huffman inflate of the zlib stream. |
| `src/png/decode.rs` | `crate::png::decode` | PNG decoding with the row filters, the file wrappers and the frame comparison. |
| `src/png/encode.rs` | `crate::png::encode` | PNG encoding: chunks, color types and palette indices. |
| `src/png.rs` | `crate::png` | PNG codec of the viewer: no external dependencies (std only). |
| `src/render.rs` | `crate::render` | Rasterization of resources into RGBA: palette, transparency and frame strips. |
| `src/startup.rs` | `crate::startup` | Finding `MAX.RES`/`COLOR.PAL` at UI startup and picking the file in the dialog. |
| `src/ui/draw.rs` | `crate::ui::draw` | Frame composition: the header, the list, the metadata block and the scrollbar. |
| `src/ui/preview.rs` | `crate::ui::preview` | Preview raster of the selected record: scaling, panning and the frame border. |
| `src/ui.rs` | `crate::ui` | The editor's pure layer: selection/filter/zoom state and frame drawing. |

## Tests

Unit tests live inline in `src/` next to the code (`#[cfg(test)] mod tests`:
`src/model.rs`, `src/png.rs`, `src/render.rs`, `src/startup.rs`, `src/ui.rs`)
and do not count toward HR-2.2, so they get no row above.

`tests/real_res.rs` — the integration pass over the real `MAX.RES`: the 1828
classified entries, the known tags, the non-image kinds and the idempotent
export. Integration tests are exempt from HR-2.2 and get no row above.
