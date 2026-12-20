//! The PAX `mtime` record of a modification time with a fraction of a
//! second: the exact instant `sec + nsec / 1e9` in decimal, a `-` for an
//! instant before the epoch, and the trailing zeros of the nine fraction
//! digits left out. Whole seconds need no record (`None`): the ustar header
//! holds them. Proved for every pair by proofs/init-copy-format-pax-mtime.rs.

pub(super) fn format_pax_mtime(sec: i64, nsec: i64) -> Option<Vec<u8>> {
    let nsec = nsec.clamp(0, 999_999_999);
    if nsec == 0 {
        return None;
    }
    let total = sec as i128 * 1_000_000_000 + nsec as i128;
    let neg = total < 0;
    let abs = if neg { (-total) as u128 } else { total as u128 };
    let mut whole = abs / 1_000_000_000;
    let mut frac = abs % 1_000_000_000;
    let mut out = Vec::new();
    if neg {
        out.push(b'-');
    }
    // The whole seconds, filled in from the last digit (at most 19 here).
    let mut digits = [0u8; 20];
    let mut start = digits.len();
    while start == digits.len() || whole > 0 {
        start -= 1;
        digits[start] = b'0' + (whole % 10) as u8;
        whole /= 10;
    }
    out.extend_from_slice(&digits[start..]);
    out.push(b'.');
    // Nine fraction digits, then the trailing zeros left out.
    let mut fraction = [0u8; 9];
    let mut index = fraction.len();
    while index > 0 {
        index -= 1;
        fraction[index] = b'0' + (frac % 10) as u8;
        frac /= 10;
    }
    let mut end = fraction.len();
    while end > 0 && fraction[end - 1] == b'0' {
        end -= 1;
    }
    out.extend_from_slice(&fraction[..end]);
    Some(out)
}
