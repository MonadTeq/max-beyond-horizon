//! The `nfPkDecomp` pattern branches (block codes 0x7…0xA), their LUTs and fills.
//!
//! Split from `mve` under HR-2.2; behaviour-neutral.

use super::*;

const NF_PK_LUT_4: [u32; 16] = [
    0xC3C3C3C3, 0xC3C3C1C3, 0xC3C3C3C1, 0xC3C3C1C1, 0xC1C3C3C3, 0xC1C3C1C3, 0xC1C3C3C1, 0xC1C3C1C1,
    0xC3C1C3C3, 0xC3C1C1C3, 0xC3C1C3C1, 0xC3C1C1C1, 0xC1C1C3C3, 0xC1C1C1C3, 0xC1C1C3C1, 0xC1C1C1C1,
];

const NF_PK_LUT_5: [u32; 256] = [
    0xC3C3C3C3, 0xC3C3C2C3, 0xC3C3C1C3, 0xC3C3C5C3, 0xC3C3C3C2, 0xC3C3C2C2, 0xC3C3C1C2, 0xC3C3C5C2,
    0xC3C3C3C1, 0xC3C3C2C1, 0xC3C3C1C1, 0xC3C3C5C1, 0xC3C3C3C5, 0xC3C3C2C5, 0xC3C3C1C5, 0xC3C3C5C5,
    0xC2C3C3C3, 0xC2C3C2C3, 0xC2C3C1C3, 0xC2C3C5C3, 0xC2C3C3C2, 0xC2C3C2C2, 0xC2C3C1C2, 0xC2C3C5C2,
    0xC2C3C3C1, 0xC2C3C2C1, 0xC2C3C1C1, 0xC2C3C5C1, 0xC2C3C3C5, 0xC2C3C2C5, 0xC2C3C1C5, 0xC2C3C5C5,
    0xC1C3C3C3, 0xC1C3C2C3, 0xC1C3C1C3, 0xC1C3C5C3, 0xC1C3C3C2, 0xC1C3C2C2, 0xC1C3C1C2, 0xC1C3C5C2,
    0xC1C3C3C1, 0xC1C3C2C1, 0xC1C3C1C1, 0xC1C3C5C1, 0xC1C3C3C5, 0xC1C3C2C5, 0xC1C3C1C5, 0xC1C3C5C5,
    0xC5C3C3C3, 0xC5C3C2C3, 0xC5C3C1C3, 0xC5C3C5C3, 0xC5C3C3C2, 0xC5C3C2C2, 0xC5C3C1C2, 0xC5C3C5C2,
    0xC5C3C3C1, 0xC5C3C2C1, 0xC5C3C1C1, 0xC5C3C5C1, 0xC5C3C3C5, 0xC5C3C2C5, 0xC5C3C1C5, 0xC5C3C5C5,
    0xC3C2C3C3, 0xC3C2C2C3, 0xC3C2C1C3, 0xC3C2C5C3, 0xC3C2C3C2, 0xC3C2C2C2, 0xC3C2C1C2, 0xC3C2C5C2,
    0xC3C2C3C1, 0xC3C2C2C1, 0xC3C2C1C1, 0xC3C2C5C1, 0xC3C2C3C5, 0xC3C2C2C5, 0xC3C2C1C5, 0xC3C2C5C5,
    0xC2C2C3C3, 0xC2C2C2C3, 0xC2C2C1C3, 0xC2C2C5C3, 0xC2C2C3C2, 0xC2C2C2C2, 0xC2C2C1C2, 0xC2C2C5C2,
    0xC2C2C3C1, 0xC2C2C2C1, 0xC2C2C1C1, 0xC2C2C5C1, 0xC2C2C3C5, 0xC2C2C2C5, 0xC2C2C1C5, 0xC2C2C5C5,
    0xC1C2C3C3, 0xC1C2C2C3, 0xC1C2C1C3, 0xC1C2C5C3, 0xC1C2C3C2, 0xC1C2C2C2, 0xC1C2C1C2, 0xC1C2C5C2,
    0xC1C2C3C1, 0xC1C2C2C1, 0xC1C2C1C1, 0xC1C2C5C1, 0xC1C2C3C5, 0xC1C2C2C5, 0xC1C2C1C5, 0xC1C2C5C5,
    0xC5C2C3C3, 0xC5C2C2C3, 0xC5C2C1C3, 0xC5C2C5C3, 0xC5C2C3C2, 0xC5C2C2C2, 0xC5C2C1C2, 0xC5C2C5C2,
    0xC5C2C3C1, 0xC5C2C2C1, 0xC5C2C1C1, 0xC5C2C5C1, 0xC5C2C3C5, 0xC5C2C2C5, 0xC5C2C1C5, 0xC5C2C5C5,
    0xC3C1C3C3, 0xC3C1C2C3, 0xC3C1C1C3, 0xC3C1C5C3, 0xC3C1C3C2, 0xC3C1C2C2, 0xC3C1C1C2, 0xC3C1C5C2,
    0xC3C1C3C1, 0xC3C1C2C1, 0xC3C1C1C1, 0xC3C1C5C1, 0xC3C1C3C5, 0xC3C1C2C5, 0xC3C1C1C5, 0xC3C1C5C5,
    0xC2C1C3C3, 0xC2C1C2C3, 0xC2C1C1C3, 0xC2C1C5C3, 0xC2C1C3C2, 0xC2C1C2C2, 0xC2C1C1C2, 0xC2C1C5C2,
    0xC2C1C3C1, 0xC2C1C2C1, 0xC2C1C1C1, 0xC2C1C5C1, 0xC2C1C3C5, 0xC2C1C2C5, 0xC2C1C1C5, 0xC2C1C5C5,
    0xC1C1C3C3, 0xC1C1C2C3, 0xC1C1C1C3, 0xC1C1C5C3, 0xC1C1C3C2, 0xC1C1C2C2, 0xC1C1C1C2, 0xC1C1C5C2,
    0xC1C1C3C1, 0xC1C1C2C1, 0xC1C1C1C1, 0xC1C1C5C1, 0xC1C1C3C5, 0xC1C1C2C5, 0xC1C1C1C5, 0xC1C1C5C5,
    0xC5C1C3C3, 0xC5C1C2C3, 0xC5C1C1C3, 0xC5C1C5C3, 0xC5C1C3C2, 0xC5C1C2C2, 0xC5C1C1C2, 0xC5C1C5C2,
    0xC5C1C3C1, 0xC5C1C2C1, 0xC5C1C1C1, 0xC5C1C5C1, 0xC5C1C3C5, 0xC5C1C2C5, 0xC5C1C1C5, 0xC5C1C5C5,
    0xC3C5C3C3, 0xC3C5C2C3, 0xC3C5C1C3, 0xC3C5C5C3, 0xC3C5C3C2, 0xC3C5C2C2, 0xC3C5C1C2, 0xC3C5C5C2,
    0xC3C5C3C1, 0xC3C5C2C1, 0xC3C5C1C1, 0xC3C5C5C1, 0xC3C5C3C5, 0xC3C5C2C5, 0xC3C5C1C5, 0xC3C5C5C5,
    0xC2C5C3C3, 0xC2C5C2C3, 0xC2C5C1C3, 0xC2C5C5C3, 0xC2C5C3C2, 0xC2C5C2C2, 0xC2C5C1C2, 0xC2C5C5C2,
    0xC2C5C3C1, 0xC2C5C2C1, 0xC2C5C1C1, 0xC2C5C5C1, 0xC2C5C3C5, 0xC2C5C2C5, 0xC2C5C1C5, 0xC2C5C5C5,
    0xC1C5C3C3, 0xC1C5C2C3, 0xC1C5C1C3, 0xC1C5C5C3, 0xC1C5C3C2, 0xC1C5C2C2, 0xC1C5C1C2, 0xC1C5C5C2,
    0xC1C5C3C1, 0xC1C5C2C1, 0xC1C5C1C1, 0xC1C5C5C1, 0xC1C5C3C5, 0xC1C5C2C5, 0xC1C5C1C5, 0xC1C5C5C5,
    0xC5C5C3C3, 0xC5C5C2C3, 0xC5C5C1C3, 0xC5C5C5C3, 0xC5C5C3C2, 0xC5C5C2C2, 0xC5C5C1C2, 0xC5C5C5C2,
    0xC5C5C3C1, 0xC5C5C2C1, 0xC5C5C1C1, 0xC5C5C5C1, 0xC5C5C3C5, 0xC5C5C2C5, 0xC5C5C1C5, 0xC5C5C5C5,
];

