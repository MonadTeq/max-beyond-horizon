//! HD remaster asset loader (`docs/development/remaster-hd.md` §R1).
//!
//! The remaster is presentation-only: it never imports or mutates `max_core`
//! (and `max_assets` itself has no `max_core` dependency, phase 5.2). The
//! asset pipeline ships derived `.ktx2` textures plus a
//! `remaster-manifest.json` into a remaster root (`target/remaster/`); this
//! module reads that directory and, for any tag the manifest maps, transcodes
//! the KTX2 payload to RGBA8 through the pure-Rust `basisu` transcoder
//! (selected in R0).
//!
//! Fallback is per-asset: a missing manifest, an unknown tag, a missing file,
//! or an undecodable `.ktx2` all make [`RemasterCache::resolve`] return `None`,
//! so the caller keeps the original `MAX.RES` path. Nothing here panics on a
//! missing remaster asset.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use basisu::{DecodeFlags, TargetFormat, Transcoder};
use serde::{Deserialize, Serialize};

// The SDF field bank (R8 UNORM KTX2) is a child module so the RGBA8 index-map
// transport and the field transport each stay within the file-size lock.
mod sdf;
pub use self::sdf::{sdf_sprite_tag, SdfField};

/// Name of the remaster manifest file in the remaster root.
pub const MANIFEST_FILE: &str = "remaster-manifest.json";
/// Current manifest schema version.
pub const MANIFEST_VERSION: u32 = 1;
/// Bytes per RGBA8 texel — the only target the SDL3 `Canvas` backend consumes (R0).
pub const RGBA_BYTES_PER_PIXEL: usize = 4;

/// KTX2 file identifier (`«KTX 20»\r\n\x1A\n`), 12 bytes.
const KTX2_IDENTIFIER: [u8; 12] = [
    0xAB, 0x4B, 0x54, 0x58, 0x20, 0x32, 0x30, 0xBB, 0x0D, 0x0A, 0x1A, 0x0A,
];

/// Fixed size of the KTX2 header, up to the level index.
const KTX2_HEADER_BYTES: usize = 80;

/// `VK_FORMAT_R8G8B8A8_UNORM`: the format of the lossless index-map transport.
const VK_FORMAT_R8G8B8A8_UNORM: u32 = 37;

/// KTX2 supercompression scheme `KTX_SS_NONE` — the level data is stored raw.
const KTX_SS_NONE: u32 = 0;

/// KTX2 supercompression scheme `KTX_SS_ZSTD` — the level data is a Zstandard frame.
const KTX_SS_ZSTD: u32 = 2;

