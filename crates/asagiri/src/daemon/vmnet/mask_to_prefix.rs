//! The prefix length of an IPv4 netmask that vmnet can serve (/1 to /30).
//! `u32::from_be_bytes` and `leading_ones` of the old code are written as
//! shifts and a search over the lengths, so the proof sees them: a mask is
//! `u32::MAX << (32 - p)` exactly when it has `p` leading ones and then only
//! zeros, so the result is the same for every mask.

pub(super) fn mask_to_prefix(mask: [u8; 4]) -> Option<u8> {
    let bits = (u32::from(mask[0]) << 24) | (u32::from(mask[1]) << 16) | (u32::from(mask[2]) << 8) | u32::from(mask[3]);
    let mut ones: u32 = 1;
    while ones <= 30 {
        if bits == u32::MAX << (32 - ones) {
            return Some(ones as u8);
        }
        ones += 1;
    }
    None
}
