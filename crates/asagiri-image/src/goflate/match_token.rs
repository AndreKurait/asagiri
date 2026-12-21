//! A match token of Go's `compress/flate` (`token.go`): the match type bit,
//! the length (minus 3) above bit 22 and the offset (minus 1) below it. The
//! parent's `token_offset` (`t & OFFSET_MASK`, the 22 bits below
//! `LENGTH_SHIFT`) and `token_length` (`(t - MATCH_TYPE) >> LENGTH_SHIFT`)
//! read them back. Proved for every length below 256 and offset below 2^22
//! by proofs/image-goflate-match-token.rs.

/// Where a match token's length starts.
pub(super) const LENGTH_SHIFT: u32 = 22;
/// Set in every match token; literals and the end marker are below it.
pub(super) const MATCH_TYPE: u32 = 1 << 30;

pub(super) fn match_token(xlength: u32, xoffset: u32) -> u32 {
    MATCH_TYPE + (xlength << LENGTH_SHIFT) + xoffset
}