/// The lossless RGBA8 transport of an index map (`hd-art-production.md`, variant b).
///
/// A unit sprite frame is stored as a KTX2 whose format is plain RGBA8 — no Basis
/// Universal payload — with its level data Zstandard-supercompressed. The
/// container is the same one the rest of the bank uses, but the reader must not
/// call the Basis transcoder: [`decode_ktx2`] recognizes this shape and inflates
/// the texels directly. That makes the palette index (`R`) and the coverage
/// (`A`) bit-exact, which a 4×4 UASTC block cannot promise once the frame is an
/// xBRZ index map (×2 mixes four source texels, ×4 is no longer block-constant).
fn decode_rgba8_ktx2(
    bytes: &[u8],
    entry: &RemasterEntry,
) -> Result<Option<RemasterTexture>, RemasterError> {
    if !bytes.starts_with(&KTX2_IDENTIFIER) {
        return Ok(None);
    }

    if bytes.len() < KTX2_HEADER_BYTES {
        return Err(RemasterError::Transcode(
            "truncated KTX2 header".to_string(),
        ));
    }

    let read_u32 = |offset: usize| {
        u32::from_le_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ])
    };
    let read_u64 = |offset: usize| {
        u64::from_le_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
            bytes[offset + 4],
            bytes[offset + 5],
            bytes[offset + 6],
            bytes[offset + 7],
        ])
    };

    let vk_format = read_u32(12);

    if vk_format != VK_FORMAT_R8G8B8A8_UNORM {
        // A Basis Universal payload (vkFormat 0): the normal R1 path handles it.
        return Ok(None);
    }

    let width = read_u32(20);
    let height = read_u32(24);
    let level_count = read_u32(40);
    let supercompression = read_u32(44);

    if width == 0 || height == 0 {
        return Err(RemasterError::Transcode(
            "RGBA8 KTX2 has no texels".to_string(),
        ));
    }

    if level_count == 0 {
        return Err(RemasterError::Transcode(
            "RGBA8 KTX2 has no levels".to_string(),
        ));
    }

    let texels = usize::try_from(width)
        .ok()
        .and_then(|width| {
            usize::try_from(height)
                .ok()
                .and_then(|height| width.checked_mul(height))
        })
        .and_then(|texels| texels.checked_mul(RGBA_BYTES_PER_PIXEL))
        .ok_or_else(|| RemasterError::Transcode("RGBA8 KTX2 size overflows".to_string()))?;

    let level = KTX2_HEADER_BYTES;
    let index_end = level
        .checked_add(
            usize::try_from(level_count)
                .unwrap_or(usize::MAX)
                .saturating_mul(24),
        )
        .ok_or_else(|| RemasterError::Transcode("RGBA8 KTX2 level index overflows".to_string()))?;

    if index_end > bytes.len() {
        return Err(RemasterError::Transcode(
            "truncated KTX2 level index".to_string(),
        ));
    }

    let offset = usize::try_from(read_u64(level))
        .map_err(|_| RemasterError::Transcode("level offset overflows".to_string()))?;
    let byte_length = usize::try_from(read_u64(level + 8))
        .map_err(|_| RemasterError::Transcode("level length overflows".to_string()))?;
    let uncompressed = usize::try_from(read_u64(level + 16))
        .map_err(|_| RemasterError::Transcode("level size overflows".to_string()))?;

    let end = offset
        .checked_add(byte_length)
        .ok_or_else(|| RemasterError::Transcode("level range overflows".to_string()))?;

    if end > bytes.len() {
        return Err(RemasterError::Transcode(
            "KTX2 level data is outside the file".to_string(),
        ));
    }

    let rgba = match supercompression {
        KTX_SS_NONE => {
            if byte_length != texels {
                return Err(RemasterError::Transcode(format!(
                    "raw RGBA8 level is {byte_length} bytes, expected {texels}"
                )));
            }

            bytes[offset..end].to_vec()
        }
        KTX_SS_ZSTD => {
            if uncompressed != texels {
                return Err(RemasterError::Transcode(format!(
                    "zstd RGBA8 level inflates to {uncompressed} bytes, expected {texels}"
                )));
            }

            let mut rgba = vec![0_u8; texels];
            let mut decoder = ruzstd::FrameDecoder::new();
            let written = decoder
                .decode_all(&bytes[offset..end], &mut rgba)
                .map_err(|error| RemasterError::Transcode(format!("{error:?}")))?;

            if written != texels {
                return Err(RemasterError::Transcode(format!(
                    "zstd RGBA8 level inflated to {written} bytes, expected {texels}"
                )));
            }

            rgba
        }
        other => {
            return Err(RemasterError::Transcode(format!(
                "RGBA8 KTX2 uses unsupported supercompression scheme {other}"
            )));
        }
    };

    Ok(Some(RemasterTexture {
        scale: entry.scale,
        has_alpha: true,
        palette: entry.palette.clone(),
        recolor: entry.recolor.clone(),
        shadow: entry.shadow.clone(),
        width,
        height,
        rgba,
    }))
}

/// Manifest tag of a pre-baked HD terrain tile (`remaster-hd.md` §R3).
///
/// Terrain tiles are the one asset class with no team colours, no brightness
/// levels and no palette cycles: the `.WRL` palette is baked into the pixels, so
/// exactly one RGBA texture is needed per `(map, tile_id)` pair. R3 derives the
/// tag from the map name (`GREEN_1`), the tile identifier and the presentation
/// scale, e.g. `terrain_tile_GREEN_1_000_x2`.
///
/// The scale is part of the tag because one tag maps to one asset in the
/// manifest (R2: `tile@4x.png` → tag `tile`, `scale = 4`): a ×2 and a ×4 bank
/// for the same tile must be separate entries.
///
/// The tag is a plain manifest key and part of the `.ktx2` file name, so it
/// contains only ASCII letters, digits and underscores.
pub fn terrain_tile_tag(world: &str, tile_id: u16, scale: u32) -> String {
    format!("terrain_tile_{world}_{tile_id:03}_x{scale}")
}

