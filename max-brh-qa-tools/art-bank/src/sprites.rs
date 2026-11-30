//! Unit sprites and shadows: the index-domain HD transport (`remaster-hd.md` §R4).
//!
//! A unit sprite is not a picture: the palette index of every pixel is recolored
//! at draw time (team colours, brightness levels, palette cycles), so the HD asset
//! is a **high-resolution index map** — `R` = palette index, `A` = coverage
//! (`max_render::hd_sprites`).
//!
//! The production source of a body frame is the **exact `×S` nearest upscale**
//! ([`SpriteMode::Identity`], the Phase 0 rule): a unit looks exactly like the
//! original, only larger. [`SpriteMode::Xbrz`] keeps the Phase 1 experiment
//! (`crate::scale`): the frame is expanded through the palette into a preview,
//! xBRZ upscales the preview, and the result is quantized back to the source
//! frame's own index set. The identity mode is the default after the owner's
//! decision to roll the sprite experiment back; the xBRZ path stays available for
//! comparison and for an explicit `--sprite-mode xbrz` run.
//!
//! Shadows are a **mask** (`R` = darkening level, `0` — no shadow, `255` — the
//! full `Rgba::darken(5)`), so an identity shadow is `255` where the original
//! frame darkens and `0` elsewhere, repeated `S × S` (owner decision: shadows stay
//! identity).
//!
//! The set of sprites is the client's own `UNIT_SPRITES` table
//! (`max_app::assets`) minus `MASTER` (no body resource in the game data): 92
//! unit types. Several unit types may share one resource, so resources — not
//! types — are the bank's unit of work (a tag is keyed by the resource name).

use std::collections::BTreeMap;

use anyhow::{Context, Result};
use max_assets::sprite::{ShadowFrame, ShadowSheet, SpriteFrame, SpriteSheet};

use crate::bank::{shadow_tag, sprite_tag, Asset, AssetSink};
use crate::data::GameData;
use crate::scale;

/// How the deterministic sprite pipeline produces a `unit_sprite_*` source.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SpriteMode {
    /// Exact `×S` nearest upscale of the index map — the original look, only
    /// larger. The production default (the Phase 1 xBRZ experiment is rolled
    /// back for unit sprites; owner decision).
    #[default]
    Identity,
    /// xBRZ preview + nearest index of the source frame's own set (Phase 1).
    Xbrz,
}

impl SpriteMode {
    /// Every mode, in report order.
    pub const ALL: [Self; 2] = [Self::Identity, Self::Xbrz];

    /// Stable name (`--sprite-mode`, `meta/recipe.json`).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Identity => "identity",
            Self::Xbrz => "xbrz",
        }
    }

    /// Parses the CLI/recipe name.
    pub fn parse(name: &str) -> anyhow::Result<Self> {
        match name {
            "identity" => Ok(Self::Identity),
            "xbrz" => Ok(Self::Xbrz),
            other => anyhow::bail!("unknown sprite mode `{other}` (expected identity|xbrz)"),
        }
    }
}

/// Outcome of the sprite extraction (for the report and for `check`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SpriteCounts {
    /// Body sheets decoded.
    pub sheets: usize,
    /// Body frames emitted.
    pub frames: usize,
    /// Shadow sheets decoded.
    pub shadows: usize,
    /// Shadow frames emitted.
    pub shadow_frames: usize,
}

/// Extracts every body frame and every shadow frame of the 92 units at `scale`
/// with the production mode ([`SpriteMode::Identity`]).
pub fn extract(data: &GameData, scale: u32, sink: &mut impl AssetSink) -> Result<SpriteCounts> {
    extract_with_mode(data, scale, SpriteMode::default(), sink)
}

/// Extracts every body frame and shadow frame at `scale` with `mode`.
pub fn extract_with_mode(
    data: &GameData,
    scale: u32,
    mode: SpriteMode,
    sink: &mut impl AssetSink,
) -> Result<SpriteCounts> {
    let mut counts = SpriteCounts::default();
    let palette = data.preview_palette()?;

    for (resource, shadow_resource) in resource_table(data) {
        let sheet = data.sprite(&resource)?;

        for index in 0..sheet.len() {
            let frame = sheet
                .frame(index)
                .with_context(|| format!("`{resource}` frame {index} is missing"))?;

            let asset = match mode {
                SpriteMode::Identity => index_map(&resource, index, frame, scale)?,
                SpriteMode::Xbrz => {
                    scale::xbrz_index_map(&resource, index, frame, scale, &palette)?
                }
            };

            sink.asset(asset)?;
            counts.frames += 1;
        }
        counts.sheets += 1;

        let Some(shadow_resource) = shadow_resource else {
            continue;
        };

        let shadows = match data.shadow(&shadow_resource) {
            Ok(shadows) => shadows,
            Err(error) => {
                // A declared shadow may be absent from the game data
                // (`SUBMARNE` → `S_SUBMAR`): the client draws no shadow there
                // either, so the bank has nothing to upscale.
                eprintln!("warning: {error:#}; the unit is banked without a shadow");

                continue;
            }
        };

        for index in 0..shadows.len() {
            let frame = shadows
                .frame(index)
                .with_context(|| format!("`{shadow_resource}` frame {index} is missing"))?;

            // The tag is keyed by the **body** resource, not by the shadow
            // resource: `HdSpriteBank::load` asks the R1 cache for
            // `sprite_shadow_tag(<sprite_name>, frame, S)` (`max_app::hd` passes the
            // body name), so `TANK`'s shadow is `unit_shadow_TANK_000_x2` even
            // though its bytes come from `S_TANK`.
            sink.asset(shadow_map(&resource, index, frame, scale)?)?;
            counts.shadow_frames += 1;
        }
        counts.shadows += 1;
    }

    Ok(counts)
}

