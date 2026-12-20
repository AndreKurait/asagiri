//! Whether a label key belongs to a family of labels: read with its ASCII
//! letters as lower case (`str::to_ascii_lowercase`), it is `word` itself or
//! begins with `word` and a `.`. So `Asagiri.Plugin.Id` is in the family
//! `asagiri.plugin`, and `asagiri.plugins` is not. `word` is lower case.

// The capital range stays a pattern: the pinned Verus has no is_ascii_uppercase.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn label_word(key: &[u8], word: &[u8]) -> bool {
    if key.len() < word.len() {
        return false;
    }
    let mut index = 0usize;
    while index < word.len() {
        let b = key[index];
        let lower = if matches!(b, b'A'..=b'Z') { b + 32 } else { b };
        if lower != word[index] {
            return false;
        }
        index += 1;
    }
    key.len() == word.len() || key[word.len()] == b'.'
}
