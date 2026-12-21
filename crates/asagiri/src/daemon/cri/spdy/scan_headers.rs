//! Where the names and values of a decompressed SPDY/3.1 header block lie: a
//! 4-byte big-endian count of at most MAX_HEADER_COUNT pairs, then each
//! name and each value as a 4-byte big-endian length and that many bytes.
//! Bytes after the last pair are ignored. Each pair comes back as (name
//! start, name length, value start, value length). The Verus contract uses
//! this body.

/// Most headers a block may hold.
pub(super) const MAX_HEADER_COUNT: usize = 64;

/// Why a header block is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Fault {
    /// The count or a length field runs past the block.
    Short,
    /// Too many headers, or a name or value runs past the block.
    Malformed,
}

pub(super) fn scan_headers(b: &[u8]) -> Result<Vec<(usize, usize, usize, usize)>, Fault> {
    if b.len() < 4 {
        return Err(Fault::Short);
    }
    let n = ((b[0] as u32) * 0x100_0000 + (b[1] as u32) * 0x1_0000 + (b[2] as u32) * 0x100 + (b[3] as u32)) as usize;
    if n > MAX_HEADER_COUNT {
        return Err(Fault::Malformed);
    }
    let mut out = Vec::with_capacity(n);
    let mut at = 4;
    let mut i = 0;
    while i < n {
        // The name: its length, big endian, then its bytes.
        if b.len() - at < 4 {
            return Err(Fault::Short);
        }
        let key_len = ((b[at] as u32) * 0x100_0000 + (b[at + 1] as u32) * 0x1_0000 + (b[at + 2] as u32) * 0x100 + (b[at + 3] as u32)) as usize;
        let key = at + 4;
        if b.len() - key < key_len {
            return Err(Fault::Malformed);
        }
        // The value, the same way, right after the name.
        let value_at = key + key_len;
        if b.len() - value_at < 4 {
            return Err(Fault::Short);
        }
        let value_len = ((b[value_at] as u32) * 0x100_0000 + (b[value_at + 1] as u32) * 0x1_0000 + (b[value_at + 2] as u32) * 0x100 + (b[value_at + 3] as u32)) as usize;
        let value = value_at + 4;
        if b.len() - value < value_len {
            return Err(Fault::Malformed);
        }
        out.push((key, key_len, value, value_len));
        at = value + value_len;
        i += 1;
    }
    Ok(out)
}
