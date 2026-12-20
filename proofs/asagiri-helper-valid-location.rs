use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// An ASCII hex digit, in either case.
spec fn hex_digit(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'a' <= b <= b'f') || (b'A' <= b <= b'F')
}

// A location the root helper may pass on: `0x` and 1 to 8 hex digits.
spec fn spec_location(s: Seq<u8>) -> bool {
    3 <= s.len() <= 10
        && s[0] == b'0'
        && s[1] == b'x'
        && forall|i: int| 2 <= i < s.len() ==> hex_digit(#[trigger] s[i])
}

fn valid_location(location: &[u8]) -> (result: bool)
    ensures
        result == spec_location(location@),
        result ==> 3 <= location@.len() <= 10,
        result ==> forall|i: int| 0 <= i < location@.len() ==> #[trigger] location@[i] != b'-' && location@[i] != b' ' && location@[i] != b'/',
{
/* EXECUTABLE_BODY */
}

fn main() {
    let one: [u8; 3] = [b'0', b'x', b'1'];
    let r = valid_location(&one);
    assert(r);
    let eight: [u8; 10] = [b'0', b'x', b'f', b'F', b'0', b'9', b'a', b'A', b'1', b'2'];
    let r = valid_location(&eight);
    assert(r);
    let nine: [u8; 11] = [b'0', b'x', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9'];
    let r = valid_location(&nine);
    assert(!r);
    let bare: [u8; 2] = [b'0', b'x'];
    let r = valid_location(&bare);
    assert(!r);
    let empty: [u8; 0] = [];
    let r = valid_location(&empty);
    assert(!r);
    let upper_x: [u8; 3] = [b'0', b'X', b'1'];
    let r = valid_location(&upper_x);
    assert(!r);
    let not_hex: [u8; 3] = [b'0', b'x', b'g'];
    let r = valid_location(&not_hex);
    assert(!r) by {
        assert(!hex_digit(not_hex@[2]));
    }
    let flag: [u8; 6] = [b'0', b'x', b'1', b' ', b'-', b'h'];
    let r = valid_location(&flag);
    assert(!r) by {
        assert(!hex_digit(flag@[3]));
    }
}

}
