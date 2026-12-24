#![forbid(unsafe_code)]

//! Clean-room `[MS-OVBA]` §2.4.1 compressed container stream decompressor.

/// Errors returned by [`decompress_ovba`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OvbaError {
    /// Input stream is empty or missing the `0x01` signature byte.
    InvalidSignature,
    /// Chunk header is truncated or malformed.
    Truncated,
    /// Copy token offset points before the start of the current chunk.
    InvalidCopyOffset,
    /// Decompressed output exceeded the caller-supplied safety budget.
    SizeLimitExceeded { limit: usize },
}

impl std::fmt::Display for OvbaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidSignature => write!(f, "invalid MS-OVBA signature byte (expected 0x01)"),
            Self::Truncated => write!(f, "truncated MS-OVBA compressed stream"),
            Self::InvalidCopyOffset => write!(f, "invalid MS-OVBA copy token offset"),
            Self::SizeLimitExceeded { limit } => {
                write!(f, "MS-OVBA output exceeded safety limit of {limit} bytes")
            }
        }
    }
}

impl std::error::Error for OvbaError {}

/// Decompresses an `[MS-OVBA]` §2.4.1 compressed byte stream with a hard output limit.
pub fn decompress_ovba(input: &[u8], max_output_bytes: usize) -> Result<Vec<u8>, OvbaError> {
    if input.first() != Some(&0x01) {
        return Err(OvbaError::InvalidSignature);
    }
    let mut pos = 1usize;
    let mut out = Vec::new();

    while pos < input.len() {
        if pos + 2 > input.len() {
            return Err(OvbaError::Truncated);
        }
        let header = u16::from_le_bytes([input[pos], input[pos + 1]]);
        pos += 2;

        // Bits 0..=11: chunk size minus 3; bit 15: compressed flag (0x8000).
        let chunk_size = ((header & 0x0FFF) as usize) + 3;
        let is_compressed = (header & 0x8000) != 0;
        let chunk_data_len = chunk_size - 2;
        if pos + chunk_data_len > input.len() {
            return Err(OvbaError::Truncated);
        }
        let chunk_end = pos + chunk_data_len;

        if !is_compressed {
            // Raw 4096-byte uncompressed chunk
            let end = out.len().saturating_add(chunk_data_len);
            if end > max_output_bytes {
                return Err(OvbaError::SizeLimitExceeded { limit: max_output_bytes });
            }
            out.extend_from_slice(&input[pos..chunk_end]);
            pos = chunk_end;
            continue;
        }

        let chunk_start_out = out.len();
        while pos < chunk_end {
            let flag_byte = input[pos];
            pos += 1;
            for bit in 0..8 {
                if pos >= chunk_end {
                    break;
                }
                if (flag_byte & (1 << bit)) == 0 {
                    // Literal byte
                    if out.len() >= max_output_bytes {
                        return Err(OvbaError::SizeLimitExceeded { limit: max_output_bytes });
                    }
                    out.push(input[pos]);
                    pos += 1;
                } else {
                    // Copy token (2 bytes LE)
                    if pos + 2 > chunk_end {
                        return Err(OvbaError::Truncated);
                    }
                    let token = u16::from_le_bytes([input[pos], input[pos + 1]]);
                    pos += 2;

                    let decomp_offset = out.len() - chunk_start_out;
                    let bit_count = copy_token_bit_count(decomp_offset);
                    let length_mask = 0xFFFFu16 >> bit_count;
                    let offset_mask = !length_mask;
                    let length = ((token & length_mask) as usize) + 3;
                    let offset = (((token & offset_mask) >> (16 - bit_count)) as usize) + 1;

                    if offset > decomp_offset {
                        return Err(OvbaError::InvalidCopyOffset);
                    }
                    if out.len().saturating_add(length) > max_output_bytes {
                        return Err(OvbaError::SizeLimitExceeded { limit: max_output_bytes });
                    }
                    let src_start = out.len() - offset;
                    for i in 0..length {
                        let b = out[src_start + i];
                        out.push(b);
                    }
                }
            }
        }
    }

    Ok(out)
}

/// `[MS-OVBA]` §2.4.1.3.19.1 `CopyToken Help` bit count calculation.
fn copy_token_bit_count(decomp_diff: usize) -> u32 {
    let mut bit_count = 4u32;
    while (1usize << bit_count) < decomp_diff {
        bit_count += 1;
    }
    bit_count.min(12)
}
