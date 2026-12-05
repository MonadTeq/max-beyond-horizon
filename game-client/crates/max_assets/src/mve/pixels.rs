//! Pixel primitives of the codec: block offsets, motion vectors, copies and the 0xA writer.
//!
//! Split from `mve` under HR-2.2; behaviour-neutral.

use super::*;

/// One 32-bit word (4 pixels) from `map1/map2` (branch 0xA).
pub(crate) fn put_lut6_word(buf: &mut [u8], dst: usize, map1: &[u8], map2: &[u32], index: usize) {
    let at = |offset: usize| -> u32 { map2[usize::from(map1[index + offset])] };
    let word = (at(0) << 16) | (at(1) << 24) | at(2) | (at(3) << 8);

    put_u32(buf, dst, word);
}

pub(crate) fn put_u32(buf: &mut [u8], offset: usize, value: u32) {
    if offset + 4 <= buf.len() {
        buf[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
}

/// Exact row-by-row port of the `case 10` branch of `nfPkDecomp`.
///
/// Unlike the other patterns, here not only the 8×8 picture matters but also
/// the write order/shifts of `dst`: the branch first writes full rows and then
/// overlays the right half. We repeat the C code verbatim.
pub(crate) fn write_case_10(
    cur: &mut [u8],
    dst: &mut usize,
    src: &[u8],
    map1: &mut [u8; 512],
    map2: &mut [u32; 256],
    stride: usize,
) -> Result<(), MveError> {
    let back_right = stride * 7 - 8;
    let mut position = *dst as isize;

    let put = |cur: &mut [u8], at: isize, value: u32| {
        if at >= 0 {
            put_u32(cur, at as usize, value);
        }
    };
    let word = |map1: &[u8; 512], map2: &[u32; 256], index: usize| -> u32 {
        (map2[usize::from(map1[index])] << 16)
            | (map2[usize::from(map1[index + 1])] << 24)
            | map2[usize::from(map1[index + 2])]
            | (map2[usize::from(map1[index + 3])] << 8)
    };

    if src[0] > src[1] {
        for i in 0..8 {
            let value = NF_PK_LUT_6[usize::from(src[4 + i])];
            map1[i * 4..i * 4 + 4].copy_from_slice(&value.to_le_bytes());
        }
        for i in 0..8 {
            let value = NF_PK_LUT_6[usize::from(src[16 + i])];
            map1[32 + i * 4..32 + i * 4 + 4].copy_from_slice(&value.to_le_bytes());
        }

        set_colors4(map2, &src[0..4]);

        if src[12] > src[13] {
            for i in 0..4 {
                put(cur, position, word(map1, map2, i * 8));
                put(cur, position + 4, word(map1, map2, i * 8 + 4));
                position += stride as isize;
            }

            set_colors4(map2, &src[12..16]);

            for i in 0..4 {
                put(cur, position, word(map1, map2, 32 + i * 8));
                put(cur, position + 4, word(map1, map2, 32 + i * 8 + 4));
                position += stride as isize;
            }

            position -= stride as isize;
            position -= back_right as isize;
        } else {
            for i in 0..4 {
                put(cur, position, word(map1, map2, i * 8));
                position += stride as isize;
                put(cur, position, word(map1, map2, i * 8 + 4));
                position += stride as isize;
            }

            position -= (stride * 8 - 4) as isize;

            set_colors4(map2, &src[12..16]);

            for i in 0..4 {
                put(cur, position, word(map1, map2, 32 + i * 8));
                position += stride as isize;
                put(cur, position, word(map1, map2, 32 + i * 8 + 4));
                position += stride as isize;
            }

            position -= stride as isize;
            position -= 4;
            position -= back_right as isize;
        }
    } else {
        for i in 0..4 {
            let value = NF_PK_LUT_6[usize::from(src[4 + i])];
            map1[i * 4..i * 4 + 4].copy_from_slice(&value.to_le_bytes());
        }
        for i in 0..4 {
            let value = NF_PK_LUT_6[usize::from(src[12 + i])];
            map1[16 + i * 4..16 + i * 4 + 4].copy_from_slice(&value.to_le_bytes());
        }
        for i in 0..4 {
            let value = NF_PK_LUT_6[usize::from(src[20 + i])];
            map1[32 + i * 4..32 + i * 4 + 4].copy_from_slice(&value.to_le_bytes());
        }
        for i in 0..4 {
            let value = NF_PK_LUT_6[usize::from(src[28 + i])];
            map1[48 + i * 4..48 + i * 4 + 4].copy_from_slice(&value.to_le_bytes());
        }

        set_colors4(map2, &src[0..4]);

        for i in 0..2 {
            put(cur, position, word(map1, map2, i * 8));
            position += stride as isize;
            put(cur, position, word(map1, map2, i * 8 + 4));
            position += stride as isize;
        }

        set_colors4(map2, &src[8..12]);

        for i in 0..2 {
            put(cur, position, word(map1, map2, 16 + i * 8));
            position += stride as isize;
            put(cur, position, word(map1, map2, 16 + i * 8 + 4));
            position += stride as isize;
        }

        position -= (stride * 8 - 4) as isize;

        set_colors4(map2, &src[16..20]);

        for i in 0..2 {
            put(cur, position, word(map1, map2, 32 + i * 8));
            position += stride as isize;
            put(cur, position, word(map1, map2, 32 + i * 8 + 4));
            position += stride as isize;
        }

        set_colors4(map2, &src[24..28]);

        for i in 0..2 {
            put(cur, position, word(map1, map2, 48 + i * 8));
            position += stride as isize;
            put(cur, position, word(map1, map2, 48 + i * 8 + 4));
            position += stride as isize;
        }

        position -= stride as isize;
        position -= 4;
        position -= back_right as isize;
    }

    *dst = position.max(0) as usize;

    Ok(())
}

pub(crate) fn set_colors4(map2: &mut [u32; 256], src: &[u8]) {
    map2[0xC1] = u32::from(src[2]);
    map2[0xC3] = u32::from(src[0]);
    map2[0xC5] = u32::from(src[3]);
    map2[0xC7] = u32::from(src[1]);
    map2[0xE1] = u32::from(src[2]);
    map2[0xE3] = u32::from(src[0]);
    map2[0xE5] = u32::from(src[3]);
    map2[0xE7] = u32::from(src[1]);
}

/// Offset of a block in the frame buffer.
#[inline]
pub(crate) fn block_offset(
    header: &FrameHeader,
    block_x: usize,
    block_y: usize,
    stride: usize,
) -> usize {
    let x = usize::from(header.x) + block_x * BLOCK_SIZE;
    let y = usize::from(header.y) + block_y * BLOCK_SIZE;

    y * stride + x
}

/// Decoding of a motion vector byte (`nf_pk_lut_3`): (dx, dy).
///
/// The oracle table unfolds into the same formula as in FFmpeg:
/// `B < 56` — positive vector `(8 + B % 7, B / 7)`, otherwise —
/// `(-14 + (B - 56) % 29, 8 + (B - 56) / 29)`.
#[inline]
pub(crate) fn motion_vector(byte: u8) -> (isize, isize) {
    let value = isize::from(byte);

    if value < 56 {
        (8 + value % 7, value / 7)
    } else {
        (-14 + (value - 56) % 29, 8 + (value - 56) / 29)
    }
}

/// Copies 8×8 from `src` at the linear offset `src_offset` into `dst` at `dst_offset`.
pub(crate) fn copy_block(
    dst: &mut [u8],
    dst_offset: usize,
    src: &[u8],
    src_offset: isize,
    stride: usize,
) {
    let mut block = [0u8; 64];

    for row in 0..8 {
        for column in 0..8 {
            let source = src_offset + (row * stride + column) as isize;

            block[row * 8 + column] = if source >= 0 && (source as usize) < src.len() {
                src[source as usize]
            } else {
                0
            };
        }
    }

    write_block(dst, dst_offset, stride, &block);
}

/// Copies 8×8 inside one buffer (reading into a temporary block).
pub(crate) fn copy_within_block(
    dst: &mut [u8],
    dst_offset: usize,
    src_offset: isize,
    stride: usize,
) {
    let mut block = [0u8; 64];

    for row in 0..8 {
        for column in 0..8 {
            let source = src_offset + (row * stride + column) as isize;

            block[row * 8 + column] = if source >= 0 && (source as usize) < dst.len() {
                dst[source as usize]
            } else {
                0
            };
        }
    }

    write_block(dst, dst_offset, stride, &block);
}

pub(crate) fn write_block(dst: &mut [u8], dst_offset: usize, stride: usize, block: &[u8; 64]) {
    for row in 0..8 {
        let offset = dst_offset + row * stride;

        if offset + 8 <= dst.len() {
            dst[offset..offset + 8].copy_from_slice(&block[row * 8..row * 8 + 8]);
        }
    }
}
