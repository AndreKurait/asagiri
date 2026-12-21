//! Whether the first line of /proc/self/uid_map is a user namespace's, read
//! as Docker reads it (moby/sys/userns): the first user namespace's map is
//! `0 0 4294967295`.

/// `true` for an empty line: a namespace just made, its map not written yet.
/// Otherwise the first three fields, split as `str::split_whitespace` splits
/// and read as `str::parse::<u64>` reads, must all be numbers, and the line
/// is a user namespace's unless they are `0 0 4294967295`; anything else is
/// not a map and is taken as the first namespace (`false`), as Docker takes
/// it. Written over bytes so the proof sees it: the whitespace is Unicode's
/// White_Space in UTF-8 (what `char::is_whitespace` tests), and a field is
/// one optional leading `+` and then decimal digits that fit in a `u64`.
// The digit test stays a byte range, the form the proof reads.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn uid_map_in_user_namespace(first_line: &str) -> bool {
    let bytes = first_line.as_bytes();
    if bytes.is_empty() {
        return true;
    }
    let mut values = [0u64; 3];
    let mut field = 0;
    // Inside a field: its value so far, and whether it has a digit yet.
    let mut inside = false;
    let mut any_digit = false;
    let mut value = 0u64;
    let mut index = 0;
    while field < 3 && index < bytes.len() {
        let byte = bytes[index];
        let rest = bytes.len() - index;
        let width = if matches!(byte, b'\t'..=b'\r' | b' ') {
            1
        } else if rest >= 2 && byte == 0xc2 && matches!(bytes[index + 1], 0x85 | 0xa0) {
            2
        } else if rest >= 3
            && ((byte == 0xe1 && bytes[index + 1] == 0x9a && bytes[index + 2] == 0x80)
                || (byte == 0xe2 && bytes[index + 1] == 0x80 && matches!(bytes[index + 2], 0x80..=0x8a | 0xa8 | 0xa9 | 0xaf))
                || (byte == 0xe2 && bytes[index + 1] == 0x81 && bytes[index + 2] == 0x9f)
                || (byte == 0xe3 && bytes[index + 1] == 0x80 && bytes[index + 2] == 0x80))
        {
            3
        } else {
            0
        };
        if width > 0 {
            if inside {
                // A `+` alone is not a number.
                if !any_digit {
                    return false;
                }
                values[field] = value;
                field += 1;
                inside = false;
                any_digit = false;
                value = 0;
            }
            index += width;
        } else if !inside && byte == b'+' {
            // One leading `+` is skipped.
            inside = true;
            index += 1;
        } else if !matches!(byte, b'0'..=b'9') {
            return false;
        } else {
            inside = true;
            let next = value as u128 * 10 + (byte - b'0') as u128;
            if next > u64::MAX as u128 {
                // A later digit cannot make an overflowing prefix fit.
                return false;
            }
            value = next as u64;
            any_digit = true;
            index += 1;
        }
    }
    if inside {
        if !any_digit {
            return false;
        }
        values[field] = value;
        field += 1;
    }
    field == 3 && (values[0], values[1], values[2]) != (0, 0, 4294967295)
}
