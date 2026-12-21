use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// An ASCII hex digit in either case (u8::is_ascii_hexdigit).
spec fn hex_digit(b: u8) -> bool {
    (b'0' <= b && b <= b'9') || (b'a' <= b && b <= b'f') || (b'A' <= b && b <= b'F')
}

fn token_ok(b: &[u8; 33]) -> (result: bool)
    ensures
        result == (b@[32] == b'\n' && forall|i: int| 0 <= i < 32 ==> hex_digit(#[trigger] b@[i])),
        result ==> forall|i: int| 0 <= i < 32 ==> #[trigger] b@[i] < 0x80u8,
        b@[32] != b'\n' ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let mut good: [u8; 33] = [b'0'; 33];
    good[32] = b'\n';
    good[0] = b'9';
    good[1] = b'a';
    good[2] = b'f';
    good[3] = b'A';
    good[31] = b'F';
    let ok = token_ok(&good);
    assert(ok) by {
        assert forall|i: int| 0 <= i < 32 implies hex_digit(#[trigger] good@[i]) by {
            if i > 3 && i < 31 { assert(good@[i] == b'0'); }
        }
    }
    let mut no_newline = good;
    no_newline[32] = b'0';
    let refused = token_ok(&no_newline);
    assert(!refused);
    let mut letter_g = good;
    letter_g[5] = b'g';
    let refused = token_ok(&letter_g);
    assert(!refused) by { assert(!hex_digit(letter_g@[5])); }
    let mut last_bad = good;
    last_bad[31] = b'G';
    let refused = token_ok(&last_bad);
    assert(!refused) by { assert(!hex_digit(last_bad@[31])); }
    let mut colon = good;
    colon[0] = b':';
    let refused = token_ok(&colon);
    assert(!refused) by { assert(!hex_digit(colon@[0])); }
    let mut at = good;
    at[0] = b'@';
    let refused = token_ok(&at);
    assert(!refused) by { assert(!hex_digit(at@[0])); }
}

}
