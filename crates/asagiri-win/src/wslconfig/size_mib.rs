//! A `.wslconfig` size in MiB, from its leading ASCII digits and its unit
//! letter (already upper case, spaces and trailing `B`s trimmed): `T`, `G`,
//! `M`, `K`, or none for bytes. A number that does not fit in `u64`, or a
//! size in MiB that does not, is no size at all.

pub(super) fn size_mib(digits: &[u8], unit: &[u8]) -> Option<u64> {
    if digits.is_empty() {
        return None;
    }
    let mut n = 0u64;
    let mut index = 0usize;
    while index < digits.len() {
        let digit = match digits[index] {
            byte @ b'0'..=b'9' => byte - b'0',
            _ => return None,
        };
        n = n.checked_mul(10)?.checked_add(digit as u64)?;
        index += 1;
    }
    if unit.is_empty() {
        return Some(n / 1_048_576);
    }
    if unit.len() != 1 {
        return None;
    }
    match unit[0] {
        b'T' => n.checked_mul(1_048_576),
        b'G' => n.checked_mul(1024),
        b'M' => Some(n),
        b'K' => Some(n / 1024),
        _ => None,
    }
}
