//! The `size` record of PAX extension data, the first one, as tar-rs takes
//! it: lines split at each `\n`, the first empty line ends the search, and a
//! line must be `<len> <key>=<value>` with `len` (as str::parse reads a
//! usize: an optional `+` and decimal digits) one more than the line's
//! length; anything else ends it with None. The value of the first `size`
//! key is read as str::parse reads a u64.

// The prover reads two comparisons, not a range's contains.
#[allow(clippy::manual_range_contains)]
pub(super) fn pax_size(data: &[u8]) -> Option<u64> {
    let mut at = 0;
    while at < data.len() {
        let mut end = at;
        while end < data.len() && data[end] != b'\n' {
            end += 1;
        }
        if end == at {
            return None;
        }
        let mut space = at;
        while space < end && data[space] != b' ' {
            space += 1;
        }
        if space == end {
            return None;
        }
        let mut i = at;
        if data[i] == b'+' {
            i += 1;
        }
        if i == space {
            return None;
        }
        let mut len: usize = 0;
        while i < space {
            if data[i] < b'0' || data[i] > b'9' {
                return None;
            }
            // A length too large for a usize does not parse.
            len = len.checked_mul(10)?.checked_add((data[i] - b'0') as usize)?;
            i += 1;
        }
        if len == 0 || end - at != len - 1 {
            return None;
        }
        let mut eq = space + 1;
        while eq < end && data[eq] != b'=' {
            eq += 1;
        }
        if eq == end {
            return None;
        }
        if eq - space == 5 && data[space + 1] == b's' && data[space + 2] == b'i' && data[space + 3] == b'z' && data[space + 4] == b'e' {
            let mut j = eq + 1;
            if j < end && data[j] == b'+' {
                j += 1;
            }
            if j == end {
                return None;
            }
            let mut size: u64 = 0;
            while j < end {
                if data[j] < b'0' || data[j] > b'9' {
                    return None;
                }
                // A size too large for a u64 does not parse.
                size = size.checked_mul(10)?.checked_add((data[j] - b'0') as u64)?;
                j += 1;
            }
            return Some(size);
        }
        if end == data.len() {
            return None;
        }
        at = end + 1;
    }
    None
}
