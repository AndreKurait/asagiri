use vstd::prelude::*;

verus! {

/// A hex digit of either case.
spec fn hex(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'a' <= b <= b'f') || (b'A' <= b <= b'F')
}

fn valid_token_bytes(t: &[u8]) -> (result: bool)
    ensures
        result == (t@.len() == 32 && forall|i: int| 0 <= i < t@.len() ==> hex(#[trigger] t@[i])),
        result ==> t@.len() == 32,
        result ==> forall|i: int| 0 <= i < t@.len() ==> #[trigger] t@[i] != b'\n' && t@[i] != 0 && t@[i] != b'/' && t@[i] != b'.',
{
/* EXECUTABLE_BODY */
}

fn main() {
    // "0123456789abcdef0123456789abcdef"
    let good: [u8; 32] = [
        b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f',
        b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f',
    ];
    assert forall|i: int| 0 <= i < 32 implies hex(#[trigger] good@[i]) by {
        assert(0 <= i < 32);
    }
    let r = valid_token_bytes(&good);
    assert(r);
    // Upper case, every digit F
    let upper: [u8; 32] = [b'F'; 32];
    assert forall|i: int| 0 <= i < 32 implies hex(#[trigger] upper@[i]) by {
        assert(0 <= i < 32);
    }
    let r = valid_token_bytes(&upper);
    assert(r);
    // 31 digits
    let short: [u8; 31] = [
        b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f',
        b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e',
    ];
    let r = valid_token_bytes(&short);
    assert(!r);
    // 33 digits
    let long: [u8; 33] = [b'a'; 33];
    let r = valid_token_bytes(&long);
    assert(!r);
    // 'g' in the last place
    let g: [u8; 32] = [
        b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f',
        b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'g',
    ];
    assert(!hex(g@[31]));
    let r = valid_token_bytes(&g);
    assert(!r);
    // A newline in the first place, then 31 digits
    let line: [u8; 32] = [
        b'\n', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f',
        b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f',
    ];
    assert(!hex(line@[0]));
    let r = valid_token_bytes(&line);
    assert(!r);
    // "../../x"
    let path: [u8; 7] = [b'.', b'.', b'/', b'.', b'.', b'/', b'x'];
    let r = valid_token_bytes(&path);
    assert(!r);
    let empty: [u8; 0] = [];
    let r = valid_token_bytes(&empty);
    assert(!r);
}

}
