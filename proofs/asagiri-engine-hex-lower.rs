use vstd::prelude::*;

verus! {

/// The lowercase hex digit for a value 0 to 15.
spec fn hex_digit(d: int) -> u8 {
    if d < 10 { (48 + d) as u8 } else { (87 + d) as u8 }
}

/// A lowercase hex digit: 0-9 or a-f.
spec fn lower_hex(c: u8) -> bool {
    (48 <= c <= 57) || (97 <= c <= 102)
}

fn hex_lower(b: &[u8]) -> (result: Vec<u8>)
    ensures
        result@.len() == 2 * b@.len(),
        forall|i: int| 0 <= i < b@.len() ==> result@[2 * i] == hex_digit(#[trigger] b@[i] as int / 16),
        forall|i: int| 0 <= i < b@.len() ==> result@[2 * i + 1] == hex_digit(#[trigger] b@[i] as int % 16),
        forall|i: int| 0 <= i < result@.len() ==> lower_hex(#[trigger] result@[i]),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = hex_lower(&empty);
    assert(r@.len() == 0);
    let bytes: [u8; 4] = [0, 9, 171, 255];
    let r = hex_lower(&bytes);
    assert(r@.len() == 8);
    assert(r@[0] == 48 && r@[1] == 48) by { assert(bytes@[0] == 0); }
    assert(r@[2] == 48 && r@[3] == 57) by { assert(bytes@[1] == 9); }
    assert(r@[4] == 97 && r@[5] == 98) by { assert(bytes@[2] == 171); }
    assert(r@[6] == 102 && r@[7] == 102) by { assert(bytes@[3] == 255); }
}

}
