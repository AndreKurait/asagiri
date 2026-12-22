//! Encodes an HPACK integer with an `N`-bit prefix and fixed high bits
//! (RFC 7541 §5.1): the value itself when it is below the all-ones prefix,
//! otherwise the all-ones prefix and the rest in 7-bit groups, least
//! significant first, every group but the last with bit 7 set.

pub(super) fn encode_int(out: &mut Vec<u8>, high_bits: u8, prefix_bits: u8, mut val: usize) {
    let mask = (1usize << prefix_bits) - 1;
    if val < mask {
        out.push(high_bits | (val as u8));
        return;
    }
    out.push(high_bits | (mask as u8));
    val -= mask;
    while val >= 128 {
        out.push(((val & 0x7f) as u8) | 0x80);
        val >>= 7;
    }
    out.push(val as u8);
}
