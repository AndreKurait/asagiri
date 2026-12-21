use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// 0-9, a-f or A-F.
spec fn digit(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'a' <= b <= b'f') || (b'A' <= b <= b'F')
}

// The value of a hex digit.
spec fn value(b: u8) -> int {
    if b'0' <= b <= b'9' {
        b - b'0'
    } else if b'a' <= b <= b'f' {
        b - b'a' + 10
    } else {
        b - b'A' + 10
    }
}

// Hex text: an even number of hex digits.
spec fn hex_text(s: Seq<u8>) -> bool {
    s.len() % 2 == 0 && forall|i: int| 0 <= i < s.len() ==> digit(#[trigger] s[i])
}

// Byte j of the decoded text: the digit pair at 2j and 2j + 1, high one first.
spec fn pair(s: Seq<u8>, j: int) -> int {
    value(s[2 * j]) * 16 + value(s[2 * j + 1])
}

fn hex_pairs(bytes: &[u8]) -> (result: Option<Vec<u8>>)
    ensures
        result is Some <==> hex_text(bytes@),
        match result {
            Some(out) => out@.len() * 2 == bytes@.len()
                && forall|j: int| 0 <= j < out@.len() ==> #[trigger] out@[j] == pair(bytes@, j),
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let none = hex_pairs(&empty);
    assert(none is Some);
    assert(none.unwrap()@.len() == 0);
    let text = [b'0', b'a', b'F', b'9'];
    let decoded = hex_pairs(&text);
    proof {
        assert(digit(text@[0]) && digit(text@[1]) && digit(text@[2]) && digit(text@[3]));
        assert(hex_text(text@));
    }
    assert(decoded is Some);
    let out = decoded.unwrap();
    assert(out@.len() == 2);
    assert(pair(text@, 0) == 10);
    assert(out@[0] == 10);
    assert(pair(text@, 1) == 249);
    assert(out@[1] == 249);
    let odd = [b'a', b'b', b'c'];
    let refused = hex_pairs(&odd);
    assert(refused is None);
    let bad_low = [b'0', b'g'];
    let refused = hex_pairs(&bad_low);
    assert(!digit(bad_low@[1]));
    assert(refused is None);
    let bad_high = [b'G', b'0'];
    let refused = hex_pairs(&bad_high);
    assert(!digit(bad_high@[0]));
    assert(refused is None);
}

}
