//! PNG codec: no external dependencies (std only).
#![allow(dead_code)]
//!
//! Copied from `game-client/crates/max_app/src/qa/png.rs` (the same format and
//! deflate), with the RGBA part from `qa/tools/max-resources-viewer/src/png.rs`, and extended with
//! [`RgbaImage`] / [`encode_rgba`] for exporting sprites, shadows and FLC frames with
//! real alpha (color type 6). RGB [`Image`] frames are still written as
//! an indexed (PLTE) or truecolor PNG.
//!
//! * [`Image`] — an RGB frame (8 bits per channel);
//! * [`RgbaImage`] — an RGBA frame (8 bits per channel, alpha not premultiplied);
//! * [`encode`] / [`encode_rgba`] / [`decode`] — PNG;
//! * [`compare`] — a per-pixel comparison of two RGB frames with a per-channel threshold;
//! * [`write`] / [`write_rgba`] / [`read`] — file wrappers.
//!
//! The decoder understands **stored** and **fixed Huffman** deflate blocks — exactly the ones
//! [`encode`] writes. Dynamic Huffman (the typical output of `libpng`,
//! `optipng` and the like) is rejected with a clear error; for checking the sizes of
//! exported files that is enough.

const SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

/// The maximum supported frame size per side.
///
/// In `max_app/src/qa/png.rs` the limit was 8192 (frames of 640×480); here it is raised:
/// the body frame strip (`sprites/sheet.png`) for `INFANTRY` and `COMMANDO` is up to
/// ~25 000 px wide (200 frames, the cell widens by the hotspot,
/// see `game-assets/README.md`, the "Frame strip" section), and such a PNG is legal. The limit
/// stays a guard against a corrupt header, not a format restriction.
pub const MAX_DIMENSION: u32 = 32768;

/// An RGB frame (8 bits per channel, rows top to bottom).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 3` RGB bytes.
    pub rgb: Vec<u8>,
}

impl Image {
    /// A black frame.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            rgb: vec![0; width as usize * height as usize * 3],
        }
    }

    /// A frame from an RGBA buffer (`RgbaBuffer::pixels`): alpha is dropped.
    pub fn from_rgba(width: u32, height: u32, rgba: &[u8]) -> Self {
        let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);

        for pixel in rgba.chunks_exact(4) {
            rgb.extend_from_slice(&pixel[..3]);
        }

        Self { width, height, rgb }
    }

    /// The number of pixels.
    pub fn pixels(&self) -> usize {
        self.width as usize * self.height as usize
    }

    /// The pixel `(x, y)`.
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 3]> {
        if x >= self.width || y >= self.height {
            return None;
        }

        let offset = (y as usize * self.width as usize + x as usize) * 3;

        Some([self.rgb[offset], self.rgb[offset + 1], self.rgb[offset + 2]])
    }

    /// Sets a pixel (outside the frame it does nothing).
    pub fn set_pixel(&mut self, x: u32, y: u32, color: [u8; 3]) {
        if x >= self.width || y >= self.height {
            return;
        }

        let offset = (y as usize * self.width as usize + x as usize) * 3;
        self.rgb[offset..offset + 3].copy_from_slice(&color);
    }
}

// ---------------------------------------------------------------------------
// An RGBA frame (for export with transparency)
// ---------------------------------------------------------------------------

/// An RGBA frame (8 bits per channel, rows top to bottom).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbaImage {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 4` RGBA bytes.
    pub rgba: Vec<u8>,
}

impl RgbaImage {
    /// A fully transparent frame.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            rgba: vec![0; width as usize * height as usize * 4],
        }
    }

    /// The number of pixels.
    pub fn pixels(&self) -> usize {
        self.width as usize * self.height as usize
    }

    /// The pixel `(x, y)`.
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }

        let offset = (y as usize * self.width as usize + x as usize) * 4;

        Some([
            self.rgba[offset],
            self.rgba[offset + 1],
            self.rgba[offset + 2],
            self.rgba[offset + 3],
        ])
    }

    /// Sets a pixel (outside the frame it does nothing).
    pub fn set_pixel(&mut self, x: u32, y: u32, color: [u8; 4]) {
        if x >= self.width || y >= self.height {
            return;
        }

        let offset = (y as usize * self.width as usize + x as usize) * 4;
        self.rgba[offset..offset + 4].copy_from_slice(&color);
    }

    /// The frame is entirely opaque (alpha of every pixel is 255).
    pub fn is_opaque(&self) -> bool {
        self.rgba.chunks_exact(4).all(|pixel| pixel[3] == 255)
    }

    /// An RGB frame without alpha (transparent pixels become black).
    pub fn to_rgb(&self) -> Image {
        Image::from_rgba(self.width, self.height, &self.rgba)
    }
}

// ---------------------------------------------------------------------------
// Checksums
// ---------------------------------------------------------------------------

const fn crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut index = 0usize;

    while index < 256 {
        let mut value = index as u32;

        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 != 0 {
                0xEDB8_8320 ^ (value >> 1)
            } else {
                value >> 1
            };
            bit += 1;
        }

        table[index] = value;
        index += 1;
    }

    table
}

const CRC_TABLE: [u32; 256] = crc_table();

