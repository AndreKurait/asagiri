//! The byte-for-byte replacement for an invalid `:authority` value: the same
//! length (so HPACK dynamic-table sizes do not change), ASCII alphanumerics
//! kept and lowercased, an interior `.` kept unless the byte before it became
//! a `.`, every other interior byte `-`, every other first or last byte `x`.

// The prover reads byte ranges; `is_ascii_alphanumeric` has no specification there.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn sanitize_authority_bytes(raw: &[u8]) -> Vec<u8> {
    let n = raw.len();
    let mut out = Vec::with_capacity(n);
    let mut i = 0;
    while i < n {
        let b = raw[i];
        let edge = i == 0 || i + 1 == n;
        let c = if matches!(b, b'a'..=b'z' | b'0'..=b'9') {
            b
        } else if matches!(b, b'A'..=b'Z') {
            b + 32
        } else if !edge && b == b'.' && out[i - 1] != b'.' {
            b'.'
        } else if !edge {
            b'-'
        } else {
            b'x'
        };
        out.push(c);
        i += 1;
    }
    out
}
