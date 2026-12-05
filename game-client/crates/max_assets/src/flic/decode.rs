//! Frame and chunk decoding: the canvas, the palette/delta/byte-run chunks and the player.
//!
//! Split from `flic` under HR-2.2; behaviour-neutral.

use super::*;

impl Canvas {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; width * height],
        }
    }

    fn set(&mut self, x: usize, y: usize, value: u8) -> Result<(), FlicError> {
        if x >= self.width || y >= self.height {
            return Err(FlicError::Format {
                offset: y * self.width + x,
                what: "пиксель за пределами кадра",
            });
        }

        self.pixels[y * self.width + x] = value;

        Ok(())
    }

    fn run(&mut self, x: usize, y: usize, value: u8, count: usize) -> Result<(), FlicError> {
        if x + count > self.width || y >= self.height {
            return Err(FlicError::Format {
                offset: y * self.width + x,
                what: "серия пикселей выходит за строку кадра",
            });
        }

        let start = y * self.width + x;
        self.pixels[start..start + count].fill(value);

        Ok(())
    }

    fn copy(&mut self, x: usize, y: usize, bytes: &[u8]) -> Result<(), FlicError> {
        if x + bytes.len() > self.width || y >= self.height {
            return Err(FlicError::Format {
                offset: y * self.width + x,
                what: "литералы выходят за строку кадра",
            });
        }

        let start = y * self.width + x;
        self.pixels[start..start + bytes.len()].copy_from_slice(bytes);

        Ok(())
    }

    /// Fills the frame with one index (`BLACK` = 0).
    fn fill(&mut self, value: u8) {
        self.pixels.fill(value);
    }
}

/// One frame after decoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlicFrame {
    /// Width.
    pub width: usize,
    /// Height.
    pub height: usize,
    /// Palette indices, row by row.
    pub pixels: Vec<u8>,
    /// Palette after applying all chunks up to and including this frame.
    pub palette: FlicPalette,
}

impl FlicFrame {
    /// RGBA pixels of the frame via the window system palette (like C++ `win_draw_rect`:
    /// the frame indices are translated by the current screen palette).
    ///
    /// `palette` — 256 colors `[r, g, b, a]`; for the portrait this is the
    /// `FRAMEPIC` palette (`crate::panels::UiPalette`), because C++ draws the FLIC
    /// into the 8-bit window buffer without replacing the system palette.
    pub fn rgba(&self, palette: &[[u8; 4]; FLIC_PALETTE_SIZE]) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pixels.len() * 4);

        for &index in &self.pixels {
            out.extend_from_slice(&palette[usize::from(index)]);
        }

        out
    }

    /// Number of pixels.
    #[inline]
    pub fn len(&self) -> usize {
        self.pixels.len()
    }

    /// Empty frame (never occurs in a valid FLC, needed for `clippy`).
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.pixels.is_empty()
    }
}

impl Flic {
    /// Decodes frame `index` from scratch: applies frames `0..=index`.
    ///
    /// # Errors
    ///
    /// [`FlicError::FrameIndex`] — no such frame; [`FlicError::Format`] /
    /// [`FlicError::Frame`] — corrupt data.
    pub fn decode_frame(&self, index: usize) -> Result<FlicFrame, FlicError> {
        if index >= self.frames.len() {
            return Err(FlicError::FrameIndex {
                index,
                frames: self.frames.len(),
            });
        }

        let mut canvas = Canvas::new(self.width(), self.height());
        let mut palette: FlicPalette = [[0; 3]; FLIC_PALETTE_SIZE];

        for (frame_index, span) in self.frames[..=index].iter().enumerate() {
            self.decode_span(span, frame_index, &mut canvas, &mut palette)?;
        }

        Ok(FlicFrame {
            width: canvas.width,
            height: canvas.height,
            pixels: canvas.pixels,
            palette,
        })
    }

