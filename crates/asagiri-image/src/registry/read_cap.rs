//! How many bytes of a blob to read at most: `max`, and with a declared size
//! `want` one byte over it, so a longer body is told from the end (and never
//! more than `max`).

pub(super) fn read_cap(max: u64, want: Option<u64>) -> u64 {
    match want {
        Some(w) => std::cmp::min(w.saturating_add(1), max),
        None => max,
    }
}
