//! Phase 0/1/2 of the HD art production plan
//! (`docs/development/hd-art-production.md`): the art-bank tool.
//!
//! The tool owns the **bank** — one lossless source per remaster tag — and the
//! steps around it:
//!
//! ```text
//! extract   MAX.RES / .WRL / GNW fonts ──xBRZ+palette+seam lock / nearest──▶ sources_x<S>/*.png
//! preview   unit frames ──identity palette + opaque magenta fill──▶   target/ai-preview
//! preview-ui  536 interface pictures ──identity RGBA + magenta fill──▶ target/ai-ui
//! preview-tiles  unique tiles ──singles + 3x3 context sheets──▶       target/ai-tiles
//! portraits  P_* portraits + FLC frames ──window palette, identity──▶  max-brh-assets/hd/portraits
//! quantize  AI picture ──source index set + nearest coverage──▶       target/art-bank-quantized
//! quantize-ui  AI UI picture ──own palette + original mask──▶          target/art-bank-ui-quantized
//! quantize-tiles  AI sheet ──centre cut + map palette + seam lock──▶  target/art-bank-quantized-tiles
//! render    the bank index maps ──identity palette, full brightness──▶ <out>/<tag>.png
//! stability AI-quantized sprite ──adjacent-frame histogram TV vs identity──▶ report / gate
//! seams     all adjacent tile pairs ──outer 1-2 px──▶                report / gate
//! freeze    the PNGs on disk ──SHA-256──▶                             meta/sources.sha256
//! encode    the bank ──remaster-encode (ktx-rs)──▶                    target/remaster/*.ktx2 + manifest
//! check     the bank + the .ktx2 ──decode──▶                          gates G0–G3 + HdStats accounting
//! ```
//!
//! Phase 1 tried xBRZ on the unit body frames, Phase 3 rolled it back, and
//! **Phase 4 (owner decision after the scaler sweep) makes xBRZ 1.8 the accepted
//! unit-sprite pipeline again**: the frame is previewed through the palette,
//! upscaled by [`scale`] and quantized back to the source frame's own index set
//! with the exact nearest coverage. `--sprite-mode identity` keeps the exact
//! nearest reference. Phase 2 does the same as Phase 3 for the terrain tiles in
//! the **picture** domain: xBRZ upscales the pre-baked RGBA tile (or a `3 × 3`
//! context sheet for the external-AI path), the result is quantized to the **map
//! palette** of that `.WRL`, and the outer 1–2 px seam band is locked to the
//! source edge ([`tile_scale`]). Phase 3 also turns **every** `MAX.RES` interface
//! picture — the 536 buttons/fields/lists (`SimpleImage`) and menu backgrounds
//! (`BigImage`) — into an xBRZ ×2/×4 source quantized to the picture's **own**
//! palette with the exact nearest coverage ([`chrome`]). Shadows, `ui_*`
//! prototypes and fonts remain the exact nearest upscale. `seams` (in
//! [`tile_scale`]) and [`sheets`] are the Phase 2 additions: the seam metric over
//! all adjacent pairs of the 24 maps and the context-sheet export/acceptance for
//! an external AI.
//!
//! **Phase 5 (owner decision 2026-12-01) makes the interface class hybrid**
//! ([`hybrid`]): the large pictures (every `BigImage` + every `SimpleImage` of at
//! least 6400 px², 81 in total) take the accepted external-AI ×4 render (own
//! palette, exact nearest coverage) with the ×2 source decimated 2:1 by nearest,
//! while the 455 small pictures keep the xBRZ pipeline. `--ui-mode hybrid` selects
//! it; the mode is recorded in `meta/recipe.json` and `check`/`reproduce ×4`
//! replay the same assembly.
//!
//! Two more commands are **outside** the bank: [`portraits`] exports the identity
//! portrait catalog (`P_*` + FLC frames) the owner remasters by hand, and [`ui`]
//! is the external-AI experiment on the interface pictures (`preview-ui` →
//! external upscaler → `quantize-ui`), which produces the artifact [`hybrid`]
//! consumes but never touches the frozen sources itself.
//!
//! Class → transport, as the R3–R6 contract of `remaster-hd.md` defines it:
//!
//! | class | payload | transport |
//! |---|---|---|
//! | `terrain_tile_*` | RGBA, map palette baked, xBRZ + palette + seam lock | ETC1S |
//! | `unit_sprite_*` (×2/×4) | index map: `R` = palette index, `A` = coverage, xBRZ + index quantization | RGBA8 + zstd (lossless) |
//! | `unit_shadow_*` | mask: `R` = darkening level, `A` = 255 | UASTC |
//! | `chrome_*` | RGBA, own palette baked, `A = 0` cut-outs; xBRZ for the small pictures, the accepted AI ×4 (decimated 2:1 for ×2) for the large ones | ETC1S |
//! | `ui_*` | RGBA box prototypes from `max_render::ui` | ETC1S |
//! | `font_*` | coverage atlas: `A` = ink | UASTC |
//!
//! The bank is a *separate Cargo project* (its own `Cargo.lock`), like
//! `remaster-encode`: it never enters the `game-client` workspace and contains no game
//! code. It reads `origins/max-original/` through the client's decoders
//! (`max_assets`/`max_render`/`max_app`) and writes only into
//! `max-brh-assets/hd/` (committed) and `target/` (ignored).

pub mod background;
pub mod bank;
pub mod check;
pub mod chrome;
pub mod data;
pub mod encode;
pub mod extract;
pub mod fonts;
pub mod hybrid;
pub mod png;
pub mod portraits;
pub mod quantize;
pub mod render;
pub mod scale;
pub mod sheets;
pub mod sprites;
pub mod stability;
pub mod tile_scale;
pub mod tiles;
pub mod ui;

pub use crate::bank::{ArtBank, Asset, AssetClass, AssetSink};
pub use crate::check::{CheckSummary, ClassCheck, ScaleCheck};
pub use crate::encode::EncodeSummary;
pub use crate::extract::{ClassTotals, ExtractSummary, ReproduceSummary, ScaleSummary};
