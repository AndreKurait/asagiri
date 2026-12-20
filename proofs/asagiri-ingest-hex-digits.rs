use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The lower-case ASCII hex digit for a nibble 0..=15.
spec fn digit(n: u8) -> u8 {
    if n < 10 { (48 + n) as u8 } else { (97 + n - 10) as u8 }
}

// An ASCII digit or a lower-case letter a to f.
spec fn lower_hex(c: u8) -> bool {
    (b'0' <= c <= b'9') || (b'a' <= c <= b'f')
}

// Output position k holds the high nibble of byte k / 2 when k is even and
// its low nibble when k is odd.
spec fn digit_at(b: Seq<u8>, k: int) -> u8 {
    if k % 2 == 0 { digit(b[k / 2] / 16) } else { digit(b[k / 2] % 16) }
}

// The digit a lower-case hex character stands for.
spec fn value(c: u8) -> int {
    if c <= 57 { c - 48 } else { c - 97 + 10 }
}

proof fn lemma_digit(n: u8)
    requires 0 <= n < 16,
    ensures
        lower_hex(digit(n)),
        value(digit(n)) == n,
{
}

fn hex_digits(b: &[u8]) -> (result: Vec<u8>)
    ensures
        result@.len() == 2 * b@.len(),
        forall|k: int| 0 <= k < result@.len() ==> #[trigger] result@[k] == digit_at(b@, k),
        forall|i: int| 0 <= i < b@.len() ==> 16 * value(#[trigger] result@[2 * i]) + value(result@[2 * i + 1]) == b@[i],
        forall|k: int| 0 <= k < result@.len() ==> lower_hex(#[trigger] result@[k]),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = hex_digits(&empty);
    assert(r@.len() == 0);
    let bytes: [u8; 4] = [0x00, 0x09, 0xaf, 0xff];
    let r = hex_digits(&bytes);
    assert(r@.len() == 8);
    assert(bytes@[0] == 0x00u8 && bytes@[1] == 0x09u8 && bytes@[2] == 0xafu8 && bytes@[3] == 0xffu8);
    assert(r@[0] == b'0' && r@[1] == b'0');
    assert(r@[2] == b'0' && r@[3] == b'9');
    assert(r@[4] == b'a' && r@[5] == b'f');
    assert(r@[6] == b'f' && r@[7] == b'f');
    let ten: [u8; 1] = [0x0a];
    let r = hex_digits(&ten);
    assert(ten@[0] == 0x0au8);
    assert(r@[0] == b'0' && r@[1] == b'a');
}

}
