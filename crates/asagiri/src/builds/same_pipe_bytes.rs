//! Whether two Docker hosts, already trimmed, name the same local pipe.
//! Docker accepts npipe://./pipe/x or npipe:////./pipe/x, with either slash,
//! in any case: with backslashes read as slashes and ASCII letters lowered,
//! both must start with `npipe://` and agree after the slashes that follow.

#[allow(clippy::manual_is_ascii_check)]
#[allow(clippy::byte_char_slices)]
pub(super) fn same_pipe_bytes(host: &[u8], endpoint: &[u8]) -> bool {
    let scheme = [b'n', b'p', b'i', b'p', b'e', b':', b'/', b'/'];
    if host.len() < 8 || endpoint.len() < 8 {
        return false;
    }
    let mut index = 0usize;
    while index < 8 {
        let slashed = if host[index] == b'\\' { b'/' } else { host[index] };
        let left = if matches!(slashed, b'A'..=b'Z') { slashed + 32 } else { slashed };
        let slashed = if endpoint[index] == b'\\' { b'/' } else { endpoint[index] };
        let right = if matches!(slashed, b'A'..=b'Z') { slashed + 32 } else { slashed };
        if left != scheme[index] || right != scheme[index] {
            return false;
        }
        index += 1;
    }
    let mut h = 8usize;
    while h < host.len() && (host[h] == b'/' || host[h] == b'\\') {
        h += 1;
    }
    let mut e = 8usize;
    while e < endpoint.len() && (endpoint[e] == b'/' || endpoint[e] == b'\\') {
        e += 1;
    }
    if host.len() - h != endpoint.len() - e {
        return false;
    }
    while h < host.len() {
        let slashed = if host[h] == b'\\' { b'/' } else { host[h] };
        let left = if matches!(slashed, b'A'..=b'Z') { slashed + 32 } else { slashed };
        let slashed = if endpoint[e] == b'\\' { b'/' } else { endpoint[e] };
        let right = if matches!(slashed, b'A'..=b'Z') { slashed + 32 } else { slashed };
        if left != right {
            return false;
        }
        h += 1;
        e += 1;
    }
    true
}
