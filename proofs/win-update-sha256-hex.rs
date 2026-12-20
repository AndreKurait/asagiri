use vstd::prelude::*;

verus! {

/// An ASCII hexadecimal digit of either case.
spec fn hex_digit(c: u8) -> bool {
    (0x30u8 <= c <= 0x39u8) || (0x61u8 <= c <= 0x66u8) || (0x41u8 <= c <= 0x46u8)
}

/// `s` is a SHA-256 digest in hex: 64 hex digits.
spec fn sha256_hex(s: Seq<u8>) -> bool {
    s.len() == 64 && forall|k: int| 0 <= k < s.len() ==> hex_digit(#[trigger] s[k])
}

fn sha256_hex_digits(s: &[u8]) -> (result: bool)
    ensures
        result == sha256_hex(s@),
        s@.len() != 64 ==> !result,
        (exists|k: int| 0 <= k < s@.len() && !hex_digit(#[trigger] s@[k])) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let lower: [u8; 64] = [b'a'; 64];
    assert(sha256_hex(lower@));
    let r = sha256_hex_digits(&lower);
    assert(r);

    let mut mixed: [u8; 64] = [b'0'; 64];
    mixed[0] = b'F';
    mixed[63] = b'9';
    assert(sha256_hex(mixed@));
    let r = sha256_hex_digits(&mixed);
    assert(r);

    let short: [u8; 63] = [b'a'; 63];
    let r = sha256_hex_digits(&short);
    assert(!r);

    let long: [u8; 65] = [b'a'; 65];
    let r = sha256_hex_digits(&long);
    assert(!r);

    let empty: [u8; 0] = [];
    let r = sha256_hex_digits(&empty);
    assert(!r);

    let mut space: [u8; 64] = [b'a'; 64];
    space[32] = b' ';
    assert(!hex_digit(space@[32]));
    let r = sha256_hex_digits(&space);
    assert(!r);

    let mut g: [u8; 64] = [b'a'; 64];
    g[63] = b'g';
    assert(!hex_digit(g@[63]));
    let r = sha256_hex_digits(&g);
    assert(!r);
}

}
