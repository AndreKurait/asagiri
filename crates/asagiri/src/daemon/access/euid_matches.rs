//! Whether a `/proc/<pid>/status` file, read over its bytes, gives `want`
//! as the effective uid: its first line that starts with `Uid:` has a second
//! word, split at Unicode white space, that is an optional `+` and ASCII
//! digits whose value is `want`. For UTF-8 text this is what
//! `lines().find_map(|l| l.strip_prefix("Uid:"))`, `split_whitespace().nth(1)`
//! and `parse::<u32>()` read: a line ends at `\n` (a `\r` before it is white
//! space anyway), and the white space is every UTF-8 sequence of a
//! `char::is_whitespace` character (none starts with a continuation byte).

// The digit test stays a byte range, the form the proof reads.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn euid_matches(status: &[u8], want: u32) -> bool {
    let len = status.len();
    // The start of the first line that begins with `Uid:`.
    let mut start = 0usize;
    loop {
        if len - start >= 4 && status[start] == b'U' && status[start + 1] == b'i' && status[start + 2] == b'd' && status[start + 3] == b':' {
            break;
        }
        while start < len && status[start] != b'\n' {
            start += 1;
        }
        if start == len {
            return false;
        }
        start += 1;
    }
    let mut end = start + 4;
    while end < len && status[end] != b'\n' {
        end += 1;
    }
    // The words after `Uid:`: `phase` 0 before the first, 1 in it, 2 before
    // the second, 3 in it (from `word`), read as a number on the way.
    let mut phase = 0u8;
    let mut word = 0usize;
    let mut valid = true;
    let mut any = false;
    let mut value = 0u64;
    let mut i = start + 4;
    while i < end {
        let b = status[i];
        // The length of the white space character at `i`, or 0.
        let space: usize = if matches!(b, b'\t'..=b'\r' | b' ') {
            1
        } else if b == 0xc2 && end - i > 1 && (status[i + 1] == 0x85 || status[i + 1] == 0xa0) {
            2
        } else if end - i > 2
            && ((b == 0xe1 && status[i + 1] == 0x9a && status[i + 2] == 0x80)
                || (b == 0xe2 && status[i + 1] == 0x80 && matches!(status[i + 2], 0x80..=0x8a | 0xa8 | 0xa9 | 0xaf))
                || (b == 0xe2 && status[i + 1] == 0x81 && status[i + 2] == 0x9f)
                || (b == 0xe3 && status[i + 1] == 0x80 && status[i + 2] == 0x80))
        {
            3
        } else {
            0
        };
        if space == 0 {
            if phase == 0 || phase == 2 {
                phase += 1;
                word = i;
            }
            if phase == 3 {
                if matches!(b, b'0'..=b'9') {
                    any = true;
                    if value <= u32::MAX as u64 {
                        value = value * 10 + (b - b'0') as u64;
                    }
                } else if b != b'+' || i != word {
                    valid = false;
                }
            }
            i += 1;
        } else {
            if phase == 3 {
                break;
            }
            if phase == 1 {
                phase = 2;
            }
            i += space;
        }
    }
    phase == 3 && valid && any && value == want as u64
}
