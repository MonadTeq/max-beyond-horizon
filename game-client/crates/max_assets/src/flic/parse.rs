//! The FLIC header, the bounds-checked reader and the frame index of a file.
//!
//! Split from `flic` under HR-2.2; behaviour-neutral.

use super::*;

/// FLIC header (128 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlicHeader {
    /// File size from the header.
    pub size: u32,
    /// `0xAF12` (FLC) or `0xAF11` (FLI).
    pub kind: u16,
    /// Number of frames.
    pub frames: u16,
    /// Frame width.
    pub width: u16,
    /// Frame height.
    pub height: u16,
    /// Color depth (8).
    pub depth: u16,
    /// Flags (3 in the MAX resources).
    pub flags: u16,
    /// Frame delay in milliseconds (`speed`).
    pub speed_ms: u32,
    /// Offset of the first frame.
    pub first_frame: u32,
    /// Offset of the second frame (`oframe2`).
    pub second_frame: u32,
}

/// Byte cursor with bounds checks.
pub(crate) struct Reader<'a> {
    data: &'a [u8],
    pub(crate) pos: usize,
    base: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(data: &'a [u8], pos: usize) -> Self {
        Self {
            data,
            pos,
            base: pos,
        }
    }

    pub(crate) fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    pub(crate) fn offset(&self) -> usize {
        self.pos
    }

    pub(crate) fn take(&mut self, count: usize) -> Result<&'a [u8], FlicError> {
        let end = self.pos.checked_add(count).ok_or(FlicError::Format {
            offset: self.base,
            what: "переполнение смещения",
        })?;

        if end > self.data.len() {
            return Err(FlicError::Format {
                offset: self.pos,
                what: "данные обрезаны",
            });
        }

        let slice = &self.data[self.pos..end];
        self.pos = end;

        Ok(slice)
    }

    pub(crate) fn u8(&mut self) -> Result<u8, FlicError> {
        Ok(self.take(1)?[0])
    }

    pub(crate) fn i8(&mut self) -> Result<i8, FlicError> {
        Ok(self.u8()? as i8)
    }

    pub(crate) fn u16(&mut self) -> Result<u16, FlicError> {
        let bytes = self.take(2)?;

        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    pub(crate) fn i16(&mut self) -> Result<i16, FlicError> {
        Ok(self.u16()? as i16)
    }

    pub(crate) fn u32(&mut self) -> Result<u32, FlicError> {
        let bytes = self.take(4)?;

        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }
}

impl Flic {
    /// Parses an FLC from bytes: header + frame list (without decoding).
    ///
    /// # Errors
    ///
    /// [`FlicError::BadMagic`] — not `0xAF12` (FLI is not supported, as in C++),
    /// [`FlicError::NoFrames`], [`FlicError::BadGeometry`], as well as structural
    /// frame errors ([`FlicError::Frame`]).
    pub fn parse(bytes: &[u8]) -> Result<Self, FlicError> {
        if bytes.len() < FLIC_HEADER_SIZE {
            return Err(FlicError::TooShort {
                len: bytes.len(),
                needed: FLIC_HEADER_SIZE,
            });
        }

        let header = FlicHeader {
            size: u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            kind: u16::from_le_bytes([bytes[4], bytes[5]]),
            frames: u16::from_le_bytes([bytes[6], bytes[7]]),
            width: u16::from_le_bytes([bytes[8], bytes[9]]),
            height: u16::from_le_bytes([bytes[10], bytes[11]]),
            depth: u16::from_le_bytes([bytes[12], bytes[13]]),
            flags: u16::from_le_bytes([bytes[14], bytes[15]]),
            speed_ms: u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]),
            first_frame: u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]),
            second_frame: u32::from_le_bytes([bytes[84], bytes[85], bytes[86], bytes[87]]),
        };

        if header.kind != FLC_MAGIC {
            return Err(FlicError::BadMagic { found: header.kind });
        }

        if header.frames == 0 {
            return Err(FlicError::NoFrames);
        }

        if header.width == 0 || header.height == 0 {
            return Err(FlicError::BadGeometry {
                width: header.width,
                height: header.height,
            });
        }

        let mut frames = Vec::with_capacity(usize::from(header.frames));
        let mut offset = header.first_frame as usize;

        for index in 0..usize::from(header.frames) {
            let span = Self::frame_span(bytes, offset, index)?;
            offset = span.offset.checked_add(span.size).ok_or(FlicError::Frame {
                index,
                offset: span.offset,
                reason: FrameError::BadSize { size: 0 },
            })?;
            frames.push(span);
        }

        Ok(Self {
            header,
            frames,
            data: bytes.to_vec(),
        })
    }

    /// Reads and parses an FLC file.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, FlicError> {
        let path = path.as_ref();
        let bytes = fs::read(path).map_err(|source| FlicError::Io {
            path: path.to_path_buf(),
            source,
        })?;

        Self::parse(&bytes)
    }

    fn frame_span(bytes: &[u8], offset: usize, index: usize) -> Result<FrameSpan, FlicError> {
        if offset + FLIC_FRAME_HEADER_SIZE > bytes.len() {
            return Err(FlicError::Frame {
                index,
                offset,
                reason: FrameError::Truncated {
                    needed: offset + FLIC_FRAME_HEADER_SIZE,
                    available: bytes.len(),
                },
            });
        }

        let size = u32::from_le_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]);
        let kind = u16::from_le_bytes([bytes[offset + 4], bytes[offset + 5]]);
        let chunks = u16::from_le_bytes([bytes[offset + 6], bytes[offset + 7]]);

        if kind != FRAME_MAGIC {
            return Err(FlicError::Frame {
                index,
                offset,
                reason: FrameError::BadType { found: kind },
            });
        }

        if (size as usize) < FLIC_FRAME_HEADER_SIZE {
            return Err(FlicError::Frame {
                index,
                offset,
                reason: FrameError::BadSize { size },
            });
        }

        let size = size as usize;

        if offset + size > bytes.len() {
            return Err(FlicError::Frame {
                index,
                offset,
                reason: FrameError::Truncated {
                    needed: offset + size,
                    available: bytes.len(),
                },
            });
        }

        Ok(FrameSpan {
            offset,
            size,
            chunks,
        })
    }

    /// Header.
    #[inline]
    pub fn header(&self) -> &FlicHeader {
        &self.header
    }

    /// Frame width.
    #[inline]
    pub fn width(&self) -> usize {
        usize::from(self.header.width)
    }

    /// Frame height.
    #[inline]
    pub fn height(&self) -> usize {
        usize::from(self.header.height)
    }

    /// Number of frames (from the header).
    #[inline]
    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }

    /// Frame duration from the header (ms); for the portrait C++ does not use it
    /// (the animation runs at a fixed 15 FPS).
    #[inline]
    pub fn speed_ms(&self) -> u32 {
        self.header.speed_ms
    }

    /// File size from the header.
    #[inline]
    pub fn declared_size(&self) -> u32 {
        self.header.size
    }

    /// Raw bytes of the file.
    #[inline]
    pub fn bytes(&self) -> &[u8] {
        &self.data
    }

    /// Animated FLC (`frames > 1`); C++ treats single frames as static.
    #[inline]
    pub fn is_animated(&self) -> bool {
        self.frames.len() > 1
    }

    /// Frame offsets (for tests/diagnostics): `(offset, size, chunks)`.
    pub fn frame_spans(&self) -> Vec<(usize, usize, u16)> {
        self.frames
            .iter()
            .map(|span| (span.offset, span.size, span.chunks))
            .collect()
    }
}
