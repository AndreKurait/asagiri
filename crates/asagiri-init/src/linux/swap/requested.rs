//! The swap size the host asked for, in MiB, from the kernel command line:
//! the value of the last word that starts with `asagiri.swap=`, words split
//! on ASCII whitespace, read as `str::parse::<u64>` reads it (an optional
//! `+`, then decimal digits, no overflow). None when no word has the key,
//! or when the last one's value is not such a number.

/// The start of the word that names the size.
const KEY: [u8; 13] = [b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b's', b'w', b'a', b'p', b'='];

pub(super) fn requested(cmdline: &str) -> Option<u64> {
    let b = cmdline.as_bytes();
    // Where the value of the last word with the key starts and ends.
    let mut found = false;
    let mut from = 0usize;
    let mut to = 0usize;
    let mut index = 0usize;
    while index < b.len() {
        // ASCII whitespace, as `split_ascii_whitespace` splits on.
        if matches!(b[index], b' ' | b'\t' | b'\n' | b'\x0c' | b'\r') {
            index += 1;
        } else {
            let start = index;
            while index < b.len() && !matches!(b[index], b' ' | b'\t' | b'\n' | b'\x0c' | b'\r') {
                index += 1;
            }
            let mut keyed = index - start >= KEY.len();
            let mut k = 0usize;
            while keyed && k < KEY.len() {
                if b[start + k] != KEY[k] {
                    keyed = false;
                }
                k += 1;
            }
            // A word with the key: the last one so far.
            if keyed {
                found = true;
                from = start + KEY.len();
                to = index;
            }
        }
    }
    if !found {
        return None;
    }
    // Its value: an optional '+', then at least one digit.
    let mut at = from;
    if at < to && b[at] == b'+' {
        at += 1;
    }
    if at == to {
        return None;
    }
    let mut value = 0u64;
    while at < to {
        // Any byte but a digit, or a value past u64::MAX, is no number.
        let digit = match b[at] {
            b'0'..=b'9' => b[at] - b'0',
            _ => return None,
        };
        value = value.checked_mul(10)?.checked_add(digit as u64)?;
        at += 1;
    }
    Some(value)
}
