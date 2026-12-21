use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn dig(b: u8) -> bool {
    b'0' <= b <= b'9'
}

// The decimal value of s[from..end].
spec fn value(s: Seq<u8>, from: int, end: int) -> int
    decreases end - from,
{
    if end <= from {
        0
    } else {
        value(s, from, end - 1) * 10 + (s[end - 1] - b'0')
    }
}

// Where the digits of s[from..end] start: after one '+', if there is one.
spec fn start_of(s: Seq<u8>, from: int, end: int) -> int {
    if from < end && s[from] == b'+' { from + 1 } else { from }
}

// What u32::from_str gives for s[from..end]: one optional '+', then one or
// more ASCII digits with a value that fits u32.
spec fn number(s: Seq<u8>, from: int, end: int) -> Option<int> {
    let start = start_of(s, from, end);
    if start < end && (forall|i: int| start <= i < end ==> dig(#[trigger] s[i])) && value(s, start, end) <= u32::MAX {
        Some(value(s, start, end))
    } else {
        None
    }
}

// c is the first ':' of s.
spec fn colon_at(s: Seq<u8>, c: int) -> bool {
    0 <= c < s.len() && s[c] == b':' && forall|i: int| 0 <= i < c ==> #[trigger] s[i] != b':'
}

// split_once(':') and then u32::from_str on both sides.
spec fn major_minor(s: Seq<u8>, c: int) -> Option<(u32, u32)> {
    match (number(s, 0, c), number(s, c + 1, s.len() as int)) {
        (Some(major), Some(minor)) => Some((major as u32, minor as u32)),
        _ => None,
    }
}

proof fn grows(s: Seq<u8>, from: int, k: int, m: int)
    requires
        from <= k <= m <= s.len(),
        forall|i: int| from <= i < m ==> dig(#[trigger] s[i]),
    ensures
        value(s, from, m) >= value(s, from, k),
    decreases m - k,
{
    if k < m {
        grows(s, from, k, m - 1);
        assert(dig(s[m - 1]));
        assert(value(s, from, m - 1) >= 0) by {
            nonnegative(s, from, m - 1);
        }
    }
}

proof fn nonnegative(s: Seq<u8>, from: int, end: int)
    requires
        end <= s.len(),
        forall|i: int| from <= i < end ==> dig(#[trigger] s[i]),
    ensures
        value(s, from, end) >= 0,
    decreases end - from,
{
    if from < end {
        nonnegative(s, from, end - 1);
        assert(dig(s[end - 1]));
    }
}

fn parse_major_minor_bytes(text: &[u8]) -> (result: Option<(u32, u32)>)
    ensures
        (forall|i: int| 0 <= i < text@.len() ==> #[trigger] text@[i] != b':') ==> result is None,
        forall|c: int| #[trigger] colon_at(text@, c) ==> result == major_minor(text@, c),
        result matches Some((major, minor)) ==> exists|c: int| colon_at(text@, c)
            && number(text@, 0, c) == Some(major as int) && number(text@, c + 1, text@.len() as int) == Some(minor as int),
{
/* EXECUTABLE_BODY */
}

fn accepted() {
    reveal_with_fuel(value, 4);
    let sysfs = [b'7', b':', b'0'];
    let r = parse_major_minor_bytes(&sysfs);
    proof { assert(colon_at(sysfs@, 1)); }
    assert(r == Some((7u32, 0u32)));
    let big = [b'2', b'5', b'9', b':', b'1', b'2'];
    let r = parse_major_minor_bytes(&big);
    proof { assert(colon_at(big@, 3)); }
    assert(r == Some((259u32, 12u32)));
    let plus = [b'+', b'7', b':', b'+', b'0'];
    let r = parse_major_minor_bytes(&plus);
    proof { assert(colon_at(plus@, 2)); }
    assert(r == Some((7u32, 0u32)));
}

fn largest() {
    reveal_with_fuel(value, 11);
    let max = [b'4', b'2', b'9', b'4', b'9', b'6', b'7', b'2', b'9', b'5', b':', b'0'];
    let r = parse_major_minor_bytes(&max);
    proof { assert(colon_at(max@, 10)); }
    assert(r == Some((4294967295u32, 0u32)));
}

fn overflow() {
    reveal_with_fuel(value, 11);
    let over = [b'0', b':', b'4', b'2', b'9', b'4', b'9', b'6', b'7', b'2', b'9', b'6'];
    let r = parse_major_minor_bytes(&over);
    proof { assert(colon_at(over@, 1)); }
    assert(r is None);
}

fn rejected() {
    let bad = [b'b', b'a', b'd'];
    let r = parse_major_minor_bytes(&bad);
    assert(r is None);
    let no_minor = [b'7', b':'];
    let r = parse_major_minor_bytes(&no_minor);
    proof { assert(colon_at(no_minor@, 1)); }
    assert(r is None);
    let no_major = [b':', b'0'];
    let r = parse_major_minor_bytes(&no_major);
    proof { assert(colon_at(no_major@, 0)); }
    assert(r is None);
    let three = [b'7', b':', b'0', b':', b'1'];
    let r = parse_major_minor_bytes(&three);
    proof { assert(colon_at(three@, 1)); assert(!dig(three@[3])); }
    assert(r is None);
    let sign_only = [b'+', b':', b'0'];
    let r = parse_major_minor_bytes(&sign_only);
    proof { assert(colon_at(sign_only@, 1)); }
    assert(r is None);
    let minus = [b'-', b'7', b':', b'0'];
    let r = parse_major_minor_bytes(&minus);
    proof { assert(colon_at(minus@, 2)); assert(!dig(minus@[0])); }
    assert(r is None);
    let newline = [b'7', b':', b'0', b'\n'];
    let r = parse_major_minor_bytes(&newline);
    proof { assert(colon_at(newline@, 1)); assert(!dig(newline@[3])); }
    assert(r is None);
}

fn main() {
    reveal_with_fuel(value, 2);
    let one = [b'1', b':', b'2'];
    let r = parse_major_minor_bytes(&one);
    proof { assert(colon_at(one@, 1)); }
    assert(r == Some((1u32, 2u32)));
    accepted();
    largest();
    overflow();
    rejected();
}

}
