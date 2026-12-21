//! Whether an output frame of `frame_len` bytes may join an outbox holding
//! `buf_len` bytes without the total passing `budget` (the sum saturates, so a
//! huge frame is refused instead of wrapping).

pub(super) fn fits_budget(buf_len: usize, frame_len: usize, budget: usize) -> bool {
    buf_len.saturating_add(frame_len) <= budget
}
