#![forbid(unsafe_code)]

//! Pure-Rust RFC 1951 DEFLATE compressor (fixed-Huffman LZ77, method 8).

const MIN_MATCH: usize = 3;
const MAX_MATCH: usize = 258;
const WINDOW_SIZE: usize = 32_768;
const HASH_BITS: usize = 15;
const HASH_SIZE: usize = 1 << HASH_BITS;
const HASH_MASK: usize = HASH_SIZE - 1;

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
    131, 163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

struct BitWriter {
    out: Vec<u8>,
    buf: u64,
    bits: u8,
}

impl BitWriter {
    fn new(capacity: usize) -> Self {
        Self {
            out: Vec::with_capacity(capacity),
            buf: 0,
            bits: 0,
        }
    }

    fn write_bits_lsb(&mut self, val: u32, count: u8) {
        self.buf |= u64::from(val) << self.bits;
        self.bits += count;
        while self.bits >= 8 {
            self.out.push((self.buf & 0xFF) as u8);
            self.buf >>= 8;
            self.bits -= 8;
        }
    }

    /// Writes a Huffman code given MSB-first (RFC 1951 convention).
    fn write_bits_msb(&mut self, code: u16, count: u8) {
        let mut rev = 0u32;
        for i in 0..count {
            if (code >> (count - 1 - i)) & 1 != 0 {
                rev |= 1 << i;
            }
        }
        self.write_bits_lsb(rev, count);
    }

    fn finish(mut self) -> Vec<u8> {
        if self.bits > 0 {
            self.out.push((self.buf & 0xFF) as u8);
        }
        self.out
    }
}

fn write_fixed_litlen(bw: &mut BitWriter, sym: u16) {
    if sym <= 143 {
        bw.write_bits_msb(0b0011_0000 + sym, 8);
    } else if sym <= 255 {
        bw.write_bits_msb(0b1_1001_0000 + (sym - 144), 9);
    } else if sym <= 279 {
        bw.write_bits_msb(sym - 256, 7);
    } else {
        bw.write_bits_msb(0b1100_0000 + (sym - 280), 8);
    }
}

fn encode_length(bw: &mut BitWriter, len: usize) {
    let mut idx = 0usize;
    for i in (0..LEN_BASE.len()).rev() {
        if len >= usize::from(LEN_BASE[i]) {
            idx = i;
            break;
        }
    }
    write_fixed_litlen(bw, 257 + idx as u16);
    let extra = LEN_EXTRA[idx];
    if extra > 0 {
        bw.write_bits_lsb((len - usize::from(LEN_BASE[idx])) as u32, extra);
    }
}

fn encode_distance(bw: &mut BitWriter, dist: usize) {
    let mut idx = 0usize;
    for i in (0..DIST_BASE.len()).rev() {
        if dist >= usize::from(DIST_BASE[i]) {
            idx = i;
            break;
        }
    }
    bw.write_bits_msb(idx as u16, 5);
    let extra = DIST_EXTRA[idx];
    if extra > 0 {
        bw.write_bits_lsb((dist - usize::from(DIST_BASE[idx])) as u32, extra);
    }
}

#[inline]
fn hash3(data: &[u8], pos: usize) -> usize {
    let v = (u32::from(data[pos]) << 16)
        | (u32::from(data[pos + 1]) << 8)
        | u32::from(data[pos + 2]);
    ((v.wrapping_mul(0x1E35_A7BD)) >> (32 - HASH_BITS)) as usize & HASH_MASK
}

/// Compresses `data` into a raw RFC 1951 DEFLATE stream (fixed Huffman + LZ77).
pub fn deflate_raw(data: &[u8]) -> Vec<u8> {
    let mut bw = BitWriter::new(data.len().max(16));
    // BFINAL = 1, BTYPE = 01 (fixed Huffman) => bits LSB-first: 1, 1, 0 => 0b011 = 3.
    bw.write_bits_lsb(0b011, 3);

    if data.len() < MIN_MATCH {
        for &b in data {
            write_fixed_litlen(&mut bw, u16::from(b));
        }
        write_fixed_litlen(&mut bw, 256);
        return bw.finish();
    }

    let mut head = vec![u32::MAX; HASH_SIZE];
    let mut prev = vec![u32::MAX; data.len()];

    let mut pos = 0usize;
    while pos < data.len() {
        let mut best_len = 0usize;
        let mut best_dist = 0usize;

        if pos + MIN_MATCH <= data.len() {
            let h = hash3(data, pos);
            let mut candidate = head[h];
            prev[pos] = candidate;
            head[h] = pos as u32;

            let max_len = (data.len() - pos).min(MAX_MATCH);
            let mut chain_steps = 0usize;
            while candidate != u32::MAX && chain_steps < 32 {
                let cand_pos = candidate as usize;
                let dist = pos - cand_pos;
                if dist > WINDOW_SIZE {
                    break;
                }
                if data[cand_pos + best_len] == data[pos + best_len]
                    || best_len == 0
                {
                    let mut len = 0usize;
                    while len < max_len && data[cand_pos + len] == data[pos + len] {
                        len += 1;
                    }
                    if len >= MIN_MATCH && len > best_len {
                        best_len = len;
                        best_dist = dist;
                        if best_len == max_len {
                            break;
                        }
                    }
                }
                candidate = prev[cand_pos];
                chain_steps += 1;
            }
        }

        if best_len >= MIN_MATCH {
            encode_length(&mut bw, best_len);
            encode_distance(&mut bw, best_dist);
            // Insert intermediate positions into hash table.
            for k in 1..best_len {
                let p = pos + k;
                if p + MIN_MATCH <= data.len() {
                    let h = hash3(data, p);
                    prev[p] = head[h];
                    head[h] = p as u32;
                }
            }
            pos += best_len;
        } else {
            write_fixed_litlen(&mut bw, u16::from(data[pos]));
            pos += 1;
        }
    }

    // End-of-block symbol
    write_fixed_litlen(&mut bw, 256);
    bw.finish()
}
