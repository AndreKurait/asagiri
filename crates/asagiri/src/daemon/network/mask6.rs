//! The IPv6 netmask of a prefix byte: the top `prefix` of 128 bits set. The
//! `match` of the old code written as an `if`, so the proof can annotate the
//! shift. Proved for every byte by proofs/asagiri-network-in-subnet6.rs.

pub(super) fn mask6(prefix: u8) -> u128 {
    // Not parsed this way (and never serialized), but `networks.json`
    // holds plain bytes and a bad one must not panic the shifts.
    if prefix == 0 || prefix > 128 {
        0
    } else {
        u128::MAX << (128 - prefix as u32)
    }
}
