//! How many payload bytes of an output frame with `overhead` header bytes
//! still fit in an outbox holding `buf_len` bytes of a `budget`: what is left
//! after both, or 0 when nothing is left.

pub(super) fn output_room(buf_len: usize, budget: usize, overhead: usize) -> usize {
    budget.saturating_sub(buf_len).saturating_sub(overhead)
}
