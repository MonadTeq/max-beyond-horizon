# max_assets — module map

> Convention: [`conventions.md` §2.7](../../../docs/conventions.md). Every
> non-test module under `src/` is listed below with its path, module path and
> one line of purpose; the test modules are listed separately. A new module or
> a change of a module's responsibility updates this file in the same commit.

A module that was split under HR-2.2 keeps its public path: the parent module
declares the child modules and re-exports the moved public items, so
`crate::<module>::<item>` did not change. The source of truth for the split
policy is [`hard-requirements.md` §2 and §8](../../../docs/development/hard-requirements.md).

`src/lib.rs` is the library root (`crate` for the `max_assets` library) and is
listed as `crate`.

## Modules

| File | Module | Purpose |
|---|---|---|
| `src/cursor.rs` | `crate::cursor` | Mouse cursors — `Cursor_Descriptor` from `MAX.RES` (`Cursor_Init`). |
| `src/flic/decode.rs` | `crate::flic::decode` | Frame and chunk decoding: the canvas, the palette/delta/byte-run chunks and the player. |
| `src/flic/parse.rs` | `crate::flic::parse` | The FLIC header, the bounds-checked reader and the frame index of a file. |
| `src/flic.rs` | `crate::flic` | FLC/FLI — Autodesk FLIC animations (`*.FLC` next to `MAX.RES`). |
| `src/image.rs` | `crate::image` | Interface images from `MAX.RES`: `ImageSimpleHeader` and `ImageBigHeader`. |
| `src/interface.rs` | `crate::interface` | Every interface picture the game draws as chrome, as one `UiImage` table. |
| `src/inventory/builder.rs` | `crate::inventory::builder` | The inventory builder: required files, references, missions and the music allowlist. |
| `src/inventory/scan.rs` | `crate::inventory::scan` | Data-directory scanning, archive file references and the SHA-256 digests. |
| `src/inventory.rs` | `crate::inventory` | Distribution file inventory — the exact `data-inventory.json` manifest. |
| `src/lib.rs` | `crate` | `max_assets` — reading the resources of the original game. |
| `src/markers.rs` | `crate::markers` | Resource markers on the map — `RAWMSK*`/`FUELMK*`/`GOLDMK*` and their small variants. |
| `src/mission.rs` | `crate::mission` | Mission descriptors (`PATCHES.RES` `SC_*`), the mission registry and mission-file resolution. |
| `src/mve/audio.rs` | `crate::mve::audio` | The audio track: format and chunks, the delta table and the PCM16 decoding. |
| `src/mve/block.rs` | `crate::mve::block` | The block codec: the frame dispatchers, the block codes and the block cursor. |
| `src/mve/container.rs` | `crate::mve::container` | The `Mve` container: the record/opcode stream and the decoder constructors. |
| `src/mve/decode.rs` | `crate::mve::decode` | `MveDecoder` playback: the frame API, event dispatch and the palette. |
| `src/mve/format.rs` | `crate::mve::format` | Container format: errors, file metadata and the frame-header helpers. |
| `src/mve/pattern.rs` | `crate::mve::pattern` | The `nfPkDecomp` pattern branches (block codes 0x7…0xA), their LUTs and fills. |
| `src/mve/pixels.rs` | `crate::mve::pixels` | Pixel primitives: block offsets, motion vectors, block copies and the 0xA writer. |
| `src/mve.rs` | `crate::mve` | Interplay MVE video decoder (`INTROFLC` → `maxint.mve`). |
| `src/remaster.rs` | `crate::remaster` | HD remaster assets: `remaster-manifest.json` and the KTX2/Basis transcoding. |
| `src/res.rs` | `crate::res` | RES / `PATCHES.RES` — the M.A.X. resource archives (header, index, records). |
| `src/sprite/decode.rs` | `crate::sprite::decode` | The sprite/shadow decoder: frame headers, the row table and the row runs. |
| `src/sprite/frame.rs` | `crate::sprite::frame` | The sprite/shadow data model: runs, rows, frames, sheets and the unit frame info. |
| `src/sprite.rs` | `crate::sprite` | Multi-frame sprites (`COMMTWR`…`WALDO`) and shadows (`S_*`) of `MAX.RES`. |
| `src/wav.rs` | `crate::wav` | RIFF/WAVE sounds of M.A.X. (`*.SPW`), the PCM16 decoder and the lazy source. |
| `src/wrl.rs` | `crate::wrl` | WRL (World) — planet maps: minimap, tile ids, tiles, palette and the pass table. |

## Tests

Unit tests live in `src/` next to the code and are included with
`#[cfg(test)] #[path = "<name>_tests.rs"] mod tests;` — the `*_tests.rs` files
do not count toward HR-2.2 and get no row above:

`src/cursor_tests.rs`, `src/flic_tests.rs`, `src/image_tests.rs`,
`src/interface_tests.rs`, `src/inventory_tests.rs`, `src/lib_tests.rs`,
`src/markers_tests.rs`, `src/mission_tests.rs`, `src/mve_tests.rs`,
`src/remaster_tests.rs`, `src/res_tests.rs`, `src/sprite_tests.rs`,
`src/wav_tests.rs`, `src/wrl_tests.rs`.

Integration tests live in `tests/` and go only through the public API:
`tests/asset_inventory.rs` (the manifest against the retail data set),
`tests/flic_assets.rs` (the 71 `flc-ref` records of `MAX.RES`), `tests/flic_vectors.rs`
(the decoder against the C++ reference vectors), `tests/mission_registry.rs`
(the `SC_*` descriptors with the `insta` inventory snapshot),
`tests/remaster.rs` (the HD remaster loader), `tests/res_wrl.rs` (the RES and
WRL fixtures) and `tests/sprite_res.rs` (reference sprite bodies). The fixtures
and snapshots they read live in `tests/data/`, `tests/snapshots/` and
`tests/support/`.