pub(crate) const NF_PK_LUT_6: [u32; 256] = [
    0xE3C3E3C3, 0xE3C7E3C3, 0xE3C1E3C3, 0xE3C5E3C3, 0xE7C3E3C3, 0xE7C7E3C3, 0xE7C1E3C3, 0xE7C5E3C3,
    0xE1C3E3C3, 0xE1C7E3C3, 0xE1C1E3C3, 0xE1C5E3C3, 0xE5C3E3C3, 0xE5C7E3C3, 0xE5C1E3C3, 0xE5C5E3C3,
    0xE3C3E3C7, 0xE3C7E3C7, 0xE3C1E3C7, 0xE3C5E3C7, 0xE7C3E3C7, 0xE7C7E3C7, 0xE7C1E3C7, 0xE7C5E3C7,
    0xE1C3E3C7, 0xE1C7E3C7, 0xE1C1E3C7, 0xE1C5E3C7, 0xE5C3E3C7, 0xE5C7E3C7, 0xE5C1E3C7, 0xE5C5E3C7,
    0xE3C3E3C1, 0xE3C7E3C1, 0xE3C1E3C1, 0xE3C5E3C1, 0xE7C3E3C1, 0xE7C7E3C1, 0xE7C1E3C1, 0xE7C5E3C1,
    0xE1C3E3C1, 0xE1C7E3C1, 0xE1C1E3C1, 0xE1C5E3C1, 0xE5C3E3C1, 0xE5C7E3C1, 0xE5C1E3C1, 0xE5C5E3C1,
    0xE3C3E3C5, 0xE3C7E3C5, 0xE3C1E3C5, 0xE3C5E3C5, 0xE7C3E3C5, 0xE7C7E3C5, 0xE7C1E3C5, 0xE7C5E3C5,
    0xE1C3E3C5, 0xE1C7E3C5, 0xE1C1E3C5, 0xE1C5E3C5, 0xE5C3E3C5, 0xE5C7E3C5, 0xE5C1E3C5, 0xE5C5E3C5,
    0xE3C3E7C3, 0xE3C7E7C3, 0xE3C1E7C3, 0xE3C5E7C3, 0xE7C3E7C3, 0xE7C7E7C3, 0xE7C1E7C3, 0xE7C5E7C3,
    0xE1C3E7C3, 0xE1C7E7C3, 0xE1C1E7C3, 0xE1C5E7C3, 0xE5C3E7C3, 0xE5C7E7C3, 0xE5C1E7C3, 0xE5C5E7C3,
    0xE3C3E7C7, 0xE3C7E7C7, 0xE3C1E7C7, 0xE3C5E7C7, 0xE7C3E7C7, 0xE7C7E7C7, 0xE7C1E7C7, 0xE7C5E7C7,
    0xE1C3E7C7, 0xE1C7E7C7, 0xE1C1E7C7, 0xE1C5E7C7, 0xE5C3E7C7, 0xE5C7E7C7, 0xE5C1E7C7, 0xE5C5E7C7,
    0xE3C3E7C1, 0xE3C7E7C1, 0xE3C1E7C1, 0xE3C5E7C1, 0xE7C3E7C1, 0xE7C7E7C1, 0xE7C1E7C1, 0xE7C5E7C1,
    0xE1C3E7C1, 0xE1C7E7C1, 0xE1C1E7C1, 0xE1C5E7C1, 0xE5C3E7C1, 0xE5C7E7C1, 0xE5C1E7C1, 0xE5C5E7C1,
    0xE3C3E7C5, 0xE3C7E7C5, 0xE3C1E7C5, 0xE3C5E7C5, 0xE7C3E7C5, 0xE7C7E7C5, 0xE7C1E7C5, 0xE7C5E7C5,
    0xE1C3E7C5, 0xE1C7E7C5, 0xE1C1E7C5, 0xE1C5E7C5, 0xE5C3E7C5, 0xE5C7E7C5, 0xE5C1E7C5, 0xE5C5E7C5,
    0xE3C3E1C3, 0xE3C7E1C3, 0xE3C1E1C3, 0xE3C5E1C3, 0xE7C3E1C3, 0xE7C7E1C3, 0xE7C1E1C3, 0xE7C5E1C3,
    0xE1C3E1C3, 0xE1C7E1C3, 0xE1C1E1C3, 0xE1C5E1C3, 0xE5C3E1C3, 0xE5C7E1C3, 0xE5C1E1C3, 0xE5C5E1C3,
    0xE3C3E1C7, 0xE3C7E1C7, 0xE3C1E1C7, 0xE3C5E1C7, 0xE7C3E1C7, 0xE7C7E1C7, 0xE7C1E1C7, 0xE7C5E1C7,
    0xE1C3E1C7, 0xE1C7E1C7, 0xE1C1E1C7, 0xE1C5E1C7, 0xE5C3E1C7, 0xE5C7E1C7, 0xE5C1E1C7, 0xE5C5E1C7,
    0xE3C3E1C1, 0xE3C7E1C1, 0xE3C1E1C1, 0xE3C5E1C1, 0xE7C3E1C1, 0xE7C7E1C1, 0xE7C1E1C1, 0xE7C5E1C1,
    0xE1C3E1C1, 0xE1C7E1C1, 0xE1C1E1C1, 0xE1C5E1C1, 0xE5C3E1C1, 0xE5C7E1C1, 0xE5C1E1C1, 0xE5C5E1C1,
    0xE3C3E1C5, 0xE3C7E1C5, 0xE3C1E1C5, 0xE3C5E1C5, 0xE7C3E1C5, 0xE7C7E1C5, 0xE7C1E1C5, 0xE7C5E1C5,
    0xE1C3E1C5, 0xE1C7E1C5, 0xE1C1E1C5, 0xE1C5E1C5, 0xE5C3E1C5, 0xE5C7E1C5, 0xE5C1E1C5, 0xE5C5E1C5,
    0xE3C3E5C3, 0xE3C7E5C3, 0xE3C1E5C3, 0xE3C5E5C3, 0xE7C3E5C3, 0xE7C7E5C3, 0xE7C1E5C3, 0xE7C5E5C3,
    0xE1C3E5C3, 0xE1C7E5C3, 0xE1C1E5C3, 0xE1C5E5C3, 0xE5C3E5C3, 0xE5C7E5C3, 0xE5C1E5C3, 0xE5C5E5C3,
    0xE3C3E5C7, 0xE3C7E5C7, 0xE3C1E5C7, 0xE3C5E5C7, 0xE7C3E5C7, 0xE7C7E5C7, 0xE7C1E5C7, 0xE7C5E5C7,
    0xE1C3E5C7, 0xE1C7E5C7, 0xE1C1E5C7, 0xE1C5E5C7, 0xE5C3E5C7, 0xE5C7E5C7, 0xE5C1E5C7, 0xE5C5E5C7,
    0xE3C3E5C1, 0xE3C7E5C1, 0xE3C1E5C1, 0xE3C5E5C1, 0xE7C3E5C1, 0xE7C7E5C1, 0xE7C1E5C1, 0xE7C5E5C1,
    0xE1C3E5C1, 0xE1C7E5C1, 0xE1C1E5C1, 0xE1C5E5C1, 0xE5C3E5C1, 0xE5C7E5C1, 0xE5C1E5C1, 0xE5C5E5C1,
    0xE3C3E5C5, 0xE3C7E5C5, 0xE3C1E5C5, 0xE3C5E5C5, 0xE7C3E5C5, 0xE7C7E5C5, 0xE7C1E5C5, 0xE7C5E5C5,
    0xE1C3E5C5, 0xE1C7E5C5, 0xE1C1E5C5, 0xE1C5E5C5, 0xE5C3E5C5, 0xE5C7E5C5, 0xE5C1E5C5, 0xE5C5E5C5,
];

