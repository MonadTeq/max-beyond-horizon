//! Audio track: format and chunks, the delta table and the PCM16 decoding.
//!
//! Split from `mve` under HR-2.2; behaviour-neutral.

use super::*;

/// Audio format of an MVE movie (`ALLOC_AUDIO_BUFFERS` opcode 3).
///
/// The oracle passes the same bits to `sndConfigure`: `flags & 1` — stereo,
/// `flags & 2` — 16 bit, `flags & 4` — delta compression (`snd_comp16`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MveAudioFormat {
    /// 1 — mono, 2 — stereo.
    pub channels: u8,
    /// Sample rate in Hz (22050 in `maxint.mve`).
    pub sample_rate: u32,
    /// Bits per sample: 8 or 16.
    pub bits: u8,
    /// 16-bit stream is delta-compressed (`sndDecompM16`/`sndDecompS16`).
    pub compressed: bool,
}

impl Default for MveAudioFormat {
    fn default() -> Self {
        DEFAULT_AUDIO_FORMAT
    }
}

impl MveAudioFormat {
    /// Bytes per output sample.
    pub fn bytes_per_sample(&self) -> usize {
        usize::from(self.bits / 8)
    }

    /// Number of PCM16 samples for `decoded_len` bytes of the stream.
    pub fn samples_for(&self, decoded_len: usize) -> usize {
        match self.bits {
            8 => decoded_len,
            _ => decoded_len / 2,
        }
    }
}

/// One decoded audio chunk (PCM16, interleaved) — one video frame of the track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MveAudioChunk {
    /// Interleaved PCM16 samples (`[L0, R0, L1, R1, …]` for stereo).
    pub samples: Vec<i16>,
    /// Number of channels of the track.
    pub channels: u8,
    /// Sample rate in Hz.
    pub sample_rate: u32,
    /// The chunk is a `SILENCE_FRAME` (still a chunk: the track keeps its timing).
    pub silent: bool,
}

impl MveAudioChunk {
    /// Number of PCM frames (samples per channel).
    pub fn frames(&self) -> usize {
        if self.channels == 0 {
            0
        } else {
            self.samples.len() / usize::from(self.channels)
        }
    }

    /// Duration of the chunk in seconds (0 for a broken sample rate).
    pub fn seconds(&self) -> f32 {
        if self.sample_rate == 0 {
            0.0
        } else {
            self.frames() as f32 / self.sample_rate as f32
        }
    }
}

/// `snd_8to16` from `mvelib32.c`: the 8-bit delta → 16-bit step table.
const SND_8TO16: [i16; 256] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 47, 51, 56, 61, 66, 72,
    79, 86, 94, 102, 112, 122, 133, 145, 158, 173, 189, 206, 225, 245, 267, 292, 318, 348, 379,
    414, 452, 493, 538, 587, 640, 699, 763, 832, 908, 991, 1081, 1180, 1288, 1405, 1534, 1673,
    1826, 1993, 2175, 2373, 2590, 2826, 3084, 3365, 3672, 4008, 4373, 4772, 5208, 5683, 6202, 6767,
    7385, 8059, 8794, 9597, 10472, 11428, 12471, 13609, 14851, 16206, 17685, 19298, 21060, 22981,
    25078, 27367, 29864, 32589, -29973, -26728, -23186, -19322, -15105, -10503, -5481, -1, 1, 1,
    5481, 10503, 15105, 19322, 23186, 26728, 29973, -32589, -29864, -27367, -25078, -22981, -21060,
    -19298, -17685, -16206, -14851, -13609, -12471, -11428, -10472, -9597, -8794, -8059, -7385,
    -6767, -6202, -5683, -5208, -4772, -4373, -4008, -3672, -3365, -3084, -2826, -2590, -2373,
    -2175, -1993, -1826, -1673, -1534, -1405, -1288, -1180, -1081, -991, -908, -832, -763, -699,
    -640, -587, -538, -493, -452, -414, -379, -348, -318, -292, -267, -245, -225, -206, -189, -173,
    -158, -145, -133, -122, -112, -102, -94, -86, -79, -72, -66, -61, -56, -51, -47, -43, -42, -41,
    -40, -39, -38, -37, -36, -35, -34, -33, -32, -31, -30, -29, -28, -27, -26, -25, -24, -23, -22,
    -21, -20, -19, -18, -17, -16, -15, -14, -13, -12, -11, -10, -9, -8, -7, -6, -5, -4, -3, -2, -1,
];

