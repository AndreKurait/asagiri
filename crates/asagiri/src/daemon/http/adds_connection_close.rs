//! Whether a response head gets `Connection: close`: a final response
//! (status 200 or more) to a request that ends its connection, unless the
//! head's own extra lines already name a Connection header (an upgrade,
//! `CLOSE`). An interim response (101) is not the one that ends the request.

/// The header name, lower case.
#[allow(clippy::byte_char_slices)]
const CONNECTION: [u8; 10] = [b'c', b'o', b'n', b'n', b'e', b'c', b't', b'i', b'o', b'n'];

/// `closing`: the request closes its connection, or still waits for a
/// 100-continue. A line of `extra` names a Connection header when the text
/// before its first `:` is `Connection` in any ASCII case, as
/// `extra.lines()`, `split_once(':')` and `eq_ignore_ascii_case` read it: a
/// name of letters only begins its line and holds no `:`, so the first `:`
/// of that line follows it.
pub(super) fn adds_connection_close(status: u16, closing: bool, extra: &[u8]) -> bool {
    if status < 200 || !closing {
        return false;
    }
    let mut start = 0usize;
    while start < extra.len() {
        if (start == 0 || extra[start - 1] == b'\n') && extra.len() - start > CONNECTION.len() && extra[start + CONNECTION.len()] == b':' {
            let mut k = 0usize;
            while k < CONNECTION.len() && (extra[start + k] == CONNECTION[k] || extra[start + k] == CONNECTION[k] - 32) {
                k += 1;
            }
            if k == CONNECTION.len() {
                // This line names its own Connection header.
                return false;
            }
        }
        start += 1;
    }
    true
}
