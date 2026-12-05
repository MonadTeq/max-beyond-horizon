//! The interface pictures of `MAX.RES` — every image the game draws as chrome.
//!
//! The remaster needs **all** of them, not just `FRAMEPIC`/`PANELTOP`/`PANELBTM`:
//! the GNW menus, dialogs, lists and fields are `SimpleImage` records (indices
//! over the window palette) and the full-screen backgrounds are `BigImage`
//! records (an own palette plus per-row RLE). The classification here is the
//! same one `max-resources-viewer` uses, restricted to the `ui` category:
//!
//! 1. cursor resources ([`CURSOR_RESOURCES`]) are not chrome;
//! 2. `S_*` shadows are not chrome;
//! 3. a `SimpleImage` is accepted only at its **exact** size `8 + w*h` (the
//!    decoder tolerates a tail, and a sprite would otherwise be mistaken for a
//!    picture);
//! 4. a `BigImage` is accepted only when its 776-byte header is plausible and it
//!    decodes;
//! 5. icon/banner/marker records ([`is_misc_name`]) belong to `misc`, not `ui`.
//!
//! Unit bodies and effects are sprites, not simple images, so they never enter
//! this list. The bank and the client build their HD lookups from the same
//! enumeration, so the two cannot disagree about what an interface picture is.

use std::collections::BTreeSet;

use crate::cursor::CURSOR_RESOURCES;
use crate::image::{BigImage, SimpleImage, BIG_HEADER, PALETTE_BYTES, SIMPLE_HEADER};
use crate::res::ResArchive;

/// Format of an interface picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiImageKind {
    /// `ImageSimpleHeader`: palette indices drawn over the window palette.
    Simple,
    /// `ImageBigHeader`: its own palette plus per-row RLE.
    Big,
}

impl UiImageKind {
    /// A short stable name (report, recipe).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Simple => "simple",
            Self::Big => "big",
        }
    }
}

/// One interface picture of the archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiImage {
    /// `MAX.RES` tag, verbatim (upper case in the archive).
    pub name: String,
    /// Record format.
    pub kind: UiImageKind,
    /// Width in pixels from the record header.
    pub width: u16,
    /// Height in pixels from the record header.
    pub height: u16,
}

impl UiImage {
    /// Body size in bytes the record must have (simple images are exact).
    pub fn byte_len(&self) -> usize {
        match self.kind {
            UiImageKind::Simple => {
                SIMPLE_HEADER + usize::from(self.width) * usize::from(self.height)
            }
            UiImageKind::Big => 0,
        }
    }
}

/// Every `ui` picture of the archive, in archive order (deterministic).
///
/// `FRAMEPIC`, `PANELTOP` and `PANELBTM` are part of the list; the caller that
/// treats them specially (the window frame and the two panel halves) filters
/// them out by name.
pub fn ui_images(archive: &ResArchive) -> Vec<UiImage> {
    let mut images = Vec::new();
    let mut seen = BTreeSet::new();

    for entry in archive.list() {
        let name = entry.name.as_str();

        if CURSOR_RESOURCES.contains(&name) || name.starts_with("S_") {
            continue;
        }

        // The archive has one duplicated tag (`PRFDNE_D`): one picture, one tag.
        if !seen.insert(name.to_string()) {
            continue;
        }

        let Ok(bytes) = archive.read(name) else {
            continue;
        };

        if let Some(image) = exact_simple(bytes) {
            if !is_misc_name(name) {
                images.push(UiImage {
                    name: name.to_string(),
                    kind: UiImageKind::Simple,
                    width: image.width as u16,
                    height: image.height as u16,
                });
            }

            continue;
        }

        if big_header_plausible(bytes) {
            if let Ok(image) = BigImage::decode(bytes) {
                if !is_misc_name(name) {
                    images.push(UiImage {
                        name: name.to_string(),
                        kind: UiImageKind::Big,
                        width: image.width as u16,
                        height: image.height as u16,
                    });
                }
            }
        }
    }

    images
}

