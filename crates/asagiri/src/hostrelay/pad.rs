//! Pads a netlink message or attribute to the 4-byte alignment netlink
//! requires: appends the fewest zero bytes (0 to 3) that make the length a
//! multiple of 4 and leaves the bytes already there unchanged. Proved for
//! every buffer by proofs/asagiri-hostrelay-pad.rs.

// The prover reads `%`; usize::is_multiple_of has no specification here.
#[allow(clippy::manual_is_multiple_of)]
pub(super) fn pad(buf: &mut Vec<u8>) {
    while buf.len() % 4 != 0 {
        buf.push(0);
    }
}
