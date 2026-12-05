# art-bank — module map

> Convention: [`conventions.md` §2.7](../../../docs/conventions.md). Every
> non-test module under `src/` is listed below with its path, module path and
> one line of purpose; the test modules are listed separately. A new module or
> a change of a module's responsibility updates this file in the same commit.

A module that was split under HR-2.2 keeps its path: the parent module declares
the child modules and re-exports the moved public items, so
`crate::<module>::<item>` did not change. The source of truth for the split
policy is [`hard-requirements.md` §2 and §8](../../../docs/development/hard-requirements.md).

`src/lib.rs` is the library root (`crate` for the `art-bank` library) and
`src/main.rs` is the root of the `art-bank` binary (`crate` for the binary); both
are listed as `crate`. The children of the binary root live in `src/main/` and
are declared through `#[path = "main/<child>.rs"]`, because a crate root
resolves a plain `mod` against `src/`.

## Modules

| File | Module | Purpose |
|---|---|---|
| `src/background.rs` | `crate::background` | Opaque background of the external-AI sprite preview. |
| `src/bank.rs` | `crate::bank` | Bank directory layout, asset classes and manifest tags. |
| `src/check/gates.rs` | `crate::check::gates` | Provenance gates: the interface recipe, the manifest gaps, the quantizer palette and the freeze list. |
| `src/check/sink.rs` | `crate::check::sink` | The check sink: gate A and gate B of one asset and the per-scale accounting. |
| `src/check/tags.rs` | `crate::check::tags` | Terrain tag helpers: the planet and the tile id read back from a tag. |
| `src/check.rs` | `crate::check` | The `check` driver: the source and transport gates, the accounting and the gate verdicts. |
| `src/chrome.rs` | `crate::chrome` | Window chrome and interface pictures (`remaster-hd.md` §R5). |
| `src/data.rs` | `crate::data` | Access to the original game data the identity bank is derived from. |
| `src/encode.rs` | `crate::encode` | The `encode` driver: bank → `.ktx2` + `remaster-manifest.json`. |
| `src/extract/freeze.rs` | `crate::extract::freeze` | The freeze list: accepting the sources on disk and reading them back. |
| `src/extract/recipe.rs` | `crate::extract::recipe` | `meta/recipe.json`: the production recipe schema and its reader. |
| `src/extract/reproduce.rs` | `crate::extract::reproduce` | The reproducibility replay of a fresh extraction against the freeze list. |
| `src/extract/sink.rs` | `crate::extract::sink` | The bank sink: writing the extracted assets as PNGs and recording their hashes. |
| `src/extract.rs` | `crate::extract` | The `extract` driver: writes the bank sources, the freeze list and the recipe. |
| `src/fonts.rs` | `crate::fonts` | Raster font atlases (`remaster-hd.md` §R6). |
| `src/hybrid.rs` | `crate::hybrid` | Hybrid interface pipeline: large pictures from the external AI, small ones from xBRZ. |
| `src/lib.rs` | `crate` | `art-bank` — the HD art bank library root (Phases 0–5 of the art production plan). |
| `src/main/args.rs` | `crate::args (binary)` | CLI option parsing: single values, repeated patterns and the scale list. |
| `src/main/commands.rs` | `crate::commands (binary)` | The subcommand handlers: option parsing, the driver call and the report. |
| `src/main/print_check.rs` | `crate::print_check (binary)` | The report of `check`: the per-class table, the accounting and the gate verdicts. |
| `src/main/print_preview.rs` | `crate::print_preview (binary)` | The reports of the preview, quantize, render and portrait commands. |
| `src/main/print_sources.rs` | `crate::print_sources (binary)` | The reports of `extract` (the bank sources) and `freeze` (accepting them on disk). |
| `src/main/print_stability.rs` | `crate::print_stability (binary)` | The report of `stability`: the per-resource drift tables and the adjacent-pair list. |
| `src/main.rs` | `crate` | CLI of the art-bank tool (the binary root; the library is `art_bank`). |
| `src/png.rs` | `crate::png` | PNG input/output and the nearest-neighbour upscale every identity asset uses. |
| `src/portraits.rs` | `crate::portraits` | The unit-portrait catalog: a separate export the owner remasters by hand. |
| `src/quantize.rs` | `crate::quantize` | `preview` and `quantize`: the external-AI half of Phase 1. |
| `src/render.rs` | `crate::render` | `render`: RGBA preview of the bank's index maps. |
| `src/scale/algorithm.rs` | `crate::scale::algorithm` | The deterministic algorithmic scalers (EPX, ScaleFX, HQx) and their index-map pipeline. |
| `src/scale/quantize.rs` | `crate::scale::quantize` | The index domain: the RGBA preview, the xBRZ pass and the nearest-index quantizer. |
| `src/scale.rs` | `crate::scale` | Index-domain scaling and quantization (Phase 1 of the art production plan). |
| `src/sheets.rs` | `crate::sheets` | Context sheets for an external AI upscaler (Phase 2). |
| `src/sprites.rs` | `crate::sprites` | Unit sprites and shadows: the index-domain HD transport (`remaster-hd.md` §R4). |
| `src/stability.rs` | `crate::stability` | Frame-to-frame palette stability: the flicker gate of an AI-quantized sprite. |
| `src/tile_scale/pipeline.rs` | `crate::tile_scale::pipeline` | The deterministic tile pipeline: quantization, scaling modes and context sheets. |
| `src/tile_scale/seams.rs` | `crate::tile_scale::seams` | The seam metric: adjacent tile pairs, boundary comparison and the report. |
| `src/tile_scale.rs` | `crate::tile_scale` | Terrain-tile scaling, map-palette quantization, context sheets and the seam metric (Phase 2). |
| `src/tiles.rs` | `crate::tiles` | Terrain tiles: one pre-baked RGBA picture per unique `(world, tile_id)` pair. |
| `src/ui.rs` | `crate::ui` | External-AI experiment on the interface pictures (`remaster-hd.md` §R5). |

## Tests

Unit tests live in `src/` next to the code and are included with
`#[cfg(test)] #[path = "<name>_tests.rs"] mod tests;` — the `*_tests.rs` files
do not count toward HR-2.2 and get no row above:
`src/background_tests.rs`, `src/bank_tests.rs`, `src/check_tests.rs`,
`src/chrome_tests.rs`, `src/data_tests.rs`, `src/encode_tests.rs`,
`src/extract_tests.rs`, `src/fonts_tests.rs`, `src/hybrid_tests.rs`,
`src/png_tests.rs`, `src/portraits_tests.rs`, `src/quantize_tests.rs`,
`src/render_tests.rs`, `src/scale_tests.rs`, `src/sheets_tests.rs`,
`src/sprites_tests.rs`, `src/stability_tests.rs`, `src/tile_scale_tests.rs`,
`src/tiles_tests.rs`, `src/ui_tests.rs`.

Integration tests (the public API and the licensed data) live in `tests/`:
`tests/full_bank.rs`, `tests/reproduce.rs`, `tests/transport.rs`.