    /// Decodes all frames in sequence (for tests and animation precomputation).
    pub fn decode_all(&self) -> Result<Vec<FlicFrame>, FlicError> {
        let mut canvas = Canvas::new(self.width(), self.height());
        let mut palette: FlicPalette = [[0; 3]; FLIC_PALETTE_SIZE];
        let mut out = Vec::with_capacity(self.frames.len());

        for (index, span) in self.frames.iter().enumerate() {
            self.decode_span(span, index, &mut canvas, &mut palette)?;
            out.push(FlicFrame {
                width: canvas.width,
                height: canvas.height,
                pixels: canvas.pixels.clone(),
                palette,
            });
        }

        Ok(out)
    }

    /// Palette after all frames (6-bit components, like the system palette of the
    /// C++ port).
    pub fn palette(&self) -> Result<FlicPalette, FlicError> {
        let mut canvas = Canvas::new(self.width(), self.height());
        let mut palette: FlicPalette = [[0; 3]; FLIC_PALETTE_SIZE];

        for (index, span) in self.frames.iter().enumerate() {
            self.decode_span(span, index, &mut canvas, &mut palette)?;
        }

        Ok(palette)
    }

    /// Applies the chunks of one frame.
    fn decode_span(
        &self,
        span: &FrameSpan,
        index: usize,
        canvas: &mut Canvas,
        palette: &mut FlicPalette,
    ) -> Result<(), FlicError> {
        let frame_end = span.offset + span.size;
        let mut reader = Reader::new(
            &self.data[..frame_end],
            span.offset + FLIC_FRAME_HEADER_SIZE,
        );

        for chunk_index in 0..usize::from(span.chunks) {
            let chunk_offset = reader.offset();

            if reader.remaining() < FLIC_CHUNK_HEADER_SIZE {
                return Err(FlicError::Frame {
                    index,
                    offset: span.offset,
                    reason: FrameError::BadChunk {
                        index: chunk_index,
                        offset: chunk_offset,
                        reason: "заголовок чанка не помещается в кадр",
                    },
                });
            }

            let mut header = Reader::new(&self.data[..frame_end], chunk_offset);
            let size = header.u32().map_err(|_| FlicError::Frame {
                index,
                offset: span.offset,
                reason: FrameError::BadChunk {
                    index: chunk_index,
                    offset: chunk_offset,
                    reason: "размер чанка не читается",
                },
            })?;
            let kind = header.u16().map_err(|_| FlicError::Frame {
                index,
                offset: span.offset,
                reason: FrameError::BadChunk {
                    index: chunk_index,
                    offset: chunk_offset,
                    reason: "тип чанка не читается",
                },
            })?;

            if size < FLIC_CHUNK_HEADER_SIZE as u32 {
                return Err(FlicError::Frame {
                    index,
                    offset: span.offset,
                    reason: FrameError::BadChunk {
                        index: chunk_index,
                        offset: chunk_offset,
                        reason: "размер чанка меньше заголовка",
                    },
                });
            }

            let size = size as usize;

            if chunk_offset + size > frame_end {
                return Err(FlicError::Frame {
                    index,
                    offset: span.offset,
                    reason: FrameError::BadChunk {
                        index: chunk_index,
                        offset: chunk_offset,
                        reason: "чанк выходит за конец кадра",
                    },
                });
            }

            let body = &self.data[chunk_offset + FLIC_CHUNK_HEADER_SIZE..chunk_offset + size];

            self.decode_chunk(kind, body, canvas, palette, index, chunk_index)?;
            reader.pos = chunk_offset + size;
        }

        Ok(())
    }

    /// Decodes one chunk (see the table in the module documentation).
    fn decode_chunk(
        &self,
        kind: u16,
        body: &[u8],
        canvas: &mut Canvas,
        palette: &mut FlicPalette,
        frame: usize,
        chunk: usize,
    ) -> Result<(), FlicError> {
        match kind {
            4 => Self::decode_color(body, 2, palette)?,
            7 => Self::decode_delta_flc(body, canvas)?,
            11 => Self::decode_color(body, 0, palette)?,
            12 => Self::decode_delta_fli(body, canvas)?,
            13 => canvas.fill(0),
            15 => Self::decode_byte_run(body, canvas)?,
            16 => {
                let needed = canvas.width * canvas.height;

                if body.len() < needed {
                    return Err(FlicError::Format {
                        offset: 0,
                        what: "литеральный кадр короче кадра",
                    });
                }

                canvas.pixels.copy_from_slice(&body[..needed]);
            }
            18 => {
                // PSTAMP: a preview "stamp", C++ does not draw it. The chunk size has already
                // been checked in `decode_span`.
            }
            other => {
                return Err(FlicError::Frame {
                    index: frame,
                    offset: 0,
                    reason: FrameError::UnknownChunk {
                        index: chunk,
                        kind: other,
                    },
                });
            }
        }

        Ok(())
    }

