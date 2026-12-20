//! Whether a Docker host address, already trimmed, names the configured
//! named pipe, over their bytes: `npipe://` in any ASCII case, then any
//! number of slashes, then the pipe's name without its own leading slashes.
//! `\` and `/` are alike and ASCII case is ignored throughout, as Docker
//! accepts either slash convention in local named-pipe addresses.

/// `npipe://`, byte by byte.
#[allow(clippy::byte_char_slices)]
const SCHEME: [u8; 8] = [b'n', b'p', b'i', b'p', b'e', b':', b'/', b'/'];

// The prover reads the byte range directly; `is_ascii_uppercase` has no specification there.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn uses_pipe_bytes(host: &[u8], pipe: &[u8]) -> bool {
    if host.len() < SCHEME.len() {
        return false;
    }
    let mut i = 0usize;
    while i < SCHEME.len() {
        let c = host[i];
        let c = if c == b'\\' { b'/' } else if matches!(c, b'A'..=b'Z') { c + 32 } else { c };
        if c != SCHEME[i] {
            return false;
        }
        i += 1;
    }
    while i < host.len() && (host[i] == b'/' || host[i] == b'\\') {
        i += 1;
    }
    let mut j = 0usize;
    while j < pipe.len() && (pipe[j] == b'/' || pipe[j] == b'\\') {
        j += 1;
    }
    if host.len() - i != pipe.len() - j {
        return false;
    }
    while i < host.len() {
        let x = host[i];
        let x = if x == b'\\' { b'/' } else if matches!(x, b'A'..=b'Z') { x + 32 } else { x };
        let y = pipe[j];
        let y = if y == b'\\' { b'/' } else if matches!(y, b'A'..=b'Z') { y + 32 } else { y };
        if x != y {
            return false;
        }
        i += 1;
        j += 1;
    }
    true
}
