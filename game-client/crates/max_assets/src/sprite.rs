//! Multi-frame sprites of M.A.X. — bodies of RES resources with tags `COMMTWR`…`WALDO`
//! and `S_*` (shadows).
//!
//! The format is described in `origins/max-original-dasm/formats/spw.md` (important: the `*.SPW` files in
//! the game directory are RIFF/WAVE sounds, not sprites, §1):
//!
//! ```text
//! ImageMultiHeader:
//! +0x00  u16 image_count
//! +0x02  u32 frame_offset[image_count]   — frame offsets FROM THE START OF THE SPRITE
//!
//! ImageMultiFrameHeader (at frame_offset[i]):
//! +0x00  i16 width, i16 height, i16 hotx, i16 hoty
//! +0x08  u32 row_offset[height]          — row offsets FROM THE START OF THE SPRITE
//!
//! sprite row: {u8 skip, u8 count, u8 pixels[count]}*, 0xFF — end of row
//! shadow row:    {u8 skip, u8 count}*,                     0xFF — end of row
//! ```
//!
//! Key properties of the format reproduced here (§4, §9):
//! * transparency is **structural**: skipped pixels are absent from the file,
//!   so [`SpriteFrame::pixels`] stores `None` in their place;
//! * the sum of `skip + count` over the runs of a row may be less than `width` —
//!   the tail of the row is transparent and not recorded in the file (`TANK` frame 0: 39 of 44, §4.2);
//! * the `0xFF` byte is a row terminator only in the position of the `skip` counter; inside
//!   the pixel field it is allowed and is read as an ordinary palette index (§4.1);
//! * a run with `count == 0` is valid ("skip only");
//! * in shadow frames there are no pixel bytes at all: a run is a pair of counters
//!   `{skip, count}`, so the shadow decodes into a darkening mask (§4.3);
//! * sprites have neither a signature nor flags — "shadow or not" is determined
//!   only by the resource tag, so the mode is set by the [`decode`] parameter.
//!
//! The decoder does not panic on corrupt data: structural errors are returned as
//! [`SpriteError`]; reading past the resource boundary is impossible (§9.13).

use std::fmt;

/// Sprite header size: `u16 image_count`.
pub const HEADER_SIZE: usize = 2;
/// Frame header size: 4 × `i16` (width, height, hotx, hoty).
pub const FRAME_HEADER_SIZE: usize = 8;
/// Row terminator (`row_delimiter` in `Gfx_DecodeSprite`).
pub const ROW_DELIMITER: u8 = 0xFF;
/// How many colors are in the palette (a pixel index is `u8`).
pub const PALETTE_SIZE: usize = 256;
/// Upper bound on the pixels of one frame: protection against OOM on a corrupt header.
pub const MAX_FRAME_PIXELS: usize = 16 * 1024 * 1024;

