//! Whether a query asked for recursion: the RD bit, the low bit of the
//! third header byte; a message too short to have it did not. Proved for
//! every message by proofs/init-dns-rd.rs.

pub(super) fn rd(q: &[u8]) -> bool {
    q.len() > 2 && q[2] & 0x01 != 0
}
