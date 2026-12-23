use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// An ASCII hexadecimal digit of either case.
spec fn hex_digit(b: u8) -> bool {
    (b'0' <= b <= b'9') || (b'a' <= b <= b'f') || (b'A' <= b <= b'F')
}

// A store id: exactly 32 bytes, every one a hexadecimal digit.
spec fn hex32(s: Seq<u8>) -> bool {
    s.len() == 32 && forall|i: int| 0 <= i < 32 ==> hex_digit(#[trigger] s[i])
}

fn is_store_id(store_id: &[u8]) -> (result: bool)
    ensures
        result == hex32(store_id@),
        store_id@.len() != 32 ==> !result,
        (exists|i: int| 0 <= i < store_id@.len() && !hex_digit(#[trigger] store_id@[i])) ==> !result,
        result ==> forall|i: int| 0 <= i < store_id@.len() ==> {
            let b = #[trigger] store_id@[i];
            b != b'/' && b != b'\\' && b != b'.' && b != b' ' && b != 0u8 && b < 0x80u8
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let lower: [u8; 32] = [b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f', b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f'];
    let r = is_store_id(&lower);
    assert(r);
    let upper: [u8; 32] = [b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'A', b'B', b'C', b'D', b'E', b'F', b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'A', b'B', b'C', b'D', b'E', b'F'];
    let r = is_store_id(&upper);
    assert(r);
    let short: [u8; 31] = [b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f', b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e'];
    let r = is_store_id(&short);
    assert(!r);
    let long: [u8; 33] = [b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f', b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f', b'0'];
    let r = is_store_id(&long);
    assert(!r);
    let letter_g: [u8; 32] = [b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f', b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'g'];
    assert(letter_g@[31] == b'g');
    let r = is_store_id(&letter_g);
    assert(!r);
    let upper_g: [u8; 32] = [b'G', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f', b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f'];
    assert(upper_g@[0] == b'G');
    let r = is_store_id(&upper_g);
    assert(!r);
    let slash: [u8; 32] = [b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f', b'/', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f'];
    assert(slash@[16] == b'/');
    let r = is_store_id(&slash);
    assert(!r);
    let space: [u8; 32] = [b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f', b' ', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f'];
    assert(space@[16] == b' ');
    let r = is_store_id(&space);
    assert(!r);
    let nul: [u8; 32] = [b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f', 0u8, b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f'];
    assert(nul@[16] == 0u8);
    let r = is_store_id(&nul);
    assert(!r);
    let backtick: [u8; 32] = [b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f', b'`', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f'];
    assert(backtick@[16] == b'`');
    let r = is_store_id(&backtick);
    assert(!r);
    let at_sign: [u8; 32] = [b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f', b'@', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'a', b'b', b'c', b'd', b'e', b'f'];
    assert(at_sign@[16] == b'@');
    let r = is_store_id(&at_sign);
    assert(!r);
    let empty: [u8; 0] = [];
    let r = is_store_id(&empty);
    assert(!r);
}

}