/// Manifest tag of an HD unit sprite frame (`remaster-hd.md` §R4).
///
/// Under fork 1 of the remaster plan the recolor model is **index-domain**:
/// the `.ktx2` payload is not a baked RGBA picture but a high-resolution index
/// map — one palette index per texel (`R` channel), the texel coverage in the
/// alpha channel (`A`), see [`crate::remaster`] and
/// `max_render::hd_sprites` for the exact transport convention. Therefore one
/// asset covers every team, every brightness level and every palette-cycle
/// frame: `ColorLut`/`BrightnessLut`/cycles are applied as a palette LUT on the
/// CPU at draw time, exactly like `SpriteRenderer::color_for`.
///
/// The tag identifies the source `MAX.RES` resource (`TANK`, `COMMTWR`,
/// …), the frame index in that sprite sheet and the presentation scale, e.g.
/// `unit_sprite_TANK_000_x2`. The scale is part of the tag because a ×2 and a
/// ×4 bank are separate manifest entries, and an asset must be encoded
/// **losslessly** (UASTC or uncompressed): a lossy ETC1S payload would shift
/// palette indices and therefore colors.
///
/// The tag is a plain manifest key and part of the `.ktx2` file name, so it
/// contains only ASCII letters, digits and underscores.
pub fn sprite_frame_tag(resource: &str, frame: u16, scale: u32) -> String {
    format!("unit_sprite_{resource}_{frame:03}_x{scale}")
}

/// Manifest tag of an HD unit sprite shadow (`remaster-hd.md` §R4).
///
/// A shadow is not a picture but a darkening mask (`spw.md` §4.3): the `.ktx2`
/// payload carries one mask level per texel (`R`: `0` — no shadow, `255` — the
/// full level-5 darkening; intermediate values blend linearly), which
/// `max_render::hd_sprites` applies with `Rgba::darken`. The tag mirrors
/// [`sprite_frame_tag`], e.g. `unit_shadow_TANK_000_x2`.
pub fn sprite_shadow_tag(resource: &str, frame: u16, scale: u32) -> String {
    format!("unit_shadow_{resource}_{frame:03}_x{scale}")
}

/// Manifest tag of an HD window-chrome / UI image (`remaster-hd.md` §R5).
///
/// The 1:1 window chrome is `FRAMEPIC` — a 640×480 `BigImage` with its **own**
/// palette — plus `PANELTOP`/`PANELBTM` (the `SimpleImage` halves of the left
/// panel drawn over the window palette) and every other `MAX.RES` interface
/// image a screen paints: menu backgrounds, buttons, fields, lists, dialogs.
/// Chrome carries no team colours, no brightness levels and no palette cycles
/// (`FRAMEPIC`'s palette is baked into its pixels, the rest use the window
/// palette), so — exactly like an R3 terrain tile — one pre-baked RGBA8 texture
/// is enough per image; the window palette of `FRAMEPIC` itself is unaffected.
///
/// The tag reuses the `MAX.RES` resource name verbatim (upper case in the
/// archive), e.g. `chrome_FRAMEPIC_x2`, `chrome_PANELTOP_x2`,
/// `chrome_ENDTRN_U_x4`. The scale is part of the tag because a ×2 and a ×4
/// texture are separate manifest entries. The name is a manifest key and part
/// of the `.ktx2` file name, so it must contain only ASCII letters, digits and
/// underscores.
pub fn chrome_image_tag(resource: &str, scale: u32) -> String {
    format!("chrome_{resource}_x{scale}")
}

/// Manifest tag of an HD raster font atlas (`remaster-hd.md` §R6).
///
/// The game text is drawn with the **raster** GNW fonts `FONT1.FON`/`FONT2.FON`/
/// `FONT5.FON`; the remaster keeps them raster (no TTF) so the pixel look,
/// the per-glyph advance and the `Text_TextLine` relief survive. An HD asset is
/// one pre-baked RGBA8 atlas per font and presentation scale; its layout and the
/// transport convention (`A` = ink coverage) are documented in
/// `max_render::hd_text`.
///
/// `font` is the original file stem verbatim, e.g. `font_FONT1_x2`,
/// `font_FONT2_x4`. The scale is part of the tag because a ×2 and a ×4 atlas are
/// separate manifest entries. The tag is a manifest key and part of the `.ktx2`
/// file name, so it contains only ASCII letters, digits and underscores.
pub fn font_tag(font: &str, scale: u32) -> String {
    format!("font_{font}_x{scale}")
}

