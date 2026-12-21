//! How many bytes the next chunk to the edge may carry: the smallest of the
//! stream's flow-control credit, the largest chunk and what is left to send.
//! The result never exceeds the credit, so the caller's `allow as u32` is
//! lossless. proofs/asagiri-share-chunk-allowance.rs verifies this exact
//! function with Verus.

pub(super) fn chunk_allowance(credit: u32, max_chunk: usize, remaining: usize) -> usize {
    std::cmp::min(std::cmp::min(credit as usize, max_chunk), remaining)
}
