//! Whether an acknowledgement's sequence number `seq` belongs to the batch
//! whose messages were numbered from `first` up to, not including, `end_seq`.
//! The numbers wrap from `u32::MAX` to 0, so a batch can run across the wrap;
//! `first == end_seq` is a batch of no messages.

// The prover reads the two comparisons; it cannot read a range's `contains`.
#[allow(clippy::manual_range_contains)]
pub(super) fn seq_in_batch(first: u32, end_seq: u32, seq: u32) -> bool {
    if first <= end_seq {
        seq >= first && seq < end_seq
    } else {
        seq >= first || seq < end_seq
    }
}