/// Scratch of pattern blocks: `map1/map2` as in `nfPkDecomp` (per frame).
pub(crate) struct PatternScratch {
    map1: [u8; 512],
    map2: [u32; 256],
}

impl PatternScratch {
    pub(crate) fn new() -> Self {
        Self {
            map1: [0u8; 512],
            map2: [0u32; 256],
        }
    }
}

/// Exact port of the pattern branches of `nfPkDecomp` (block codes 0x7…0xA).
pub(crate) fn decode_pattern_block(
    opcode: u8,
    _frame: usize,
    mut dst: usize,
    stride: usize,
    cur: &mut [u8],
    cursor: &mut VideoCursor<'_>,
    pattern: &mut PatternScratch,
) -> Result<(), MveError> {
    let available = cursor.data.len().saturating_sub(cursor.pos);
    let take = available.min(64);
    let mut buffer = [0u8; 64];
    buffer[..take].copy_from_slice(&cursor.data[cursor.pos..cursor.pos + take]);

    // Code 0xA — a row-by-row port of `nfPkDecomp` (in it every
    // adjustment of `dst` matters, not just the final picture of the block).
    if opcode == 0xA {
        let result = write_case_10(
            cur,
            &mut dst,
            &buffer,
            &mut pattern.map1,
            &mut pattern.map2,
            stride,
        );

        // The `src[0] > src[1]` branch (A) reads 24 bytes, otherwise (B) — 32.
        let consumed = if buffer[0] > buffer[1] { 24 } else { 32 };

        cursor.pos = (cursor.pos + consumed).min(cursor.data.len());

        return result;
    }

    match opcode {
        0x7 => {
            let src = &buffer[..];

            if src[0] > src[1] {
                for i in 0..2 {
                    let value = NF_PK_LUT_4[usize::from(src[2 + i] & 0x0F)];
                    pattern.map1[i * 8..i * 8 + 4].copy_from_slice(&value.to_le_bytes());
                    let value = NF_PK_LUT_4[usize::from(src[2 + i] >> 4)];
                    pattern.map1[4 + i * 8..4 + i * 8 + 4].copy_from_slice(&value.to_le_bytes());
                }

                pattern.map2[0xC1] = (u32::from(src[1]) << 8) | u32::from(src[1]);
                pattern.map2[0xC3] = (u32::from(src[0]) << 8) | u32::from(src[0]);

                for pair in 0..4 {
                    let base = pair * 4;
                    let word0 = (pattern.map2[usize::from(pattern.map1[base])] << 16)
                        | pattern.map2[usize::from(pattern.map1[base + 1])];
                    let word1 = (pattern.map2[usize::from(pattern.map1[base + 2])] << 16)
                        | pattern.map2[usize::from(pattern.map1[base + 3])];

                    for row in [pair * 2, pair * 2 + 1] {
                        put_u32(cur, dst + row * stride, word0);
                        put_u32(cur, dst + row * stride + 4, word1);
                    }
                }

                cursor.pos += 4;
            } else {
                fill_pattern(
                    cur,
                    dst,
                    stride,
                    src,
                    &mut pattern.map1,
                    &mut pattern.map2,
                    8,
                    0,
                    0,
                );
                cursor.pos += 10;
            }
        }
        0x8 => {
            let src = &buffer[..];

            if src[0] > src[1] {
                if src[6] > src[7] {
                    fill_pattern(
                        cur,
                        dst,
                        stride,
                        src,
                        &mut pattern.map1,
                        &mut pattern.map2,
                        4,
                        0,
                        0,
                    );
                    fill_pattern(
                        cur,
                        dst + 4 * stride,
                        stride,
                        &src[6..],
                        &mut pattern.map1,
                        &mut pattern.map2,
                        4,
                        16,
                        0,
                    );
                } else {
                    fill_pattern(
                        cur,
                        dst,
                        stride,
                        src,
                        &mut pattern.map1,
                        &mut pattern.map2,
                        4,
                        0,
                        1,
                    );
                    fill_pattern(
                        cur,
                        dst + 4,
                        stride,
                        &src[6..],
                        &mut pattern.map1,
                        &mut pattern.map2,
                        4,
                        16,
                        2,
                    );
                }

                cursor.pos += 12;
            } else {
                fill_pattern(
                    cur,
                    dst,
                    stride,
                    src,
                    &mut pattern.map1,
                    &mut pattern.map2,
                    2,
                    0,
                    2,
                );
                fill_pattern(
                    cur,
                    dst + 4 * stride,
                    stride,
                    &src[4..],
                    &mut pattern.map1,
                    &mut pattern.map2,
                    2,
                    8,
                    2,
                );
                fill_pattern(
                    cur,
                    dst + 4,
                    stride,
                    &src[8..],
                    &mut pattern.map1,
                    &mut pattern.map2,
                    2,
                    16,
                    2,
                );
                fill_pattern(
                    cur,
                    dst + 4 * stride + 4,
                    stride,
                    &src[12..],
                    &mut pattern.map1,
                    &mut pattern.map2,
                    2,
                    24,
                    2,
                );
                cursor.pos += 16;
            }
        }
        0x9 => {
            let src = &buffer[..];

            if src[0] > src[1] {
                if src[2] > src[3] {
                    fill_pattern11(src, &mut pattern.map1, &mut pattern.map2, 8, 0);

                    for i in 0..4 {
                        fill_pattern12(
                            cur,
                            dst + i * 2 * stride,
                            &pattern.map1,
                            &pattern.map2,
                            i * 8,
                            0,
                        );
                        fill_pattern12(
                            cur,
                            dst + (i * 2 + 1) * stride,
                            &pattern.map1,
                            &pattern.map2,
                            i * 8,
                            0,
                        );
                    }

                    cursor.pos += 12;
                } else {
                    fill_pattern11(src, &mut pattern.map1, &mut pattern.map2, 8, 1);

                    for i in 0..8 {
                        fill_pattern12(
                            cur,
                            dst + i * stride,
                            &pattern.map1,
                            &pattern.map2,
                            i * 4,
                            1,
                        );
                    }

                    cursor.pos += 12;
                }
            } else if src[2] > src[3] {
                fill_pattern11(src, &mut pattern.map1, &mut pattern.map2, 8, 1);

                for i in 0..4 {
                    fill_pattern12(
                        cur,
                        dst + i * 2 * stride,
                        &pattern.map1,
                        &pattern.map2,
                        i * 4,
                        1,
                    );
                    fill_pattern12(
                        cur,
                        dst + (i * 2 + 1) * stride,
                        &pattern.map1,
                        &pattern.map2,
                        i * 4,
                        1,
                    );
                }

                cursor.pos += 8;
            } else {
                fill_pattern11(src, &mut pattern.map1, &mut pattern.map2, 16, 0);

                for i in 0..8 {
                    fill_pattern12(
                        cur,
                        dst + i * stride,
                        &pattern.map1,
                        &pattern.map2,
                        i * 8,
                        0,
                    );
                }

                cursor.pos += 20;
            }
        }
        0xA => {
            let src = &buffer[..];

            if src[0] > src[1] {
                for i in 0..8 {
                    let value = NF_PK_LUT_6[usize::from(src[4 + i])];
                    pattern.map1[i * 4..i * 4 + 4].copy_from_slice(&value.to_le_bytes());
                }
                for i in 0..8 {
                    let value = NF_PK_LUT_6[usize::from(src[16 + i])];
                    pattern.map1[32 + i * 4..32 + i * 4 + 4].copy_from_slice(&value.to_le_bytes());
                }

                set_colors4(&mut pattern.map2, &src[0..4]);

                if src[12] > src[13] {
                    for i in 0..4 {
                        fill_pattern12(
                            cur,
                            dst + i * stride,
                            &pattern.map1,
                            &pattern.map2,
                            i * 8,
                            0,
                        );
                    }

                    set_colors4(&mut pattern.map2, &src[12..16]);

                    for i in 0..4 {
                        fill_pattern12(
                            cur,
                            dst + (4 + i) * stride,
                            &pattern.map1,
                            &pattern.map2,
                            32 + i * 8,
                            0,
                        );
                    }
                } else {
                    // The left half — full 8-pixel rows.
                    for i in 0..4 {
                        fill_pattern12(
                            cur,
                            dst + i * 2 * stride,
                            &pattern.map1,
                            &pattern.map2,
                            i * 8,
                            0,
                        );
                        fill_pattern12(
                            cur,
                            dst + (i * 2 + 1) * stride,
                            &pattern.map1,
                            &pattern.map2,
                            i * 8,
                            0,
                        );
                    }

                    // The right half — 4-pixel words over the right columns.
                    set_colors4(&mut pattern.map2, &src[12..16]);

                    for i in 0..4 {
                        put_lut6_word(
                            cur,
                            dst + i * 2 * stride + 4,
                            &pattern.map1,
                            &pattern.map2,
                            32 + i * 8,
                        );
                        put_lut6_word(
                            cur,
                            dst + (i * 2 + 1) * stride + 4,
                            &pattern.map1,
                            &pattern.map2,
                            32 + i * 8 + 4,
                        );
                    }
                }

                cursor.pos += 24;
            } else {
                for i in 0..4 {
                    let value = NF_PK_LUT_6[usize::from(src[4 + i])];
                    pattern.map1[i * 4..i * 4 + 4].copy_from_slice(&value.to_le_bytes());
                }
                for i in 0..4 {
                    let value = NF_PK_LUT_6[usize::from(src[12 + i])];
                    pattern.map1[16 + i * 4..16 + i * 4 + 4].copy_from_slice(&value.to_le_bytes());
                }
                for i in 0..4 {
                    let value = NF_PK_LUT_6[usize::from(src[20 + i])];
                    pattern.map1[32 + i * 4..32 + i * 4 + 4].copy_from_slice(&value.to_le_bytes());
                }
                for i in 0..4 {
                    let value = NF_PK_LUT_6[usize::from(src[28 + i])];
                    pattern.map1[48 + i * 4..48 + i * 4 + 4].copy_from_slice(&value.to_le_bytes());
                }

                // Four 4x4 quadrants, one u32 per row.
                set_colors4(&mut pattern.map2, &src[0..4]);

                for i in 0..2 {
                    put_lut6_word(
                        cur,
                        dst + i * 2 * stride,
                        &pattern.map1,
                        &pattern.map2,
                        i * 8,
                    );
                    put_lut6_word(
                        cur,
                        dst + (i * 2 + 1) * stride,
                        &pattern.map1,
                        &pattern.map2,
                        i * 8 + 4,
                    );
                }

                set_colors4(&mut pattern.map2, &src[8..12]);

                for i in 0..2 {
                    put_lut6_word(
                        cur,
                        dst + (4 + i * 2) * stride,
                        &pattern.map1,
                        &pattern.map2,
                        16 + i * 8,
                    );
                    put_lut6_word(
                        cur,
                        dst + (4 + i * 2 + 1) * stride,
                        &pattern.map1,
                        &pattern.map2,
                        16 + i * 8 + 4,
                    );
                }

                set_colors4(&mut pattern.map2, &src[16..20]);

                for i in 0..2 {
                    put_lut6_word(
                        cur,
                        dst + i * 2 * stride + 4,
                        &pattern.map1,
                        &pattern.map2,
                        32 + i * 8,
                    );
                    put_lut6_word(
                        cur,
                        dst + (i * 2 + 1) * stride + 4,
                        &pattern.map1,
                        &pattern.map2,
                        32 + i * 8 + 4,
                    );
                }

                set_colors4(&mut pattern.map2, &src[24..28]);

                for i in 0..2 {
                    put_lut6_word(
                        cur,
                        dst + (4 + i * 2) * stride + 4,
                        &pattern.map1,
                        &pattern.map2,
                        48 + i * 8,
                    );
                    put_lut6_word(
                        cur,
                        dst + (4 + i * 2 + 1) * stride + 4,
                        &pattern.map1,
                        &pattern.map2,
                        48 + i * 8 + 4,
                    );
                }

                cursor.pos += 32;
            }
        }
        _ => unreachable!("decode_pattern_block: 0x7..=0xA"),
    }

    cursor.pos = cursor.pos.min(cursor.data.len());

    Ok(())
}

