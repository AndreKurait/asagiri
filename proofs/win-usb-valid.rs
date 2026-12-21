use vstd::prelude::*;

verus! {

// An ASCII digit.
spec fn digit(b: u8) -> bool {
    b'0' <= b <= b'9'
}

// The bus id `s` is a non-empty run of digits, one '-', and a non-empty run of digits.
spec fn digits_dash_digits(s: Seq<u8>) -> bool {
    exists|d: int|
        0 < d < s.len() - 1 && #[trigger] s[d] == b'-' && forall|i: int| 0 <= i < s.len() && i != d ==> digit(#[trigger] s[i])
}

fn valid_bus_id(bus: &[u8]) -> (result: bool)
    ensures
        result == (bus@.len() <= 16 && digits_dash_digits(bus@)),
        bus@.len() > 16 ==> !result,
        (forall|i: int| 0 <= i < bus@.len() ==> #[trigger] bus@[i] != b'-') ==> !result,
        result ==> forall|i: int| 0 <= i < bus@.len() ==> (digit(#[trigger] bus@[i]) || bus@[i] == b'-'),
        result ==> digit(bus@[0]) && digit(bus@[bus@.len() - 1]),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let one: [u8; 3] = [b'1', b'-', b'3'];
    assert(digits_dash_digits(one@)) by {
        assert(one@[1] == b'-');
        assert forall|i: int| 0 <= i < 3 && i != 1 implies digit(#[trigger] one@[i]) by {
            assert(0 <= i < 3);
        }
    }
    let ok = valid_bus_id(&one);
    assert(ok);
    let two: [u8; 5] = [b'1', b'2', b'-', b'1', b'0'];
    assert(digits_dash_digits(two@)) by {
        assert(two@[2] == b'-');
        assert forall|i: int| 0 <= i < 5 && i != 2 implies digit(#[trigger] two@[i]) by {
            assert(0 <= i < 5);
        }
    }
    let ok = valid_bus_id(&two);
    assert(ok);
    let empty: [u8; 0] = [];
    let refused = valid_bus_id(&empty);
    assert(!refused);
    let lead: [u8; 2] = [b'-', b'1'];
    let refused = valid_bus_id(&lead);
    if refused {
        assert(digit(lead@[0]));
    }
    assert(!refused);
    let trail: [u8; 2] = [b'1', b'-'];
    let refused = valid_bus_id(&trail);
    if refused {
        assert(digit(trail@[1]));
    }
    assert(!refused);
    let three: [u8; 5] = [b'1', b'-', b'2', b'-', b'3'];
    let refused = valid_bus_id(&three);
    if refused {
        assert(digit(three@[1]) || digit(three@[3]));
    }
    assert(!refused);
    let shell: [u8; 10] = [b'1', b'-', b'3', b' ', b'&', b' ', b'c', b'a', b'l', b'c'];
    let refused = valid_bus_id(&shell);
    if refused {
        assert(digit(shell@[3]) || shell@[3] == b'-');
    }
    assert(!refused);
    let flag: [u8; 7] = [b'-', b'-', b'b', b'u', b's', b'i', b'd'];
    let refused = valid_bus_id(&flag);
    if refused {
        assert(digit(flag@[0]));
    }
    assert(!refused);
    let digits: [u8; 2] = [b'1', b'3'];
    let refused = valid_bus_id(&digits);
    if refused {
        assert(digits@[0] != b'-' && digits@[1] != b'-');
    }
    assert(!refused);
    let longest: [u8; 16] = [b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'-', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8'];
    assert(digits_dash_digits(longest@)) by {
        assert(longest@[7] == b'-');
        assert forall|i: int| 0 <= i < 16 && i != 7 implies digit(#[trigger] longest@[i]) by {
            assert(0 <= i < 16);
        }
    }
    let ok = valid_bus_id(&longest);
    assert(ok);
    let too_long: [u8; 17] = [b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'-', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9'];
    let refused = valid_bus_id(&too_long);
    assert(!refused);
}

}