/// Manifest tag of an HD skin of a procedural UI widget (`remaster-hd.md` §R5).
///
/// `max_render::ui::render_ui` draws its boxes procedurally (a theme fill and a
/// 1 px border); the HD remaster can substitute pre-baked RGBA8 art for them,
/// stretched to the widget rectangle. `part` is the stable slot name of
/// `max_render::ui::UiBox` (`background`, `panel`, `button`, `button_hover`,
/// `button_disabled`, `selection`), e.g. `ui_button_x2`. The scale is part of
/// the tag because a ×2 and a ×4 skin are separate manifest entries.
pub fn ui_skin_tag(part: &str, scale: u32) -> String {
    format!("ui_{part}_x{scale}")
}

/// Remaster asset error, returned as a value (never a panic).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemasterError {
    /// The manifest is not valid JSON or does not match the schema.
    InvalidManifest(String),
    /// The `.ktx2` payload is not a decodable Basis container, or the
    /// `(source, target)` pair is unsupported by the transcoder.
    Transcode(String),
    /// The file system refused a read (missing file, permissions, ...).
    Io(String),
}

impl std::fmt::Display for RemasterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidManifest(detail) => write!(f, "invalid remaster manifest: {detail}"),
            Self::Transcode(detail) => write!(f, "KTX2 transcode failed: {detail}"),
            Self::Io(detail) => write!(f, "cannot read remaster asset: {detail}"),
        }
    }
}

impl std::error::Error for RemasterError {}

/// One entry of the remaster manifest: how to substitute an original asset tag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemasterEntry {
    /// `.ktx2` path relative to the remaster root.
    pub path: String,
    /// Presentation scale the asset was authored for (1, 2, 4).
    #[serde(default = "default_scale")]
    pub scale: u32,
    /// Palette tag for recolor semantics (refined in R3/R4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette: Option<String>,
    /// Recolor model tag (index-domain HD + palette LUT; refined in R4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recolor: Option<String>,
    /// Shadow mask tag (`S_*`), if the asset has a separate shadow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<String>,
    /// Content hash of the `.ktx2` file (integrity; enforced in R2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
}

fn default_scale() -> u32 {
    1
}

/// The parsed `remaster-manifest.json` (tag → [`RemasterEntry`]).
///
/// Unknown JSON fields are ignored (forward-compatible: R2–R4 may extend the
/// schema without invalidating older loaders).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemasterManifest {
    /// Schema version (reserved for forward-compatible evolution).
    #[serde(default = "default_version")]
    pub version: u32,
    /// Tag → remaster asset entry.
    #[serde(default)]
    pub assets: BTreeMap<String, RemasterEntry>,
}

fn default_version() -> u32 {
    MANIFEST_VERSION
}

impl RemasterManifest {
    /// Parse a manifest from JSON text.
    pub fn parse(json: &str) -> Result<Self, RemasterError> {
        serde_json::from_str(json)
            .map_err(|error| RemasterError::InvalidManifest(error.to_string()))
    }

    /// Read and parse a manifest file.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, RemasterError> {
        let path = path.as_ref();
        let bytes = std::fs::read(path).map_err(|error| RemasterError::Io(error.to_string()))?;
        let text = String::from_utf8(bytes)
            .map_err(|error| RemasterError::InvalidManifest(error.to_string()))?;

        Self::parse(&text)
    }

    /// The entry mapped to `tag`, if the manifest lists it.
    pub fn get(&self, tag: &str) -> Option<&RemasterEntry> {
        self.assets.get(tag)
    }

    /// Whether the manifest lists no assets.
    pub fn is_empty(&self) -> bool {
        self.assets.is_empty()
    }
}

