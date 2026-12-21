use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn digit(b: u8) -> bool {
    b'0' <= b <= b'9'
}

// A byte a segment may hold: digits in the numbers, also ASCII letters and
// `-` in the identifiers.
spec fn allowed(b: u8, ident: bool) -> bool {
    digit(b) || (ident && ((b'a' <= b <= b'z') || (b'A' <= b <= b'Z') || b == b'-'))
}

// The length of the segment that the first `i` bytes end in.
spec fn seg_len(s: Seq<u8>, i: int) -> int
    decreases i,
{
    if i <= 0 { 0 } else if s[i - 1] == b'.' { 0 } else { seg_len(s, i - 1) + 1 }
}

// Whether that segment is all digits.
spec fn seg_digits(s: Seq<u8>, i: int) -> bool
    decreases i,
{
    if i <= 0 { true } else if s[i - 1] == b'.' { true } else { digit(s[i - 1]) && seg_digits(s, i - 1) }
}

// Its decimal value (meaningful when it is all digits).
spec fn seg_val(s: Seq<u8>, i: int) -> int
    decreases i,
{
    if i <= 0 { 0 } else if s[i - 1] == b'.' { 0 } else { seg_val(s, i - 1) * 10 + (s[i - 1] - b'0') }
}

// Position `i` ends a segment: the end of the input or a dot.
spec fn boundary(s: Seq<u8>, i: int) -> bool {
    i == s.len() || s[i] == b'.'
}

// `s.split('.')` gives only nonempty segments of allowed bytes, and every
// all-digit segment is at most u64::MAX.
spec fn segments(s: Seq<u8>, ident: bool) -> bool {
    (forall|i: int| 0 <= i < s.len() ==> #[trigger] s[i] == b'.' || allowed(s[i], ident))
        && (forall|i: int| 0 <= i <= s.len() && #[trigger] boundary(s, i)
            ==> seg_len(s, i) >= 1 && (seg_digits(s, i) ==> seg_val(s, i) <= u64::MAX))
}

fn dotted_segments(s: &[u8], ident: bool) -> (result: bool)
    ensures
        result == segments(s@, ident),
        // Numbers hold digits and dots only.
        result && !ident ==> forall|i: int| 0 <= i < s@.len() ==> #[trigger] s@[i] == b'.' || digit(s@[i]),
        // No segment is empty: no leading, trailing or doubled dot, and not empty.
        result ==> s@.len() >= 1 && s@[0] != b'.' && s@[s@.len() - 1] != b'.',
{
/* EXECUTABLE_BODY */
}

// The witnesses get a prover of their own: checked after a rejected body in the same solver,
// they ran out of its resource limit at 30% of the default budget on x86-64 Linux.
#[verifier::spinoff_prover]
fn main() {
    let one: [u8; 1] = [b'1'];
    let r = dotted_segments(&one, false);
    assert(r) by {
        assert(boundary(one@, 1));
        reveal_with_fuel(seg_len, 2);
        reveal_with_fuel(seg_digits, 2);
        reveal_with_fuel(seg_val, 2);
    }
    let empty: [u8; 0] = [];
    let r = dotted_segments(&empty, true);
    assert(!r) by {
        assert(boundary(empty@, 0));
    }
    let trailing: [u8; 2] = [b'1', b'.'];
    let r = dotted_segments(&trailing, false);
    assert(!r) by {
        assert(boundary(trailing@, 2));
    }
    let doubled: [u8; 4] = [b'1', b'.', b'.', b'2'];
    let r = dotted_segments(&doubled, false);
    assert(!r) by {
        assert(boundary(doubled@, 2));
    }
    let letter: [u8; 2] = [b'1', b'a'];
    let r = dotted_segments(&letter, false);
    assert(!r) by {
        assert(!allowed(letter@[1], false));
    }
    let rc: [u8; 5] = [b'r', b'c', b'-', b'1', b'x'];
    let r = dotted_segments(&rc, true);
    assert(r) by {
        assert forall|i: int| 0 <= i <= 5 && #[trigger] boundary(rc@, i) implies seg_len(rc@, i) >= 1
            && (seg_digits(rc@, i) ==> seg_val(rc@, i) <= u64::MAX) by {
            assert(i == 5);
            reveal_with_fuel(seg_len, 6);
            reveal_with_fuel(seg_digits, 6);
        }
    }
    let slash: [u8; 3] = [b'r', b'/', b'c'];
    let r = dotted_segments(&slash, true);
    assert(!r) by {
        assert(!allowed(slash@[1], true));
    }
    let max: [u8; 20] = [b'1', b'8', b'4', b'4', b'6', b'7', b'4', b'4', b'0', b'7', b'3', b'7', b'0', b'9', b'5', b'5', b'1', b'6', b'1', b'5'];
    let r = dotted_segments(&max, false);
    assert(r) by {
        assert forall|i: int| 0 <= i <= 20 && #[trigger] boundary(max@, i) implies seg_len(max@, i) >= 1
            && (seg_digits(max@, i) ==> seg_val(max@, i) <= u64::MAX) by {
            assert(i == 20);
            reveal_with_fuel(seg_len, 21);
            reveal_with_fuel(seg_val, 21);
        }
    }
    let over: [u8; 20] = [b'1', b'8', b'4', b'4', b'6', b'7', b'4', b'4', b'0', b'7', b'3', b'7', b'0', b'9', b'5', b'5', b'1', b'6', b'1', b'6'];
    let r = dotted_segments(&over, false);
    assert(!r) by {
        assert(boundary(over@, 20));
        reveal_with_fuel(seg_digits, 21);
        reveal_with_fuel(seg_val, 21);
    }
    // An identifier with a letter is text whatever its digits' value.
    let text: [u8; 21] = [b'1', b'8', b'4', b'4', b'6', b'7', b'4', b'4', b'0', b'7', b'3', b'7', b'0', b'9', b'5', b'5', b'1', b'6', b'1', b'6', b'x'];
    let r = dotted_segments(&text, true);
    assert(r) by {
        assert forall|i: int| 0 <= i <= 21 && #[trigger] boundary(text@, i) implies seg_len(text@, i) >= 1
            && (seg_digits(text@, i) ==> seg_val(text@, i) <= u64::MAX) by {
            assert(i == 21);
            reveal_with_fuel(seg_len, 22);
            reveal_with_fuel(seg_digits, 2);
        }
    }
}

}