// The `sprite` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::sprite::*` paths are unchanged.
mod decode;
mod frame;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::decode::decode;
pub use self::decode::decode_shadow;
pub use self::decode::decode_sprite;
pub use self::frame::DecodedSprite;
pub use self::frame::FrameInfo;
pub use self::frame::ShadowFrame;
pub use self::frame::ShadowSheet;
pub use self::frame::SpriteFrame;
pub use self::frame::SpriteRow;
pub use self::frame::SpriteRun;
pub use self::frame::SpriteSheet;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Sprite body parsing error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpriteError {
    /// The body is shorter than the two-byte `image_count`.
    TooShort {
        /// Actual length of the resource body.
        len: usize,
        /// Minimum required length.
        needed: usize,
    },
    /// `image_count == 0` — the sprite has no frames at all (§9.13).
    ZeroImages,
    /// The frame offset table does not fit into the resource body.
    OffsetTableTruncated {
        /// `image_count` from the header.
        image_count: u16,
        /// Required end of the table (in bytes from the start of the sprite).
        needed: usize,
        /// Actual body length.
        len: usize,
    },
    /// `frame_offset[i]` points beyond the resource body.
    FrameOutOfBounds {
        /// Frame index.
        frame: usize,
        /// Frame offset from the table.
        offset: u32,
        /// Actual body length.
        len: usize,
    },
    /// The frame header or the row offset table does not fit into the body.
    FrameTruncated {
        /// Frame index.
        frame: usize,
        /// Frame offset.
        offset: u32,
        /// Required end of the frame header together with the row table.
        needed: usize,
        /// Actual body length.
        len: usize,
    },
    /// The frame dimensions are not positive (`width <= 0` or `height <= 0`).
    BadDimensions {
        /// Frame index.
        frame: usize,
        /// `width` from the frame header.
        width: i16,
        /// `height` from the frame header.
        height: i16,
    },
    /// The frame requires more pixels than [`MAX_FRAME_PIXELS`] — the header is corrupt.
    FrameTooLarge {
        /// Frame index.
        frame: usize,
        /// `width` from the frame header.
        width: u16,
        /// `height` from the frame header.
        height: u16,
    },
    /// `row_offset[y]` points beyond the resource body.
    RowOutOfBounds {
        /// Frame index.
        frame: usize,
        /// Row index.
        row: usize,
        /// Row offset from the table.
        offset: u32,
        /// Actual body length.
        len: usize,
    },
    /// The row did not end with the `0xFF` terminator before the end of the resource body.
    RowUnterminated {
        /// Frame index.
        frame: usize,
        /// Row index.
        row: usize,
        /// Row offset.
        offset: u32,
        /// Actual body length.
        len: usize,
    },
    /// The counter pair `{skip, count}` or the terminator byte is cut off by the end of the body.
    RunHeaderTruncated {
        /// Frame index.
        frame: usize,
        /// Row index.
        row: usize,
        /// Read offset.
        offset: usize,
        /// Actual body length.
        len: usize,
    },
    /// The pixel field of a run is cut off by the end of the resource body.
    PixelPayloadTruncated {
        /// Frame index.
        frame: usize,
        /// Row index.
        row: usize,
        /// Read offset.
        offset: usize,
        /// Actual body length.
        len: usize,
    },
    /// The sum of `skip + count` over the runs of a row exceeds `width` (§4.2).
    RowOverrun {
        /// Frame index.
        frame: usize,
        /// Row index.
        row: usize,
        /// Accumulated x position after the run.
        x: u32,
        /// `width` of the frame.
        width: u16,
    },
}

impl fmt::Display for SpriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort { len, needed } => write!(
                f,
                "спрайт слишком короткий: {len} байт (нужно минимум {needed})"
            ),
            Self::ZeroImages => write!(f, "image_count = 0: в спрайте нет кадров"),
            Self::OffsetTableTruncated {
                image_count,
                needed,
                len,
            } => write!(
                f,
                "таблица смещений кадров ({image_count} записей) требует {needed} байт, тело {len}"
            ),
            Self::FrameOutOfBounds { frame, offset, len } => write!(
                f,
                "кадр {frame}: смещение 0x{offset:X} за концом спрайта (0x{len:X})"
            ),
            Self::FrameTruncated {
                frame,
                offset,
                needed,
                len,
            } => write!(
                f,
                "кадр {frame} (0x{offset:X}): заголовок со строками требует {needed} байт, тело {len}"
            ),
            Self::BadDimensions {
                frame,
                width,
                height,
            } => write!(
                f,
                "кадр {frame}: неположительные размеры {width}×{height}"
            ),
            Self::FrameTooLarge {
                frame,
                width,
                height,
            } => write!(
                f,
                "кадр {frame}: размеры {width}×{height} превышают предел в {MAX_FRAME_PIXELS} пикселей"
            ),
            Self::RowOutOfBounds {
                frame,
                row,
                offset,
                len,
            } => write!(
                f,
                "кадр {frame} строка {row}: смещение 0x{offset:X} за концом спрайта (0x{len:X})"
            ),
            Self::RowUnterminated {
                frame,
                row,
                offset,
                len,
            } => write!(
                f,
                "кадр {frame} строка {row} (0x{offset:X}): нет терминатора 0xFF до конца тела (0x{len:X})"
            ),
            Self::RunHeaderTruncated {
                frame,
                row,
                offset,
                len,
            } => write!(
                f,
                "кадр {frame} строка {row}: пара счётчиков на 0x{offset:X} обрывается концом тела (0x{len:X})"
            ),
            Self::PixelPayloadTruncated {
                frame,
                row,
                offset,
                len,
            } => write!(
                f,
                "кадр {frame} строка {row}: пиксели прогона на 0x{offset:X} обрываются концом тела (0x{len:X})"
            ),
            Self::RowOverrun {
                frame,
                row,
                x,
                width,
            } => write!(
                f,
                "кадр {frame} строка {row}: прогоны выходят за width={width} (x={x})"
            ),
        }
    }
}

impl std::error::Error for SpriteError {}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "sprite_tests.rs"]
mod tests;
