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

// The token's meaning: a name unless it is a number; a number is an id
// only when unsigned and below u32::MAX.
spec fn meaning(s: Seq<u8>) -> UserToken {
    if !numeric(s) {
        UserToken::Name
    } else if has_sign(s) || decimal(s, digits_start(s), s.len() as int) >= 4294967295 {
        UserToken::OutOfRange
    } else {
        UserToken::Id(decimal(s, 0, s.len() as int) as u32)
    }
}

fn user_token(tok: &[u8]) -> (result: UserToken)
    ensures
        result == meaning(tok@),
        !numeric(tok@) ==> result == UserToken::Name,
        numeric(tok@) && has_sign(tok@) ==> result == UserToken::OutOfRange,
        match result {
            UserToken::Id(v) => !has_sign(tok@) && numeric(tok@) && v as int == decimal(tok@, 0, tok@.len() as int) && v < 4294967295,
            _ => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = user_token(&empty);
    assert(r == UserToken::Name);
    let plus: [u8; 1] = [b'+'];
    let r = user_token(&plus);
    assert(r == UserToken::Name);
    let minus_one: [u8; 2] = [b'-', b'1'];
    let r = user_token(&minus_one);
    assert(r == UserToken::OutOfRange);
    let plus_zero: [u8; 2] = [b'+', b'0'];
    let r = user_token(&plus_zero);
    assert(r == UserToken::OutOfRange);
    let double_sign: [u8; 3] = [b'+', b'-', b'1'];
    let r = user_token(&double_sign);
    assert(r == UserToken::Name);
    let name: [u8; 5] = [b'n', b'g', b'i', b'n', b'x'];
    let r = user_token(&name);
    assert(r == UserToken::Name);
    let mixed: [u8; 2] = [b'1', b'a'];
    let r = user_token(&mixed);
    assert(r == UserToken::Name);
    let zero: [u8; 1] = [b'0'];
    let r = user_token(&zero);
    assert(r == UserToken::Id(0u32)) by {
        reveal_with_fuel(decimal, 2);
    }
    let uid: [u8; 4] = [b'1', b'0', b'0', b'2'];
    let r = user_token(&uid);
    assert(r == UserToken::Id(1002u32)) by {
        reveal_with_fuel(decimal, 5);
    }
    let largest: [u8; 10] = [b'4', b'2', b'9', b'4', b'9', b'6', b'7', b'2', b'9', b'4'];
    let r = user_token(&largest);
    assert(r == UserToken::Id(4294967294u32)) by {
        reveal_with_fuel(decimal, 11);
    }
    let invalid: [u8; 10] = [b'4', b'2', b'9', b'4', b'9', b'6', b'7', b'2', b'9', b'5'];
    let r = user_token(&invalid);
    assert(r == UserToken::OutOfRange) by {
        reveal_with_fuel(decimal, 11);
    }
    let over: [u8; 10] = [b'4', b'2', b'9', b'4', b'9', b'6', b'7', b'2', b'9', b'6'];
    let r = user_token(&over);
    assert(r == UserToken::OutOfRange) by {
        reveal_with_fuel(decimal, 11);
    }
    let zeros: [u8; 12] = [b'0', b'0', b'4', b'2', b'9', b'4', b'9', b'6', b'7', b'2', b'9', b'4'];
    let r = user_token(&zeros);
    assert(r == UserToken::Id(4294967294u32)) by {
        reveal_with_fuel(decimal, 13);
    }
}

}
