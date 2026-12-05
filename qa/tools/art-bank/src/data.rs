//! Access to the original game data the identity bank is derived from.
//!
//! Everything comes from the same decoders the client uses, so an identity asset
//! is by construction the picture the game draws:
//!
//! * maps — [`WrlMap`] from the `MAX.RES` resource of the planet (`GREEN_1`, …),
//!   with a fallback to the loose `<world>.WRL` file when a checkout only has the
//!   extracted files;
//! * unit bodies and shadows — [`SpriteSheet`]/[`ShadowSheet`] from `MAX.RES`,
//!   through the client's own `UNIT_SPRITES` table (`max_app::assets`), so the bank
//!   covers exactly the sprites a match loads — 92 of the 93 unit types
//!   (`MASTER` has no body resource in the game data);
//! * chrome — `FRAMEPIC` (a `BigImage` with its own palette) and the
//!   `PANELTOP`/`PANELBTM` `SimpleImage` halves drawn over that palette
//!   (`max_render::hd_chrome::ChromeSource` semantics);
//! * fonts — the GNW raster fonts compiled into `max_render::text::gnw`
//!   (`FONT1`/`FONT2`/`FONT5`), the exact bitmaps the client draws.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use max_app::assets::{UNIT_SPRITES, UNIT_TYPES_WITHOUT_SPRITE_DATA, WORLD_ASSETS};
use max_assets::image::{BigImage, SimpleImage};
use max_assets::interface::{decode_ui_image, ui_images, UiImage, UiImageData};
use max_assets::res::ResArchive;
use max_assets::sprite::{decode_shadow, decode_sprite, ShadowSheet, SpriteSheet};
use max_assets::wrl::WrlMap;
use max_core::enums::UnitType;
use max_render::palette::Palette;

use crate::scale::PreviewPalette;

/// One unit of the client's sprite table.
#[derive(Debug, Clone, Copy)]
pub struct UnitSprite {
    /// The unit type (the map/HUD key of the sprite).
    pub unit_type: UnitType,
    /// `MAX.RES` resource of the body sheet.
    pub sprite: &'static str,
    /// `MAX.RES` resource of the shadow sheet, if the type has one.
    pub shadow: Option<&'static str>,
}

/// The original game data of one checkout.
#[derive(Debug, Clone)]
pub struct GameData {
    root: PathBuf,
    archive: ResArchive,
}

impl GameData {
    /// Opens `MAX.RES` of the data directory (`<root>/origins/max-original`).
    pub fn open(root: &Path) -> Result<Self> {
        let data = root.join("origins/max-original");
        let max_res = data.join("MAX.RES");
        let archive = ResArchive::open(&max_res)
            .with_context(|| format!("cannot open {}", max_res.display()))?;

        Ok(Self {
            root: root.to_path_buf(),
            archive,
        })
    }

    /// Repository root this data belongs to.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The `MAX.RES` archive.
    pub fn archive(&self) -> &ResArchive {
        &self.archive
    }

