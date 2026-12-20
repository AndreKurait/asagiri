//! The dot-separated part of a version, read over its bytes: the numbers
//! before the first `-` (`ident` false) or the identifiers after it (`ident`
//! true). Every segment is nonempty; a number holds ASCII digits only, an
//! identifier ASCII letters, digits and `-`; and every segment made of
//! digits alone has a value that fits `u64`, as `str::parse::<u64>` reads it.

// The digit and letter tests stay byte ranges, the form the proof reads.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn dotted_segments(s: &[u8], ident: bool) -> bool {
    // The segment read so far: its length, whether it is all digits and,
    // while it is, whether its value fits a `u64`, and that value.
    let mut len = 0usize;
    let mut digits = true;
    let mut fits = true;
    let mut value = 0u64;
    let mut index = 0usize;
    while index < s.len() {
        let b = s[index];
        if b == b'.' {
            if len == 0 || (digits && !fits) {
                // An empty segment, or a number beyond `u64`.
                return false;
            }
            len = 0;
            digits = true;
            fits = true;
            value = 0;
        } else {
            if matches!(b, b'0'..=b'9') {
                if digits && fits {
                    let next = value as u128 * 10 + (b - b'0') as u128;
                    if next > u64::MAX as u128 {
                        fits = false;
                    } else {
                        value = next as u64;
                    }
                }
            } else if ident && matches!(b, b'a'..=b'z' | b'A'..=b'Z' | b'-') {
                digits = false;
            } else {
                // Not a byte this part may hold.
                return false;
            }
            len += 1;
        }
        index += 1;
    }
    len > 0 && (!digits || fits)
}
