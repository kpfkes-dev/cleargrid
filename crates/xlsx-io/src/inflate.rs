#![forbid(unsafe_code)]

use crate::security::PackageError;

const MAX_BITS: usize = 15;

const LENGTH_BASE: [usize; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];

const DIST_BASE: [usize; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

const CODE_LEN_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    buf: u64,
    bits: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            buf: 0,
            bits: 0,
        }
    }

    fn ensure(&mut self, n: u32) -> Result<(), PackageError> {
        while self.bits < n {
            if self.pos >= self.data.len() {
                return Err(PackageError::CorruptZip("unexpected EOF in deflate stream".to_owned()));
            }
            self.buf |= u64::from(self.data[self.pos]) << self.bits;
            self.pos += 1;
            self.bits += 8;
        }
        Ok(())
    }

    fn read_bits(&mut self, n: u32) -> Result<u32, PackageError> {
        if n == 0 {
            return Ok(0);
        }
        self.ensure(n)?;
        let mask = (1u64 << n) - 1;
        let val = (self.buf & mask) as u32;
        self.buf >>= n;
        self.bits -= n;
        Ok(val)
    }

    fn align_byte(&mut self) {
        let drop = self.bits % 8;
        self.buf >>= drop;
        self.bits -= drop;
    }

    fn read_bytes(&mut self, count: usize) -> Result<&'a [u8], PackageError> {
        self.align_byte();
        let buffered = (self.bits / 8) as usize;
        if buffered > 0 {
            self.pos = self.pos.saturating_sub(buffered);
            self.buf = 0;
            self.bits = 0;
        }
        let end = self
            .pos
            .checked_add(count)
            .ok_or_else(|| PackageError::CorruptZip("stored block length overflow".to_owned()))?;
        let slice = self
            .data
            .get(self.pos..end)
            .ok_or_else(|| PackageError::CorruptZip("truncated stored deflate block".to_owned()))?;
        self.pos = end;
        Ok(slice)
    }
}

struct HuffTable {
    counts: [u16; MAX_BITS + 1],
    symbols: Vec<u16>,
}

impl HuffTable {
    fn build(lengths: &[u8]) -> Result<Self, PackageError> {
        let mut counts = [0u16; MAX_BITS + 1];
        for &l in lengths {
            if l as usize > MAX_BITS {
                return Err(PackageError::CorruptZip("huffman code length > 15".to_owned()));
            }
            if l > 0 {
                counts[l as usize] += 1;
            }
        }
        let mut offsets = [0usize; MAX_BITS + 1];
        let mut sum = 0usize;
        for len in 1..=MAX_BITS {
            offsets[len] = sum;
            sum += counts[len] as usize;
        }
        let mut symbols = vec![0u16; sum];
        for (sym, &l) in lengths.iter().enumerate() {
            if l > 0 {
                let idx = offsets[l as usize];
                symbols[idx] = sym as u16;
                offsets[l as usize] += 1;
            }
        }
        Ok(Self { counts, symbols })
    }

