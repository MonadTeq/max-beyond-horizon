//! The block codec: the frame dispatchers, the block codes and the block cursor.
//!
//! Split from `mve` under HR-2.2; behaviour-neutral.

use super::*;

/// `VIDEO_DATA_11` — `nfPkDecomp`: block codes from decoding map 2.
#[allow(clippy::too_many_arguments)]
pub(crate) fn decode_block_frame(
    map: &[u8],
    stream: &[u8],
    frame: usize,
    header: &FrameHeader,
    stride: usize,
    cur: &mut [u8],
    prv: &[u8],
) -> Result<(), MveError> {
    let mut cursor = VideoCursor::new(stream, frame);
    let mut pattern = PatternScratch::new();
    let mut map_pos = 0usize;

    for block_y in 0..usize::from(header.height) {
        for pair in 0..usize::from(header.width) / 2 {
            let byte = map[map_pos];

            map_pos += 1;

            for (offset, opcode) in [(0usize, byte & 0x0F), (1usize, byte >> 4)] {
                let block_x = pair * 2 + offset;

                decode_block(
                    opcode,
                    frame,
                    block_x,
                    block_y,
                    header,
                    stride,
                    cur,
                    prv,
                    &mut cursor,
                    &mut pattern,
                )?;
            }
        }
    }

    Ok(())
}

/// `VIDEO_DATA_06` — `nfDecomp`: raw 8×8 blocks without a decoding map.
///
/// The oracle dispatches the opcode to `nfDecomp` (a `\todo` stub there); the payload is
/// the literal block stream of the Interplay container: 64 palette indices per block,
/// row by row, blocks in the same order as the decoding map of `VIDEO_DATA_11`.
pub(crate) fn decode_raw_frame(
    stream: &[u8],
    frame: usize,
    header: &FrameHeader,
    stride: usize,
    cur: &mut [u8],
) -> Result<(), MveError> {
    let mut offset = 0usize;

    for block_y in 0..usize::from(header.height) {
        for block_x in 0..usize::from(header.width) {
            let dst = block_offset(header, block_x, block_y, stride);
            let end = offset + 64;

            let Some(block) = stream.get(offset..end) else {
                return Err(MveError::TruncatedVideo { frame });
            };

            for row in 0..BLOCK_SIZE {
                let at = dst + row * stride;

                if at + BLOCK_SIZE <= cur.len() {
                    cur[at..at + BLOCK_SIZE]
                        .copy_from_slice(&block[row * BLOCK_SIZE..row * BLOCK_SIZE + BLOCK_SIZE]);
                }
            }

            offset = end;
        }
    }

    Ok(())
}

/// `VIDEO_DATA_10` — `nfDecompChg`: only the blocks with a set change bit are decoded.
///
/// Decoding map 1 (opcode 0x0E) is the change mask — one bit per 8×8 block in row-major
/// order, bit 0 of a byte is the earlier block. The block codes come from decoding map 2
/// (opcode 0x0F), the same nibble-pair layout as `VIDEO_DATA_11` (low nibble — the left
/// block of the pair). Blocks with a clear bit are copied from the previous frame, exactly
/// what `nfAdvance` + `nfDecompChg` do in the oracle (the double buffer after the swap
/// holds the frame before the last one, so the copy source is `prv`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn decode_change_frame(
    map: &[u8],
    change_map: &[u8],
    stream: &[u8],
    frame: usize,
    header: &FrameHeader,
    stride: usize,
    cur: &mut [u8],
    prv: &[u8],
) -> Result<(), MveError> {
    let mut cursor = VideoCursor::new(stream, frame);
    let mut pattern = PatternScratch::new();
    let blocks_x = usize::from(header.width);

    for block_y in 0..usize::from(header.height) {
        for block_x in 0..blocks_x {
            let block = block_y * blocks_x + block_x;

            if change_map[block / 8] & (1 << (block % 8)) == 0 {
                // The block did not change: take it from the previous frame. The
                // double buffer after `nfAdvance` holds the frame *before* the last
                // one, so the block is copied from `prv` (the last shown frame).
                let dst = block_offset(header, block_x, block_y, stride);

                copy_block(cur, dst, prv, dst as isize, stride);
                continue;
            }

            let pair_byte = map[block_y * blocks_x / 2 + block_x / 2];
            let opcode = if block_x % 2 == 0 {
                pair_byte & 0x0F
            } else {
                pair_byte >> 4
            };

            decode_block(
                opcode,
                frame,
                block_x,
                block_y,
                header,
                stride,
                cur,
                prv,
                &mut cursor,
                &mut pattern,
            )?;
        }
    }

    Ok(())
}

