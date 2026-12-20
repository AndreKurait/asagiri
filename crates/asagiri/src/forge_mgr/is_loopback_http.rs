//! Whether a plain-HTTP Forge update URL stays on this machine. Proved for
//! every URL by proofs/asagiri-forge-mgr-is-loopback-http.rs.

/// `http://` followed by an authority (up to the first `/`, `?` or `#`) that
/// is exactly `127.0.0.1` or `[::1]`, optionally with `:` and a decimal port.
/// Anything else in the authority (user info such as
/// `127.0.0.1:1@example.com`, whose host is example.com) is refused.
// Verus has no is_ascii_digit; it proves the range match clippy would replace.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn is_loopback_http(url: &str) -> bool {
    let b = url.as_bytes();
    if b.len() < 7
        || b[0] != b'h'
        || b[1] != b't'
        || b[2] != b't'
        || b[3] != b'p'
        || b[4] != b':'
        || b[5] != b'/'
        || b[6] != b'/'
    {
        return false;
    }
    let mut end = 7usize;
    while end < b.len() {
        if b[end] == b'/' || b[end] == b'?' || b[end] == b'#' {
            break;
        }
        end += 1;
    }
    // The host: 127.0.0.1 or [::1].
    let host_end = if end >= 16
        && b[7] == b'1'
        && b[8] == b'2'
        && b[9] == b'7'
        && b[10] == b'.'
        && b[11] == b'0'
        && b[12] == b'.'
        && b[13] == b'0'
        && b[14] == b'.'
        && b[15] == b'1'
    {
        16
    } else if end >= 12 && b[7] == b'[' && b[8] == b':' && b[9] == b':' && b[10] == b'1' && b[11] == b']' {
        12
    } else {
        return false;
    };
    if host_end == end {
        return true;
    }
    if b[host_end] != b':' || host_end + 1 == end {
        return false;
    }
    let mut index = host_end + 1;
    while index < end {
        if !matches!(b[index], b'0'..=b'9') {
            return false;
        }
        index += 1;
    }
    true
}