    /// Palette chunk: `u16 packets`, packets `u8 skip, u8 count (0→256), RGB`.
    ///
    /// `shift` — shift into the 6-bit system palette of the C++ port (`2` for
    /// `COLOR_256` = 8-bit file bytes, `0` for `COLOR_64`).
    fn decode_color(body: &[u8], shift: u32, palette: &mut FlicPalette) -> Result<(), FlicError> {
        let mut reader = Reader::new(body, 0);
        let packets = reader.u16()?;
        let mut entry = 0usize;

        for _ in 0..packets {
            let skip = usize::from(reader.u8()?);
            let count = match reader.u8()? {
                0 => 256,
                value => usize::from(value),
            };

            entry += skip;

            if entry + count > FLIC_PALETTE_SIZE {
                return Err(FlicError::Format {
                    offset: reader.offset(),
                    what: "палитровый пакет выходит за 256 цветов",
                });
            }

            for slot in palette.iter_mut().skip(entry).take(count) {
                let rgb = reader.take(3)?;
                *slot = [
                    (u32::from(rgb[0]) >> shift) as u8,
                    (u32::from(rgb[1]) >> shift) as u8,
                    (u32::from(rgb[2]) >> shift) as u8,
                ];
            }

            entry += count;
        }

        Ok(())
    }

    /// `BYTE_RUN` (15): a full frame, per row a `u8` (number of packets, not
    /// used), then packets `i8 count`: `>= 0` — repeat the next
    /// byte, `< 0` — `-count` literal bytes.
    fn decode_byte_run(body: &[u8], canvas: &mut Canvas) -> Result<(), FlicError> {
        let mut reader = Reader::new(body, 0);

        for y in 0..canvas.height {
            // The first byte of a row is the packet counter; C++ skips it.
            let _packets = reader.u8()?;
            let mut x = 0usize;

            while x < canvas.width {
                let count = reader.i8()?;

                if count >= 0 {
                    let count = usize::from(count as u8);

                    if count == 0 {
                        return Err(FlicError::Format {
                            offset: reader.offset(),
                            what: "нулевая серия в BYTE_RUN",
                        });
                    }

                    let value = reader.u8()?;
                    canvas.run(x, y, value, count)?;
                    x += count;
                } else {
                    let count = count.unsigned_abs() as usize;
                    let bytes = reader.take(count)?;
                    canvas.copy(x, y, bytes)?;
                    x += count;
                }
            }
        }

        Ok(())
    }

    /// `DELTA_FLC` (7), also `FLI_SS2`: rows with word pixels.
    ///
    /// Row format: optional words (`0x8000`), then `packet_count`,
    /// then packets `u8 skip, i8 words`.
    ///
    /// Optional word: if bit `0x4000` is set, it is a negative
    /// number of skipped rows (`-word`), otherwise the low byte is the last
    /// pixel of the current row (exactly as in `flicsmgr_decode_delta_flc`).
    fn decode_delta_flc(body: &[u8], canvas: &mut Canvas) -> Result<(), FlicError> {
        let mut reader = Reader::new(body, 0);
        let lines = reader.u16()?;
        let mut line = 0usize;

        for _ in 0..lines {
            let mut opt = reader.i16()? as u16;

            while opt & 0x8000 != 0 {
                if opt & 0x4000 != 0 {
                    line += (opt as i16).unsigned_abs() as usize;
                } else {
                    canvas.set(canvas.width - 1, line, (opt & 0xFF) as u8)?;
                }

                opt = reader.i16()? as u16;
            }

            let packets = opt;
            let mut offset = 0usize;

            for _ in 0..packets {
                let skip = usize::from(reader.u8()?);
                let kind = reader.i8()?;

                offset += skip;

                if kind >= 0 {
                    let count = usize::from(kind as u8) * 2;
                    let bytes = reader.take(count)?;
                    canvas.copy(offset, line, bytes)?;
                    offset += count;
                } else {
                    let count = kind.unsigned_abs() as usize;
                    let word = reader.u16()?;

                    for _ in 0..count {
                        canvas.set(offset, line, (word & 0xFF) as u8)?;
                        canvas.set(offset + 1, line, (word >> 8) as u8)?;
                        offset += 2;
                    }
                }
            }

            line += 1;
        }

        Ok(())
    }

