//! Whether `asagiri share`'s command line holds a `--json` and whether it holds
//! a flag only a plugin can answer, outside the value slots of `--name VALUE`
//! and `--auth VALUE`: the word right after a bare `--name` or `--auth` is that
//! flag's value, never a flag of its own.

/// What a command-line word is to `asagiri share`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Word {
    /// A bare `--name` or `--auth`: the next word is its value.
    TakesValue,
    /// `--json`.
    Json,
    /// A flag only a plugin can answer.
    Foreign,
    /// Anything else.
    Other,
}

/// `(json, foreign)`: whether a `--json`, and whether a plugin's flag, is read
/// as a word of its own.
pub(super) fn visible_words(words: &[Word]) -> (bool, bool) {
    let mut json = false;
    let mut foreign = false;
    let mut value_slot = false;
    let mut index = 0usize;
    while index < words.len() {
        let word = words[index];
        index += 1;
        if value_slot {
            value_slot = false;
        } else {
            match word {
                Word::TakesValue => value_slot = true,
                Word::Json => json = true,
                Word::Foreign => foreign = true,
                Word::Other => {}
            }
        }
    }
    (json, foreign)
}