impl<'a> VideoCursor<'a> {
    fn new(data: &'a [u8], frame: usize) -> Self {
        Self {
            data,
            pos: 0,
            frame,
        }
    }

    fn byte(&mut self) -> Result<u8, MveError> {
        let value = *self
            .data
            .get(self.pos)
            .ok_or(MveError::TruncatedVideo { frame: self.frame })?;

        self.pos += 1;

        Ok(value)
    }

    fn block(&mut self) -> Result<[u8; 64], MveError> {
        let mut block = [0u8; 64];

        for pixel in &mut block {
            *pixel = self.byte()?;
        }

        Ok(block)
    }
}

#[allow(clippy::too_many_arguments)]
fn decode_block(
    opcode: u8,
    frame: usize,
    block_x: usize,
    block_y: usize,
    header: &FrameHeader,
    stride: usize,
    cur: &mut [u8],
    prv: &[u8],
    cursor: &mut VideoCursor<'_>,
    pattern: &mut PatternScratch,
) -> Result<(), MveError> {
    let dst = block_offset(header, block_x, block_y, stride);

    // Pattern blocks 0x7…0xA are ported from the oracle's `nfFillPattern*`
    // (tables `nf_pk_lut_4/5/6`), otherwise the order of pairs in some branches
    // differs from `nfPkDecomp` by a couple of pixels.
    if (0x7..=0xA).contains(&opcode) {
        return decode_pattern_block(opcode, frame, dst, stride, cur, cursor, pattern);
    }

    match opcode {
        // Copy of a block from the previous frame.
        0x0 => {
            copy_block(cur, dst, prv, dst as isize, stride);
        }
        // The block remains from the frame before (the double buffer already contains it).
        0x1 => {}
        // Motion vector from the frame before (positive).
        0x2 => {
            let byte = cursor.byte()?;
            let (dx, dy) = motion_vector(byte);
            let src = dst as isize + dy * stride as isize + dx;

            copy_within_block(cur, dst, src, stride);
        }
        // Motion vector from the current frame (negative).
        0x3 => {
            let byte = cursor.byte()?;
            let (dx, dy) = motion_vector(byte);
            let src = dst as isize - dy * stride as isize - dx;

            copy_within_block(cur, dst, src, stride);
        }
        // Copy from the previous frame with a shift of −8..7 on both axes.
        0x4 => {
            let byte = cursor.byte()?;
            let dx = isize::from(byte & 0x0F) - 8;
            let dy = isize::from(byte >> 4) - 8;
            let src = dst as isize + dy * stride as isize + dx;

            copy_block(cur, dst, prv, src, stride);
        }
        // Copy from the previous frame with an extended range (i8, i8).
        0x5 => {
            let dx = cursor.byte()? as i8 as isize;
            let dy = cursor.byte()? as i8 as isize;
            let src = dst as isize + dy * stride as isize + dx;

            copy_block(cur, dst, prv, src, stride);
        }
        // Does not occur in M.A.X.; FFmpeg does not touch the buffer either.
        0x6 => {}
        0xB => {
            let block = cursor.block()?;

            write_block(cur, dst, stride, &block);
        }
        0xC => {
            let mut block = [0u8; 64];

            for y in (0..8).step_by(2) {
                for x in (0..8).step_by(2) {
                    let value = cursor.byte()?;

                    block[y * 8 + x] = value;
                    block[y * 8 + x + 1] = value;
                    block[(y + 1) * 8 + x] = value;
                    block[(y + 1) * 8 + x + 1] = value;
                }
            }

            write_block(cur, dst, stride, &block);
        }
        0xD => {
            let mut block = [0u8; 64];
            let mut colors = [0u8; 2];

            for y in 0..8 {
                if y % 4 == 0 {
                    colors[0] = cursor.byte()?;
                    colors[1] = cursor.byte()?;
                }

                for x in 0..4 {
                    block[y * 8 + x] = colors[0];
                    block[y * 8 + 4 + x] = colors[1];
                }
            }

            write_block(cur, dst, stride, &block);
        }
        0xE => {
            let value = cursor.byte()?;
            let block = [value; 64];

            write_block(cur, dst, stride, &block);
        }
        0xF => {
            let mut block = [0u8; 64];
            let sample = [cursor.byte()?, cursor.byte()?];

            for y in 0..8 {
                for x in (0..8).step_by(2) {
                    block[y * 8 + x] = sample[y & 1];
                    block[y * 8 + x + 1] = sample[1 - (y & 1)];
                }
            }

            write_block(cur, dst, stride, &block);
        }
        other => {
            return Err(MveError::UnsupportedBlock {
                frame,
                opcode: other,
            });
        }
    }

    Ok(())
}
