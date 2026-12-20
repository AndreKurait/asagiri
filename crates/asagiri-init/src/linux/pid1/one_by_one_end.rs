//! The end (exclusive) of `close_one_by_one_below`'s loop over the
//! descriptors from `first` to `last`, under the hard limit `hard`: the
//! smallest of `hard`, `i32::MAX` (so every number fits a `c_int`) and
//! `last + 1` (computed without overflow). `None` when there is no limit
//! (`hard == infinity`) and the range runs to `u32::MAX`: the caller then
//! closes everything from `first` another way.

pub(super) fn one_by_one_end(last: u32, hard: u64, infinity: u64) -> Option<u64> {
    if hard == infinity && last == u32::MAX {
        return None;
    }
    Some(hard.min(i32::MAX as u64).min((last as u64).saturating_add(1)))
}
