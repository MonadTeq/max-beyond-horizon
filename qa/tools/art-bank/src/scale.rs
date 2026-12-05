//! Index-domain scaling and quantization (Phase 1 of
//! `docs/development/hd-art-production.md`).
//!
//! A unit sprite is not a picture: `R` is a palette index and `A` is coverage.
//! Upscaling it therefore cannot be a plain image resize:
//!
//! * **xBRZ** runs on a **preview** — every index expanded through the palette
//!   (identity LUT, full brightness) into an ordinary RGBA picture. xBRZ is an
//!   edge-directed algorithm: it preserves the block structure of pixel art, and
//!   its blend ratios are derived from the *existing* preview colours.
//! * The preview is mapped back to an index with **nearest-neighbour
//!   quantization over the source frame's own index set** (the plan's §3). xBRZ
//!   blends corner pixels, so a naive `R` channel upscale would invent indices;
//!   the quantizer is what makes gate G2 ("indices ⊆ source") hold by
//!   construction. The tie-break is deterministic: on equal RGB distance the
//!   candidate of the **same palette class as the texel's source anchor**
//!   (animated cycle slot or static slot) wins, and inside a class the smaller
//!   palette index. `FRAMEPIC` carries exact colour duplicates between body
//!   slots and the animated ranges (`19`/`23`/`25` and `207` are all
//!   `(12,12,12)`), so a plain smaller-index tie-break moved the whole factory
//!   body into the smoke cycles and the powered building "glowed" in HD
//!   (`analysis/glow-clan-landing.md` §1).
//! * **Coverage** (`A`) is not taken from xBRZ at all: it is the exact
//!   `×S` nearest upscale of the original frame's coverage (the plan's "силуэт без
//!   дрейфа"). Alpha blending at an edge cannot move the silhouette.
//!
//! The same quantizer serves an **external AI picture** (`art-bank quantize`):
//! Real-ESRGAN or any other non-deterministic upscaler may produce the RGBA
//! preview, but the bank only ever accepts indices of the source frame and the
//! original silhouette. Error diffusion is off by default; it is an explicit
//! option for an experiment, and it still cannot leave the index set.
//!
//! # Algorithmic (non-AI) scalers
//!
//! The owner rejected the trained-network upscalers (soft edges, invented
//! shading), so the tool also offers the classic deterministic pixel-art
//! algorithms behind `--sprite-mode`:
//!
//! * [`AlgorithmScaler::Epx`] — EPX / Scale2x (the 2× corner rule, also known as
//!   AdvMAME2x). ×4 is two passes of the same rule over the ×2 result, i.e. the
//!   published "Scale4x" composition.
//! * [`AlgorithmScaler::ScaleFx`] — the ScaleFX-family corner chamfer: the same
//!   corner rule applied over a triangular chamfer of the `S × S` output block
//!   instead of a single texel, so a diagonal edge is cut at 45° at any factor.
//! * [`AlgorithmScaler::Hqx`] — hq2x / hq4x (Maxim Stepin's rule tables, via the
//!   `hqx` crate: the port is checked against the reference C implementation and
//!   carries alpha through the blends).
//!
//! All three run on the same RGBA preview as xBRZ and are followed by the same
//! nearest-index quantizer, so an algorithmic mode is subject to the same gates
//! as xBRZ: indices come from the source frame, coverage is the exact nearest
//! silhouette. EPX and ScaleFX only ever copy an existing preview colour, so
//! their quantizer step is exact; HQx blends, so its output is approximated by
//! the nearest source index. No mode uses a random source or a clock, so every
//! run is bit-identical (the tests pin this).

use std::collections::BTreeMap;

use anyhow::{Context, Result};
use max_assets::sprite::SpriteFrame;
use max_render::palette::{Palette, PALETTE_SIZE};

use crate::bank::{sprite_tag, Asset};

/// Palette used to render a preview of an index map, and to measure the RGB
/// distance of the quantizer.
///
/// It is the identity LUT at full brightness of the art plan: one RGB colour per
/// palette index, no team substitution, no palette cycles. Two indices that share
/// a colour are legitimate (the game palette has duplicates); the quantizer then
/// breaks the tie by the smaller index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewPalette {
    rgb: [[u8; 3]; PALETTE_SIZE],
}

