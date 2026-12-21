//! How long a match runs (Go's `matchLen` in `deflate.go`): the number of
//! leading bytes `a` and `b` share, at most `max`. Both must hold `max`
//! bytes; a shorter one panics, as slicing them did. Proved by
//! proofs/image-goflate-match-len.rs.

pub(super) fn match_len(a: &[u8], b: &[u8], max: usize) -> usize {
    if max > a.len() || max > b.len() {
        panic!("match_len: max beyond an input");
    }
    let mut index = 0;
    while index < max {
        if a[index] != b[index] {
            return index;
        }
        index += 1;
    }
    max
}
