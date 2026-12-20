use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn digit(b: u8) -> bool {
    b'0' <= b <= b'9'
}

// One leading '+' or '-'.
spec fn has_sign(s: Seq<u8>) -> bool {
    s.len() >= 1 && (s[0] == b'+' || s[0] == b'-')
}

// Where the digits start: after the sign, if there is one.
spec fn digits_start(s: Seq<u8>) -> int {
    if has_sign(s) { 1 } else { 0 }
}

// The text after the optional sign is nonempty and all decimal digits.
spec fn numeric(s: Seq<u8>) -> bool {
    digits_start(s) < s.len() && forall|j: int| digits_start(s) <= j < s.len() ==> digit(#[trigger] s[j])
}

// The decimal value of the bytes s[from..to].
spec fn decimal(s: Seq<u8>, from: int, to: int) -> int
    decreases to - from,
{
    if to <= from { 0 } else { decimal(s, from, to - 1) * 10 + (s[to - 1] - b'0') }
}

fn numeric_id_refused(id: &[u8]) -> (result: bool)
    ensures
        result == (numeric(id@) && (has_sign(id@) || decimal(id@, digits_start(id@), id@.len() as int) >= 4294967295)),
        !numeric(id@) ==> !result,
        numeric(id@) && has_sign(id@) ==> result,
        numeric(id@) && !has_sign(id@) ==> (result == (decimal(id@, 0, id@.len() as int) >= 4294967295)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = numeric_id_refused(&empty);
    assert(!r);
    let plus: [u8; 1] = [b'+'];
    let r = numeric_id_refused(&plus);
    assert(!r);
    let minus: [u8; 1] = [b'-'];
    let r = numeric_id_refused(&minus);
    assert(!r);
    let minus_one: [u8; 2] = [b'-', b'1'];
    let r = numeric_id_refused(&minus_one);
    assert(r);
    let plus_zero: [u8; 2] = [b'+', b'0'];
    let r = numeric_id_refused(&plus_zero);
    assert(r);
    let double_sign: [u8; 3] = [b'+', b'-', b'1'];
    let r = numeric_id_refused(&double_sign);
    assert(!r);
    let name: [u8; 4] = [b'r', b'o', b'o', b't'];
    let r = numeric_id_refused(&name);
    assert(!r);
    let mixed: [u8; 2] = [b'1', b'a'];
    let r = numeric_id_refused(&mixed);
    assert(!r);
    let zero: [u8; 1] = [b'0'];
    let r = numeric_id_refused(&zero);
    assert(!r) by {
        reveal_with_fuel(decimal, 2);
    }
    let largest: [u8; 10] = [b'4', b'2', b'9', b'4', b'9', b'6', b'7', b'2', b'9', b'4'];
    let r = numeric_id_refused(&largest);
    assert(!r) by {
        reveal_with_fuel(decimal, 11);
    }
    let invalid: [u8; 10] = [b'4', b'2', b'9', b'4', b'9', b'6', b'7', b'2', b'9', b'5'];
    let r = numeric_id_refused(&invalid);
    assert(r) by {
        reveal_with_fuel(decimal, 11);
    }
    let over: [u8; 10] = [b'4', b'2', b'9', b'4', b'9', b'6', b'7', b'2', b'9', b'6'];
    let r = numeric_id_refused(&over);
    assert(r) by {
        reveal_with_fuel(decimal, 11);
    }
    let zeros: [u8; 12] = [b'0', b'0', b'4', b'2', b'9', b'4', b'9', b'6', b'7', b'2', b'9', b'4'];
    let r = numeric_id_refused(&zeros);
    assert(!r) by {
        reveal_with_fuel(decimal, 13);
    }
}

}