/// CRC32 (IEEE, as in PNG).
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;

    for byte in data {
        crc = CRC_TABLE[((crc ^ u32::from(*byte)) & 0xFF) as usize] ^ (crc >> 8);
    }

    crc ^ 0xFFFF_FFFF
}

/// Adler-32 (as in zlib).
pub fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65_521;

    let mut a = 1u32;
    let mut b = 0u32;

    for byte in data {
        a = (a + u32::from(*byte)) % MOD;
        b = (b + a) % MOD;
    }

    (b << 16) | a
}

// The `png` body is split by concern into private child modules (HR-2.2):
// the fixed-Huffman deflate/inflate, the encoder and the decoder. The checksums
// stay here, shared by all three. The public items of the children are re-exported
// below, so the `crate::png::*` paths are unchanged.
mod compress;
mod decode;
mod encode;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::decode::{compare, decode, read, write, write_rgba, FrameDiff};
pub use self::encode::{encode, encode_auto, encode_rgba};

// Internal entry points shared between the children: the encoder compresses,
// the decoder inflates.
use self::compress::{inflate, zlib_compress};

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(width: u32, height: u32) -> Image {
        let mut image = Image::new(width, height);

        for y in 0..height {
            for x in 0..width {
                let value = ((x * 7 + y * 13) % 251) as u8;
                image.set_pixel(
                    x,
                    y,
                    [value, value.wrapping_mul(3), value.wrapping_add(y as u8)],
                );
            }
        }

        image
    }

    #[test]
    fn png_roundtrip_preserves_every_pixel() {
        let image = sample(160, 120);
        let bytes = encode(&image);

        assert_eq!(&bytes[..8], &SIGNATURE);
        assert_eq!(&bytes[12..16], b"IHDR");

        let decoded = decode(&bytes).expect("PNG разбирается");

        assert_eq!(decoded, image);
    }

    #[test]
    fn palette_png_is_used_for_few_colors_and_roundtrips() {
        // 8-bit graphics: 4 colors → an indexed PNG (color type 3).
        let palette = [[10u8, 20, 30], [40, 50, 60], [255, 255, 255], [0, 0, 0]];
        let mut image = Image::new(64, 48);

        for y in 0..48 {
            for x in 0..64 {
                image.set_pixel(x, y, palette[((x / 8 + y / 8) % 4) as usize]);
            }
        }

        let bytes = encode(&image);

        assert_eq!(bytes[25], 3, "color type 3 (индексированный)");
        assert!(
            bytes.windows(4).any(|window| window == b"PLTE"),
            "есть палитра"
        );
        assert_eq!(decode(&bytes).expect("разбирается"), image);
        assert!(
            bytes.len() < 2_000,
            "четырёхцветный кадр 64×48: {} байт",
            bytes.len()
        );
    }

    #[test]
    fn many_colors_fall_back_to_truecolor() {
        let image = sample(64, 64);
        let bytes = encode(&image);

        assert_eq!(bytes[25], 2, "color type 2 (truecolor)");
        assert_eq!(decode(&bytes).expect("разбирается"), image);
    }

    #[test]
    fn flat_frame_compresses_well() {
        let mut image = Image::new(640, 480);
        image.rgb.fill(0x40);

        let bytes = encode(&image);

        assert!(
            bytes.len() < 8_000,
            "однотонный кадр 640×480: {} байт",
            bytes.len()
        );
        assert_eq!(decode(&bytes).expect("разбирается"), image);
    }

    #[test]
    fn crc_and_adler_catch_corruption() {
        let image = sample(32, 24);
        let mut bytes = encode(&image);

        let last = bytes.len() - 1;
        bytes[last] ^= 0xFF;

        assert!(decode(&bytes).is_err(), "порча IEND ловится CRC");
    }

    #[test]
    fn compare_counts_only_pixels_above_the_threshold() {
        let expected = Image::new(10, 10);
        let mut actual = expected.clone();

        actual.set_pixel(0, 0, [30, 0, 0]); // exactly the threshold — not a change
        actual.set_pixel(1, 0, [31, 0, 0]); // above the threshold

        let diff = compare(&expected, &actual, 30).expect("сверка");

        assert_eq!(diff.total, 100);
        assert_eq!(diff.changed, 1);
        assert_eq!(diff.max_delta, 31);
        assert_eq!(diff.image.pixel(1, 0), Some([0xC0, 0x20, 0x20]));
        assert_eq!(diff.image.pixel(0, 0), Some([0xFF, 0xFF, 0xFF]));
    }

    #[test]
    fn compare_rejects_different_sizes() {
        let left = Image::new(4, 4);
        let right = Image::new(5, 4);

        assert!(compare(&left, &right, 30).is_err());
    }

    #[test]
    fn rgba_conversion_drops_alpha() {
        let rgba = [1u8, 2, 3, 255, 4, 5, 6, 0];
        let image = Image::from_rgba(2, 1, &rgba);

        assert_eq!(image.rgb, vec![1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn adler32_matches_the_reference_value() {
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn png_files_roundtrip_through_the_filesystem() {
        let dir = std::env::temp_dir().join(format!("max_png_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp");
        let path = dir.join("frame.png");

        let image = sample(64, 48);
        write(&path, &image).expect("запись");
        assert_eq!(read(&path).expect("чтение"), image);

        std::fs::remove_dir_all(dir).ok();
    }
}
