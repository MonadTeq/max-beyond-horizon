//! FLC/FLI — Autodesk FLIC animations (`*.FLC` next to `MAX.RES`).
//!
//! Oracle — `origins/max-cpp-port/src/flicsmgr.cpp` (decoder `flicsmgr_*`) and
//! `game_manager.cpp::GameManager_MenuCreateFlic`/`AdvanceFlic` (the
//! `WINDOW_CORNER_FLIC` portrait). The format is described in the public Autodesk
//! FLIC specification (`flic.htm`): a 128-byte header, then frames with a 16-byte
//! header, and chunks inside a frame.
//!
//! ```text
//! +0x00 u32 size            — file size (matches in the reference files)
//! +0x04 u16 type            — 0xAF12 (FLC) / 0xAF11 (FLI; not supported)
//! +0x06 u16 frames          — number of frames
//! +0x08 u16 width, +0x0A height, +0x0C depth, +0x0E flags
//! +0x10 u32 speed           — ms per frame (in MAX.RES: 71, for 128×256 — 67)
//! +0x50 u32 oframe1         — offset of the first frame
//! +0x54 u32 oframe2         — offset of the second frame (ring frame)
//! ```
//!
//! Frame: `u32 size` (including the header), `u16 type = 0xF1FA`, `u16 chunks`,
//! 8 bytes of reserve. Chunk: `u32 size` (including the 6-byte header, the size
//! is even), `u16 type`, then the body.
//!
//! | Chunk | ID | What it does |
//! |---|---|---|
//! | `COLOR_256` | 4 | palette: `u16 packets`, packets `u8 skip, u8 count (0→256), count×RGB` |
//! | `DELTA_FLC` | 7 | word-based delta (`FLI_SS2`): rows, optional words, packets `u8 skip, i8 words` |
//! | `COLOR_64` | 11 | palette in 6-bit components |
//! | `DELTA_FLI` | 12 | byte-based delta (`FLI_LC`): `u16 first_line, u16 lines`, packets `u8 skip, i8 count` |
//! | `BLACK` | 13 | frame to black |
//! | `BYTE_RUN` | 15 | full RLE frame: per row `u8 packets`, then `i8 count` + byte/literals |
//! | `LITERAL` | 16 | full frame without compression (`width*height` bytes) |
//! | `PSTAMP` | 18 | "postage stamp" (preview) — ignored in the C++ port |
//!
//! # Differences from the C++ port (and why they are safe)
//!
//! * **Bounds are checked**: C++ reads with `memcpy` without length control, our
//!   decoder returns [`FlicError`] instead of a panic/heap corruption. On all 71
//!   MAX.RES resources both decoders give identical pixels (`flic_vectors`).
//! * **`DELTA_FLI` (12) is implemented**: C++ does not have it, and it does not occur
//!   in the 71 MAX.RES resources — it is needed only for format completeness.
//! * **Palette chunks accumulate in 6-bit form** — like the system palette of the
//!   C++ port: `COLOR_256` bytes are shifted `>> 2`, `COLOR_64` are already 6-bit
//!   (for 8-bit RGB multiply by 4). The palette is not applied to the portrait:
//!   `load_flic_palette = 0` in `GameManager_MenuCreateFlic`, the frame indices go
//!   through the window palette (`FRAMEPIC`). The palette is needed for format completeness and
//!   future screens with `load_flic_palette = 1`.
//! * **`PSTAMP` is skipped** (like `default:` in C++), but its size
//!   is validated.
//!
//! The frames are delta-encoded: frame `N` requires applying frames `0..=N`.
//! [`Flic::decode_frame`] does this from scratch (deterministically, without state),
//! [`FlicPlayer`] — incrementally, like `flicsmgr_advance_animation`.
//!
//! Format errors are returned as values; there are no panics on corrupt data:
//! `#![forbid(unsafe_code)]` in the crate and checks on every read.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// FLIC header size (`sizeof(FlicHeader)` in the C++ port).
pub const FLIC_HEADER_SIZE: usize = 128;
/// Frame header size (`sizeof(FrameHeader)`).
pub const FLIC_FRAME_HEADER_SIZE: usize = 16;
/// Chunk header size (`sizeof(FlicChunkHeader)`).
pub const FLIC_CHUNK_HEADER_SIZE: usize = 6;
/// FLC signature (`FLICSMGR_FLC_TYPE`).
pub const FLC_MAGIC: u16 = 0xAF12;
/// FLI signature (`FLICSMGR_FLI_TYPE`) — the format is not supported.
pub const FLI_MAGIC: u16 = 0xAF11;
/// Frame type (`FLICSMGR_FRAME_TYPE`).
pub const FRAME_MAGIC: u16 = 0xF1FA;
/// Colors in the palette.
pub const FLIC_PALETTE_SIZE: usize = 256;

/// Frame palette: 256 × RGB in 6-bit form (like the system palette of the C++ port;
/// for 8-bit RGB multiply the components by 4).
pub type FlicPalette = [[u8; 3]; FLIC_PALETTE_SIZE];