/// `nfFillPattern`: 2-color pattern (`run` iterations of 1/2 rows).
#[allow(clippy::too_many_arguments)]
fn fill_pattern(
    buf: &mut [u8],
    dst: usize,
    stride: usize,
    src: &[u8],
    map1: &mut [u8],
    map2: &mut [u32],
    run: usize,
    offset: usize,
    mode: usize,
) {
    for i in 0..run {
        let value = NF_PK_LUT_5[usize::from(src[2 + i])];

        map1[offset + i * 4..offset + i * 4 + 4].copy_from_slice(&value.to_le_bytes());
    }

    map2[0xC1] = (u32::from(src[1]) << 8) | u32::from(src[0]);
    map2[0xC2] = (u32::from(src[0]) << 8) | u32::from(src[1]);
    map2[0xC3] = (u32::from(src[0]) << 8) | u32::from(src[0]);
    map2[0xC5] = (u32::from(src[1]) << 8) | u32::from(src[1]);

    let mut row = dst;

    for i in 0..run {
        let index = offset + i * 4;

        match mode {
            2 => {
                put_u32(
                    buf,
                    row,
                    (map2[usize::from(map1[index])] << 16) | map2[usize::from(map1[index + 1])],
                );
                row += stride;
                put_u32(
                    buf,
                    row,
                    (map2[usize::from(map1[index + 2])] << 16) | map2[usize::from(map1[index + 3])],
                );
                row += stride;
            }
            1 => {
                put_u32(
                    buf,
                    row,
                    (map2[usize::from(map1[index + 2])] << 16) | map2[usize::from(map1[index + 1])],
                );
                row += stride;
                put_u32(
                    buf,
                    row,
                    (map2[usize::from(map1[index + 2])] << 16) | map2[usize::from(map1[index + 3])],
                );
                row += stride;
            }
            _ => {
                put_u32(
                    buf,
                    row,
                    (map2[usize::from(map1[index])] << 16) | map2[usize::from(map1[index + 1])],
                );
                put_u32(
                    buf,
                    row + 4,
                    (map2[usize::from(map1[index + 2])] << 16) | map2[usize::from(map1[index + 3])],
                );
                row += stride;
            }
        }
    }
}

