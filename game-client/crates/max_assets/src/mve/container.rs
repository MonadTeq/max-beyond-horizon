//! The `Mve` container: the record/opcode stream and the decoder constructors.
//!
//! Split from `mve` under HR-2.2; behaviour-neutral.

use super::*;

impl Mve {
    /// Reads and parses an MVE file.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, MveError> {
        let bytes = std::fs::read(path.as_ref()).map_err(|_| MveError::TooShort {
            len: 0,
            needed: FILE_HEADER_SIZE,
        })?;

        Self::parse(bytes)
    }

    /// Parses MVE from bytes.
    ///
    /// The `Vec` is moved into the film, not copied: the caller's buffer becomes
    /// the decoder's buffer (one allocation for the whole file).
    pub fn parse(bytes: Vec<u8>) -> Result<Self, MveError> {
        if bytes.len() < FILE_HEADER_SIZE {
            return Err(MveError::TooShort {
                len: bytes.len(),
                needed: FILE_HEADER_SIZE,
            });
        }

        if &bytes[..MVE_SIGNATURE.len()] != MVE_SIGNATURE {
            return Err(MveError::BadSignature);
        }

        let magic = u16::from_le_bytes([bytes[20], bytes[21]]);
        let version = u16::from_le_bytes([bytes[22], bytes[23]]);
        let checksum = u16::from_le_bytes([bytes[24], bytes[25]]);

        if magic != 0x001A || version != 0x0100 || checksum != expected_checksum(version) {
            return Err(MveError::BadHeader);
        }

        // No `Arc::from(bytes)` here: `Arc<[u8]>` would allocate a new buffer and
        // memcpy all 68 MiB of `maxint.mve`. The `Vec` is stored as is inside
        // `Arc<Inner>`, which already provides the sharing.
        let data = bytes;
        let mut events = Vec::new();
        let mut width = 0u16;
        let mut height = 0u16;
        let mut frame_count = 0usize;
        let mut frame_delay_us = 0u32;
        let mut video_formats = [0u8; 3];
        let mut video_format_count = 0u8;
        let mut audio: Option<MveAudioFormat> = None;
        // Decoding map 2 (`SET_DECODING_MAP`, opcode 0x0F): block codes of 0x10/0x11.
        let mut map: Option<(usize, usize)> = None;
        // Decoding map 1 (`SET_DECODING_MAP1`, opcode 0x0E): change mask of 0x10.
        let mut change_map: Option<(usize, usize)> = None;
        let mut offset = FILE_HEADER_SIZE;
        let mut end_of_stream = false;

        while offset + 4 <= data.len() {
            let size = u16::from_le_bytes([data[offset], data[offset + 1]]) as usize;
            let kind = u16::from_le_bytes([data[offset + 2], data[offset + 3]]);
            let payload_start = offset + 4;
            let payload_end = payload_start
                .checked_add(size)
                .ok_or(MveError::TruncatedChunk {
                    offset,
                    needed: payload_start,
                    len: data.len(),
                })?;

            if size == 0 && kind == CHUNK_END {
                break;
            }

            if payload_end > data.len() {
                return Err(MveError::TruncatedChunk {
                    offset,
                    needed: payload_end,
                    len: data.len(),
                });
            }

            if kind == CHUNK_SHUTDOWN {
                break;
            }

            if !matches!(
                kind,
                CHUNK_INIT_AUDIO | CHUNK_AUDIO_ONLY | CHUNK_INIT_VIDEO | CHUNK_VIDEO
            ) {
                // Unknown record type: skip it entirely (like FFmpeg CHUNK_BAD).
                offset = payload_end;
                continue;
            }

            let mut pos = payload_start;

            while pos + OPCODE_HEADER_SIZE <= payload_end {
                let opcode_size = u16::from_le_bytes([data[pos], data[pos + 1]]) as usize;
                let opcode = data[pos + 2];
                let data_start = pos + OPCODE_HEADER_SIZE;
                let data_end =
                    data_start
                        .checked_add(opcode_size)
                        .ok_or(MveError::TruncatedOpcode {
                            offset: pos,
                            needed: data_start,
                            len: payload_end,
                        })?;

                if data_end > payload_end {
                    return Err(MveError::TruncatedOpcode {
                        offset: pos,
                        needed: data_end,
                        len: payload_end,
                    });
                }

                match opcode {
                    OP_END_OF_STREAM => {
                        end_of_stream = true;
                        break;
                    }
                    OP_END_OF_CHUNK => break,
                    OP_CREATE_TIMER => {
                        if opcode_size >= 6 {
                            let rate = u32::from_le_bytes([
                                data[data_start],
                                data[data_start + 1],
                                data[data_start + 2],
                                data[data_start + 3],
                            ]);
                            let divider =
                                u16::from_le_bytes([data[data_start + 4], data[data_start + 5]]);
                            frame_delay_us = rate.saturating_mul(u32::from(divider));
                        }
                    }
                    OP_ALLOC_AUDIO_BUFFERS => {
                        // Version 0 and 1 share the first 6 bytes: flags, sample rate.
                        // `sndConfigure`: bit0 stereo, bit1 16 bit, bit2 delta compression.
                        if opcode_size >= 6 {
                            let flags =
                                u16::from_le_bytes([data[data_start + 2], data[data_start + 3]]);
                            let sample_rate =
                                u16::from_le_bytes([data[data_start + 4], data[data_start + 5]]);
                            let format = MveAudioFormat {
                                channels: if flags & 0x01 != 0 { 2 } else { 1 },
                                sample_rate: u32::from(sample_rate),
                                bits: if flags & 0x02 != 0 { 16 } else { 8 },
                                compressed: flags & 0x04 != 0,
                            };

                            audio = Some(format);
                            events.push(Event::AudioFormat(format));
                        }
                    }
                    OP_SYNCH_AUDIO => {
                        // The oracle calls `sndSync`: a presentation clock marker only.
                    }
                    OP_INIT_VIDEO_BUFFERS => {
                        if opcode_size >= 6 {
                            let width_blocks =
                                u16::from_le_bytes([data[data_start], data[data_start + 1]]);
                            let height_blocks =
                                u16::from_le_bytes([data[data_start + 2], data[data_start + 3]]);
                            let fqty = if opcode_size >= 8 {
                                u16::from_le_bytes([data[data_start + 4], data[data_start + 5]])
                            } else {
                                1
                            };
                            let fqty = fqty.max(1);

                            width = width_blocks.saturating_mul(8);
                            height = height_blocks.saturating_mul(fqty).saturating_mul(8);
                        }
                    }
                    OP_SET_PALETTE => {
                        if opcode_size >= 4 {
                            let start =
                                u16::from_le_bytes([data[data_start], data[data_start + 1]]);
                            let count =
                                u16::from_le_bytes([data[data_start + 2], data[data_start + 3]]);
                            let available = (data_end - data_start - 4) / 3;

                            if available > 0 {
                                events.push(Event::Palette(PaletteUpdate {
                                    start,
                                    count: count.min(available as u16),
                                    offset: data_start + 4,
                                }));
                            }
                        }
                    }
                    OP_SET_DECODING_MAP1 => {
                        change_map = Some((data_start, opcode_size));
                    }
                    OP_SET_DECODING_MAP2 => {
                        map = Some((data_start, opcode_size));
                    }
                    OP_AUDIO_FRAME | OP_SILENCE_FRAME => {
                        // `MveOpcodeAudioFrame`: id u16, mask u16, length u16, data.
                        if opcode_size >= AUDIO_HEADER_SIZE {
                            let mask =
                                u16::from_le_bytes([data[data_start + 2], data[data_start + 3]]);
                            let decoded_len =
                                u16::from_le_bytes([data[data_start + 4], data[data_start + 5]])
                                    as usize;

                            events.push(Event::Audio(AudioSpec {
                                data_offset: data_start + AUDIO_HEADER_SIZE,
                                data_len: opcode_size - AUDIO_HEADER_SIZE,
                                decoded_len,
                                mask,
                                silent: opcode == OP_SILENCE_FRAME,
                            }));
                        }
                    }
                    OP_VIDEO_DATA_11 | OP_VIDEO_DATA_10 | OP_VIDEO_DATA_06 => {
                        if opcode_size < VIDEO_HEADER_SIZE {
                            return Err(MveError::TruncatedVideoHeader {
                                frame: frame_count,
                                len: opcode_size,
                            });
                        }

                        // `nfDecomp` (0x06) has no decoding map; `nfDecompChg` (0x10) needs
                        // the change map (0x0E) and the block-code map (0x0F); `nfPkDecomp`
                        // (0x11) needs the block-code map only.
                        let (map_offset, map_len, change_map_offset, change_map_len) = match opcode
                        {
                            OP_VIDEO_DATA_06 => (data_start, 0, data_start, 0),
                            OP_VIDEO_DATA_10 => {
                                let Some((map_offset, map_len)) = map else {
                                    return Err(MveError::MissingDecodingMap {
                                        frame: frame_count,
                                    });
                                };
                                let Some((change_offset, change_len)) = change_map else {
                                    return Err(MveError::MissingChangeMap { frame: frame_count });
                                };

                                (map_offset, map_len, change_offset, change_len)
                            }
                            _ => {
                                let Some((map_offset, map_len)) = map else {
                                    return Err(MveError::MissingDecodingMap {
                                        frame: frame_count,
                                    });
                                };

                                (map_offset, map_len, data_start, 0)
                            }
                        };

                        if video_format_count == 0 {
                            video_formats[0] = opcode;
                            video_format_count = 1;
                        } else if !video_formats[..usize::from(video_format_count)]
                            .contains(&opcode)
                            && usize::from(video_format_count) < video_formats.len()
                        {
                            video_formats[usize::from(video_format_count)] = opcode;
                            video_format_count += 1;
                        }

                        events.push(Event::Frame(FrameSpec {
                            format: opcode,
                            map_offset,
                            map_len,
                            change_map_offset,
                            change_map_len,
                            video_offset: data_start,
                            video_len: opcode_size,
                            header: parse_frame_header(&data, data_start),
                        }));
                        frame_count += 1;
                    }
                    _ => {}
                }

                pos = data_end;
            }

            if end_of_stream {
                break;
            }

            offset = payload_end;
        }

        if width == 0 || height == 0 || frame_count == 0 {
            return Err(MveError::NoVideo);
        }

        if frame_delay_us == 0 {
            frame_delay_us = DEFAULT_FRAME_DELAY_US;
        }

        Ok(Self {
            inner: Arc::new(Inner {
                data,
                events,
                info: MveInfo {
                    width,
                    height,
                    frame_count,
                    frame_delay_us,
                    video_format: video_formats[0],
                    video_formats,
                    video_format_count,
                    audio,
                },
            }),
        })
    }

    /// File metadata.
    pub fn info(&self) -> MveInfo {
        self.inner.info
    }

    /// Creates a decoder with zeroed frames and the initial palette
    /// (`movie_init_palette`: all black, index 255 = 50/50/50).
    pub fn decoder(&self) -> MveDecoder {
        self.decoder_with_track(0)
    }

    /// Creates a decoder with an audio track selected (`movie_run(..., track, ...)`).
    ///
    /// `track` is `1 << track` against the `mask` of an audio frame, exactly like
    /// `rm_track_bit` in `MVELIB32.c` (`Track_English` = 0 in `movie.cpp`).
    /// A track without sound in the container stays silent — the video still plays.
    pub fn decoder_with_track(&self, track: u8) -> MveDecoder {
        let width = usize::from(self.inner.info.width);
        let height = usize::from(self.inner.info.height);
        let mut palette = [[0u8; 3]; PALETTE_SIZE];

        palette[PALETTE_SIZE - 1] = [50, 50, 50];

        MveDecoder {
            inner: Arc::clone(&self.inner),
            event: 0,
            frame_index: 0,
            cur: vec![0u8; width * height],
            prv: vec![0u8; width * height],
            palette,
            finished: false,
            track: track % AUDIO_TRACKS,
            audio_format: self.inner.info.audio,
            pending_audio: Vec::new(),
            dropped_audio: 0,
            audio_events_without_format: 0,
        }
    }
}
