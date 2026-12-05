//! PNG encoding: chunks, color types and palette indices.
//!
//! Split from `png` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// PNG: encoding
// ---------------------------------------------------------------------------

fn push_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);

    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(kind);
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}

/// The PNG bytes of a frame.
///
/// If the frame has at most 256 distinct colors (and M.A.X. frames are 8-bit
/// palette graphics), an **indexed** PNG is written (color type 3): one
/// byte per pixel instead of three. Otherwise — truecolor (color type 2).
pub fn encode(image: &Image) -> Vec<u8> {
    match palette_index(image) {
        Some((palette, indices)) => encode_indexed(image, &palette, &indices),
        None => encode_truecolor(image),
    }
}

/// The PNG bytes of an RGBA frame (color type 6, alpha as is).
///
/// For fully opaque frames [`encode_auto`] is better: it compresses
/// palette graphics 3–4 times more.
pub fn encode_rgba(image: &RgbaImage) -> Vec<u8> {
    let stride = image.width as usize * 4;
    let mut raw = Vec::with_capacity((stride + 1) * image.height as usize);

    for y in 0..image.height as usize {
        raw.push(0);
        raw.extend_from_slice(&image.rgba[y * stride..(y + 1) * stride]);
    }

    let compressed = zlib_compress(&raw);

    let mut out = Vec::with_capacity(compressed.len() + 128);
    out.extend_from_slice(&SIGNATURE);
    encode_header(&mut out, image.width, image.height, 6);
    push_chunk(&mut out, b"IDAT", &compressed);
    push_chunk(&mut out, b"IEND", &[]);

    out
}

/// The PNG bytes of a frame: RGB (indexed/truecolor) if alpha is 255 everywhere,
/// otherwise RGBA.
pub fn encode_auto(image: &RgbaImage) -> Vec<u8> {
    if image.is_opaque() {
        encode(&image.to_rgb())
    } else {
        encode_rgba(image)
    }
}

/// The palette (≤256 colors) and pixel indices; `None` — more than 256 colors.
fn palette_index(image: &Image) -> Option<(Vec<[u8; 3]>, Vec<u8>)> {
    let mut lookup: std::collections::HashMap<[u8; 3], u8> = std::collections::HashMap::new();
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut indices = Vec::with_capacity(image.pixels());

    for pixel in image.rgb.chunks_exact(3) {
        let color = [pixel[0], pixel[1], pixel[2]];

        let index = match lookup.get(&color) {
            Some(index) => *index,
            None => {
                if palette.len() == 256 {
                    return None;
                }

                let index = palette.len() as u8;
                palette.push(color);
                lookup.insert(color, index);
                index
            }
        };

        indices.push(index);
    }

    Some((palette, indices))
}

fn encode_header(out: &mut Vec<u8>, width: u32, height: u32, color_type: u8) {
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, color_type, 0, 0, 0]); // 8 bits, no interlace
    push_chunk(out, b"IHDR", &ihdr);
}

fn encode_indexed(image: &Image, palette: &[[u8; 3]], indices: &[u8]) -> Vec<u8> {
    let stride = image.width as usize;
    let mut raw = Vec::with_capacity((stride + 1) * image.height as usize);

    // Row filter — None (0): for QA frames it yields the smallest PNG.
    // Measured on the 8 screens of `visual-screens.qa` (this encoder, filters):
    // None 866 KiB; "cheapest of 0/1/2" 891 KiB; all five 1.2 MiB.
    // The reason: deflate here is LZ77 over 3-byte matches, and raw
    // rows of palette indices give long repeats, while filters
    // turn them into high-entropy residuals.
    for y in 0..image.height as usize {
        raw.push(0);
        raw.extend_from_slice(&indices[y * stride..(y + 1) * stride]);
    }

    let compressed = zlib_compress(&raw);

    let mut out = Vec::with_capacity(compressed.len() + palette.len() * 3 + 128);
    out.extend_from_slice(&SIGNATURE);
    encode_header(&mut out, image.width, image.height, 3);

    let mut plte = Vec::with_capacity(palette.len() * 3);
    for color in palette {
        plte.extend_from_slice(color);
    }
    push_chunk(&mut out, b"PLTE", &plte);
    push_chunk(&mut out, b"IDAT", &compressed);
    push_chunk(&mut out, b"IEND", &[]);

    out
}

fn encode_truecolor(image: &Image) -> Vec<u8> {
    let stride = image.width as usize * 3;
    let mut raw = Vec::with_capacity((stride + 1) * image.height as usize);

    // See the comment in `encode_indexed`: filter 0 measures better than the rest.
    for y in 0..image.height as usize {
        raw.push(0);
        raw.extend_from_slice(&image.rgb[y * stride..(y + 1) * stride]);
    }

    let compressed = zlib_compress(&raw);

    let mut out = Vec::with_capacity(compressed.len() + 128);
    out.extend_from_slice(&SIGNATURE);
    encode_header(&mut out, image.width, image.height, 2);
    push_chunk(&mut out, b"IDAT", &compressed);
    push_chunk(&mut out, b"IEND", &[]);

    out
}
