//! The seconds and nanoseconds of a PAX layer timestamp (`mtime`, `atime`),
//! a decimal that may precede the epoch or exceed nanosecond precision. The
//! byte loops are `str::from_utf8`, `split_once('.')`, `str::parse::<i64>`
//! and the digit loop of layers.rs's `pax_node_time` written out, so the
//! proof sees them.

/// `(tv_sec, tv_nsec)` for `[+|-]<digits>[.<digits>]`: the whole part is a
/// decimal `i64`; fraction digits past the ninth are truncated toward zero
/// and a shorter fraction is scaled to nanoseconds; a negative value with a
/// nonzero fraction is normalized to one second less and a nonnegative
/// nanosecond. `None` for anything else, for a whole part outside `i64` and
/// for `i64::MIN` with a nonzero fraction.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn pax_time_parts(value: &[u8]) -> Option<(i64, i32)> {
    let len = value.len();
    // `split_once('.')`: the whole part ends at the first '.'.
    let mut dot = 0usize;
    while dot < len && value[dot] != b'.' {
        dot += 1;
    }
    // `str::parse::<i64>` of the whole part: an optional sign, then at least
    // one digit and nothing else, from i64::MIN to i64::MAX.
    if dot == 0 {
        return None;
    }
    let negative = value[0] == b'-';
    let mut index = if negative || value[0] == b'+' { 1 } else { 0 };
    if index == dot {
        return None;
    }
    let mut seconds: i64 = 0;
    while index < dot {
        let digit = value[index];
        if !matches!(digit, b'0'..=b'9') {
            return None;
        }
        let d = (digit - b'0') as i64;
        if negative {
            if seconds < -922_337_203_685_477_580 || (seconds == -922_337_203_685_477_580 && d > 8) {
                return None;
            }
            seconds = seconds * 10 - d;
        } else {
            if seconds > 922_337_203_685_477_580 || (seconds == 922_337_203_685_477_580 && d > 7) {
                return None;
            }
            seconds = seconds * 10 + d;
        }
        index += 1;
    }
    // The fraction: every byte a digit, the first nine counted.
    let start = if dot < len { dot + 1 } else { len };
    let mut nanos: i32 = 0;
    index = start;
    while index < len {
        let digit = value[index];
        if !matches!(digit, b'0'..=b'9') {
            return None;
        }
        if index - start < 9 {
            nanos = nanos * 10 + (digit - b'0') as i32;
        }
        index += 1;
    }
    let mut counted = len - start;
    while counted < 9 {
        nanos *= 10;
        counted += 1;
    }
    // A negative value keeps a nonnegative nanosecond: one second less.
    if negative && nanos != 0 {
        if seconds == i64::MIN {
            return None;
        }
        seconds -= 1;
        nanos = 1_000_000_000 - nanos;
    }
    Some((seconds, nanos))
}
