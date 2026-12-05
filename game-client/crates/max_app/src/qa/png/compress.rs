//! CRC/Adler checksums and the fixed-Huffman deflate/inflate implementation.
//!
//! Split from `qa::png` under HR-2.2; behaviour-neutral.

pub(crate) const fn crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut index = 0usize;

    while index < 256 {
        let mut value = index as u32;

        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 != 0 {
                0xEDB8_8320 ^ (value >> 1)
            } else {
                value >> 1
            };
            bit += 1;
        }

        table[index] = value;
        index += 1;
    }

    table
}

pub(crate) const CRC_TABLE: [u32; 256] = crc_table();

/// CRC32 (IEEE, as in PNG).
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;

    for byte in data {
        crc = CRC_TABLE[((crc ^ u32::from(*byte)) & 0xFF) as usize] ^ (crc >> 8);
    }

    crc ^ 0xFFFF_FFFF
}

/// Adler-32 (as in zlib).
pub fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65_521;

    let mut a = 1u32;
    let mut b = 0u32;

    for byte in data {
        a = (a + u32::from(*byte)) % MOD;
        b = (b + a) % MOD;
    }

    (b << 16) | a
}

/// Base lengths of codes 257…285 (`RFC 1951` §3.2.5).
pub(crate) const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];

/// Extra bits of the length codes.
pub(crate) const LENGTH_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];

/// Base distances of codes 0…29.
pub(crate) const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];

/// Extra bits of the distance codes.
pub(crate) const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

/// Match length → (symbol, number of extra bits, extra bits value).
pub(crate) fn length_code(length: u16) -> (u16, u8, u16) {
    for index in (0..LENGTH_BASE.len()).rev() {
        if length >= LENGTH_BASE[index] {
            return (
                257 + index as u16,
                LENGTH_EXTRA[index],
                length - LENGTH_BASE[index],
            );
        }
    }

    (257, 0, 0)
}

/// Distance → (code, number of extra bits, extra bits value).
pub(crate) fn distance_code(distance: u16) -> (u16, u8, u16) {
    for index in (0..DIST_BASE.len()).rev() {
        if distance >= DIST_BASE[index] {
            return (index as u16, DIST_EXTRA[index], distance - DIST_BASE[index]);
        }
    }

    (0, 0, distance.saturating_sub(1))
}

/// Fixed literal/length tree code (`RFC 1951` §3.2.6).
pub(crate) fn fixed_literal(symbol: u16) -> (u32, u32) {
    match symbol {
        0..=143 => (0x30 + u32::from(symbol), 8),
        144..=255 => (0x190 + u32::from(symbol) - 144, 9),
        256..=279 => (u32::from(symbol) - 256, 7),
        _ => (0xC0 + u32::from(symbol) - 280, 8),
    }
}

/// Bit writer: bytes are filled from the least significant bit, Huffman codes
/// are sent starting from the most significant (as deflate requires).
pub(crate) struct BitWriter {
    out: Vec<u8>,
    bits: u32,
    count: u32,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            out: Vec::new(),
            bits: 0,
            count: 0,
        }
    }

    /// Write `count` bits of the value `value` (least significant bit first).
    fn put(&mut self, value: u32, count: u32) {
        debug_assert!(count < 32);

        if count == 0 {
            return;
        }

        self.bits |= (value & ((1u32 << count) - 1)) << self.count;
        self.count += count;

        while self.count >= 8 {
            self.out.push((self.bits & 0xFF) as u8);
            self.bits >>= 8;
            self.count -= 8;
        }
    }

    /// Write a Huffman code: the code bits go from most to least significant.
    fn put_code(&mut self, code: u32, length: u32) {
        let mut reversed = 0u32;
        let mut value = code;
        let mut remaining = length;

        while remaining > 0 {
            reversed = (reversed << 1) | (value & 1);
            value >>= 1;
            remaining -= 1;
        }

        self.put(reversed, length);
    }

    fn finish(mut self) -> Vec<u8> {
        if self.count > 0 {
            self.out.push((self.bits & 0xFF) as u8);
        }

        self.out
    }
}

