//! One line of the guest's disk usage report (`Msg::Usage`): `<kind>
//! <name> <bytes>`, three fields split at single spaces. The byte loops are
//! the `split(' ')` and `str::parse::<u64>` of the old code written out, so
//! the proof sees them. Proved for every line by
//! proofs/asagiri-ops-usage-line.rs.

/// Which map a line's size goes to: `l` unpacked layers, `c` writable
/// layers, `v` volumes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Layer,
    Container,
    Volume,
}

/// The kind, the end of the name (which starts at byte 2) and the size of
/// `line`, or `None` unless it is exactly `l`, `c` or `v`, a space, a name
/// without spaces (perhaps empty), a space and a `u64` in decimal, with one
/// optional leading `+` as `str::parse` accepts.
pub(super) fn usage_line(line: &[u8]) -> Option<(Kind, usize, u64)> {
    if line.len() < 2 || line[1] != b' ' {
        return None;
    }
    let kind = match line[0] {
        b'l' => Kind::Layer,
        b'c' => Kind::Container,
        b'v' => Kind::Volume,
        _ => return None,
    };
    let mut end = 2;
    while end < line.len() && line[end] != b' ' {
        end += 1;
    }
    let mut index = end + 1;
    if index < line.len() && line[index] == b'+' {
        index += 1;
    }
    if index >= line.len() {
        return None;
    }
    let mut value = 0u64;
    while index < line.len() {
        let byte = line[index];
        let digit = match byte {
            b'0'..=b'9' => (byte - b'0') as u128,
            _ => {
                // A fourth field, a sign or any other byte.
                return None;
            }
        };
        let next = value as u128 * 10 + digit;
        if next > u64::MAX as u128 {
            // Past u64::MAX: no later digit brings it back.
            return None;
        }
        value = next as u64;
        index += 1;
    }
    Some((kind, end, value))
}
