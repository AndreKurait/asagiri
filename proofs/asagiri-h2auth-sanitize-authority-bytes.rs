use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn lower_or_digit(b: u8) -> bool {
    (0x61 <= b <= 0x7a) || (0x30 <= b <= 0x39)
}

spec fn upper(b: u8) -> bool {
    0x41 <= b <= 0x5a
}

/// The output byte at `k`: an ASCII letter lowercased or a digit kept; at an
/// interior position a '.' kept when the previous output byte is not '.',
/// otherwise '-'; at the first or last position 'x'.
spec fn sanitized(raw: Seq<u8>, out: Seq<u8>, k: int) -> u8 {
    let b = raw[k];
    let interior = 0 < k && k + 1 < raw.len();
    if lower_or_digit(b) {
        b
    } else if upper(b) {
        (b + 32) as u8
    } else if interior && b == 0x2e && out[k - 1] != 0x2e {
        0x2e
    } else if interior {
        0x2d
    } else {
        0x78
    }
}

/// Bytes an authority host may hold after sanitizing: a-z, 0-9, '.', '-'.
spec fn safe(c: u8) -> bool {
    lower_or_digit(c) || c == 0x2e || c == 0x2d
}

fn sanitize_authority_bytes(raw: &[u8]) -> (out: Vec<u8>)
    ensures
        out@.len() == raw@.len(),
        forall|k: int| 0 <= k < raw@.len() ==> #[trigger] out@[k] == sanitized(raw@, out@, k),
        forall|k: int| 0 <= k < raw@.len() ==> safe(#[trigger] out@[k]),
        raw@.len() > 0 ==> lower_or_digit(out@[0]) || out@[0] == 0x78,
        raw@.len() > 0 ==> lower_or_digit(out@[raw@.len() - 1]) || out@[raw@.len() - 1] == 0x78,
        forall|k: int| 0 < k < raw@.len() ==> !(out@[k - 1] == 0x2e && #[trigger] out@[k] == 0x2e),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = sanitize_authority_bytes(&empty);
    assert(r@.len() == 0);
    // "%2Fa.B" -> "x2fa.b": '%' at the edge is 'x', 'F' and 'B' lowercased.
    let raw: [u8; 6] = [0x25, 0x32, 0x46, 0x61, 0x2e, 0x42];
    let r = sanitize_authority_bytes(&raw);
    assert(r@[0] == 0x78 && r@[1] == 0x32 && r@[2] == 0x66 && r@[3] == 0x61 && r@[4] == 0x2e && r@[5] == 0x62);
    // "a..b/" -> "a.-bx": the second '.' becomes '-', a trailing '/' becomes 'x'.
    let dots: [u8; 5] = [0x61, 0x2e, 0x2e, 0x62, 0x2f];
    let r = sanitize_authority_bytes(&dots);
    assert(r@[0] == 0x61 && r@[1] == 0x2e && r@[2] == 0x2d && r@[3] == 0x62 && r@[4] == 0x78);
    // ".": a single byte is both edges.
    let dot: [u8; 1] = [0x2e];
    let r = sanitize_authority_bytes(&dot);
    assert(r@[0] == 0x78);
    // 'Z', '@', '[' and '`' around the letter ranges.
    let around: [u8; 4] = [0x5a, 0x40, 0x5b, 0x60];
    let r = sanitize_authority_bytes(&around);
    assert(r@[0] == 0x7a && r@[1] == 0x2d && r@[2] == 0x2d && r@[3] == 0x78);
}

}
