//! `MveDecoder` playback: the frame API, event dispatch and the palette.
//!
//! Split from `mve` under HR-2.2; behaviour-neutral.

use super::*;

impl MveDecoder {
    /// Metadata.
    pub fn info(&self) -> MveInfo {
        self.inner.info
    }

    /// Current palette (8-bit components; updated by `SET_PALETTE` opcodes).
    pub fn palette(&self) -> &[[u8; 3]; PALETTE_SIZE] {
        &self.palette
    }

    /// How many frames have already been decoded.
    pub fn frame_index(&self) -> usize {
        self.frame_index
    }

    /// The decoder reached the end of the file.
    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// Selected audio track (`0` — English, as `movie_get_track_for_language`).
    pub fn track(&self) -> u8 {
        self.track
    }

    /// Audio format seen by the decoder so far.
    pub fn audio_format(&self) -> Option<MveAudioFormat> {
        self.audio_format
    }

    /// Decoded audio chunks accumulated since the previous call.
    ///
    /// The chunks belong to the video frames decoded since the previous
    /// [`Self::take_audio`] (one chunk per frame in the M.A.X. movies); the
    /// caller schedules them on its own clock, the decoder has none.
    pub fn take_audio(&mut self) -> Vec<MveAudioChunk> {
        std::mem::take(&mut self.pending_audio)
    }

    /// Audio chunks dropped because the consumer did not drain them
    /// (bounded memory; a non-zero value is a presentation diagnostic).
    pub fn dropped_audio_chunks(&self) -> usize {
        self.dropped_audio
    }

    /// Audio frames skipped because the stream had no `ALLOC_AUDIO_BUFFERS`.
    pub fn audio_events_without_format(&self) -> usize {
        self.audio_events_without_format
    }

    /// Decodes the next frame. `Ok(None)` — the file has ended.
    ///
    /// Audio opcodes met on the way are decoded into [`Self::take_audio`]; they
    /// never fail the video stream.
    pub fn next_frame(&mut self) -> Result<Option<&[u8]>, MveError> {
        loop {
            if self.event >= self.inner.events.len() {
                self.finished = true;

                return Ok(None);
            }

            let event = self.inner.events[self.event];

            self.event += 1;

            match event {
                Event::Palette(update) => self.apply_palette(update),
                Event::AudioFormat(format) => self.audio_format = Some(format),
                Event::Audio(spec) => self.decode_audio(spec),
                Event::Frame(frame) => {
                    let inner = Arc::clone(&self.inner);

                    self.decode_frame(&inner, frame)?;

                    return Ok(Some(&self.cur));
                }
            }
        }
    }
}

impl MveDecoder {
    fn apply_palette(&mut self, update: PaletteUpdate) {
        let data = &self.inner.data;

        for index in 0..usize::from(update.count) {
            let color = usize::from(update.start) + index;

            if color >= PALETTE_SIZE {
                break;
            }

            let offset = update.offset + index * 3;

            if offset + 2 >= data.len() {
                break;
            }

            // 6-bit VGA palette -> 8-bit components, like `movie_cb_set_palette`.
            self.palette[color] = [
                data[offset].saturating_mul(4),
                data[offset + 1].saturating_mul(4),
                data[offset + 2].saturating_mul(4),
            ];
        }
    }

    fn decode_frame(&mut self, inner: &Inner, frame: FrameSpec) -> Result<(), MveError> {
        let info = inner.info;
        let width = usize::from(info.width);
        let height = usize::from(info.height);
        let header = frame.header;

        if !matches!(
            frame.format,
            OP_VIDEO_DATA_06 | OP_VIDEO_DATA_10 | OP_VIDEO_DATA_11
        ) {
            return Err(MveError::UnsupportedVideoFormat {
                format: frame.format,
            });
        }

        if header.width == 0 || header.height == 0 {
            return Err(MveError::BadFrameRect {
                frame: self.frame_index,
                x: header.x,
                y: header.y,
                width: header.width,
                height: header.height,
            });
        }

        let frame_width = usize::from(header.width) * BLOCK_SIZE;
        let frame_height = usize::from(header.height) * BLOCK_SIZE;

        if usize::from(header.x) + frame_width > width
            || usize::from(header.y) + frame_height > height
        {
            return Err(MveError::BadFrameRect {
                frame: self.frame_index,
                x: header.x,
                y: header.y,
                width: header.width,
                height: header.height,
            });
        }

        let map_end = frame.map_offset + frame.map_len;
        let change_map_end = frame.change_map_offset + frame.change_map_len;
        let video_end = frame.video_offset + frame.video_len;

        if map_end > inner.data.len()
            || change_map_end > inner.data.len()
            || video_end > inner.data.len()
        {
            return Err(MveError::TruncatedVideo {
                frame: self.frame_index,
            });
        }

        let map = &inner.data[frame.map_offset..map_end];
        let change_map = &inner.data[frame.change_map_offset..change_map_end];
        let video = &inner.data[frame.video_offset..video_end];

        if video.len() < VIDEO_HEADER_SIZE {
            return Err(MveError::TruncatedVideoHeader {
                frame: self.frame_index,
                len: video.len(),
            });
        }

        let blocks = usize::from(header.width) * usize::from(header.height);

        if frame.format != OP_VIDEO_DATA_06 && map.len() < blocks / 2 {
            return Err(MveError::BadDecodingMap {
                frame: self.frame_index,
                needed: blocks / 2,
                len: map.len(),
            });
        }

        if frame.format == OP_VIDEO_DATA_10 {
            let needed = blocks.div_ceil(8);

            if change_map.len() < needed {
                return Err(MveError::BadChangeMap {
                    frame: self.frame_index,
                    needed,
                    len: change_map.len(),
                });
            }
        }

        if header.flags & 0x01 != 0 {
            std::mem::swap(&mut self.cur, &mut self.prv);
        }

        match frame.format {
            OP_VIDEO_DATA_06 => decode_raw_frame(
                &video[VIDEO_HEADER_SIZE..],
                self.frame_index,
                &header,
                width,
                &mut self.cur,
            )?,
            OP_VIDEO_DATA_10 => decode_change_frame(
                map,
                change_map,
                &video[VIDEO_HEADER_SIZE..],
                self.frame_index,
                &header,
                width,
                &mut self.cur,
                &self.prv,
            )?,
            _ => decode_block_frame(
                map,
                &video[VIDEO_HEADER_SIZE..],
                self.frame_index,
                &header,
                width,
                &mut self.cur,
                &self.prv,
            )?,
        }

        self.frame_index += 1;

        Ok(())
    }
}
