//! What is left of a list reply's byte budget after one more item.

/// The budget left after an item of `fixed` bytes plus `len` more, or `None`
/// when the item does not fit in `remaining`.
pub(super) fn budget_left(remaining: usize, fixed: usize, len: usize) -> Option<usize> {
    remaining.checked_sub(fixed)?.checked_sub(len)
}