    /// `DELTA_FLI` (12), also `FLI_LC`: `u16 first_line, u16 lines`, in each
    /// row `u8 packets` and packets `u8 skip, i8 count` (byte-based).
    ///
    /// The C++ port has no such chunk (it does not occur in the 71 MAX.RES resources);
    /// it is implemented per the specification for format completeness.
    fn decode_delta_fli(body: &[u8], canvas: &mut Canvas) -> Result<(), FlicError> {
        let mut reader = Reader::new(body, 0);
        let first_line = usize::from(reader.u16()?);
        let lines = usize::from(reader.u16()?);
        let mut line = first_line;

        for _ in 0..lines {
            if line >= canvas.height {
                return Err(FlicError::Format {
                    offset: reader.offset(),
                    what: "DELTA_FLI за пределами кадра",
                });
            }

            let packets = reader.u8()?;
            let mut offset = 0usize;

            for _ in 0..packets {
                let skip = usize::from(reader.u8()?);
                let count = reader.i8()?;

                offset += skip;

                if count >= 0 {
                    let count = usize::from(count as u8);
                    let bytes = reader.take(count)?;
                    canvas.copy(offset, line, bytes)?;
                    offset += count;
                } else {
                    let count = count.unsigned_abs() as usize;
                    let value = reader.u8()?;
                    canvas.run(offset, line, value, count)?;
                    offset += count;
                }
            }

            line += 1;
        }

        Ok(())
    }
}

impl<'a> FlicPlayer<'a> {
    /// Starts at frame 0.
    pub fn new(flic: &'a Flic) -> Result<Self, FlicError> {
        let mut player = Self {
            flic,
            canvas: Canvas::new(flic.width(), flic.height()),
            palette: [[0; 3]; FLIC_PALETTE_SIZE],
            frame_index: 0,
        };

        player.apply(0)?;

        Ok(player)
    }

    fn apply(&mut self, index: usize) -> Result<(), FlicError> {
        let span = self
            .flic
            .frames
            .get(index)
            .copied()
            .ok_or(FlicError::FrameIndex {
                index,
                frames: self.flic.frames.len(),
            })?;

        self.flic
            .decode_span(&span, index, &mut self.canvas, &mut self.palette)?;
        self.frame_index = index;

        Ok(())
    }

    /// Number of the current frame.
    #[inline]
    pub fn frame_index(&self) -> usize {
        self.frame_index
    }

    /// Current palette indices.
    #[inline]
    pub fn pixels(&self) -> &[u8] {
        &self.canvas.pixels
    }

    /// Palette after the current frame.
    #[inline]
    pub fn palette(&self) -> &FlicPalette {
        &self.palette
    }

    /// Next frame. After the last one — frame 1 again (like
    /// `flicsmgr_advance_animation` with `animate == 2`); for a static FLC
    /// (`frames == 1`) frame 0 stays.
    pub fn advance(&mut self) -> Result<usize, FlicError> {
        if self.flic.frames.len() <= 1 {
            return Ok(self.frame_index);
        }

        let next = self.frame_index + 1;

        if next >= self.flic.frames.len() {
            self.apply(1)?;
        } else {
            self.apply(next)?;
        }

        Ok(self.frame_index)
    }

    /// Current frame as a [`FlicFrame`] (for comparison with `decode_frame`).
    pub fn frame(&self) -> FlicFrame {
        FlicFrame {
            width: self.canvas.width,
            height: self.canvas.height,
            pixels: self.canvas.pixels.clone(),
            palette: self.palette,
        }
    }
}
