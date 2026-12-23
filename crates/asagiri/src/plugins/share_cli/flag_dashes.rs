//! How many leading dashes come before a command-line word's flag body: two
//! for `--x`, one for `-x`, and none (not a flag) when the word has no dash or
//! the body would be empty or start with another dash (`-`, `--`, `---x`).

pub(super) fn flag_dashes(a: &[u8]) -> Option<usize> {
    let dashes = if a.len() >= 2 && a[0] == b'-' && a[1] == b'-' {
        2
    } else if !a.is_empty() && a[0] == b'-' {
        1
    } else {
        return None;
    };
    if a.len() > dashes && a[dashes] != b'-' { Some(dashes) } else { None }
}
