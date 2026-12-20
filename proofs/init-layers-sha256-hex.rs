use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The ASCII bytes of `sha256:`.
pub open spec fn prefix() -> Seq<u8> {
    seq![115u8, 104u8, 97u8, 50u8, 53u8, 54u8, 58u8]
}

/// The lowercase hex digit for a value below 16: `0`-`9`, then `a`-`f`.
pub open spec fn digit(n: int) -> u8 {
    if n < 10 { (48 + n) as u8 } else { (97 + n - 10) as u8 }
}

/// What a lowercase hex digit stands for; -1 for any other byte.
pub open spec fn value_of(c: u8) -> int {
    if 48 <= c <= 57 { c - 48 } else if 97 <= c <= 102 { c - 97 + 10 } else { -1 }
}

fn sha256_hex(bytes: &[u8]) -> (result: Vec<u8>)
    ensures
        result@.len() == 7 + 2 * bytes@.len(),
        result@.subrange(0, 7) == prefix(),
        forall|i: int| 0 <= i < bytes@.len() ==> #[trigger] result@[7 + 2 * i] == digit(bytes@[i] as int / 16),
        forall|i: int| 0 <= i < bytes@.len() ==> #[trigger] result@[8 + 2 * i] == digit(bytes@[i] as int % 16),
        forall|i: int| 0 <= i < bytes@.len() ==>
            value_of(#[trigger] result@[7 + 2 * i]) * 16 + value_of(result@[8 + 2 * i]) == bytes@[i],
        forall|j: int| 7 <= j < result@.len() ==> 0 <= value_of(#[trigger] result@[j]) < 16,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let e = sha256_hex(&empty);
    assert(e@.len() == 7);
    assert(e@ == prefix());
    let some = [0u8, 0x9fu8, 0xa0u8, 0xffu8];
    let s = sha256_hex(&some);
    assert(s@.len() == 15);
    assert(s@[7 + 2 * (0 as int)] == digit(0) && s@[8 + 2 * (0 as int)] == digit(0));
    assert(s@[7 + 2 * (1 as int)] == digit(9) && s@[8 + 2 * (1 as int)] == digit(15));
    assert(s@[7 + 2 * (2 as int)] == digit(10) && s@[8 + 2 * (2 as int)] == digit(0));
    assert(s@[7 + 2 * (3 as int)] == digit(15) && s@[8 + 2 * (3 as int)] == digit(15));
    assert(s@[7] == 48u8 && s@[8] == 48u8);
    assert(s@[9] == 57u8 && s@[10] == 102u8);
    assert(s@[11] == 97u8 && s@[12] == 48u8);
    assert(s@[13] == 102u8 && s@[14] == 102u8);
}

}
