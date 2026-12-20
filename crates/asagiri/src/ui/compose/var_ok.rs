//! A name the person may set for a project: ASCII letters, digits and `_`,
//! not starting with a digit, and, in any ASCII case, none of the names and
//! prefixes that belong to the CLI, the engine or the OS (a UI value over
//! one of them would break the connection, `DOCKER_HOST`, or change what
//! every child process sees, `LD_PRELOAD`).

// The prover reads byte ranges, not u8::is_ascii_alphanumeric and the like.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn var_ok(k: &str) -> bool {
    let b = k.as_bytes();
    if b.is_empty() || !(matches!(b[0], b'A'..=b'Z' | b'a'..=b'z') || b[0] == b'_') {
        return false;
    }
    // The first 12 bytes in ASCII upper case, then zeros: enough for the
    // longest reserved name (11 bytes) and the end after it.
    let mut u = [0u8; 12];
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if !(matches!(c, b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9') || c == b'_') {
            return false;
        }
        if i < 12 {
            u[i] = if matches!(c, b'a'..=b'z') { c - 32 } else { c };
        }
        i += 1;
    }
    !matches!(
        u,
        [b'P', b'A', b'T', b'H', 0, 0, 0, 0, 0, 0, 0, 0]
            | [b'H', b'O', b'M', b'E', 0, 0, 0, 0, 0, 0, 0, 0]
            | [b'T', b'M', b'P', b'D', b'I', b'R', 0, 0, 0, 0, 0, 0]
            | [b'W', b'S', b'L', b'E', b'N', b'V', 0, 0, 0, 0, 0, 0]
            | [b'U', b'S', b'E', b'R', b'P', b'R', b'O', b'F', b'I', b'L', b'E', 0]
            | [b'S', b'Y', b'S', b'T', b'E', b'M', b'R', b'O', b'O', b'T', 0, 0]
            | [b'C', b'O', b'M', b'S', b'P', b'E', b'C', 0, 0, 0, 0, 0]
            | [b'P', b'A', b'T', b'H', b'E', b'X', b'T', 0, 0, 0, 0, 0]
            | [b'D', b'O', b'C', b'K', b'E', b'R', b'_', _, _, _, _, _]
            | [b'C', b'O', b'M', b'P', b'O', b'S', b'E', b'_', _, _, _, _]
            | [b'A', b'S', b'A', b'G', b'I', b'R', b'I', b'_', _, _, _, _]
            | [b'B', b'U', b'I', b'L', b'D', b'K', b'I', b'T', b'_', _, _, _]
            | [b'L', b'D', b'_', _, _, _, _, _, _, _, _, _]
            | [b'D', b'Y', b'L', b'D', b'_', _, _, _, _, _, _, _]
    )
}
