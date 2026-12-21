use vstd::prelude::*;

verus! {

/// The lowercase hex digit for a value 0 to 15: 0-9 then a-f.
spec fn hex_digit(d: int) -> u8 {
    if d < 10 { (48 + d) as u8 } else { (87 + d) as u8 }
}

/// 0-9 or a-f.
spec fn is_lower_hex(c: u8) -> bool {
    (48 <= c <= 57) || (97 <= c <= 102)
}

/// The value of a lowercase hex digit (the inverse of hex_digit).
spec fn digit_value(c: u8) -> int {
    if c <= 57 { c as int - 48 } else { c as int - 87 }
}

fn hex_bytes(bytes: &[u8]) -> (result: Vec<u8>)
    ensures
        result@.len() == 2 * bytes@.len(),
        forall|i: int| 0 <= i < bytes@.len() ==> #[trigger] result@[2 * i] == hex_digit(bytes@[i] as int / 16),
        forall|i: int| 0 <= i < bytes@.len() ==> #[trigger] result@[2 * i + 1] == hex_digit(bytes@[i] as int % 16),
        forall|j: int| 0 <= j < result@.len() ==> is_lower_hex(#[trigger] result@[j]),
        forall|i: int| 0 <= i < bytes@.len() ==> 16 * digit_value(#[trigger] result@[2 * i]) + digit_value(result@[2 * i + 1]) == bytes@[i] as int,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = hex_bytes(&empty);
    assert(r@.len() == 0);
    // 0x00, 0x09, 0x0a, 0xff, 0xa5
    let some: [u8; 5] = [0, 9, 10, 255, 165];
    let r = hex_bytes(&some);
    assert(r@.len() == 10);
    assert(r@[2 * 0int] == 48u8 && r@[2 * 0int + 1] == 48u8);
    assert(r@[2 * 1int] == 48u8 && r@[2 * 1int + 1] == 57u8);
    assert(r@[2 * 2int] == 48u8 && r@[2 * 2int + 1] == 97u8);
    assert(r@[2 * 3int] == 102u8 && r@[2 * 3int + 1] == 102u8);
    assert(r@[2 * 4int] == 97u8 && r@[2 * 4int + 1] == 53u8);
}

}
