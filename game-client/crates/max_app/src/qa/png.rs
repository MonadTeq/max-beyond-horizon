//! PNG codec of QA layer 3: no external dependencies (std only).
//!
//! Why a custom codec: golden frames must be generated and compared in
//! `rust:1.94.0-bookworm` **without network** and without `image`/`png`/`flate2` in
//! `Cargo.lock` — otherwise `cargo test` in CI pulls new crates, and the frames
//! themselves (640×480 × 3 bytes = 900 KB) do not fit into git.
//!
//! What is here:
//!
//! * [`Image`] — RGB frame (8 bits per channel);
//! * [`encode`] / [`decode`] — PNG: `IHDR` + `PLTE` (for ≤256 colors) +
//!   `IDAT` ([`zlib_compress`]: deflate fixed Huffman + LZ77) + `IEND`;
//! * [`compare`] — per-pixel comparison of two frames with a per-channel threshold;
//! * [`write`] / [`read`] — file wrappers.
//!
//! Limitations (deliberate, described in `qa/scripts/README.md`):
//! the decoder understands **stored** and **fixed Huffman** deflate blocks — exactly those
//! that [`encode`] writes. Dynamic Huffman (the typical output of `libpng`,
//! `optipng`, etc.) is rejected with a clear error, so golden frames are
//! regenerated only via `qa_run`, not with third-party tools.
//!
//! The frame format is the same as `RgbaBuffer` (RGBA, alpha = 255), but in PNG
//! RGB (or a palette index) is written: the alpha in application frames is always
//! opaque. This saves both the file and git: 8 screens of `visual-screens.qa`
//! take ~870 KiB instead of ~7 MB of raw frames.

// The `qa::png` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::qa::png::*` paths are unchanged.
mod compress;
mod decode;
mod encode;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::compress::adler32;
pub use self::compress::crc32;
pub(crate) use self::compress::inflate;
pub(crate) use self::compress::zlib_compress;
pub use self::decode::compare;
pub use self::decode::decode;
pub use self::decode::FrameDiff;
pub use self::encode::encode;

const SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

/// Maximum supported frame size per side.
pub const MAX_DIMENSION: u32 = 8192;

/// RGB frame (8 bits per channel, rows top to bottom).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 3` bytes of RGB.
    pub rgb: Vec<u8>,
}

impl Image {
    /// Black frame.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            rgb: vec![0; width as usize * height as usize * 3],
        }
    }

    /// Frame from an RGBA buffer (`RgbaBuffer::pixels`): alpha is dropped.
    pub fn from_rgba(width: u32, height: u32, rgba: &[u8]) -> Self {
        let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);

        for pixel in rgba.chunks_exact(4) {
            rgb.extend_from_slice(&pixel[..3]);
        }

        Self { width, height, rgb }
    }

    /// Number of pixels.
    pub fn pixels(&self) -> usize {
        self.width as usize * self.height as usize
    }

    /// Pixel `(x, y)`.
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 3]> {
        if x >= self.width || y >= self.height {
            return None;
        }

        let offset = (y as usize * self.width as usize + x as usize) * 3;

        Some([self.rgb[offset], self.rgb[offset + 1], self.rgb[offset + 2]])
    }

    /// Sets a pixel (outside the frame — does nothing).
    pub fn set_pixel(&mut self, x: u32, y: u32, color: [u8; 3]) {
        if x >= self.width || y >= self.height {
            return;
        }

        let offset = (y as usize * self.width as usize + x as usize) * 3;
        self.rgb[offset..offset + 3].copy_from_slice(&color);
    }
}

// ---------------------------------------------------------------------------
// Checksums
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Deflate: encoding (fixed Huffman + LZ77)
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Inflate: decoding (stored + fixed Huffman)
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// PNG: encoding
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// PNG: decoding
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Files and comparison
// ---------------------------------------------------------------------------

/// Writes the frame to a PNG file.
pub fn write(path: impl AsRef<std::path::Path>, image: &Image) -> Result<(), String> {
    let path = path.as_ref();
    let bytes = encode(image);

    std::fs::write(path, &bytes).map_err(|error| format!("png: запись {}: {error}", path.display()))
}

/// Reads a PNG file.
pub fn read(path: impl AsRef<std::path::Path>) -> Result<Image, String> {
    let path = path.as_ref();
    let bytes =
        std::fs::read(path).map_err(|error| format!("png: чтение {}: {error}", path.display()))?;

    decode(&bytes).map_err(|error| format!("png: {}: {error}", path.display()))
}

#[cfg(test)]
#[path = "png_tests.rs"]
mod tests;