    /// The 24 planet map resources, in the client's order (`SNOW_1` … `DESERT_6`).
    pub fn worlds(&self) -> &'static [&'static str] {
        &WORLD_ASSETS
    }

    /// Parses the `.WRL` map of a planet.
    ///
    /// The map data is the loose `<world>.WRL` file next to `MAX.RES` — a
    /// `MAX.RES` resource of that name is only a *file-name reference*
    /// (`snow_1.wrl\0`, the client checks the file first for the same reason). The
    /// archive is therefore the fallback, for a build that packs the map into it.
    pub fn wrl(&self, world: &str) -> Result<WrlMap> {
        let loose = self.root.join("origins/max-original").join(format!("{world}.WRL"));

        if loose.is_file() {
            return WrlMap::open(&loose)
                .with_context(|| format!("cannot parse {}", loose.display()));
        }

        let bytes = self.archive.read(world).with_context(|| {
            format!(
                "{} is missing and MAX.RES has no `{world}` map resource",
                loose.display()
            )
        })?;

        tracing_note(&format!(
            "{world}: no {}.WRL file; reading the MAX.RES resource",
            world
        ));

        WrlMap::parse(bytes).with_context(|| format!("cannot parse the `{world}` map resource"))
    }

    /// Decodes a unit body sheet from `MAX.RES`.
    pub fn sprite(&self, resource: &str) -> Result<SpriteSheet> {
        let bytes = self
            .archive
            .read(resource)
            .with_context(|| format!("MAX.RES has no `{resource}` sprite"))?;

        decode_sprite(bytes).with_context(|| format!("cannot decode the `{resource}` sprite"))
    }

    /// Decodes a unit shadow sheet from `MAX.RES`.
    pub fn shadow(&self, resource: &str) -> Result<ShadowSheet> {
        let bytes = self
            .archive
            .read(resource)
            .with_context(|| format!("MAX.RES has no `{resource}` shadow"))?;

        decode_shadow(bytes).with_context(|| format!("cannot decode the `{resource}` shadow"))
    }

    /// Decodes a `BigImage` (a picture with its own palette, e.g. `FRAMEPIC`).
    pub fn big_image(&self, resource: &str) -> Result<BigImage> {
        let bytes = self
            .archive
            .read(resource)
            .with_context(|| format!("MAX.RES has no `{resource}` image"))?;

        BigImage::decode(bytes).with_context(|| format!("cannot decode the `{resource}` image"))
    }

    /// Decodes a `SimpleImage` (palette indices, e.g. `PANELTOP`).
    pub fn simple_image(&self, resource: &str) -> Result<SimpleImage> {
        let bytes = self
            .archive
            .read(resource)
            .with_context(|| format!("MAX.RES has no `{resource}` image"))?;

        SimpleImage::decode(bytes).with_context(|| format!("cannot decode the `{resource}` image"))
    }

    /// Every interface picture of `MAX.RES` (buttons, fields, lists, panels and
    /// menu backgrounds), in archive order — 537 records of the original data.
    ///
    /// The classification is the shared one of `max_assets::interface`, i.e. the
    /// same list the client uses to map a draw call back to its resource name.
    pub fn ui_images(&self) -> Vec<UiImage> {
        ui_images(&self.archive)
    }

    /// Decodes one interface picture (its record format decides the decoder).
    pub fn ui_image(&self, image: &UiImage) -> Result<UiImageData> {
        decode_ui_image(&self.archive, image)
            .with_context(|| format!("cannot decode the `{}` interface image", image.name))
    }

    /// Every unit the client draws with a sprite of its own — 92 types.
    ///
    /// `MASTER` is excluded because the game data has no body resource for it
    /// (`max_app::assets::UNIT_TYPES_WITHOUT_SPRITE_DATA`): the original draws
    /// nothing there either, so there is no picture to upscale.
    pub fn units(&self) -> Vec<UnitSprite> {
        UNIT_SPRITES
            .iter()
            .filter(|(unit_type, ..)| !UNIT_TYPES_WITHOUT_SPRITE_DATA.contains(unit_type))
            .map(|(unit_type, sprite, shadow)| UnitSprite {
                unit_type: *unit_type,
                sprite,
                shadow: *shadow,
            })
            .collect()
    }

    /// The game's system palette, used as the **preview** of an index map and as the
    /// colour table of the quantizer.
    ///
    /// The runtime never draws sprite indices with `COLOR.PAL`: slots `0..64` and
    /// `160..256` come from `FRAMEPIC`'s own palette
    /// (`WindowManager_LoadBigImage(..., palette_from_image = true)`; the port's
    /// `max_app::assets::system_palette`), slots `64..160` are overwritten with the
    /// planet `.WRL` palette at map load (`World::ApplyPaletteAndTints`,
    /// `world.cpp:329-331`).
    ///
    /// `COLOR.PAL` holds placeholder magenta in slots `9..32` and `64..160`, so a
    /// preview over it saw every light and every smoke shade as the same colour and
    /// the quantizer's tie-break (lower index) collapsed the whole factory smoke
    /// onto slot 9 (light blue) or 15 (red) — the "blue smoke"/"red steam" defects.
    /// `FRAMEPIC`'s palette carries the real light (`9..16`), smoke (`17..31`) and
    /// window (`160..256`) colours.
    ///
    /// Slots `64..160` of the file are placeholder magenta as well (the original
    /// replaces them with the map palette per planet). Picking a canonical planet
    /// for them is a presentation decision (Graphic Programmer); the smoke defect
    /// does not depend on those slots, because factory smoke lives in `17..31`.
    pub fn preview_palette(&self) -> Result<PreviewPalette> {
        let frame = self.big_image("FRAMEPIC")?;
        // `Palette::from_rgb8` applies the same 6-bit DAC truncation the client's
        // `system_palette` uses, so the quantizer measures the colours the screen
        // will actually show.
        let palette = Palette::from_rgb8(&frame.palette)
            .with_context(|| "cannot build the system palette from FRAMEPIC")?;

        Ok(PreviewPalette::new(&palette))
    }

    /// The distinct body resources of [`Self::units`] (a resource may serve
    /// several unit types), in table order.
    pub fn sprite_resources(&self) -> Vec<&'static str> {
        let mut seen = BTreeSet::new();

        self.units()
            .into_iter()
            .filter(|unit| seen.insert(unit.sprite))
            .map(|unit| unit.sprite)
            .collect()
    }
}

/// Diagnostics of the tool: a warning on stderr, in the usual `warning:` form.
fn tracing_note(message: &str) {
    eprintln!("warning: {message}");
}

#[cfg(test)]
#[path = "data_tests.rs"]
mod tests;