/// Decodes one interface picture by its classification.
///
/// `None` when the record does not decode as the kind `image` names (the bank
/// then skips it with a warning instead of writing a corrupt source).
pub fn decode_ui_image(archive: &ResArchive, image: &UiImage) -> Option<UiImageData> {
    let bytes = archive.read(&image.name).ok()?;

    match image.kind {
        UiImageKind::Simple => SimpleImage::decode(bytes).ok().map(UiImageData::Simple),
        UiImageKind::Big => BigImage::decode(bytes).ok().map(UiImageData::Big),
    }
}

/// A decoded interface picture.
#[derive(Debug, Clone)]
pub enum UiImageData {
    /// Indices over the window palette, with a transparent index.
    Simple(SimpleImage),
    /// Own palette and RLE, fully opaque.
    Big(BigImage),
}

impl UiImageData {
    /// Stable content key used to match a draw call back to its resource name.
    ///
    /// The primitive draw helpers of the client only see the decoded picture, not
    /// the `MAX.RES` name, so the HD layer looks the asset up by content.
    pub fn content_key(&self) -> u64 {
        match self {
            Self::Simple(image) => image.content_key(),
            Self::Big(image) => image.content_key(),
        }
    }

    /// Width in pixels.
    pub fn width(&self) -> u16 {
        match self {
            Self::Simple(image) => image.width as u16,
            Self::Big(image) => image.width as u16,
        }
    }

    /// Height in pixels.
    pub fn height(&self) -> u16 {
        match self {
            Self::Simple(image) => image.height as u16,
            Self::Big(image) => image.height as u16,
        }
    }
}

/// An exactly-sized `SimpleImage` (`8 + w*h` bytes, no trailing data).
fn exact_simple(bytes: &[u8]) -> Option<SimpleImage> {
    if bytes.len() < SIMPLE_HEADER + 1 {
        return None;
    }

    let image = SimpleImage::decode(bytes).ok()?;
    let expected =
        SIMPLE_HEADER + usize::from(image.width as u16) * usize::from(image.height as u16);

    (bytes.len() == expected).then_some(image)
}

/// The 776-byte `BigImage` header describes a sane picture (the RLE decoder is
/// very tolerant, so text and data records must be rejected up front).
fn big_header_plausible(bytes: &[u8]) -> bool {
    if bytes.len() <= BIG_HEADER {
        return false;
    }

    let width = i16::from_le_bytes([bytes[4], bytes[5]]);
    let height = i16::from_le_bytes([bytes[6], bytes[7]]);

    width > 0
        && height > 0
        && width <= 1024
        && height <= 1024
        && usize::from(width as u16) * usize::from(height as u16) <= 1_048_576
}

/// Marker, icon, banner and logo prefixes of the `misc` category.
const MARKER_PREFIXES: [&str; 6] = ["RAWMSK", "FUELMK", "GOLDMK", "SMRWMK", "SMFLMK", "SMGDMK"];

/// Planet pictures (`SNOW_PIC` … `STAR_PIC`, 128×128 own-palette images).
const PLANET_PICTURES: [&str; 5] = ["SNOW_PIC", "CRTR_PIC", "GREN_PIC", "DSRT_PIC", "STAR_PIC"];

/// `true` for an image of the `misc` category (not chrome).
///
/// Mirrors `image_category`/`is_misc` of `max-resources-viewer` exactly, so the
/// bank covers the same 537 pictures the report counts as `ui`.
pub fn is_misc_name(name: &str) -> bool {
    if CURSOR_RESOURCES.contains(&name) {
        return true;
    }

    if MARKER_PREFIXES
        .iter()
        .any(|prefix| name.starts_with(prefix))
    {
        return true;
    }

    if PLANET_PICTURES.contains(&name) || name == "ILOGO" {
        return true;
    }

    if name.starts_with("I_")
        || name.starts_with("P_")
        || name.starts_with("A_")
        || name.starts_with("E_")
    {
        return true;
    }

    if name.starts_with("CLN") && name.ends_with("LOGO") {
        return true;
    }

    name.starts_with("CH_CN") || name.starts_with("CH_TM")
}

/// Palette bytes of an own-palette picture (`BigImage`), for tests/helpers.
pub const BIG_PALETTE_BYTES: usize = PALETTE_BYTES;

#[cfg(test)]
#[path = "interface_tests.rs"]
mod tests;
