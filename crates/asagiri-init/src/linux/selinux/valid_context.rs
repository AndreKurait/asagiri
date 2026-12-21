//! Whether a string is a full four-field SELinux context
//! (`user:role:type:level`) that may be written to procfs or embedded inside
//! `context="<label>"`: user, role and type are 1 to 128 bytes of
//! `[A-Za-z0-9._-]`; the level is everything after the third `:`, 1 to 128
//! bytes, `low` or `low-high` with one `-`; each half is `s<1-5 digits>`,
//! then optionally `:` and a nonempty `,`-separated list of categories
//! `c<n>` or `c<lo>.c<hi>` with 1 to 4 digits, n below 1024 and lo <= hi.
//! Quotes, `=`, whitespace, slashes, and NUL/control bytes are strictly
//! rejected.

/// Validates a full four-field SELinux context (`user:role:type:level`) before
/// writing it to procfs or embedding it inside `context="<label>"`.
// Verus has no specification of u8::is_ascii_alphanumeric or is_ascii_digit; the byte ranges say the same.
#[allow(clippy::manual_is_ascii_check)]
// Verus has no specification of RangeInclusive::contains; the comparisons say the same.
#[allow(clippy::manual_range_contains)]
pub fn valid_context(raw: &str) -> bool {
    let b = raw.as_bytes();
    let len = b.len();
    if len == 0 || len > 255 {
        return false;
    }
    // User, role and type: each up to the next ':'.
    let mut start = 0usize;
    let mut field = 0usize;
    while field < 3 {
        let mut end = start;
        while end < len && b[end] != b':' {
            end += 1;
        }
        if end == len || end == start || end - start > 128 {
            return false;
        }
        let mut i = start;
        while i < end {
            if !matches!(b[i], b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-') {
                return false;
            }
            i += 1;
        }
        start = end + 1;
        field += 1;
    }
    // The level: split at its first '-', with no second one.
    if start == len || len - start > 128 {
        return false;
    }
    let mut dash = start;
    while dash < len && b[dash] != b'-' {
        dash += 1;
    }
    if dash < len {
        let mut i = dash + 1;
        while i < len {
            if b[i] == b'-' {
                return false;
            }
            i += 1;
        }
    }
    // Each half: the sensitivity up to its first ':', then the categories.
    let mut half_lo = start;
    let mut half_hi = dash;
    loop {
        let mut colon = half_lo;
        while colon < half_hi && b[colon] != b':' {
            colon += 1;
        }
        if colon - half_lo < 2 || colon - half_lo > 6 || b[half_lo] != b's' {
            return false;
        }
        let mut i = half_lo + 1;
        while i < colon {
            if !matches!(b[i], b'0'..=b'9') {
                return false;
            }
            i += 1;
        }
        if colon < half_hi {
            // Each category up to the next ',': `c<n>` or `c<lo>.c<hi>`.
            let mut cat_lo = colon + 1;
            loop {
                let mut comma = cat_lo;
                while comma < half_hi && b[comma] != b',' {
                    comma += 1;
                }
                let mut dot = cat_lo;
                while dot < comma && b[dot] != b'.' {
                    dot += 1;
                }
                let mut first = 0u16;
                let mut second = false;
                let mut part_lo = cat_lo;
                let mut part_hi = dot;
                loop {
                    if part_hi - part_lo < 2 || part_hi - part_lo > 5 || b[part_lo] != b'c' {
                        return false;
                    }
                    let mut n = 0u16;
                    let mut j = part_lo + 1;
                    while j < part_hi {
                        if !matches!(b[j], b'0'..=b'9') {
                            return false;
                        }
                        n = n * 10 + (b[j] - b'0') as u16;
                        j += 1;
                    }
                    if n >= 1024 || (second && first > n) {
                        return false;
                    }
                    if second || dot == comma {
                        break;
                    }
                    first = n;
                    second = true;
                    part_lo = dot + 1;
                    part_hi = comma;
                }
                if comma == half_hi {
                    break;
                }
                cat_lo = comma + 1;
            }
        }
        if half_hi == len {
            return true;
        }
        half_lo = half_hi + 1;
        half_hi = len;
    }
}
