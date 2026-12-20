use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The value of an ASCII hex digit of either case, 16 for any other byte.
spec fn hex_value(c: u8) -> int {
    if b'0' <= c <= b'9' {
        c - b'0'
    } else if b'a' <= c <= b'f' {
        c - b'a' + 10
    } else if b'A' <= c <= b'F' {
        c - b'A' + 10
    } else {
        16
    }
}

spec fn hex_digit(c: u8) -> bool {
    (b'0' <= c <= b'9') || (b'a' <= c <= b'f') || (b'A' <= c <= b'F')
}

// A well-formed escape starts at index `i`: `%` and two hex digits, all inside `b`.
spec fn escape_at(b: Seq<u8>, i: int) -> bool {
    b[i] == b'%' && i + 2 < b.len() && hex_digit(b[i + 1]) && hex_digit(b[i + 2])
}

// The decoding of `b` from index `i` on, read left to right: an escape gives
// the byte 16 * high + low and consumes three bytes, `+` in form mode gives a
// space, and any other byte (a `%` that starts no escape included) is itself.
spec fn decoded(b: Seq<u8>, form: bool, i: int) -> Seq<u8>
    decreases b.len() - i,
{
    if i < 0 || i >= b.len() {
        Seq::empty()
    } else if b[i] == b'+' && form {
        seq![b' '] + decoded(b, form, i + 1)
    } else if escape_at(b, i) {
        seq![(16 * hex_value(b[i + 1]) + hex_value(b[i + 2])) as u8] + decoded(b, form, i + 3)
    } else {
        seq![b[i]] + decoded(b, form, i + 1)
    }
}

fn percent_decode_bytes(b: &[u8], form: bool) -> (result: Vec<u8>)
    ensures
        result@ == decoded(b@, form, 0),
        result@.len() <= b@.len(),
        b@.len() == 0 ==> result@.len() == 0,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [u8; 0] = [];
    let r = percent_decode_bytes(&empty, true);
    assert(r@ == Seq::<u8>::empty());

    let slash: [u8; 3] = [b'%', b'2', b'F'];
    let r = percent_decode_bytes(&slash, false);
    proof { reveal_with_fuel(decoded, 2); }
    assert(r@ == seq![b'/']);

    let lower: [u8; 3] = [b'%', b'f', b'f'];
    let r = percent_decode_bytes(&lower, false);
    proof { reveal_with_fuel(decoded, 2); }
    assert(r@ == seq![0xffu8]);

    let plus: [u8; 3] = [b'a', b'+', b'b'];
    let r = percent_decode_bytes(&plus, true);
    proof { reveal_with_fuel(decoded, 4); }
    assert(r@ == seq![b'a', b' ', b'b']);
    let r = percent_decode_bytes(&plus, false);
    proof { reveal_with_fuel(decoded, 4); }
    assert(r@ == seq![b'a', b'+', b'b']);

    let tail: [u8; 4] = [b'1', b'0', b'0', b'%'];
    let r = percent_decode_bytes(&tail, true);
    proof { reveal_with_fuel(decoded, 5); }
    assert(r@ == seq![b'1', b'0', b'0', b'%']);

    let short: [u8; 2] = [b'%', b'4'];
    let r = percent_decode_bytes(&short, true);
    proof { reveal_with_fuel(decoded, 3); }
    assert(r@ == seq![b'%', b'4']);

    let not_hex: [u8; 3] = [b'%', b'4', b'g'];
    let r = percent_decode_bytes(&not_hex, true);
    proof { reveal_with_fuel(decoded, 4); }
    assert(r@ == seq![b'%', b'4', b'g']);

    // A decoded `%` is not decoded again.
    let twice: [u8; 5] = [b'%', b'2', b'5', b'4', b'1'];
    let r = percent_decode_bytes(&twice, false);
    proof { reveal_with_fuel(decoded, 4); }
    assert(r@ == seq![b'%', b'4', b'1']);

    // A `%` that starts no escape is copied, and the next one still decodes.
    let double: [u8; 4] = [b'%', b'%', b'4', b'1'];
    let r = percent_decode_bytes(&double, false);
    proof { reveal_with_fuel(decoded, 3); }
    assert(r@ == seq![b'%', b'A']);
}

}
