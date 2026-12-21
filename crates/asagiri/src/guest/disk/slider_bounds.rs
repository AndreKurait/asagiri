//! The range the Settings → Resources disk slider offers.

/// `(min_gb, max_gb)`: the minimum is the larger of `current_gb` and
/// `floor_gb`, so the slider never offers a smaller disk; the maximum is at
/// least `ceiling_gb`, the minimum and `effective_gb`.
pub(super) fn slider_bounds(current_gb: u64, effective_gb: u64, floor_gb: u64, ceiling_gb: u64) -> (u64, u64) {
    let min_gb = std::cmp::max(current_gb, floor_gb);
    let max_gb = std::cmp::max(std::cmp::max(ceiling_gb, min_gb), effective_gb);
    (min_gb, max_gb)
}
