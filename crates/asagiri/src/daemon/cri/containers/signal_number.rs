//! The CRI `Signal` enum as Linux signal numbers.

/// Linux numbers of the CRI signals 0 (RuntimeDefault) to 34 (SIGXFSZ), in CRI order.
const TABLE: [u32; 35] = [0, 6, 14, 7, 17, 17, 18, 8, 1, 4, 2, 29, 6, 9, 13, 29, 27, 30, 3, 11, 16, 19, 31, 15, 5, 20, 21, 22, 23, 10, 12, 26, 28, 24, 25];

/// The CRI's `Signal` enum as Linux signal numbers (the engine's).
pub(super) fn signal_number(s: i32) -> Option<u32> {
    match s {
        0..=34 => Some(TABLE[s as usize]),
        35..=50 => Some(34 + (s - 35) as u32),
        51..=65 => Some(64 - (65 - s) as u32),
        _ => None,
    }
}
