//! Container format: errors, file metadata and the frame-header helpers.
//!
//! Split from `mve` under HR-2.2; behaviour-neutral.

use super::*;

/// MVE parse/decoding error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MveError {
    /// The file is shorter than the header.
    TooShort {
        /// Actual length.
        len: usize,
        /// Minimum required.
        needed: usize,
    },
    /// No `Interplay MVE File` signature.
    BadSignature,
    /// Magic/version/checksum did not match.
    BadHeader,
    /// A container record extends beyond the end of the file.
    TruncatedChunk {
        /// Record offset.
        offset: usize,
        /// Required end.
        needed: usize,
        /// Actual length.
        len: usize,
    },
    /// An opcode extends beyond the end of the record.
    TruncatedOpcode {
        /// Opcode offset.
        offset: usize,
        /// Required end.
        needed: usize,
        /// Actual length.
        len: usize,
    },
    /// The first video opcode appeared before the decoding map.
    MissingDecodingMap {
        /// Frame index.
        frame: usize,
    },
    /// A `VIDEO_DATA_10` frame has no change map (`SET_DECODING_MAP1`, opcode 0x0E).
    MissingChangeMap {
        /// Frame index.
        frame: usize,
    },
    /// The frame dimensions/coordinates do not fit into the buffer.
    BadFrameRect {
        /// Frame index.
        frame: usize,
        /// x offset (in pixels).
        x: u16,
        /// y offset (in pixels).
        y: u16,
        /// Width (in pixels).
        width: u16,
        /// Height (in pixels).
        height: u16,
    },
    /// The decoding map is shorter than `width*height/2` bytes.
    BadDecodingMap {
        /// Frame index.
        frame: usize,
        /// Minimum required length.
        needed: usize,
        /// Actual length.
        len: usize,
    },
    /// The change map (`SET_DECODING_MAP1`) is shorter than `width*height/8` bytes.
    BadChangeMap {
        /// Frame index.
        frame: usize,
        /// Minimum required length.
        needed: usize,
        /// Actual length.
        len: usize,
    },
    /// The video opcode is shorter than the 14-byte header.
    TruncatedVideoHeader {
        /// Frame index.
        frame: usize,
        /// Actual length.
        len: usize,
    },
    /// The block stream is cut off.
    TruncatedVideo {
        /// Frame index.
        frame: usize,
    },
    /// Video format `0x06`/`0x10` is not supported (M.A.X. resources use `0x11`).
    UnsupportedVideoFormat {
        /// Opcode format.
        format: u8,
    },
    /// Unknown block code (does not occur in the resources).
    UnsupportedBlock {
        /// Frame index.
        frame: usize,
        /// Block code.
        opcode: u8,
    },
    /// There is no video in the file (no `INIT_VIDEO_BUFFERS`/`VIDEO_DATA`).
    NoVideo,
}

impl fmt::Display for MveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort { len, needed } => write!(
                f,
                "MVE слишком короткий: {len} байт (нужно минимум {needed})"
            ),
            Self::BadSignature => write!(f, "нет подписи Interplay MVE"),
            Self::BadHeader => write!(f, "magic/version/checksum MVE не совпали"),
            Self::TruncatedChunk {
                offset,
                needed,
                len,
            } => write!(
                f,
                "запись на 0x{offset:X} требует {needed} байт, файл {len}"
            ),
            Self::TruncatedOpcode {
                offset,
                needed,
                len,
            } => write!(
                f,
                "опкод на 0x{offset:X} требует {needed} байт, запись {len}"
            ),
            Self::MissingDecodingMap { frame } => {
                write!(f, "кадр {frame}: видео без карты декодирования")
            }
            Self::BadFrameRect {
                frame,
                x,
                y,
                width,
                height,
            } => write!(
                f,
                "кадр {frame}: прямоугольник ({x},{y}) {width}×{height} вне буфера"
            ),
            Self::BadDecodingMap { frame, needed, len } => write!(
                f,
                "кадр {frame}: карта декодирования {len} байт (нужно {needed})"
            ),
            Self::MissingChangeMap { frame } => {
                write!(f, "кадр {frame}: VIDEO_DATA_10 без карты изменений")
            }
            Self::BadChangeMap { frame, needed, len } => write!(
                f,
                "кадр {frame}: карта изменений {len} байт (нужно {needed})"
            ),
            Self::TruncatedVideoHeader { frame, len } => write!(
                f,
                "кадр {frame}: видео-опкод {len} байт (нужен заголовок 14)"
            ),
            Self::TruncatedVideo { frame } => {
                write!(f, "кадр {frame}: поток блоков обрывается")
            }
            Self::UnsupportedVideoFormat { format } => {
                write!(f, "формат видео 0x{format:02X} не поддержан")
            }
            Self::UnsupportedBlock { frame, opcode } => {
                write!(f, "кадр {frame}: неизвестный код блока {opcode}")
            }
            Self::NoVideo => write!(f, "в MVE нет видео"),
        }
    }
}

impl std::error::Error for MveError {}

/// MVE file passport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MveInfo {
    /// Frame width in pixels (`width_blocks * 8`).
    pub width: u16,
    /// Frame height in pixels (`height_blocks * fqty * 8`).
    pub height: u16,
    /// Number of video frames (all video-data opcodes).
    pub frame_count: usize,
    /// Frame duration in microseconds (`rate * divider`).
    pub frame_delay_us: u32,
    /// Video format of the first frame (`0x11` in `maxint.mve`).
    ///
    /// A container may mix formats; the decoder dispatches per frame, this field
    /// is the file's passport (C4).
    pub video_format: u8,
    /// Distinct video formats of the file, in order of appearance.
    pub video_formats: [u8; 3],
    /// How many of [`Self::video_formats`] entries are used.
    pub video_format_count: u8,
    /// Audio track format (`ALLOC_AUDIO_BUFFERS`), `None` — the movie is silent.
    pub audio: Option<MveAudioFormat>,
}

impl MveInfo {
    /// Frame duration in seconds.
    pub fn frame_delay_seconds(&self) -> f32 {
        if self.frame_delay_us == 0 {
            DEFAULT_FRAME_DELAY_US as f32 / 1_000_000.0
        } else {
            self.frame_delay_us as f32 / 1_000_000.0
        }
    }

    /// Frames per second (for logs/tests).
    pub fn frames_per_second(&self) -> f32 {
        1.0 / self.frame_delay_seconds()
    }

    /// Video formats of the file actually used by frames.
    pub fn used_video_formats(&self) -> &[u8] {
        &self.video_formats[..usize::from(self.video_format_count).min(3)]
    }

    /// Whether the file has an audio track.
    pub fn has_audio(&self) -> bool {
        self.audio.is_some()
    }
}

pub(crate) fn expected_checksum(version: u16) -> u16 {
    (!version).wrapping_add(0x1234)
}

pub(crate) fn parse_frame_header(data: &[u8], offset: usize) -> FrameHeader {
    let word = |index: usize| -> u16 {
        u16::from_le_bytes([data[offset + index * 2], data[offset + index * 2 + 1]])
    };

    FrameHeader {
        x: word(2),
        y: word(3),
        width: word(4),
        height: word(5),
        flags: word(6),
    }
}