/// `nfFillPattern11`: 4-color pattern, fills `map1`.
fn fill_pattern11(src: &[u8], map1: &mut [u8], map2: &mut [u32], stride: usize, mode: usize) {
    for i in 0..stride {
        let mut value = NF_PK_LUT_6[usize::from(src[4 + i])];

        if mode != 0 {
            value = value.swap_bytes();
        }

        map1[i * 4..i * 4 + 4].copy_from_slice(&value.to_le_bytes());
    }

    map2[0xC1] = u32::from(src[2]);
    map2[0xC3] = u32::from(src[0]);
    map2[0xC5] = u32::from(src[3]);
    map2[0xC7] = u32::from(src[1]);
    map2[0xE1] = u32::from(src[2]);
    map2[0xE3] = u32::from(src[0]);
    map2[0xE5] = u32::from(src[3]);
    map2[0xE7] = u32::from(src[1]);
}

/// `nfFillPattern12`: a 4-color row/two rows over `map1`.
fn fill_pattern12(
    buf: &mut [u8],
    dst: usize,
    map1: &[u8],
    map2: &[u32],
    index: usize,
    mode: usize,
) {
    let at = |offset: usize| -> u32 { map2[usize::from(map1[index + offset])] };

    match mode {
        0 => {
            put_u32(
                buf,
                dst,
                (at(0) << 16) | (at(1) << 24) | at(2) | (at(3) << 8),
            );
            put_u32(
                buf,
                dst + 4,
                (at(4) << 16) | (at(5) << 24) | at(6) | (at(7) << 8),
            );
        }
        1 => {
            put_u32(
                buf,
                dst,
                (at(0) << 24) | (at(0) << 16) | (at(1) << 8) | at(1),
            );
            put_u32(
                buf,
                dst + 4,
                (at(2) << 24) | (at(2) << 16) | (at(3) << 8) | at(3),
            );
        }
        _ => unreachable!("fill_pattern12 mode"),
    }
}