    fn decode(&self, br: &mut BitReader<'_>) -> Result<u16, PackageError> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0usize;
        for len in 1..=MAX_BITS {
            let bit = br.read_bits(1)? as i32;
            code |= bit;
            let count = self.counts[len] as i32;
            if code - count < first {
                let pos = index + (code - first) as usize;
                return self
                    .symbols
                    .get(pos)
                    .copied()
                    .ok_or_else(|| PackageError::CorruptZip("invalid huffman symbol".to_owned()));
            }
            index += count as usize;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        Err(PackageError::CorruptZip("invalid huffman code".to_owned()))
    }
}

fn fixed_tables() -> Result<(HuffTable, HuffTable), PackageError> {
    let mut lit = [0u8; 288];
    for b in &mut lit[0..=143] {
        *b = 8;
    }
    for b in &mut lit[144..=255] {
        *b = 9;
    }
    for b in &mut lit[256..=279] {
        *b = 7;
    }
    for b in &mut lit[280..=287] {
        *b = 8;
    }
    let dist = [5u8; 32];
    Ok((HuffTable::build(&lit)?, HuffTable::build(&dist)?))
}

fn dynamic_tables(br: &mut BitReader<'_>) -> Result<(HuffTable, HuffTable), PackageError> {
    let hlit = br.read_bits(5)? as usize + 257;
    let hdist = br.read_bits(5)? as usize + 1;
    let hclen = br.read_bits(4)? as usize + 4;
    if hlit > 286 || hdist > 30 {
        return Err(PackageError::CorruptZip("invalid dynamic huffman header".to_owned()));
    }

    let mut cl_lens = [0u8; 19];
    for i in 0..hclen {
        cl_lens[CODE_LEN_ORDER[i]] = br.read_bits(3)? as u8;
    }
    let cl_table = HuffTable::build(&cl_lens)?;

    let total = hlit + hdist;
    let mut lens = Vec::with_capacity(total);
    while lens.len() < total {
        let sym = cl_table.decode(br)? as usize;
        if sym < 16 {
            lens.push(sym as u8);
        } else if sym == 16 {
            let prev = *lens
                .last()
                .ok_or_else(|| PackageError::CorruptZip("repeat code at start".to_owned()))?;
            let repeat = br.read_bits(2)? as usize + 3;
            for _ in 0..repeat {
                lens.push(prev);
            }
        } else if sym == 17 {
            let repeat = br.read_bits(3)? as usize + 3;
            lens.resize(lens.len() + repeat, 0);
        } else if sym == 18 {
            let repeat = br.read_bits(7)? as usize + 11;
            lens.resize(lens.len() + repeat, 0);
        } else {
            return Err(PackageError::CorruptZip("invalid code length symbol".to_owned()));
        }
        if lens.len() > total {
            return Err(PackageError::CorruptZip("code length table overflow".to_owned()));
        }
    }

    let lit_table = HuffTable::build(&lens[..hlit])?;
    let dist_table = HuffTable::build(&lens[hlit..])?;
    Ok((lit_table, dist_table))
}

/// Decompresses a raw RFC 1951 DEFLATE stream enforcing a strict output byte cap.
pub fn inflate_raw(input: &[u8], max_output: usize) -> Result<Vec<u8>, PackageError> {
    let mut br = BitReader::new(input);
    let mut out = Vec::new();

    loop {
        let bfinal = br.read_bits(1)?;
        let btype = br.read_bits(2)?;

        match btype {
            0 => {
                let hdr = br.read_bytes(4)?;
                let len = u16::from_le_bytes([hdr[0], hdr[1]]) as usize;
                let nlen = u16::from_le_bytes([hdr[2], hdr[3]]) as usize;
                if (len ^ 0xFFFF) != nlen {
                    return Err(PackageError::CorruptZip("invalid stored block LEN/NLEN".to_owned()));
                }
                if out.len().saturating_add(len) > max_output {
                    return Err(PackageError::ZipBomb(format!(
                        "deflate output exceeds cap {max_output}"
                    )));
                }
                let data = br.read_bytes(len)?;
                out.extend_from_slice(data);
            }
            1 | 2 => {
                let (lit_table, dist_table) = if btype == 1 {
                    fixed_tables()?
                } else {
                    dynamic_tables(&mut br)?
                };
                loop {
                    let sym = lit_table.decode(&mut br)? as usize;
                    if sym < 256 {
                        if out.len() >= max_output {
                            return Err(PackageError::ZipBomb(format!(
                                "deflate output exceeds cap {max_output}"
                            )));
                        }
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else if sym <= 285 {
                        let l_idx = sym - 257;
                        let length = LENGTH_BASE[l_idx] + br.read_bits(u32::from(LENGTH_EXTRA[l_idx]))? as usize;
                        let d_sym = dist_table.decode(&mut br)? as usize;
                        if d_sym >= DIST_BASE.len() {
                            return Err(PackageError::CorruptZip("invalid distance symbol".to_owned()));
                        }
                        let dist = DIST_BASE[d_sym] + br.read_bits(u32::from(DIST_EXTRA[d_sym]))? as usize;
                        if dist == 0 || dist > out.len() {
                            return Err(PackageError::CorruptZip("invalid LZ77 back-reference".to_owned()));
                        }
                        if out.len().saturating_add(length) > max_output {
                            return Err(PackageError::ZipBomb(format!(
                                "deflate output exceeds cap {max_output}"
                            )));
                        }
                        for _ in 0..length {
                            let b = out[out.len() - dist];
                            out.push(b);
                        }
                    } else {
                        return Err(PackageError::CorruptZip("invalid literal/length symbol".to_owned()));
                    }
                }
            }
            _ => return Err(PackageError::CorruptZip("reserved deflate block type 3".to_owned())),
        }

        if bfinal != 0 {
            break;
        }
    }

    Ok(out)
}
