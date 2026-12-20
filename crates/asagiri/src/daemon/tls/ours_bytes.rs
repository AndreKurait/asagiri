//! Whether a host name is one the local authority may vouch for, read over
//! its bytes: one trailing `.` dropped, 1..=253 bytes, ending in
//! `.asagiri.local` or `.asagiri.localhost` in any letter case, and every
//! dot-separated label 1..=63 ASCII letters, digits or `-`, neither starting
//! nor ending with `-`. These are `tls::SUFFIXES` with the dot before them.

/// `.asagiri.local`.
#[allow(clippy::byte_char_slices)]
const LOCAL: [u8; 14] = [b'.', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b'l', b'o', b'c', b'a', b'l'];

/// `.asagiri.localhost`.
#[allow(clippy::byte_char_slices)]
const LOCALHOST: [u8; 18] = [b'.', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'.', b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b't'];

pub(super) fn ours_bytes(host: &[u8]) -> bool {
    let mut n = host.len();
    if n > 0 && host[n - 1] == b'.' {
        n -= 1;
    }
    if n == 0 || n > 253 {
        return false;
    }
    // The suffixes are lowercase letters and dots: a byte matches one of
    // their letters in either case.
    let mut local = n >= LOCAL.len();
    let mut k = 0;
    while local && k < LOCAL.len() {
        let c = host[n - LOCAL.len() + k];
        local = c == LOCAL[k] || (LOCAL[k] != b'.' && c == LOCAL[k] - 32);
        k += 1;
    }
    let mut localhost = n >= LOCALHOST.len();
    let mut j = 0;
    while localhost && j < LOCALHOST.len() {
        let c = host[n - LOCALHOST.len() + j];
        localhost = c == LOCALHOST[j] || (LOCALHOST[j] != b'.' && c == LOCALHOST[j] - 32);
        j += 1;
    }
    if !local && !localhost {
        return false;
    }
    // Labels: `label` bytes of the current one so far.
    let mut label = 0usize;
    let mut index = 0usize;
    while index < n {
        let c = host[index];
        if c == b'.' {
            if label == 0 || host[index - 1] == b'-' {
                return false;
            }
            label = 0;
        } else {
            if !matches!(c, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-') || (c == b'-' && label == 0) || label == 63 {
                return false;
            }
            label += 1;
        }
        index += 1;
    }
    // The suffix ends the name with a letter: its last label is not empty
    // and does not end with `-`.
    true
}