/// A decoded remaster texture: RGBA8 pixels plus the manifest metadata the
/// presentation layer needs to substitute it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemasterTexture {
    /// Presentation scale the texture was authored for.
    pub scale: u32,
    /// Whether the payload carries an alpha channel.
    pub has_alpha: bool,
    /// Palette tag for recolor semantics (if any).
    pub palette: Option<String>,
    /// Recolor model tag (if any).
    pub recolor: Option<String>,
    /// Shadow mask tag (if any).
    pub shadow: Option<String>,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl RemasterTexture {
    /// Width in texels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in texels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Decoded RGBA8 pixels, row-major: exactly `width * height * 4` bytes.
    pub fn pixels(&self) -> &[u8] {
        &self.rgba
    }
}

/// In-memory cache of a remaster asset root.
#[derive(Debug, Clone)]
pub struct RemasterCache {
    /// Root directory of the remaster assets (`target/remaster/`).
    root: PathBuf,
    /// The parsed manifest; empty when the manifest is missing/unreadable.
    manifest: RemasterManifest,
}

impl RemasterCache {
    /// Open the remaster asset root. Never fails: a missing or unreadable
    /// manifest yields an empty cache, so every [`Self::resolve`] returns `None`.
    pub fn open(root: impl AsRef<Path>) -> Self {
        let root = root.as_ref().to_path_buf();
        let manifest =
            RemasterManifest::load(root.join(MANIFEST_FILE)).unwrap_or_else(|_| RemasterManifest {
                version: MANIFEST_VERSION,
                assets: BTreeMap::new(),
            });

        Self { root, manifest }
    }

    /// Build a cache from an already-parsed manifest (tests, or callers that
    /// load the manifest themselves).
    pub fn with_manifest(root: impl AsRef<Path>, manifest: RemasterManifest) -> Self {
        Self {
            root: root.as_ref().to_path_buf(),
            manifest,
        }
    }

    /// The remaster asset root directory.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The parsed manifest (possibly empty).
    pub fn manifest(&self) -> &RemasterManifest {
        &self.manifest
    }

    /// Resolve `tag` to a decoded RGBA8 texture, or `None` when the remaster
    /// has no such asset — the caller then falls back to the original
    /// `MAX.RES` path. Never panics on a missing manifest/entry/file or an
    /// undecodable payload.
    pub fn resolve(&self, tag: &str) -> Option<RemasterTexture> {
        let entry = self.manifest.get(tag)?;
        let bytes = std::fs::read(self.root.join(&entry.path)).ok()?;

        decode_ktx2(&bytes, entry).ok()
    }
}

/// Transcodes a `.ktx2` payload to RGBA8 and attaches the entry metadata.
///
/// Two transports exist in the bank:
///
/// * a plain RGBA8 KTX2 (raw or Zstandard-supercompressed) — the lossless
///   index-map transport of ×2 sprites. It is inflated directly, the Basis
///   transcoder is not involved;
/// * a Basis Universal KTX2 (ETC1S or UASTC, `vkFormat = 0`) — decoded through
///   the pure-Rust `basisu` transcoder as before.
fn decode_ktx2(bytes: &[u8], entry: &RemasterEntry) -> Result<RemasterTexture, RemasterError> {
    // The lossless transport is recognized by its format + container, so a
    // Basis payload (vkFormat 0) falls through to the transcoder below.
    if let Some(texture) = decode_rgba8_ktx2(bytes, entry)? {
        return Ok(texture);
    }

    // `basisu::Error` has no `std::error::Error` impl, so it is stringified
    // (its `Debug` is stable) instead of chained.
    let transcoder =
        Transcoder::new(bytes).map_err(|error| RemasterError::Transcode(format!("{error:?}")))?;
    let (width, height) = transcoder.base_dimensions();
    let rgba = transcoder
        .transcode(0, TargetFormat::Rgba32, DecodeFlags::NONE)
        .map_err(|error| RemasterError::Transcode(format!("{error:?}")))?;

    Ok(RemasterTexture {
        scale: entry.scale,
        has_alpha: transcoder.has_alpha(),
        palette: entry.palette.clone(),
        recolor: entry.recolor.clone(),
        shadow: entry.shadow.clone(),
        width,
        height,
        rgba,
    })
}

#[cfg(test)]
#[path = "remaster_tests.rs"]
mod tests;
