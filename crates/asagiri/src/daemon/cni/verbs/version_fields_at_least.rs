//! Whether a CNI version is at least `min_major.min_minor`, read over its
//! bytes as `split('.')` and `str::parse::<u32>` read it: the first
//! `.`-separated field is the major and the second the minor; a missing
//! field, or one that is not one optional leading `+` and then at least
//! one ASCII digit with a value that fits in a `u32`, counts as 0.

// The digit test stays a byte range, the form the proof reads.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn version_fields_at_least(ver: &[u8], min_major: u32, min_minor: u32) -> bool {
    let n = ver.len();
    let mut i = 0usize;
    let mut major_ok = true;
    let mut major_digits = 0usize;
    let mut major = 0u32;
    while i < n && ver[i] != b'.' {
        let b = ver[i];
        if major_ok && !(i == 0 && b == b'+') {
            if matches!(b, b'0'..=b'9') {
                let next = major as u64 * 10 + (b - b'0') as u64;
                if next > u32::MAX as u64 {
                    major_ok = false;
                } else {
                    major = next as u32;
                    major_digits += 1;
                }
            } else {
                major_ok = false;
            }
        }
        i += 1;
    }
    let major = if major_ok && major_digits > 0 { major } else { 0 };
    let mut minor = 0u32;
    if i < n {
        let start = i + 1;
        let mut j = start;
        let mut minor_ok = true;
        let mut minor_digits = 0usize;
        while j < n && ver[j] != b'.' {
            let b = ver[j];
            if minor_ok && !(j == start && b == b'+') {
                if matches!(b, b'0'..=b'9') {
                    let next = minor as u64 * 10 + (b - b'0') as u64;
                    if next > u32::MAX as u64 {
                        minor_ok = false;
                    } else {
                        minor = next as u32;
                        minor_digits += 1;
                    }
                } else {
                    minor_ok = false;
                }
            }
            j += 1;
        }
        if !(minor_ok && minor_digits > 0) {
            minor = 0;
        }
    }
    major > min_major || (major == min_major && minor >= min_minor)
}
