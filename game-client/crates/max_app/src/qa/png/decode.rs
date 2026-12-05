//! PNG decoding, the Paeth filter and frame comparison.
//!
//! Split from `qa::png` under HR-2.2; behaviour-neutral.

use super::*;

pub(crate) fn paeth(left: u8, up: u8, up_left: u8) -> u8 {
    let p = i32::from(left) + i32::from(up) - i32::from(up_left);
    let pa = (p - i32::from(left)).abs();
    let pb = (p - i32::from(up)).abs();
    let pc = (p - i32::from(up_left)).abs();

    if pa <= pb && pa <= pc {
        left
    } else if pb <= pc {
        up
    } else {
        up_left
    }
}

/// Parses PNG bytes into an RGB frame.
pub fn decode(bytes: &[u8]) -> Result<Image, String> {
    if bytes.len() < SIGNATURE.len() || bytes[..SIGNATURE.len()] != SIGNATURE {
        return Err("png: нет сигнатуры PNG".to_string());
    }

    let mut pos = SIGNATURE.len();
    let mut width = 0u32;
    let mut height = 0u32;
    let mut channels = 0usize;
    let mut idat = Vec::new();
    let mut seen_header = false;
    let mut palette: Vec<[u8; 3]> = Vec::new();

    while pos + 8 <= bytes.len() {
        let length =
            u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
                as usize;
        let kind: [u8; 4] = [
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ];

        if pos + 12 + length > bytes.len() {
            return Err("png: чанк выходит за пределы файла".to_string());
        }

        let data = &bytes[pos + 8..pos + 8 + length];
        let stored_crc = u32::from_be_bytes([
            bytes[pos + 8 + length],
            bytes[pos + 9 + length],
            bytes[pos + 10 + length],
            bytes[pos + 11 + length],
        ]);

        let mut crc_input = Vec::with_capacity(4 + length);
        crc_input.extend_from_slice(&kind);
        crc_input.extend_from_slice(data);

        if crc32(&crc_input) != stored_crc {
            return Err(format!(
                "png: CRC чанка {} не совпал",
                String::from_utf8_lossy(&kind)
            ));
        }

        match &kind {
            b"IHDR" => {
                if data.len() < 13 {
                    return Err("png: короткий IHDR".to_string());
                }

                width = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
                height = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
                let depth = data[8];
                let color_type = data[9];
                let interlace = data[12];

                if depth != 8 {
                    return Err(format!("png: битовая глубина {depth} (поддержка — 8)"));
                }
                channels = match color_type {
                    2 => 3,
                    3 => 1,
                    6 => 4,
                    other => return Err(format!("png: тип цвета {other} (поддержка — 2, 3 и 6)")),
                };
                if interlace != 0 {
                    return Err("png: interlace не поддерживается".to_string());
                }
                if width == 0 || height == 0 || width > MAX_DIMENSION || height > MAX_DIMENSION {
                    return Err(format!("png: недопустимый размер {width}×{height}"));
                }

                seen_header = true;
            }
            b"PLTE" => {
                for chunk in data.chunks_exact(3) {
                    palette.push([chunk[0], chunk[1], chunk[2]]);
                }
            }
            b"IDAT" => idat.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }

        pos += 12 + length;
    }

    if !seen_header {
        return Err("png: нет IHDR".to_string());
    }
    if idat.is_empty() {
        return Err("png: нет IDAT".to_string());
    }
    if channels == 1 && palette.is_empty() {
        return Err("png: индексированный кадр без PLTE".to_string());
    }

    let raw = inflate(&idat)?;
    let stride = width as usize * channels;
    let expected = (stride + 1) * height as usize;

    if raw.len() < expected {
        return Err(format!(
            "png: данных {} байт, ожидалось {expected}",
            raw.len()
        ));
    }

    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    let mut previous = vec![0u8; stride];

    for y in 0..height as usize {
        let offset = y * (stride + 1);
        let filter = raw[offset];
        let row = &raw[offset + 1..offset + 1 + stride];
        let mut current = vec![0u8; stride];

        for index in 0..stride {
            let left = if index >= channels {
                current[index - channels]
            } else {
                0
            };
            let up = previous[index];
            let up_left = if index >= channels {
                previous[index - channels]
            } else {
                0
            };

            current[index] = match filter {
                0 => row[index],
                1 => row[index].wrapping_add(left),
                2 => row[index].wrapping_add(up),
                3 => {
                    let average = (u16::from(left) + u16::from(up)) / 2;
                    row[index].wrapping_add(average as u8)
                }
                4 => row[index].wrapping_add(paeth(left, up, up_left)),
                other => return Err(format!("png: неизвестный фильтр строки {other}")),
            };
        }

        for pixel in 0..width as usize {
            let base = pixel * channels;

            if channels == 1 {
                let index = usize::from(current[base]);
                let color = palette
                    .get(index)
                    .copied()
                    .ok_or_else(|| format!("png: индекс палитры {index} вне PLTE"))?;
                rgb.extend_from_slice(&color);
            } else {
                rgb.extend_from_slice(&current[base..base + 3]);
            }
        }

        previous = current;
    }

    Ok(Image { width, height, rgb })
}

/// Difference of two frames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameDiff {
    /// Total pixels.
    pub total: usize,
    /// Pixels where at least one channel differs by more than the threshold.
    pub changed: usize,
    /// Maximum per-channel delta.
    pub max_delta: u8,
    /// Difference map (RGB): white background, changed pixels — red.
    pub image: Image,
}

impl FrameDiff {
    /// Fraction of changed pixels (`0.0..=1.0`).
    pub fn changed_ratio(&self) -> f64 {
        if self.total == 0 {
            return 0.0;
        }

        self.changed as f64 / self.total as f64
    }
}

/// Per-pixel comparison: a pixel "changed" if `max|Δchannel| > threshold`.
///
/// The frames must be the same size.
pub fn compare(expected: &Image, actual: &Image, threshold: u8) -> Result<FrameDiff, String> {
    if expected.width != actual.width || expected.height != actual.height {
        return Err(format!(
            "png: размеры кадров не совпадают: {}×{} и {}×{}",
            expected.width, expected.height, actual.width, actual.height
        ));
    }

    let mut image = Image::new(expected.width, expected.height);
    image.rgb.fill(0xFF);

    let mut changed = 0usize;
    let mut max_delta = 0u8;

    for y in 0..expected.height {
        for x in 0..expected.width {
            let left = expected.pixel(x, y).unwrap_or([0, 0, 0]);
            let right = actual.pixel(x, y).unwrap_or([0, 0, 0]);
            let mut delta = 0u8;

            for channel in 0..3 {
                let difference = left[channel].abs_diff(right[channel]);
                delta = delta.max(difference);
            }

            if delta > threshold {
                changed += 1;
                max_delta = max_delta.max(delta);
                image.set_pixel(x, y, [0xC0, 0x20, 0x20]);
            }
        }
    }

    Ok(FrameDiff {
        total: expected.pixels(),
        changed,
        max_delta,
        image,
    })
}
