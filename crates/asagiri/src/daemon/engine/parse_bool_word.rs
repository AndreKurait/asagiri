//! A boolean flag's already trimmed text in any ASCII case: `1`, `on`, `true`
//! or `yes` is true, `0`, `off`, `false` or `no` is false, anything else is
//! not a flag. Proved for every byte string by
//! proofs/asagiri-engine-parse-bool-word.rs.

// The pinned Verus has no u8::is_ascii_uppercase, so the range is a pattern.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn parse_bool_word(word: &[u8]) -> Option<bool> {
    // No flag word is longer than five bytes.
    if word.len() > 5 {
        return None;
    }
    // The word in ASCII lowercase, as `str::to_ascii_lowercase` makes it.
    let mut lower = [0u8; 5];
    let mut index = 0;
    while index < word.len() {
        let b = word[index];
        lower[index] = if matches!(b, b'A'..=b'Z') { b + 32 } else { b };
        index += 1;
    }
    let n = word.len();
    if (n == 1 && lower[0] == b'1')
        || (n == 2 && lower[0] == b'o' && lower[1] == b'n')
        || (n == 4 && lower[0] == b't' && lower[1] == b'r' && lower[2] == b'u' && lower[3] == b'e')
        || (n == 3 && lower[0] == b'y' && lower[1] == b'e' && lower[2] == b's')
    {
        Some(true)
    } else if (n == 1 && lower[0] == b'0')
        || (n == 3 && lower[0] == b'o' && lower[1] == b'f' && lower[2] == b'f')
        || (n == 5 && lower[0] == b'f' && lower[1] == b'a' && lower[2] == b'l' && lower[3] == b's' && lower[4] == b'e')
        || (n == 2 && lower[0] == b'n' && lower[1] == b'o')
    {
        Some(false)
    } else {
        None
    }
}
