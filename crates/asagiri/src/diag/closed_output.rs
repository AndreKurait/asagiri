//! Whether a panic is Rust's `print!`/`eprint!` failing because the other
//! end of stdout or stderr went away: a broken pipe (EPIPE, os error 32 on
//! Unix; 109 on Windows) or Windows' "the pipe is being closed" (232).
//! Proved for every message by proofs/asagiri-diag-closed-output.rs.

/// The message starts with `failed printing to stdout` or `... stderr` and
/// contains `Broken pipe`, `(os error 32)`, `(os error 109)` or
/// `(os error 232)` anywhere.
pub(super) fn closed_output(message: &str) -> bool {
    let b = message.as_bytes();
    let prefixes = ["failed printing to stdout".as_bytes(), "failed printing to stderr".as_bytes()];
    let endings = ["Broken pipe".as_bytes(), "(os error 32)".as_bytes(), "(os error 109)".as_bytes(), "(os error 232)".as_bytes()];
    let mut printing = false;
    let mut p = 0;
    while p < prefixes.len() && !printing {
        let prefix = prefixes[p];
        let mut j = 0;
        while j < prefix.len() && j < b.len() && b[j] == prefix[j] {
            j += 1;
        }
        printing = j == prefix.len();
        p += 1;
    }
    if !printing {
        return false;
    }
    let mut e = 0;
    while e < endings.len() {
        let ending = endings[e];
        let mut start = 0;
        while ending.len() <= b.len() - start {
            let mut j = 0;
            while j < ending.len() && b[start + j] == ending[j] {
                j += 1;
            }
            if j == ending.len() {
                return true;
            }
            start += 1;
        }
        e += 1;
    }
    false
}
