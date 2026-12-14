//! Dependency-free PNG writer for the manual A/B frames.
//!
//! The gate writes 8-bit RGB PNGs with stored (uncompressed) zlib blocks, so
//! the example needs no image crate and the files open in any viewer.

use max_render::buffer::RgbaBuffer;

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
/// Amplification of the per-channel absolute difference in `diff.png`.
const DIFF_GAIN: u32 = 8;

/// Writes `frame` as an RGB PNG (alpha is dropped, like the PPM dump).
pub(crate) fn write_png(path: &str, frame: &RgbaBuffer) -> Result<(), Box<dyn std::error::Error>> {
    let mut rgb = Vec::with_capacity(frame.width() as usize * frame.height() as usize * 3);

    for pixel in frame.pixels().chunks_exact(4) {
        rgb.extend_from_slice(&pixel[..3]);
    }

    write_rgb(path, frame.width(), frame.height(), &rgb)
}

/// Writes an amplified per-channel absolute difference of two same-sized
/// frames: unchanged pixels stay black, changed pixels show the channel delta.
pub(crate) fn write_diff_png(
    path: &str,
    gpu: &RgbaBuffer,
    cpu: &RgbaBuffer,
) -> Result<(), Box<dyn std::error::Error>> {
    if (gpu.width(), gpu.height()) != (cpu.width(), cpu.height()) {
        return Err(format!(
            "diff PNG needs same-sized frames, got {}×{} and {}×{}",
            gpu.width(),
            gpu.height(),
            cpu.width(),
            cpu.height()
        )
        .into());
    }

    let mut rgb = Vec::with_capacity(gpu.width() as usize * gpu.height() as usize * 3);

    for (gpu_pixel, cpu_pixel) in gpu
        .pixels()
        .chunks_exact(4)
        .zip(cpu.pixels().chunks_exact(4))
    {
        for channel in 0..3 {
            let delta = u32::from(gpu_pixel[channel].abs_diff(cpu_pixel[channel]));
            rgb.push((delta * DIFF_GAIN).min(255) as u8);
        }
    }

    write_rgb(path, gpu.width(), gpu.height(), &rgb)
}

/// Writes `rgb` (row-major, three bytes per pixel) as an 8-bit RGB PNG.
fn write_rgb(
    path: &str,
    width: u32,
    height: u32,
    rgb: &[u8],
) -> Result<(), Box<dyn std::error::Error>> {
    let row_bytes = width as usize * 3;

    if rgb.len() != row_bytes * height as usize {
        return Err("RGB buffer size does not match the frame".into());
    }

    // Raw scanlines, each prefixed by filter type 0 (none).
    let mut raw = Vec::with_capacity((row_bytes + 1) * height as usize);

    for y in 0..height as usize {
        raw.push(0);
        raw.extend_from_slice(&rgb[y * row_bytes..(y + 1) * row_bytes]);
    }

    let mut out = Vec::new();
    out.extend_from_slice(&PNG_SIGNATURE);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // depth, RGB, deflate, filter, no interlace
    push_chunk(&mut out, b"IHDR", &ihdr);
    push_chunk(&mut out, b"IDAT", &zlib_stored(&raw));
    push_chunk(&mut out, b"IEND", &[]);

    std::fs::write(path, &out)?;

    Ok(())
}

/// `zlib` stream around a stored (uncompressed) deflate payload.
fn zlib_stored(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len() + raw.len() / 65_535 * 5 + 16);
    out.extend_from_slice(&[0x78, 0x01]);

    let mut offset = 0;

    loop {
        let end = (offset + 65_535).min(raw.len());
        let last = end == raw.len();
        let len = (end - offset) as u16;
        out.push(u8::from(last));
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(&raw[offset..end]);
        offset = end;

        if last {
            break;
        }
    }

    out.extend_from_slice(&adler32(raw).to_be_bytes());

    out
}

/// Adler-32 checksum of a zlib payload.
fn adler32(data: &[u8]) -> u32 {
    let mut a = 1_u32;
    let mut b = 0_u32;

    for &byte in data {
        a = (a + u32::from(byte)) % 65_521;
        b = (b + a) % 65_521;
    }

    (b << 16) | a
}

/// Appends one PNG chunk (length, type, data, CRC over type + data).
fn push_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);

    let mut crc = 0xFFFF_FFFF_u32;

    for byte in kind.iter().chain(data) {
        crc ^= u32::from(*byte);

        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }

    out.extend_from_slice(&(!crc).to_be_bytes());
}
