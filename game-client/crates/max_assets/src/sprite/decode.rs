//! The sprite/shadow decoder: frame headers, the row table and the row runs.
//!
//! Split from `sprite` under HR-2.2; behaviour-neutral.

use super::*;

/// Decodes the sprite body. `shadow = true` reads rows as `{skip, count}` pairs
/// without pixel bytes (tags `S_*`, §4.3).
///
/// The mode cannot be determined from the contents (§3.4), so it comes from outside.
pub fn decode(bytes: &[u8], shadow: bool) -> Result<DecodedSprite, SpriteError> {
    if bytes.len() < HEADER_SIZE {
        return Err(SpriteError::TooShort {
            len: bytes.len(),
            needed: HEADER_SIZE,
        });
    }

    let image_count = u16::from_le_bytes([bytes[0], bytes[1]]);

    if image_count == 0 {
        return Err(SpriteError::ZeroImages);
    }

    let table_end = HEADER_SIZE + 4 * image_count as usize;

    if bytes.len() < table_end {
        return Err(SpriteError::OffsetTableTruncated {
            image_count,
            needed: table_end,
            len: bytes.len(),
        });
    }

    let frames = if shadow {
        let mut frames = Vec::with_capacity(image_count as usize);

        for index in 0..image_count as usize {
            frames.push(decode_frame(
                bytes,
                index,
                frame_offset(bytes, index),
                true,
            )?);
        }

        DecodedSprite::Shadow(ShadowSheet {
            image_count,
            frames: frames
                .into_iter()
                .map(ShadowFrame::from_raw)
                .collect::<Vec<ShadowFrame>>(),
        })
    } else {
        let mut frames = Vec::with_capacity(image_count as usize);

        for index in 0..image_count as usize {
            frames.push(sprite_frame_from_raw(decode_frame(
                bytes,
                index,
                frame_offset(bytes, index),
                false,
            )?));
        }

        DecodedSprite::Sprite(SpriteSheet {
            image_count,
            frames,
        })
    };

    Ok(frames)
}

/// Decodes the body of an ordinary sprite (tags `COMMTWR`…`WALDO`).
pub fn decode_sprite(bytes: &[u8]) -> Result<SpriteSheet, SpriteError> {
    match decode(bytes, false)? {
        DecodedSprite::Sprite(sheet) => Ok(sheet),
        DecodedSprite::Shadow(_) => unreachable!("decode(false) всегда даёт Sprite"),
    }
}

/// Decodes the body of a shadow (tags `S_*`).
pub fn decode_shadow(bytes: &[u8]) -> Result<ShadowSheet, SpriteError> {
    match decode(bytes, true)? {
        DecodedSprite::Shadow(sheet) => Ok(sheet),
        DecodedSprite::Sprite(_) => unreachable!("decode(true) всегда даёт Shadow"),
    }
}

#[inline]
fn frame_offset(bytes: &[u8], index: usize) -> u32 {
    let pos = HEADER_SIZE + 4 * index;

    u32::from_le_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
}

/// Raw (not yet laid out into `pixels`/`mask`) frame.
struct RawFrame {
    width: u16,
    height: u16,
    hotx: i16,
    hoty: i16,
    rows: Vec<SpriteRow>,
}

impl ShadowFrame {
    fn from_raw(raw: RawFrame) -> Self {
        let width = raw.width as usize;
        let height = raw.height as usize;
        let mut mask = vec![false; width * height];

        for (y, row) in raw.rows.iter().enumerate() {
            let mut x = 0usize;

            for run in &row.runs {
                x += usize::from(run.skip);

                for i in 0..usize::from(run.count) {
                    let index = y * width + x + i;

                    if let Some(cell) = mask.get_mut(index) {
                        *cell = true;
                    }
                }

                x += usize::from(run.count);
            }
        }

        Self {
            width: raw.width,
            height: raw.height,
            hotx: raw.hotx,
            hoty: raw.hoty,
            rows: raw.rows,
            mask,
        }
    }
}

