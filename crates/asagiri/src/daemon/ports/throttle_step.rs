//! One step of a throttled warning: given the nanoseconds since the last one
//! written (`None` before the first), the window and the count skipped since,
//! whether this one is written (`Some(skipped)`) and the new skipped count.

pub(super) fn throttle_step(elapsed_ns: Option<u128>, window_ns: u128, skipped: usize) -> (Option<usize>, usize) {
    match elapsed_ns {
        Some(elapsed) if elapsed < window_ns => (None, skipped.saturating_add(1)),
        _ => (Some(skipped), 0),
    }
}
