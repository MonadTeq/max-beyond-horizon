//! Interplay MVE video decoder (`INTROFLC` → `maxint.mve`).
//!
//! Format — the Interplay MVE container (M.A.X. plays the intro through
//! `movie_run(INTROFLC, …)` → `mvelib32.c`). Layout:
//!
//! ```text
//! file: 20-byte signature "Interplay MVE File\x1A\0",
//!       u16 magic 0x001A, u16 version 0x0100, u16 checksum
//!       (checksum == !version + 0x1234);
//! then records (chunk): u16 payload_size, u16 type
//!       type 0 init_audio, 1 audio_only, 2 init_video, 3 video,
//!       4 shutdown, 5 end;
//! inside a record — an opcode stream: u16 size, u8 opcode, u8 version, data.
//! ```
//!
//! # Video formats
//!
//! The opcodes needed by the intro are supported: `CREATE_TIMER` (2), `INIT_VIDEO_BUFFERS`
//! (5), `SET_PALETTE` (12), `SET_DECODING_MAP` (15), `VIDEO_DATA_11` (17). Video is 8-bit
//! indexed frames sliced into 8×8 blocks; the decoding map of `VIDEO_DATA_11` is one nibble
//! per block (the low nibble is the left block, the high one the right). The block codec is an
//! exact port of `nfPkDecomp` from `origins/max-cpp-port/src/mvelib32.c` (0x0 — copy of the previous
//! frame, 0x1 — of the one before, 0x2/0x3 — motion vectors, 0x4/0x5 — copy with a small
//! shift, 0x7…0xF — patterns of 2/4/16/64 colors, 0x6 does not occur in M.A.X.
//! resources and is left a no-op, as in FFmpeg). The frame's `flags & 1` flag
//! toggles double buffering (like `nfAdvance`), so frame N is fully
//! determined by frames N−1/N−2 — the decoder is deterministic.
//!
//! All three video-data opcodes of the container are decoded (C4):
//!
//! * `VIDEO_DATA_11` (0x11) — block codes from decoding map 2 (`SET_DECODING_MAP`, 0x0F);
//!   this is the only format M.A.X. movies use (`maxint.mve`, `maxmve1/2.mve`);
//! * `VIDEO_DATA_06` (0x06) — `nfDecomp` in the oracle: raw 8×8 blocks, no decoding map
//!   (64 bytes of indices per block, row by row);
//! * `VIDEO_DATA_10` (0x10) — `nfDecompChg` in the oracle: decoding map 1 (`0x0E`) is a
//!   change mask (one bit per 8×8 block), decoding map 2 (`0x0F`) holds the block codes;
//!   blocks with a clear change bit are kept from the previous frame.
//!
//! The oracle (`origins/max-cpp-port/src/mvelib32.c`) dispatches all three opcodes but leaves
//! `nfDecomp`/`nfDecompChg` as `\todo` stubs, and no M.A.X. resource exercises 0x06/0x10, so
//! the reconstruction follows the documented Interplay/FFmpeg contract of those two opcodes
//! (see [`MveInfo::video_formats`] and the `mve` tests with synthetic containers).
//!
//! # Audio
//!
//! The audio track is decoded into PCM16 chunks instead of being skipped:
//! `ALLOC_AUDIO_BUFFERS` (3) sets the format (channels/sample rate/bits/delta compression),
//! `AUDIO_FRAME` (8) and `SILENCE_FRAME` (9) carry one video-frame worth of sound each.
//! The decompression is an exact port of `sndDecompM16`/`sndDecompS16` (the 8-bit delta
//! table `snd_8to16`) and the track mask selection matches `rm_track_bit & opcode->mask`.
//! Decoded chunks are drained with [`MveDecoder::take_audio`]; the layer itself never
//! touches an output device (the oracle's `sndAdd` without a driver is a no-op as well).
//! `INTROSUB` subtitles are a separate layer (`max_app::subtitles`, `moviesubtitle.cpp`).
//!
//! Verification: the unit tests below check the metadata of the real `MAXINT.MVE`
//! (432×320, 4391 frames, 15 FPS), the FNV-1a hashes of frames 0/50/100 against a reference
//! captured by a C harness over the oracle's `nfPkDecomp`, the real audio track
//! (22050 Hz stereo 16-bit delta, one chunk per frame) and synthetic 0x06/0x10 containers.

use std::fmt;
use std::path::Path;
use std::sync::Arc;

