use vstd::prelude::*;

verus! {

/// The value of one hex digit of either case, or -1 for any other byte.
spec fn digit_value(c: u8) -> int {
    if 48 <= c <= 57 {
        c - 48
    } else if 97 <= c <= 102 {
        c - 87
    } else if 65 <= c <= 70 {
        c - 55
    } else {
        -1
    }
}

/// The first `n` bytes of `b` are all hex digits.
spec fn all_hex(b: Seq<u8>, n: int) -> bool {
    forall|i: int| 0 <= i < n ==> digit_value(#[trigger] b[i]) >= 0
}

/// The byte that digits 2k and 2k+1 of `b` spell.
spec fn byte_value(b: Seq<u8>, k: int) -> int {
    16 * digit_value(b[2 * k]) + digit_value(b[2 * k + 1])
}

fn unhex_bytes(b: &[u8]) -> (result: Option<Vec<u8>>)
    ensures
        result.is_some() == (b@.len() % 2 == 0 && all_hex(b@, b@.len() as int)),
        result matches Some(v) ==> v@.len() == b@.len() / 2,
        result matches Some(v) ==> forall|k: int| 0 <= k < v@.len() ==> v@[k] as int == byte_value(b@, k),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = unhex_bytes(&empty);
    assert(r matches Some(v) && v@.len() == 0);
    // "0A"
    let ten: [u8; 2] = [48, 65];
    let r = unhex_bytes(&ten);
    assert(r matches Some(v) && v@.len() == 1 && v@[0] == 10);
    // "fF"
    let max: [u8; 2] = [102, 70];
    let r = unhex_bytes(&max);
    assert(r matches Some(v) && v@.len() == 1 && v@[0] == 255);
    // "09", the high digit first
    let nine: [u8; 2] = [48, 57];
    let r = unhex_bytes(&nine);
    assert(r matches Some(v) && v@.len() == 1 && v@[0] == 9);
    // "abc": odd length
    let odd: [u8; 3] = [97, 98, 99];
    let r = unhex_bytes(&odd);
    assert(digit_value(odd@[0]) >= 0 && digit_value(odd@[1]) >= 0 && digit_value(odd@[2]) >= 0);
    assert(r.is_none());
    // "zz", "g0", "0:", "@0", and a UTF-8 byte
    let zz: [u8; 2] = [122, 122];
    let r = unhex_bytes(&zz);
    assert(digit_value(zz@[0]) < 0);
    assert(r.is_none());
    let g: [u8; 2] = [103, 48];
    let r = unhex_bytes(&g);
    assert(digit_value(g@[0]) < 0);
    assert(r.is_none());
    let colon: [u8; 2] = [48, 58];
    let r = unhex_bytes(&colon);
    assert(digit_value(colon@[1]) < 0);
    assert(r.is_none());
    let at: [u8; 2] = [64, 48];
    let r = unhex_bytes(&at);
    assert(digit_value(at@[0]) < 0);
    assert(r.is_none());
    let high: [u8; 2] = [0xc3, 0xa9];
    let r = unhex_bytes(&high);
    assert(digit_value(high@[0]) < 0);
    assert(r.is_none());
    // "00ff7A"
    let mixed: [u8; 6] = [48, 48, 102, 102, 55, 65];
    let r = unhex_bytes(&mixed);
    assert(r matches Some(v) && v@.len() == 3 && v@[0] == 0 && v@[1] == 255 && v@[2] == 0x7a);
    // The euro sign's three bytes and a digit: even length, not hex
    let euro: [u8; 4] = [0xe2, 0x82, 0xac, 48];
    let r = unhex_bytes(&euro);
    assert(digit_value(euro@[0]) < 0);
    assert(r.is_none());
    // "0x" and "+1"
    let x: [u8; 2] = [48, 120];
    let r = unhex_bytes(&x);
    assert(digit_value(x@[1]) < 0);
    assert(r.is_none());
    let plus: [u8; 2] = [43, 49];
    let r = unhex_bytes(&plus);
    assert(digit_value(plus@[0]) < 0);
    assert(r.is_none());
}

}
