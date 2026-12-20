//! Decodes an HPACK integer with an `N`-bit prefix (RFC 7541 §5.1),
//! returning `(value, bytes_consumed)`. At most four continuation bytes are
//! read (values below 2^28 plus the prefix), so the value never overflows.

pub(super) fn decode_int(buf: &[u8], prefix_bits: u8) -> Option<(usize, usize)> {
    let first = *buf.first()?;
    let mask = ((1u16 << prefix_bits) - 1) as u8;
    let mut val = (first & mask) as usize;
    // A prefix below all ones holds the whole value.
    if val < mask as usize {
        return Some((val, 1));
    }
    let mut shift = 0u32;
    let mut idx = 1usize;
    loop {
        let b = *buf.get(idx)?;
        idx += 1;
        if shift >= 28 {
            return None;
        }
        // Each continuation byte carries 7 more bits, least significant first.
        val = val.checked_add(((b & 0x7f) as usize) << shift)?;
        shift += 7;
        if b & 0x80 == 0 {
            return Some((val, idx));
        }
    }
}