/// deflate in a single block with a fixed tree (BTYPE = 01).
///
/// Greedy LZ77 over 3-byte matches: a hash chain of up to
/// [`MAX_CHAIN`] candidates, a 32 KiB window, matches up to 258 bytes. This is
/// enough for 640×480 frames (see the measurements in `encode_indexed`).
pub(crate) fn deflate_fixed(data: &[u8]) -> Vec<u8> {
    const WINDOW: usize = 32_768;
    const MIN_MATCH: usize = 3;
    const MAX_MATCH: usize = 258;
    const MAX_CHAIN: usize = 256;
    const NICE_LENGTH: usize = 258;
    const HASH_SIZE: usize = 1 << 15;

    let mut writer = BitWriter::new();
    writer.put(1, 1); // BFINAL
    writer.put(1, 2); // BTYPE = 01 (fixed Huffman)

    let hash_at = |index: usize| -> usize {
        let a = usize::from(data[index]);
        let b = usize::from(data[index + 1]);
        let c = usize::from(data[index + 2]);

        ((a << 10) ^ (b << 5) ^ c) & (HASH_SIZE - 1)
    };

    let mut head = vec![usize::MAX; HASH_SIZE];
    let mut prev = vec![usize::MAX; data.len()];
    let mut index = 0usize;

    while index < data.len() {
        let mut best_length = 0usize;
        let mut best_distance = 0usize;

        if index + MIN_MATCH <= data.len() {
            let hash = hash_at(index);
            let limit = index.saturating_sub(WINDOW);
            let max_length = (data.len() - index).min(MAX_MATCH);
            let mut candidate = head[hash];
            let mut chain = 0usize;

            while candidate != usize::MAX && candidate >= limit && chain < MAX_CHAIN {
                let mut length = 0usize;

                while length < max_length && data[candidate + length] == data[index + length] {
                    length += 1;
                }

                if length >= MIN_MATCH && length > best_length {
                    best_length = length;
                    best_distance = index - candidate;

                    if length >= NICE_LENGTH {
                        break;
                    }
                }

                candidate = prev[candidate];
                chain += 1;
            }

            prev[index] = head[hash];
            head[hash] = index;
        }

        if best_length >= MIN_MATCH {
            let (symbol, extra_bits, extra_value) = length_code(best_length as u16);
            let (code, code_length) = fixed_literal(symbol);
            writer.put_code(code, code_length);
            writer.put(u32::from(extra_value), u32::from(extra_bits));

            let (distance, distance_bits, distance_value) = distance_code(best_distance as u16);
            writer.put_code(u32::from(distance), 5);
            writer.put(u32::from(distance_value), u32::from(distance_bits));

            // Positions inside a match also go into the hash chain, otherwise
            // the following matches are searched only by the "heads" of the strings.
            for offset in 1..best_length {
                let position = index + offset;

                if position + MIN_MATCH <= data.len() {
                    let hash = hash_at(position);
                    prev[position] = head[hash];
                    head[hash] = position;
                }
            }

            index += best_length;
        } else {
            let (code, length) = fixed_literal(u16::from(data[index]));
            writer.put_code(code, length);
            index += 1;
        }
    }

    let (end_code, end_length) = fixed_literal(256);
    writer.put_code(end_code, end_length);

    writer.finish()
}

/// zlib stream (`0x78 0x01` + deflate + Adler-32).
pub(crate) fn zlib_compress(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() / 4 + 64);
    out.push(0x78);
    out.push(0x01);
    out.extend_from_slice(&deflate_fixed(data));
    out.extend_from_slice(&adler32(data).to_be_bytes());

    out
}

/// deflate bit reader.
pub(crate) struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    bit: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            bit: 0,
        }
    }

    fn bit(&mut self) -> Result<u32, String> {
        let byte = *self
            .data
            .get(self.pos)
            .ok_or_else(|| "deflate: поток оборван".to_string())?;
        let value = (u32::from(byte) >> self.bit) & 1;

        self.bit += 1;
        if self.bit == 8 {
            self.bit = 0;
            self.pos += 1;
        }

        Ok(value)
    }

    /// `count` bits least significant bit first (extra bits of lengths/distances).
    fn le_bits(&mut self, count: u32) -> Result<u32, String> {
        let mut value = 0u32;

        for shift in 0..count {
            value |= self.bit()? << shift;
        }

        Ok(value)
    }

    /// `count` bits most significant bit first (Huffman codes).
    fn huff(&mut self, count: u32) -> Result<u32, String> {
        let mut value = 0u32;

        for _ in 0..count {
            value = (value << 1) | self.bit()?;
        }

        Ok(value)
    }

    /// Byte boundary alignment (before a stored block).
    fn align(&mut self) {
        if self.bit != 0 {
            self.bit = 0;
            self.pos += 1;
        }
    }

    fn byte(&mut self) -> Result<u8, String> {
        let byte = *self
            .data
            .get(self.pos)
            .ok_or_else(|| "deflate: поток оборван".to_string())?;
        self.pos += 1;

        Ok(byte)
    }
}