/// Decodes the payload of `AUDIO_FRAME` into PCM16 (an exact port of `sndAdd` +
/// `sndDecompM16`/`sndDecompS16`).
///
/// 16-bit delta streams: two initial samples (left, then right for stereo), then one
/// byte per sample added through the oracle's `snd_8to16` table. Uncompressed 8-bit
/// PCM is converted to signed 16-bit exactly as miniaudio would play unsigned 8-bit
/// samples (the oracle hands the raw bytes to the device).
fn decode_pcm(format: MveAudioFormat, input: &[u8], decoded_len: usize) -> Vec<i16> {
    let samples = format.samples_for(decoded_len);

    if format.bits == 8 {
        return input
            .iter()
            .map(|&byte| (i16::from(byte) - 128) * 256)
            .collect();
    }

    if !format.compressed {
        return input
            .chunks_exact(2)
            .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
            .collect();
    }

    let mut out = Vec::with_capacity(samples);

    if format.channels >= 2 {
        // `sndDecompS16`: left/right alternate, the first two 16-bit values are absolute.
        if input.len() < 4 {
            return out;
        }

        let mut left = i16::from_le_bytes([input[0], input[1]]);
        let mut right = i16::from_le_bytes([input[2], input[3]]);

        out.push(left);
        out.push(right);

        let mut index = 4usize;

        while out.len() < samples {
            let Some(&delta) = input.get(index) else {
                break;
            };

            left = left.wrapping_add(SND_8TO16[usize::from(delta)]);
            out.push(left);
            index += 1;

            if out.len() >= samples {
                break;
            }

            let Some(&delta) = input.get(index) else {
                break;
            };

            right = right.wrapping_add(SND_8TO16[usize::from(delta)]);
            out.push(right);
            index += 1;
        }
    } else {
        // `sndDecompM16`: one absolute sample, then one delta byte per sample.
        if input.len() < 2 {
            return out;
        }

        let mut left = i16::from_le_bytes([input[0], input[1]]);

        out.push(left);

        for &delta in &input[2..] {
            if out.len() >= samples {
                break;
            }

            left = left.wrapping_add(SND_8TO16[usize::from(delta)]);
            out.push(left);
        }
    }

    out.truncate(samples);

    out
}

impl MveDecoder {
    /// Decodes one audio opcode into PCM16 (`sndAdd` without the device).
    pub(super) fn decode_audio(&mut self, spec: AudioSpec) {
        // `if (rm_track_bit & opcode->mask)` — the same gate for sound and silence.
        if u16::from(1u8 << self.track.min(15)) & spec.mask == 0 {
            return;
        }

        let Some(format) = self.audio_format else {
            self.audio_events_without_format += 1;

            return;
        };

        let samples = if spec.silent {
            vec![0i16; format.samples_for(spec.decoded_len)]
        } else {
            let data = &self.inner.data;
            let start = spec.data_offset;
            let end = start.saturating_add(spec.data_len).min(data.len());

            if start >= data.len() || end < start {
                return;
            }

            decode_pcm(format, &data[start..end], spec.decoded_len)
        };

        if self.pending_audio.len() >= MAX_PENDING_AUDIO_CHUNKS {
            self.dropped_audio += 1;

            return;
        }

        self.pending_audio.push(MveAudioChunk {
            samples,
            channels: format.channels,
            sample_rate: format.sample_rate,
            silent: spec.silent,
        });
    }
}
