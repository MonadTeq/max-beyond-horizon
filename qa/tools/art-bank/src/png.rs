//! PNG input/output and the nearest-neighbour upscale every identity asset uses.
//!
//! PNG is the only bank format on purpose (lossless, hand-editable, the format
//! `remaster-encode` reads back). An index map is stored like any other picture:
//! `R` = palette index, `G`/`B` unused (0), `A` = coverage
//! (`max_render::hd_sprites`); a font atlas stores ink in `A`
//! (`max_render::hd_text`). Writing those channels into a plain RGBA PNG keeps
//! the artist's tools (Aseprite, Krita, GIMP) usable — with the caveat that an
//! indexed-mode editor may drop `R`; the freeze list (`meta/sources.sha256`)
//! makes such damage visible immediately.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// Encodes an RGBA8 buffer as PNG bytes in memory.
///
/// The extractor hashes exactly the bytes it writes, so the freeze list
/// (`meta/sources.sha256`) is a hash of the bank file and nothing else.
pub fn encode(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>> {
    anyhow::ensure!(width > 0 && height > 0, "cannot encode an empty PNG");
    anyhow::ensure!(
        rgba.len() == width as usize * height as usize * 4,
        "{} bytes for {width}x{height}",
        rgba.len()
    );

    let mut cursor = std::io::Cursor::new(Vec::new());

    image::write_buffer_with_format(
        &mut cursor,
        rgba,
        width,
        height,
        image::ExtendedColorType::Rgba8,
        image::ImageFormat::Png,
    )
    .context("cannot encode the PNG")?;

    Ok(cursor.into_inner())
}

/// Writes an RGBA8 buffer as a PNG, creating the parent directory.
pub fn write(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<()> {
    let bytes = encode(width, height, rgba)?;

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
    }

    std::fs::write(path, bytes).with_context(|| format!("cannot write {}", path.display()))
}

/// Reads a PNG as RGBA8, converting if the file is not already RGBA.
pub fn read(path: &Path) -> Result<(u32, u32, Vec<u8>)> {
    let bytes = std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
    let dynamic = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        .with_context(|| format!("cannot decode PNG {}", path.display()))?;
    let image = dynamic.to_rgba8();
    let (width, height) = image.dimensions();

    Ok((width, height, image.into_raw()))
}

/// The exact `×factor` nearest-neighbour upscale of an image.
///
/// Every source texel becomes a `factor × factor` block, so the identity bank is
/// `<picture>×S` by construction — that is the whole "zero art cost" property.
pub fn nearest_upscale(width: u32, height: u32, rgba: &[u8], factor: u32) -> Vec<u8> {
    let factor = factor.max(1);

    if factor == 1 {
        return rgba.to_vec();
    }

    let new_width = width * factor;
    let new_height = height * factor;
    let source_width = width as usize;
    let mut out = Vec::with_capacity(new_width as usize * new_height as usize * 4);

    for y in 0..new_height {
        let source_y = (y / factor) as usize;
        let row = source_y * source_width;

        for x in 0..new_width {
            let source_x = (x / factor) as usize;
            let at = (row + source_x) * 4;

            out.extend_from_slice(&rgba[at..at + 4]);
        }
    }

    out
}

/// One image compared against another.
///
/// The report separates the channels the R4/R6 transport actually consumes:
/// `R` (palette index / shadow level) and `A` (coverage / ink). A picture class
/// (ETC1S) is only reported, an index-domain class must match exactly on those
/// two channels (see `art_bank::check`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Diff {
    /// Texels whose `R` channel differs.
    pub r: usize,
    /// Texels whose `A` channel differs.
    pub a: usize,
    /// Texels with any of `R`/`G`/`B`/`A` differing.
    pub rgba: usize,
    /// Largest absolute channel difference over all four channels.
    pub max_delta: u8,
    /// Texels compared.
    pub texels: usize,
}

impl Diff {
    /// Every channel of every texel is identical.
    pub fn is_identical(&self) -> bool {
        self.rgba == 0
    }

    /// Coverage/ink is identical even if the payload is not.
    pub fn coverage_identical(&self) -> bool {
        self.a == 0
    }
}

/// Collects every `.png` under `directory` (recursively), in a stable order.
///
/// Shared by `quantize` and `render`: both walk an AI/quantized directory whose
/// file name is the bank tag.
pub fn collect_pngs(directory: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    if !directory.is_dir() {
        anyhow::bail!("{} is not a directory", directory.display());
    }

    let mut entries: Vec<PathBuf> = std::fs::read_dir(directory)
        .with_context(|| format!("cannot list {}", directory.display()))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<Vec<_>>>()
        .with_context(|| format!("cannot list {}", directory.display()))?;
    entries.sort();

    for path in entries {
        if path.is_dir() {
            collect_pngs(&path, out)?;
        } else if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
        {
            out.push(path);
        }
    }

    Ok(())
}

/// Compares two same-sized RGBA8 buffers channel by channel.
pub fn diff(left: &[u8], right: &[u8]) -> Diff {
    let texels = left.len().min(right.len()) / 4;
    let mut diff = Diff {
        texels,
        ..Diff::default()
    };

    for texel in 0..texels {
        let at = texel * 4;
        let left_texel = &left[at..at + 4];
        let right_texel = &right[at..at + 4];

        if left_texel[0] != right_texel[0] {
            diff.r += 1;
        }
        if left_texel[3] != right_texel[3] {
            diff.a += 1;
        }
        if left_texel != right_texel {
            diff.rgba += 1;

            for channel in 0..4 {
                diff.max_delta = diff
                    .max_delta
                    .max(left_texel[channel].abs_diff(right_texel[channel]));
            }
        }
    }

    diff
}

/// The set of `R` values present in an RGBA8 index map (the palette indices of a
/// frame).
///
/// Gate G2 of the art plan ("palette indices ⊆ source") is a containment test
/// against this set: a quantized HD frame may only use indices the original frame
/// already used, so a team slot can never appear out of nowhere.
///
/// Only painted texels (`A != 0`) contribute: the payload of a transparent texel
/// is meaningless and the recolor path never reads it.
pub fn index_set(rgba: &[u8]) -> [bool; 256] {
    let mut present = [false; 256];

    for texel in rgba.chunks_exact(4) {
        if texel[3] != 0 {
            present[usize::from(texel[0])] = true;
        }
    }

    present
}

#[cfg(test)]
#[path = "png_tests.rs"]
mod tests;
