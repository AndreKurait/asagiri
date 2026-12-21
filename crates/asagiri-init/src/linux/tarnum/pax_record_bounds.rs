//! Where the parts of one PAX record (`"<len> <key>=<value>\n"`) lie in
//! `rest`, as `(key start, '=' index, len)`: the bytes up to the first space
//! are 1 to 20 decimal digits whose value `len` fits a usize, is more than the
//! digits and the space plus two, is at most `rest`'s length, and ends the
//! record with a newline; the key runs from after the space up to the first
//! `=` before that newline, is not empty and holds no newline. Anything else
//! is `None` (a malformed record).

// The prover reads two comparisons, not a range's contains.
#[allow(clippy::manual_range_contains)]
pub(super) fn pax_record_bounds(rest: &[u8]) -> Option<(usize, usize, usize)> {
    let mut sp = 0;
    while sp < rest.len() && rest[sp] != b' ' {
        sp += 1;
    }
    if sp == rest.len() || sp == 0 || sp > 20 {
        return None;
    }
    let mut i = 0;
    while i < sp {
        if rest[i] < b'0' || rest[i] > b'9' {
            return None;
        }
        i += 1;
    }
    let mut len: usize = 0;
    let mut j = 0;
    while j < sp {
        // A number too large for a usize is malformed, as parse refuses it.
        len = len.checked_mul(10)?.checked_add((rest[j] - b'0') as usize)?;
        j += 1;
    }
    if len <= sp + 2 || len > rest.len() || rest[len - 1] != b'\n' {
        return None;
    }
    let mut eq = sp + 1;
    while eq < len - 1 && rest[eq] != b'=' {
        eq += 1;
    }
    if eq == len - 1 || eq == sp + 1 {
        return None;
    }
    let mut k = sp + 1;
    while k < eq {
        if rest[k] == b'\n' {
            return None;
        }
        k += 1;
    }
    Some((sp + 1, eq, len))
}