impl PreviewPalette {
    /// A preview palette from the client's palette snapshot.
    pub fn new(palette: &Palette) -> Self {
        let mut rgb = [[0_u8; 3]; PALETTE_SIZE];

        for (index, color) in rgb.iter_mut().enumerate() {
            *color = palette.rgb(index as u8);
        }

        Self { rgb }
    }

    /// A preview palette from explicit RGB entries (tests and synthetic subjects).
    pub fn from_rgb(rgb: [[u8; 3]; PALETTE_SIZE]) -> Self {
        Self { rgb }
    }

    /// RGB colour of one palette index.
    pub fn color(&self, index: u8) -> [u8; 3] {
        self.rgb[usize::from(index)]
    }

    /// RGBA colour of one palette index (alpha is the coverage, so a preview
    /// texel is opaque here and transparent by its absence).
    pub fn rgba(&self, index: u8) -> [u8; 4] {
        let [r, g, b] = self.color(index);

        [r, g, b, u8::MAX]
    }
}

/// The palette-cycle ranges of the original that a **unit sprite** frame can use:
/// the light/beacon (`9..=16`) and smoke (`17..=31`) slots of
/// `World::InitColorCycles` (`world.cpp:542-557`, `max_render::palette::COLOR_CYCLES`).
///
/// The water ranges `96..=127` are `.WRL` map-palette slots, not sprite colours, and
/// are not part of the sprite bank's colour contract.
pub const SPRITE_CYCLE_RANGES: [(u8, u8); 6] =
    [(9, 12), (13, 16), (17, 20), (21, 24), (25, 30), (31, 31)];

/// Painted source pixels of one frame inside each [`SPRITE_CYCLE_RANGES`] group.
///
/// The quantizer measures RGB distance, so two palette slots with the same preview
/// colour are interchangeable for it. When the preview is not the game's palette
/// (the `COLOR.PAL` magenta placeholder) every smoke shade ties and the lower index
/// wins — the source distribution over the cycle groups is then destroyed. This
/// count is the reference of gate G2''' (the bank keeps the group distribution).
pub fn frame_cycle_groups(frame: &SpriteFrame) -> [u32; SPRITE_CYCLE_RANGES.len()] {
    let mut counts = [0_u32; SPRITE_CYCLE_RANGES.len()];

    for index in frame.pixels.iter().flatten() {
        for (group, (start, end)) in SPRITE_CYCLE_RANGES.iter().enumerate() {
            if (*start..=*end).contains(index) {
                counts[group] += 1;
            }
        }
    }

    counts
}

/// The `A != 0` index set of a source frame.
///
/// Gate G2's reference. A quantized map may only use these indices — that is what
/// keeps team slots from "расползаться" (the plan's risk table).
pub fn frame_index_set(frame: &SpriteFrame) -> [bool; 256] {
    let mut present = [false; 256];

    for index in frame.pixels.iter().flatten() {
        present[usize::from(*index)] = true;
    }

    present
}

// The `scale` body is split by concern into private child modules (HR-2.2);
// their items are re-exported below, so the `crate::scale::*` paths are
// unchanged.
mod algorithm;
mod quantize;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::algorithm::algorithm_index_map;
pub use self::algorithm::algorithm_upscale;
pub use self::algorithm::epx_upscale;
pub use self::algorithm::hqx_upscale;
pub use self::algorithm::scalefx_upscale;
pub use self::algorithm::AlgorithmScaler;
pub use self::quantize::preview_rgba;
pub use self::quantize::quantize_external;
pub use self::quantize::quantize_rgba;
pub use self::quantize::xbrz_index_map;
pub use self::quantize::xbrz_upscale;

// Private helper kept in the module scope of the unit tests (`scale_tests.rs`).
#[cfg(test)]
use self::algorithm::pack_rgba;

#[cfg(test)]
#[path = "scale_tests.rs"]
mod tests;
