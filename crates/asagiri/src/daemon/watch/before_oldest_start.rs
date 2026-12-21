//! Whether an FSEvents event comes from before its bind source was added,
//! when several (nested) sources may hold the path.

/// `start_of` gives, for each of `roots`, the event id it began to be
/// watched from if it holds the event's path, else None. The event is
/// stale when at least one source holds the path and `id` is at or below
/// the oldest of their starts: a parent added later must not hide a change
/// the already-watched child is owed.
pub(super) fn before_oldest_start<R>(id: u64, roots: &[R], start_of: impl Fn(&R) -> Option<u64>) -> bool {
    let mut oldest: Option<u64> = None;
    let mut index = 0usize;
    while index < roots.len() {
        if let Some(start) = start_of(&roots[index]) {
            // This source holds the path: keep the oldest start.
            oldest = Some(match oldest {
                Some(seen) => std::cmp::min(seen, start),
                None => start,
            });
        }
        index += 1;
    }
    match oldest {
        Some(start) => id <= start,
        None => false,
    }
}