/// File signature (19 bytes; in the file it is followed by NUL).
pub const MVE_SIGNATURE: &[u8; 19] = b"Interplay MVE File\x1a";
/// File header size: signature + magic + version + checksum.
pub const FILE_HEADER_SIZE: usize = 26;
/// Opcode header size: `u16 size`, `u8 opcode`, `u8 version`.
pub const OPCODE_HEADER_SIZE: usize = 4;
/// Header of the `VIDEO_DATA_11` video opcode: 7 × `u16` (unused×2, x, y, w, h, flags).
pub const VIDEO_HEADER_SIZE: usize = 14;
/// How many colors are in the palette.
pub const PALETTE_SIZE: usize = 256;
/// Default frame delay (15 FPS) if `CREATE_TIMER` was not encountered.
pub const DEFAULT_FRAME_DELAY_US: u32 = 66_667;
/// Codec block: 8×8 pixels.
pub const BLOCK_SIZE: usize = 8;

/// Container record type.
const CHUNK_INIT_AUDIO: u16 = 0;
const CHUNK_AUDIO_ONLY: u16 = 1;
const CHUNK_INIT_VIDEO: u16 = 2;
const CHUNK_VIDEO: u16 = 3;
const CHUNK_SHUTDOWN: u16 = 4;
const CHUNK_END: u16 = 5;

/// Opcodes.
const OP_END_OF_STREAM: u8 = 0x00;
const OP_END_OF_CHUNK: u8 = 0x01;
const OP_CREATE_TIMER: u8 = 0x02;
const OP_ALLOC_AUDIO_BUFFERS: u8 = 0x03;
const OP_SYNCH_AUDIO: u8 = 0x04;
const OP_INIT_VIDEO_BUFFERS: u8 = 0x05;
const OP_VIDEO_DATA_06: u8 = 0x06;
const OP_AUDIO_FRAME: u8 = 0x08;
const OP_SILENCE_FRAME: u8 = 0x09;
const OP_SET_PALETTE: u8 = 0x0C;
const OP_SET_DECODING_MAP1: u8 = 0x0E;
const OP_SET_DECODING_MAP2: u8 = 0x0F;
const OP_VIDEO_DATA_10: u8 = 0x10;
const OP_VIDEO_DATA_11: u8 = 0x11;

/// Header of an audio opcode (`AUDIO_FRAME`/`SILENCE_FRAME`): `id`, `mask`, `length`.
pub const AUDIO_HEADER_SIZE: usize = 6;
/// Audio tracks of an MVE movie (`Track_English`…`Track_Spanish` in `movie.cpp`).
pub const AUDIO_TRACKS: u8 = 5;
/// How many decoded audio chunks the decoder keeps before the consumer drains them.
///
/// The frame loop drains them after every decoded frame; the cap only protects a
/// consumer that never asks for the sound (QA/headless) from unbounded memory.
pub const MAX_PENDING_AUDIO_CHUNKS: usize = 64;
/// Default M.A.X. movie soundtrack format, used when the stream has no
/// `ALLOC_AUDIO_BUFFERS` (the real files have it: stereo, 22050 Hz, 16-bit, delta).
pub const DEFAULT_AUDIO_FORMAT: MveAudioFormat = MveAudioFormat {
    channels: 2,
    sample_rate: 22_050,
    bits: 16,
    compressed: true,
};

// The `mve` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::mve::*` paths are unchanged.
mod audio;
mod block;
mod container;
mod decode;
mod format;
mod pattern;
mod pixels;

// Re-exports of the moved public items keep the crate paths unchanged.
pub use self::audio::MveAudioChunk;
pub use self::audio::MveAudioFormat;
pub use self::format::MveError;
pub use self::format::MveInfo;

// Internal helpers shared by the child modules.
pub(crate) use self::block::decode_block_frame;
pub(crate) use self::block::decode_change_frame;
pub(crate) use self::block::decode_raw_frame;
pub(crate) use self::format::expected_checksum;
pub(crate) use self::format::parse_frame_header;
pub(crate) use self::pattern::decode_pattern_block;
pub(crate) use self::pattern::PatternScratch;
pub(crate) use self::pattern::NF_PK_LUT_6;
pub(crate) use self::pixels::block_offset;
pub(crate) use self::pixels::copy_block;
pub(crate) use self::pixels::copy_within_block;
pub(crate) use self::pixels::motion_vector;
pub(crate) use self::pixels::put_lut6_word;
pub(crate) use self::pixels::put_u32;
pub(crate) use self::pixels::set_colors4;
pub(crate) use self::pixels::write_block;
pub(crate) use self::pixels::write_case_10;

