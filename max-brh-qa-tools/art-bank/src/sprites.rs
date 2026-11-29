//! Unit sprites and shadows: the index-domain HD transport (`remaster-hd.md` §R4).
//!
//! A unit sprite is not a picture: the palette index of every pixel is recolored
//! at draw time (team colours, brightness levels, palette cycles), so the HD asset
//! is a **high-resolution index map** — `R` = palette index, `A` = coverage
//! (`max_render::hd_sprites`). The identity bank therefore does not touch the
//! palette at all: it repeats every source index into an `S × S` block and marks
//! painted texels with `A = 255`. Recoloring such a map is, by construction, the
//! `×S` nearest upscale of the 1:1 `SpriteRenderer` output.
//!
//! Shadows are a **mask** (`R` = darkening level, `0` — no shadow, `255` — the
//! full `Rgba::darken(5)`), so an identity shadow is `255` where the original
//! frame darkens and `0` elsewhere, again repeated `S × S`.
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

/// Extracts every body frame and every shadow frame of the 92 units at `scale`.
pub fn extract(data: &GameData, scale: u32, sink: &mut impl AssetSink) -> Result<SpriteCounts> {
    let mut counts = SpriteCounts::default();

    for (resource, shadow_resource) in resource_table(data) {
        let sheet = data.sprite(&resource)?;

        for index in 0..sheet.len() {
            let frame = sheet
                .frame(index)
                .with_context(|| format!("`{resource}` frame {index} is missing"))?;

            sink.asset(index_map(&resource, index, frame, scale)?)?;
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
