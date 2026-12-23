use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// An ASCII hexadecimal digit of either case.
spec fn hex_digit(c: u8) -> bool {
    (0x30u8 <= c <= 0x39u8) || (0x61u8 <= c <= 0x66u8) || (0x41u8 <= c <= 0x46u8)
}

/// The value of a hexadecimal digit.
spec fn hex_value(c: u8) -> int {
    if 0x30u8 <= c <= 0x39u8 {
        c - 0x30
    } else if 0x61u8 <= c <= 0x66u8 {
        c - 0x61 + 10
    } else {
        c - 0x41 + 10
    }
}

/// `s` is pairs of hexadecimal digits.
spec fn hex_pairs(s: Seq<u8>) -> bool {
    s.len() % 2 == 0 && forall|k: int| 0 <= k < s.len() ==> hex_digit(#[trigger] s[k])
}

fn hex_bytes(s: &[u8]) -> (result: Option<Vec<u8>>)
    ensures
        result is Some <==> hex_pairs(s@),
        result matches Some(v) ==> v@.len() == s@.len() / 2,
        result matches Some(v) ==> forall|i: int| 0 <= i < v@.len()
            ==> #[trigger] v@[i] == 16 * hex_value(s@[2 * i]) + hex_value(s@[2 * i + 1]),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = hex_bytes(&empty);
    assert(hex_pairs(empty@));
    assert(r matches Some(v) && v@.len() == 0);

    let ff: [u8; 4] = [b'0', b'f', b'A', b'b'];
    assert(hex_pairs(ff@));
    let r = hex_bytes(&ff);
    assert(r matches Some(v) && v@.len() == 2 && v@[0] == 15 && v@[1] == 171);

    let odd: [u8; 3] = [b'a', b'b', b'c'];
    let r = hex_bytes(&odd);
    assert(r is None);

    let plus: [u8; 2] = [b'+', b'f'];
    assert(!hex_digit(plus@[0]));
    let r = hex_bytes(&plus);
    assert(r is None);

    let letter: [u8; 2] = [b'f', b'g'];
    assert(!hex_digit(letter@[1]));
    let r = hex_bytes(&letter);
    assert(r is None);

    let high: [u8; 2] = [0xc3u8, 0xa9u8];
    assert(!hex_digit(high@[0]));
    let r = hex_bytes(&high);
    assert(r is None);
}

}
