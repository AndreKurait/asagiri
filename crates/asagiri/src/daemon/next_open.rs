//! One more open connection in a pool that admits `limit` of them (mod.rs
//! `ConnCap::try_acquire`): the new count, or `None` when the pool is full.

pub(super) fn next_open(open: usize, limit: usize) -> Option<usize> {
    if open < limit { Some(open + 1) } else { None }
}
