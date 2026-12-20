//! Which mount propagation a mount's flag words name.

/// The one propagation word among `flags`, by its index in `rprivate` 0,
/// `private` 1, `rslave` 2, `slave` 3, `rshared` 4, `shared` 5: `Ok(None)`
/// when there is none, `Ok(Some(word))` when every propagation word in
/// `flags` is that word (repeats are fine; other words are ignored), and
/// `Err(i)` when `flags[i]` is the first that names another propagation than
/// an earlier one.
pub(super) fn propagation_word(flags: &[&str]) -> Result<Option<usize>, usize> {
    let mut found: Option<usize> = None;
    let mut index = 0;
    while index < flags.len() {
        let word = flags[index];
        let kind: usize = if word == "rprivate" {
            0
        } else if word == "private" {
            1
        } else if word == "rslave" {
            2
        } else if word == "slave" {
            3
        } else if word == "rshared" {
            4
        } else if word == "shared" {
            5
        } else {
            6
        };
        if kind < 6 {
            match found {
                Some(previous) if previous != kind => return Err(index),
                _ => found = Some(kind),
            }
        }
        index += 1;
    }
    Ok(found)
}
