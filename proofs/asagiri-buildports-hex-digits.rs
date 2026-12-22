use vstd::prelude::*;

verus! {

// The lowercase hex digit of a nibble.
spec fn digit(n: u8) -> u8 {
    if n < 10 { (48 + n) as u8 } else { (97 + n - 10) as u8 }
}

spec fn lower_hex(c: u8) -> bool {
    (b'0' <= c && c <= b'9') || (b'a' <= c && c <= b'f')
}

// The value of a lowercase hex digit.
spec fn value(c: u8) -> int {
    if c <= b'9' { c - 48 } else { c - 97 + 10 }
}

fn hex_digits(b: &[u8]) -> (result: Vec<u8>)
    ensures
        result@.len() == 2 * b@.len(),
        forall|i: int| 0 <= i < b@.len() ==> result@[2 * i] == digit(#[trigger] b@[i] / 16) && result@[2 * i + 1] == digit(b@[i] % 16),
        forall|k: int| 0 <= k < result@.len() ==> lower_hex(#[trigger] result@[k]),
        // Each byte decodes back from its two digits.
        forall|i: int| 0 <= i < b@.len() ==> 16 * value(result@[2 * i]) + value(result@[2 * i + 1]) == #[trigger] b@[i],
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let none = hex_digits(&empty);
    assert(none@.len() == 0);
    let edges: [u8; 4] = [0, 9, 0xa0, 0xff];
    let text = hex_digits(&edges);
    assert(text@.len() == 8);
    assert(text@[0] == b'0' && text@[1] == b'0') by { assert(edges@[0] == 0); }
    assert(text@[2] == b'0' && text@[3] == b'9') by { assert(edges@[1] == 9); }
    assert(text@[4] == b'a' && text@[5] == b'0') by { assert(edges@[2] == 0xa0); }
    assert(text@[6] == b'f' && text@[7] == b'f') by { assert(edges@[3] == 0xff); }
}

}