/// Symbol of the fixed literal/length tree.
pub(crate) fn fixed_symbol(reader: &mut BitReader<'_>) -> Result<u16, String> {
    let first = reader.huff(7)?;

    if first <= 0x17 {
        return Ok((256 + first) as u16);
    }

    let second = (first << 1) | reader.huff(1)?;

    if (0x30..=0xBF).contains(&second) {
        return Ok((second - 0x30) as u16);
    }

    if (0xC0..=0xC7).contains(&second) {
        return Ok((280 + second - 0xC0) as u16);
    }

    let third = (second << 1) | reader.huff(1)?;

    if (0x190..=0x1FF).contains(&third) {
        return Ok((144 + third - 0x190) as u16);
    }

    Err(format!(
        "deflate: недопустимый код фиксированного дерева {third:#05x}"
    ))
}

pub(crate) fn inflate(zlib: &[u8]) -> Result<Vec<u8>, String> {
    if zlib.len() < 6 {
        return Err("zlib: поток короче заголовка".to_string());
    }

    let cmf = zlib[0];
    let flg = zlib[1];

    if cmf & 0x0F != 8 {
        return Err(format!(
            "zlib: метод сжатия {} (ожидался deflate 8)",
            cmf & 0x0F
        ));
    }
    if (u16::from(cmf) * 256 + u16::from(flg)) % 31 != 0 {
        return Err("zlib: неверная контрольная сумма заголовка".to_string());
    }
    if flg & 0x20 != 0 {
        return Err("zlib: preset dictionary не поддерживается".to_string());
    }

    let body = &zlib[2..zlib.len() - 4];
    let mut reader = BitReader::new(body);
    let mut out: Vec<u8> = Vec::new();

    loop {
        let last = reader.le_bits(1)? == 1;
        let kind = reader.le_bits(2)?;

        match kind {
            0 => {
                reader.align();
                let length = u32::from(reader.byte()?) | (u32::from(reader.byte()?) << 8);
                let inverse = u32::from(reader.byte()?) | (u32::from(reader.byte()?) << 8);

                if length != (!inverse & 0xFFFF) {
                    return Err("deflate: stored-блок с неверной длиной".to_string());
                }

                for _ in 0..length {
                    out.push(reader.byte()?);
                }
            }
            1 => loop {
                let symbol = fixed_symbol(&mut reader)?;

                match symbol {
                    0..=255 => out.push(symbol as u8),
                    256 => break,
                    257..=285 => {
                        let index = usize::from(symbol - 257);
                        let length = usize::from(LENGTH_BASE[index])
                            + reader.le_bits(u32::from(LENGTH_EXTRA[index]))? as usize;

                        let code = reader.huff(5)? as usize;
                        if code >= DIST_BASE.len() {
                            return Err(format!("deflate: код расстояния {code}"));
                        }
                        let distance = usize::from(DIST_BASE[code])
                            + reader.le_bits(u32::from(DIST_EXTRA[code]))? as usize;

                        if distance == 0 || distance > out.len() {
                            return Err(format!(
                                "deflate: расстояние {distance} больше выхода {}",
                                out.len()
                            ));
                        }

                        let start = out.len() - distance;
                        for offset in 0..length {
                            let byte = out[start + offset];
                            out.push(byte);
                        }
                    }
                    other => return Err(format!("deflate: символ {other} вне алфавита")),
                }
            },
            2 => return Err(
                "png: динамический Huffman не поддерживается — перегенерируйте кадр через qa_run"
                    .to_string(),
            ),
            _ => return Err("deflate: недопустимый тип блока (11)".to_string()),
        }

        if last {
            break;
        }
    }

    let expected = u32::from_be_bytes([
        zlib[zlib.len() - 4],
        zlib[zlib.len() - 3],
        zlib[zlib.len() - 2],
        zlib[zlib.len() - 1],
    ]);

    if adler32(&out) != expected {
        return Err("zlib: не совпала контрольная сумма данных".to_string());
    }

    Ok(out)
}
