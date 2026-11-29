//! Phase 0/1 of the HD art production plan
//! (`max-brh-docs/development/hd-art-production.md`): the art-bank tool.
//!
//! The tool owns the **bank** — one lossless source per remaster tag — and the
//! steps around it:
//!
//! ```text
//! extract   MAX.RES / .WRL / GNW fonts ──xBRZ+quantize / nearest ×S──▶ sources_x<S>/*.png
//! preview   unit frames ──identity palette──▶                         target/ai-preview
//! quantize  AI picture ──source index set + nearest coverage──▶       target/art-bank-quantized
//! freeze    the PNGs on disk ──SHA-256──▶                             meta/sources.sha256
//! encode    the bank ──remaster-encode (ktx-rs)──▶                    target/remaster/*.ktx2 + manifest
//! check     the bank + the .ktx2 ──decode──▶                          gates Г0–Г2 + HdStats accounting
//! ```
//!
//! Phase 1 replaces the nearest placeholders of the unit body frames with xBRZ:
//! the frame is expanded through the palette into a preview, xBRZ upscales it, and
//! the result is quantized back to the source frame's own index set
//! ([`scale`]). Pictures, shadows and fonts remain the exact nearest upscale. A
//! human artist — or the owner's AI experiment — replaces file after file; the
//! pipeline, the manifest and the gates never change, and the frozen
//! `meta/sources.sha256` records exactly what is in the bank.
//!
//! Class → transport, as the R3–R6 contract of `remaster-hd.md` defines it:
//!
//! | class | payload | transport |
//! |---|---|---|
//! | `terrain_tile_*` | RGBA, map palette baked | ETC1S |
//! | `unit_sprite_*` (×2/×4) | index map: `R` = palette index, `A` = coverage | RGBA8 + zstd (lossless) |
//! | `unit_shadow_*` | mask: `R` = darkening level, `A` = 255 | UASTC |
//! | `chrome_*` | RGBA, window palette baked, `A = 0` cut-outs | ETC1S |
//! | `ui_*` | RGBA box prototypes from `max_render::ui` | ETC1S |
//! | `font_*` | coverage atlas: `A` = ink | UASTC |
//!
//! The bank is a *separate Cargo project* (its own `Cargo.lock`), like
//! `remaster-encode`: it never enters the `max-brh` workspace and contains no game
//! code. It reads `max-original/` through the client's decoders
//! (`max_assets`/`max_render`/`max_app`) and writes only into
//! `max-brh-assets/hd/` (committed) and `target/` (ignored).

pub mod bank;
pub mod check;
pub mod chrome;
pub mod data;
pub mod encode;
pub mod extract;
pub mod fonts;
pub mod png;
pub mod quantize;
pub mod scale;
pub mod sprites;
pub mod tiles;

pub use crate::bank::{ArtBank, Asset, AssetClass, AssetSink};
pub use crate::check::{CheckSummary, ClassCheck, ScaleCheck};
pub use crate::encode::EncodeSummary;
pub use crate::extract::{ClassTotals, ExtractSummary, ReproduceSummary, ScaleSummary};