/// The distinct `(body resource, shadow resource)` pairs of the unit table.
///
/// A body resource that the table maps to two *different* shadow resources would
/// make the tag ambiguous (one resource, two shadows), so it is rejected instead of
/// silently keeping the first one.
pub fn resource_table(data: &GameData) -> Vec<(String, Option<String>)> {
    let mut table: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut conflicts = Vec::new();

    for unit in data.units() {
        let shadow = unit.shadow.map(str::to_string);

        match table.get(unit.sprite) {
            None => {
                table.insert(unit.sprite.to_string(), shadow);
            }
            Some(existing) if *existing == shadow => {}
            Some(existing) => conflicts.push((unit.sprite, existing.clone(), shadow)),
        }
    }

    for (resource, first, second) in conflicts {
        eprintln!(
            "warning: `{resource}` is declared with two shadows ({first:?} and {second:?}); \
             the bank keeps the first one"
        );
    }

    table.into_iter().collect()
}

/// The exact `×scale` nearest upscale of a body frame as an index map.
///
/// This is the *identity reference* (Phase 0) — the picture xBRZ/quantization is
/// compared with in the transport tests. Phase 1 extraction uses
/// [`crate::scale::xbrz_index_map`] instead; the nearest map is kept because it is
/// the simplest possible oracle for coverage and index containment.
pub fn index_map(resource: &str, index: usize, frame: &SpriteFrame, scale: u32) -> Result<Asset> {
    let width = u32::from(frame.width) * scale;
    let height = u32::from(frame.height) * scale;
    let mut rgba = vec![0_u8; (width * height * 4) as usize];

    for y in 0..height {
        for x in 0..width {
            let Some(value) = frame.pixel(x / scale, y / scale) else {
                continue;
            };

            let at = ((y * width + x) * 4) as usize;

            // `R` = palette index, `G`/`B` unused, `A` = coverage.
            rgba[at] = value;
            rgba[at + 3] = u8::MAX;
        }
    }

    let frame_index = u16::try_from(index).context("frame index does not fit in u16")?;

    Asset::new(
        sprite_tag(resource, frame_index, scale),
        width,
        height,
        rgba,
    )
    .map(|asset| asset.with_origin_indices(crate::scale::frame_index_set(frame)))
}

/// The exact `×scale` nearest upscale of a shadow frame as a darkening mask.
///
/// `resource` is the **body** sprite resource, not the shadow resource: the R4 tag
/// of a shadow is keyed by the body name (`unit_shadow_TANK_000_x2` for the bytes of
/// `S_TANK`), because `sprite_shadow_tag` is called by `HdSpriteBank::load` with the
/// body name (`max_app::hd`).
pub fn shadow_map(resource: &str, index: usize, frame: &ShadowFrame, scale: u32) -> Result<Asset> {
    let width = u32::from(frame.width) * scale;
    let height = u32::from(frame.height) * scale;
    let mut rgba = vec![0_u8; (width * height * 4) as usize];

    for y in 0..height {
        for x in 0..width {
            let at = ((y * width + x) * 4) as usize;

            if frame.darkened(x / scale, y / scale) {
                rgba[at] = u8::MAX;
            }

            // A hard-edged identity mask is fully opaque: only `R` carries data.
            rgba[at + 3] = u8::MAX;
        }
    }

    let frame_index = u16::try_from(index).context("frame index does not fit in u16")?;

    Asset::new(
        shadow_tag(resource, frame_index, scale),
        width,
        height,
        rgba,
    )
}

/// Frames of a decoded sheet (for the report).
pub fn sheet_frames(sheet: &SpriteSheet) -> usize {
    sheet.len()
}

/// Frames of a decoded shadow sheet (for the report).
pub fn shadow_frames(sheet: &ShadowSheet) -> usize {
    sheet.len()
}

#[cfg(test)]
#[path = "sprites_tests.rs"]
mod tests;
