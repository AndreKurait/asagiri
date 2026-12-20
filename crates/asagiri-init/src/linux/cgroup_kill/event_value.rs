//! What a `cgroup.events` text says for `key`, failing closed: the value of
//! the one line whose first word is `key`, when that line has exactly two
//! words and the second is `0` or `1`. Lines are split at `\n` and words at
//! Unicode whitespace, as `str::lines` and `str::split_whitespace` split
//! them; the lines of other keys are ignored. Proved for every text and key
//! by proofs/init-cgroup-kill-event-value.rs.

/// Why `key` has no value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EventError {
    /// The key's line has no second word, or one other than `0` or `1`.
    Invalid,
    /// The key has a second line, or its line a third word.
    Ambiguous,
    /// No line has the key.
    Missing,
}

// One branch per whitespace character keeps the proof within its resource limit.
#[allow(clippy::if_same_then_else)]
pub(super) fn event_value(text: &[u8], key: &[u8]) -> Result<bool, EventError> {
    let mut found = None;
    let mut line = 0;
    while line < text.len() {
        let mut end = line;
        while end < text.len() && text[end] != b'\n' {
            end += 1;
        }
        // The words of `text[line..end]`: how many (counting up to 3), whether the
        // first is a prefix of `key` and its length, and the second's first byte and length.
        let mut words = 0u8;
        let mut keyed = true;
        let mut first_len = 0usize;
        let mut value = 0u8;
        let mut value_len = 0usize;
        let mut in_word = false;
        let mut at = line;
        while at < end {
            // The length of the whitespace character at `at`, or 0.
            let byte = text[at];
            let width = if matches!(byte, b'\t' | 0x0b | 0x0c | b'\r' | b' ') {
                1
            } else if byte == 0xc2 && text.len() - at > 1 && matches!(text[at + 1], 0x85 | 0xa0) {
                2
            } else if byte == 0xe1 && text.len() - at > 2 && text[at + 1] == 0x9a && text[at + 2] == 0x80 {
                3
            } else if byte == 0xe2 && text.len() - at > 2 && text[at + 1] == 0x80 && matches!(text[at + 2], 0x80..=0x8a | 0xa8 | 0xa9 | 0xaf) {
                3
            } else if byte == 0xe2 && text.len() - at > 2 && text[at + 1] == 0x81 && text[at + 2] == 0x9f {
                3
            } else if byte == 0xe3 && text.len() - at > 2 && text[at + 1] == 0x80 && text[at + 2] == 0x80 {
                3
            } else {
                0
            };
            if width > 0 {
                in_word = false;
                at += width;
            } else {
                if !in_word {
                    in_word = true;
                    if words < 3 {
                        words += 1;
                    }
                }
                if words == 1 {
                    if first_len >= key.len() || text[at] != key[first_len] {
                        keyed = false;
                    }
                    first_len += 1;
                } else if words == 2 {
                    if value_len == 0 {
                        value = text[at];
                    }
                    value_len += 1;
                }
                at += 1;
            }
        }
        // The line is decided.
        if words > 0 && keyed && first_len == key.len() {
            if words < 2 || value_len != 1 || (value != b'0' && value != b'1') {
                return Err(EventError::Invalid);
            }
            if found.is_some() || words > 2 {
                return Err(EventError::Ambiguous);
            }
            found = Some(value == b'1');
        }
        line = if end < text.len() { end + 1 } else { end };
    }
    match found {
        Some(value) => Ok(value),
        None => Err(EventError::Missing),
    }
}