// ---------------------------------------------------------------------------
// Shared record descriptors
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
struct PaletteUpdate {
    start: u16,
    count: u16,
    /// Absolute offset of 3·count bytes of the 6-bit palette.
    offset: usize,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct FrameHeader {
    x: u16,
    y: u16,
    width: u16,
    height: u16,
    flags: u16,
}

#[derive(Debug, Clone, Copy)]
struct FrameSpec {
    /// Video-data opcode (`0x06`, `0x10`, `0x11`).
    format: u8,
    /// Decoding map 2 (block codes) — `0x10`/`0x11`.
    map_offset: usize,
    map_len: usize,
    /// Decoding map 1 (change mask, one bit per 8×8 block) — `0x10` only.
    change_map_offset: usize,
    change_map_len: usize,
    video_offset: usize,
    video_len: usize,
    header: FrameHeader,
}

/// One audio opcode (`AUDIO_FRAME`/`SILENCE_FRAME`).
#[derive(Debug, Clone, Copy)]
struct AudioSpec {
    /// Absolute offset of the compressed payload (after the 6-byte header).
    data_offset: usize,
    /// Compressed payload length (`opcode size - 6`).
    data_len: usize,
    /// Decoded length in bytes from the opcode header (`length`).
    decoded_len: usize,
    /// Track mask (`rm_track_bit & mask` selects the language track).
    mask: u16,
    /// `SILENCE_FRAME` — the chunk carries no payload.
    silent: bool,
}

#[derive(Debug, Clone, Copy)]
enum Event {
    Palette(PaletteUpdate),
    Frame(FrameSpec),
    AudioFormat(MveAudioFormat),
    Audio(AudioSpec),
}

// ---------------------------------------------------------------------------
// Container and decoder
// ---------------------------------------------------------------------------

#[derive(Debug)]
struct Inner {
    /// The whole file, owned by the shared `Arc<Inner>`. `Mve::parse` moves the
    /// caller's `Vec` in, so opening a 68 MiB movie does not copy it into an
    /// `Arc<[u8]>` (which would need a second 68 MiB allocation: the `Arc`
    /// header cannot be prepended to the `Vec` buffer). Every `Mve`/`MveDecoder`
    /// clone shares these bytes through the `Arc<Inner>`.
    data: Vec<u8>,
    events: Vec<Event>,
    info: MveInfo,
}

/// Parsed MVE file: metadata + indexed frames.
///
/// The file bytes live inside the shared `Arc<Inner>` and are never copied;
/// frames are decoded on demand by [`MveDecoder`], so the 71 MB of
/// `maxint.mve` do not turn into 600 MB of decompressed frames.
#[derive(Debug, Clone)]
pub struct Mve {
    inner: Arc<Inner>,
}

/// Frame-by-frame MVE decoder.
///
/// The frames are delta-encoded, so they must be decoded sequentially from
/// zero. `next_frame()` returns an indexed frame
/// (`width * height` bytes) and advances; the palette is [`Self::palette`].
#[derive(Debug, Clone)]
pub struct MveDecoder {
    inner: Arc<Inner>,
    event: usize,
    frame_index: usize,
    /// Buffer the current frame is written into.
    cur: Vec<u8>,
    /// The previously shown frame (for copying blocks).
    prv: Vec<u8>,
    palette: [[u8; 3]; PALETTE_SIZE],
    finished: bool,
    /// Language track (`1 << track` against the audio-frame mask).
    track: u8,
    /// Audio format of the current record (`ALLOC_AUDIO_BUFFERS`).
    audio_format: Option<MveAudioFormat>,
    /// Decoded audio chunks the consumer has not taken yet.
    pending_audio: Vec<MveAudioChunk>,
    /// Audio chunks dropped by the [`MAX_PENDING_AUDIO_CHUNKS`] cap.
    dropped_audio: usize,
    /// Audio frames that arrived before any `ALLOC_AUDIO_BUFFERS`.
    audio_events_without_format: usize,
}

/// Cursor over the compressed block stream of a frame.
pub(crate) struct VideoCursor<'a> {
    data: &'a [u8],
    pos: usize,
    frame: usize,
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "mve_tests.rs"]
mod tests;
