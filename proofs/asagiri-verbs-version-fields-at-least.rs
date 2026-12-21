use vstd::prelude::*;

verus! {

spec fn is_digit(byte: u8) -> bool {
    b'0' <= byte <= b'9'
}

// The decimal value of bytes[from..end]; None for a non-digit or a value
// beyond u32::MAX. Leading zeroes are valid.
spec fn prefix(bytes: Seq<u8>, from: int, end: int) -> Option<int>
    decreases end - from,
{
    if end <= from {
        Some(0)
    } else {
        match prefix(bytes, from, end - 1) {
            None => None,
            Some(previous) => {
                let next = previous * 10 + (bytes[end - 1] as int - b'0' as int);
                if !is_digit(bytes[end - 1]) || next > u32::MAX {
                    None
                } else {
                    Some(next)
                }
            },
        }
    }
}

proof fn lemma_prefix_bounds(bytes: Seq<u8>, from: int, end: int)
    ensures
        prefix(bytes, from, end) matches Some(v) ==> 0 <= v <= u32::MAX,
    decreases end - from,
{
    if end > from {
        lemma_prefix_bounds(bytes, from, end - 1);
    }
}

proof fn lemma_rejected_stays(bytes: Seq<u8>, from: int, at: int, end: int)
    requires
        from <= at <= end,
        prefix(bytes, from, at) is None,
    ensures
        prefix(bytes, from, end) is None,
    decreases end - at,
{
    if at < end {
        lemma_rejected_stays(bytes, from, at, end - 1);
    }
}

// The end of the '.'-separated field that starts at `i`.
spec fn dot_end(s: Seq<u8>, i: int) -> int
    decreases s.len() - i,
{
    if i < 0 || i >= s.len() || s[i] == b'.' { i } else { dot_end(s, i + 1) }
}

proof fn lemma_dot_end(s: Seq<u8>, i: int)
    requires
        0 <= i <= s.len(),
    ensures
        i <= dot_end(s, i) <= s.len(),
        dot_end(s, i) == s.len() || s[dot_end(s, i)] == b'.',
        forall|k: int| i <= k < dot_end(s, i) ==> s[k] != b'.',
    decreases s.len() - i,
{
    if i < s.len() && s[i] != b'.' {
        lemma_dot_end(s, i + 1);
    }
}

// str::parse::<u32>().unwrap_or(0) on s[from..end]: one optional leading
// '+' that is not the whole field, then the digits; anything else is 0.
spec fn field_value(s: Seq<u8>, from: int, end: int) -> int {
    let a = if end - from > 1 && s[from] == b'+' { from + 1 } else { from };
    if end <= a {
        0
    } else {
        match prefix(s, a, end) {
            Some(v) => v,
            None => 0,
        }
    }
}

spec fn major_of(s: Seq<u8>) -> int {
    field_value(s, 0, dot_end(s, 0))
}

spec fn minor_of(s: Seq<u8>) -> int {
    if dot_end(s, 0) < s.len() {
        field_value(s, dot_end(s, 0) + 1, dot_end(s, dot_end(s, 0) + 1))
    } else {
        0
    }
}

/* EXECUTABLE_ITEMS */

fn version_fields_at_least(ver: &[u8], min_major: u32, min_minor: u32) -> (result: bool)
    requires
        // Rust bounds every slice by isize::MAX bytes.
        ver@.len() <= isize::MAX,
    ensures
        result == (major_of(ver@) > min_major || (major_of(ver@) == min_major && minor_of(ver@) >= min_minor)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    reveal_with_fuel(prefix, 3);
    reveal_with_fuel(dot_end, 7);
    // The CNI versions Asagiri speaks: CHECK needs 0.4, STATUS and GC 1.1.
    let v031 = [b'0', b'.', b'3', b'.', b'1'];
    let r = version_fields_at_least(&v031, 0, 4);
    assert(!r);
    let v040 = [b'0', b'.', b'4', b'.', b'0'];
    let r = version_fields_at_least(&v040, 0, 4);
    assert(r);
    let v100 = [b'1', b'.', b'0', b'.', b'0'];
    let r = version_fields_at_least(&v100, 0, 4);
    assert(r);
    let r = version_fields_at_least(&v100, 1, 1);
    assert(!r);
    let v110 = [b'1', b'.', b'1', b'.', b'0'];
    let r = version_fields_at_least(&v110, 1, 1);
    assert(r);
    // A missing minor is 0; a missing major too.
    let one = [b'1'];
    let r = version_fields_at_least(&one, 1, 0);
    assert(r);
    let r = version_fields_at_least(&one, 1, 1);
    assert(!r);
    let empty: [u8; 0] = [];
    let r = version_fields_at_least(&empty, 0, 0);
    assert(r);
    let r = version_fields_at_least(&empty, 0, 1);
    assert(!r);
    // '+' before digits is read, '-' and a bare '+' are 0.
    let plus = [b'+', b'1', b'.', b'+', b'1'];
    let r = version_fields_at_least(&plus, 1, 1);
    assert(r);
    let bare = [b'+', b'.', b'9'];
    let r = version_fields_at_least(&bare, 0, 9);
    assert(r);
    let r = version_fields_at_least(&bare, 1, 0);
    assert(!r);
    let minus = [b'-', b'1', b'.', b'5'];
    let r = version_fields_at_least(&minus, 1, 0);
    assert(!r);
    // A field past u32::MAX is 0.
    let big = [b'4', b'2', b'9', b'4', b'9', b'6', b'7', b'2', b'9', b'6'];
    let r = version_fields_at_least(&big, 1, 0);
    proof {
        reveal_with_fuel(prefix, 11);
        reveal_with_fuel(dot_end, 11);
    }
    assert(!r);
    let max = [b'4', b'2', b'9', b'4', b'9', b'6', b'7', b'2', b'9', b'5'];
    let r = version_fields_at_least(&max, u32::MAX, 0);
    proof {
        reveal_with_fuel(prefix, 11);
        reveal_with_fuel(dot_end, 11);
    }
    assert(r);
}

}
