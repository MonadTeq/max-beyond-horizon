//! Phase 0 of the HD art production plan
//! (`max-brh-docs/development/hd-art-production.md`): the art-bank tool.
//!
//! The tool owns the **identity bank** — one lossless source per remaster tag,
//! authored as the exact `×S` nearest upscale of the original game data — and the
//! three steps around it:
//!
//! ```text
//! extract   MAX.RES / .WRL / GNW fonts ──nearest ×S──▶ max-brh-assets/hd/sources_x<S>/*.png
//! encode    the bank ──remaster-encode (ktx-rs)──▶      target/remaster/*.ktx2 + manifest
//! check     the bank + the .ktx2 ──decode──▶            gates Г1/Г2 + HdStats accounting
//! ```
//!
//! Why an identity bank at all: Phase 0 costs no art time, yet it exercises the
//! **final** transport, encoder and VRAM accounting on a complete, realistic bank
//! (every map tile, all 92 unit sprites, chrome, fonts, UI). A human artist then
//! replaces file after file (Phases 1–5) — the pipeline, the manifest and the gates
//! never change, and the frozen `meta/sources.sha256` records exactly what is in
//! the bank.
//!
//! Class → transport, as the R3–R6 contract of `remaster-hd.md` defines it:
//!
//! | class | payload | primary codec |
//! |---|---|---|
//! | `terrain_tile_*` | RGBA, map palette baked | ETC1S |
//! | `unit_sprite_*` | index map: `R` = palette index, `A` = coverage | UASTC |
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
pub mod sprites;
pub mod tiles;

pub use crate::bank::{ArtBank, Asset, AssetClass, AssetSink};
pub use crate::check::{CheckSummary, ClassCheck, ScaleCheck};
pub use crate::encode::EncodeSummary;
pub use crate::extract::{ClassTotals, ExtractSummary, ReproduceSummary, ScaleSummary};
