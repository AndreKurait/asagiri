//! The order of two API versions, as Docker compares them.

/// Orders two versions number by number between the dots, a missing or
/// empty number counting as 0, so `1.47.0` is `1.47` and `1.` is `1.0`.
/// Each number reads as `str::parse::<u64>` reads it (an optional `+`, then
/// one or more ASCII digits); one that does not read, or does not fit,
/// counts as `u64::MAX`: larger than any real version. (A version prefix
/// holds digits and dots only.)
// The digit range stays a pattern: the pinned Verus has no is_ascii_digit.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    // Where the next number of each version starts; None once it has no
    // number left.
    let (mut i, mut j) = (Some(0usize), Some(0usize));
    while i.is_some() || j.is_some() {
        let mut x = 0u64;
        if let Some(start) = i {
            let mut end = start;
            while end < a.len() && a[end] != b'.' {
                end += 1;
            }
            if end > start {
                let mut k = if a[start] == b'+' { start + 1 } else { start };
                x = if k == end { u64::MAX } else { 0 };
                while k < end {
                    if matches!(a[k], b'0'..=b'9') {
                        let d = (a[k] - b'0') as u64;
                        x = if x > (u64::MAX - d) / 10 { u64::MAX } else { x * 10 + d };
                        k += 1;
                    } else {
                        x = u64::MAX;
                        k = end;
                    }
                }
            }
            i = if end < a.len() { Some(end + 1) } else { None };
        }
        let mut y = 0u64;
        if let Some(start) = j {
            let mut end = start;
            while end < b.len() && b[end] != b'.' {
                end += 1;
            }
            if end > start {
                let mut l = if b[start] == b'+' { start + 1 } else { start };
                y = if l == end { u64::MAX } else { 0 };
                while l < end {
                    if matches!(b[l], b'0'..=b'9') {
                        let d = (b[l] - b'0') as u64;
                        y = if y > (u64::MAX - d) / 10 { u64::MAX } else { y * 10 + d };
                        l += 1;
                    } else {
                        y = u64::MAX;
                        l = end;
                    }
                }
            }
            j = if end < b.len() { Some(end + 1) } else { None };
        }
        if x != y {
            return if x < y { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater };
        }
    }
    std::cmp::Ordering::Equal
}