fn sprite_frame_from_raw(raw: RawFrame) -> SpriteFrame {
    let width = raw.width as usize;
    let height = raw.height as usize;
    let mut pixels = vec![None; width * height];

    for (y, row) in raw.rows.iter().enumerate() {
        let mut x = 0usize;

        for run in &row.runs {
            x += usize::from(run.skip);

            for &pixel in &run.pixels {
                let index = y * width + x;

                if let Some(cell) = pixels.get_mut(index) {
                    *cell = Some(pixel);
                }

                x += 1;
            }
        }
    }

    SpriteFrame {
        width: raw.width,
        height: raw.height,
        hotx: raw.hotx,
        hoty: raw.hoty,
        rows: raw.rows,
        pixels,
    }
}

/// Parses one frame: header, row table and the rows themselves.
fn decode_frame(
    bytes: &[u8],
    index: usize,
    offset: u32,
    shadow: bool,
) -> Result<RawFrame, SpriteError> {
    let start = offset as usize;

    if start + FRAME_HEADER_SIZE > bytes.len() {
        return Err(SpriteError::FrameOutOfBounds {
            frame: index,
            offset,
            len: bytes.len(),
        });
    }

    let width = i16::from_le_bytes([bytes[start], bytes[start + 1]]);
    let height = i16::from_le_bytes([bytes[start + 2], bytes[start + 3]]);
    let hotx = i16::from_le_bytes([bytes[start + 4], bytes[start + 5]]);
    let hoty = i16::from_le_bytes([bytes[start + 6], bytes[start + 7]]);

    if width <= 0 || height <= 0 {
        return Err(SpriteError::BadDimensions {
            frame: index,
            width,
            height,
        });
    }

    let width = width as u16;
    let height = height as u16;
    let pixels = usize::from(width) * usize::from(height);

    if pixels > MAX_FRAME_PIXELS {
        return Err(SpriteError::FrameTooLarge {
            frame: index,
            width,
            height,
        });
    }

    let header_end = start + FRAME_HEADER_SIZE + 4 * height as usize;

    if header_end > bytes.len() {
        return Err(SpriteError::FrameTruncated {
            frame: index,
            offset,
            needed: header_end,
            len: bytes.len(),
        });
    }

    let mut rows = Vec::with_capacity(height as usize);

    for y in 0..height as usize {
        let pos = start + FRAME_HEADER_SIZE + 4 * y;
        let row_offset =
            u32::from_le_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]]);

        if row_offset as usize >= bytes.len() {
            return Err(SpriteError::RowOutOfBounds {
                frame: index,
                row: y,
                offset: row_offset,
                len: bytes.len(),
            });
        }

        rows.push(decode_row(bytes, index, y, row_offset, width, shadow)?);
    }

    Ok(RawFrame {
        width,
        height,
        hotx,
        hoty,
        rows,
    })
}

/// Parses a row up to the `0xFF` terminator (§4.1 / §4.3).
fn decode_row(
    bytes: &[u8],
    frame: usize,
    row: usize,
    row_offset: u32,
    width: u16,
    shadow: bool,
) -> Result<SpriteRow, SpriteError> {
    let len = bytes.len();
    let mut pos = row_offset as usize;
    let mut x = 0u32;
    let mut runs = Vec::new();

    loop {
        if pos >= len {
            return Err(SpriteError::RowUnterminated {
                frame,
                row,
                offset: row_offset,
                len,
            });
        }

        if bytes[pos] == ROW_DELIMITER {
            break;
        }

        if pos + 1 >= len {
            return Err(SpriteError::RunHeaderTruncated {
                frame,
                row,
                offset: pos,
                len,
            });
        }

        let skip = bytes[pos];
        let count = bytes[pos + 1];

        pos += 2;
        x += u32::from(skip);

        let pixels = if shadow {
            Vec::new()
        } else {
            let end = pos + usize::from(count);

            if end > len {
                return Err(SpriteError::PixelPayloadTruncated {
                    frame,
                    row,
                    offset: pos,
                    len,
                });
            }

            let pixels = bytes[pos..end].to_vec();

            pos = end;

            pixels
        };

        x += u32::from(count);

        if x > u32::from(width) {
            return Err(SpriteError::RowOverrun {
                frame,
                row,
                x,
                width,
            });
        }

        runs.push(SpriteRun {
            skip,
            count,
            pixels,
        });
    }

    Ok(SpriteRow { runs, painted: x })
}
