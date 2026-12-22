//! One byte of a PAX `x` payload through the scan that finds where each
//! record's value lies, so that the copy tar-rs reads has each newline
//! inside a value (not of a `path` or `linkpath`, nor the record's own
//! closing newline) as a NUL: tar-rs's `PaxExtensions` splits on `\n`. A
//! record that does not fit what is left of the payload, or is malformed,
//! stops the scan for good (`Broken`). `after` is how many payload bytes
//! follow this one. The result is the next state and whether this byte is
//! to become a NUL.

/// Where the scan of a PAX `x` payload is.
#[derive(Clone, Copy)]
pub(super) enum PaxScrub {
    /// Reading the record's length: its digits so far and their value.
    Len { digits: usize, len: u64 },
    /// Reading the key, `rem` bytes of the record left, its first nine bytes kept.
    Key { rem: u64, key_buf: [u8; 9], key_len: usize },
    /// Reading the value, `rem` bytes of the record left (the closing newline last).
    Value { rem: u64, scrub_nl: bool },
    /// Malformed: the rest passes as it is.
    Broken,
}

// The prover reads two comparisons, not a range's contains.
#[allow(clippy::manual_range_contains)]
pub(super) fn pax_scrub_step(state: PaxScrub, b: u8, after: u64) -> (PaxScrub, bool) {
    match state {
        PaxScrub::Len { digits, len } => {
            if b >= b'0' && b <= b'9' && digits < 20 {
                match len.checked_mul(10) {
                    Some(tens) => match tens.checked_add((b - b'0') as u64) {
                        Some(next) => (PaxScrub::Len { digits: digits + 1, len: next }, false),
                        None => (PaxScrub::Broken, false),
                    },
                    None => (PaxScrub::Broken, false),
                }
            } else if b == b' ' && digits > 0 {
                match len.checked_sub(digits as u64 + 1) {
                    Some(rem) if rem >= 2 && rem <= after => (PaxScrub::Key { rem, key_buf: [0; 9], key_len: 0 }, false),
                    _ => (PaxScrub::Broken, false),
                }
            } else {
                (PaxScrub::Broken, false)
            }
        }
        PaxScrub::Key { rem, mut key_buf, mut key_len } => {
            if b == b'=' {
                let path = key_len == 4 && key_buf[0] == b'p' && key_buf[1] == b'a' && key_buf[2] == b't' && key_buf[3] == b'h';
                let linkpath = key_len == 8
                    && key_buf[0] == b'l'
                    && key_buf[1] == b'i'
                    && key_buf[2] == b'n'
                    && key_buf[3] == b'k'
                    && key_buf[4] == b'p'
                    && key_buf[5] == b'a'
                    && key_buf[6] == b't'
                    && key_buf[7] == b'h';
                (PaxScrub::Value { rem: rem - 1, scrub_nl: !(path || linkpath) }, false)
            } else if b == b'\n' || rem <= 2 {
                (PaxScrub::Broken, false)
            } else {
                if key_len < key_buf.len() {
                    key_buf[key_len] = b;
                    key_len += 1;
                }
                (PaxScrub::Key { rem: rem - 1, key_buf, key_len }, false)
            }
        }
        PaxScrub::Value { rem, scrub_nl } => {
            if rem > 1 {
                (PaxScrub::Value { rem: rem - 1, scrub_nl }, scrub_nl && b == b'\n')
            } else if b == b'\n' {
                (PaxScrub::Len { digits: 0, len: 0 }, false)
            } else {
                (PaxScrub::Broken, false)
            }
        }
        PaxScrub::Broken => (PaxScrub::Broken, false),
    }
}