// The `flic` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::flic::*` paths are unchanged.
mod decode;
mod parse;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::decode::FlicFrame;
pub use self::parse::FlicHeader;
pub(crate) use self::parse::Reader;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// FLC parse/decoding error.
#[derive(Debug)]
pub enum FlicError {
    /// The file cannot be read.
    Io {
        /// The path that was being read.
        path: PathBuf,
        /// Reason from the OS.
        source: io::Error,
    },
    /// Less data than needed for the header.
    TooShort {
        /// Actual length.
        len: usize,
        /// Minimum required length.
        needed: usize,
    },
    /// The signature is not `0xAF12`.
    BadMagic {
        /// The signature found.
        found: u16,
    },
    /// Zero frames in the header — nothing to animate.
    NoFrames,
    /// Zero or unreasonably large frame dimensions.
    BadGeometry {
        /// Width from the header.
        width: u16,
        /// Height from the header.
        height: u16,
    },
    /// A frame with that number does not exist.
    FrameIndex {
        /// The requested number.
        index: usize,
        /// How many frames are in the file.
        frames: usize,
    },
    /// Structural error in a frame.
    Frame {
        /// Frame number.
        index: usize,
        /// Offset of the frame in the file.
        offset: usize,
        /// What exactly is wrong.
        reason: FrameError,
    },
    /// Structural error while reading/decoding.
    Format {
        /// Offset in the file where the error was detected.
        offset: usize,
        /// What was expected.
        what: &'static str,
    },
}

/// What is wrong with the frame.
#[derive(Debug)]
pub enum FrameError {
    /// The frame extends beyond the end of the file.
    Truncated {
        /// Bytes needed.
        needed: usize,
        /// Bytes available.
        available: usize,
    },
    /// The frame type is not `0xF1FA`.
    BadType {
        /// The type found.
        found: u16,
    },
    /// The frame size is smaller than the header.
    BadSize {
        /// The size found.
        size: u32,
    },
    /// The chunk extends beyond the frame bounds or has a zero size.
    BadChunk {
        /// Chunk number in the frame.
        index: usize,
        /// Chunk offset.
        offset: usize,
        /// What is wrong.
        reason: &'static str,
    },
    /// Unknown/unsupported chunk type.
    UnknownChunk {
        /// Chunk number in the frame.
        index: usize,
        /// Chunk type.
        kind: u16,
    },
}

impl fmt::Display for FlicError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => {
                write!(f, "не удалось прочитать {}: {source}", path.display())
            }
            Self::TooShort { len, needed } => write!(
                f,
                "FLC слишком короткий: {len} байт (нужно минимум {needed})"
            ),
            Self::BadMagic { found } => write!(
                f,
                "некорректная сигнатура FLC: ожидалось 0xAF12, получено 0x{found:04X}"
            ),
            Self::NoFrames => write!(f, "в заголовке FLC ноль кадров"),
            Self::BadGeometry { width, height } => {
                write!(f, "некорректный размер кадра FLC: {width}×{height}")
            }
            Self::FrameIndex { index, frames } => {
                write!(f, "кадр {index} за пределами FLC: всего кадров {frames}")
            }
            Self::Frame {
                index,
                offset,
                reason,
            } => write!(f, "кадр {index} (смещение {offset}): {reason}"),
            Self::Format { offset, what } => {
                write!(f, "битые данные FLC на смещении {offset}: {what}")
            }
        }
    }
}

impl std::error::Error for FlicError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { needed, available } => {
                write!(f, "кадр обрезан: нужно {needed} байт, доступно {available}")
            }
            Self::BadType { found } => write!(f, "тип кадра не 0xF1FA, а 0x{found:04X}"),
            Self::BadSize { size } => {
                write!(f, "размер кадра {size} меньше {FLIC_FRAME_HEADER_SIZE}")
            }
            Self::BadChunk {
                index,
                offset,
                reason,
            } => write!(f, "чанк {index} (смещение {offset}): {reason}"),
            Self::UnknownChunk { index, kind } => {
                write!(f, "чанк {index}: неизвестный тип 0x{kind:04X}")
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Shared state
// ---------------------------------------------------------------------------

/// Frame bounds in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FrameSpan {
    offset: usize,
    size: usize,
    chunks: u16,
}

/// Indexed frame canvas: `width × height` bytes of palette indices.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Canvas {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

/// Parsed FLC file: header, found frames, raw bytes.
#[derive(Debug, Clone)]
pub struct Flic {
    header: FlicHeader,
    frames: Vec<FrameSpan>,
    data: Vec<u8>,
}

/// Incremental frame player — a port of `flicsmgr_advance_animation`:
/// frames are applied one by one, without re-decoding from scratch.
#[derive(Debug, Clone)]
pub struct FlicPlayer<'a> {
    flic: &'a Flic,
    canvas: Canvas,
    palette: FlicPalette,
    frame_index: usize,
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "flic_tests.rs"]
mod tests;
