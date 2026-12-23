use vstd::prelude::*;

verus! {

spec fn is_digit(b: u8) -> bool {
    b'0' <= b <= b'9'
}

// The UTF-8 bytes of `s` (what `str::as_bytes` returns).
spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

// Every byte of s[0..end] is a decimal digit.
spec fn digits(s: Seq<u8>, end: int) -> bool {
    forall|i: int| 0 <= i < end ==> is_digit(#[trigger] s[i])
}

// The decimal value of s[0..end], with no bound; leading zeroes count as 0.
spec fn number(s: Seq<u8>, end: int) -> int
    decreases end,
{
    if end <= 0 {
        0
    } else {
        number(s, end - 1) * 10 + (s[end - 1] as int - b'0' as int)
    }
}

// The id the text names: at least one byte, every byte a decimal digit, and
// a value below u32::MAX.
spec fn id_of(s: Seq<u8>) -> Option<u32> {
    if s.len() > 0 && digits(s, s.len() as int) && number(s, s.len() as int) < u32::MAX {
        Some(number(s, s.len() as int) as u32)
    } else {
        None
    }
}

// More digits never make the value smaller, and it is never negative.
proof fn number_grows(s: Seq<u8>, k: int, end: int)
    requires
        0 <= k <= end <= s.len(),
        digits(s, end),
    ensures
        0 <= number(s, k) <= number(s, end),
    decreases end - k + end,
{
    if k < end {
        number_grows(s, k, end - 1);
        number_grows(s, end - 1, end - 1);
        assert(is_digit(s[end - 1]));
    } else if k > 0 {
        number_grows(s, k - 1, k - 1);
        assert(is_digit(s[k - 1]));
    }
}

fn parse_strict_id(s: &str) -> (result: Option<u32>)
    ensures
        result == id_of(utf8(s)),
        match result { Some(id) => id < u32::MAX, None => true },
        utf8(s).len() == 0 ==> result == None::<u32>,
        !digits(utf8(s), utf8(s).len() as int) ==> result == None::<u32>,
{
/* EXECUTABLE_BODY */
}

// The test's ids and the largest accepted one.
fn accepted() {
    reveal_with_fuel(number, 11);
    let root = parse_strict_id("0");
    proof {
        reveal_strlit("0");
        vstd::utf8::is_ascii_chars_encode_utf8("0"@);
    }
    assert(root == Some(0u32));
    let user = parse_strict_id("1000");
    proof {
        reveal_strlit("1000");
        vstd::utf8::is_ascii_chars_encode_utf8("1000"@);
    }
    assert(user == Some(1000u32));
    let zeros = parse_strict_id("007");
    proof {
        reveal_strlit("007");
        vstd::utf8::is_ascii_chars_encode_utf8("007"@);
    }
    assert(zeros == Some(7u32));
    let largest = parse_strict_id("4294967294");
    proof {
        reveal_strlit("4294967294");
        vstd::utf8::is_ascii_chars_encode_utf8("4294967294"@);
    }
    assert(largest == Some(4294967294u32));
}

// u32::MAX and anything wider: refused.
fn too_large() {
    reveal_with_fuel(number, 11);
    let max = parse_strict_id("4294967295");
    proof {
        reveal_strlit("4294967295");
        vstd::utf8::is_ascii_chars_encode_utf8("4294967295"@);
    }
    assert(max == None::<u32>);
    let past = parse_strict_id("4294967296");
    proof {
        reveal_strlit("4294967296");
        vstd::utf8::is_ascii_chars_encode_utf8("4294967296"@);
    }
    assert(past == None::<u32>);
}

// Empty, signs, spaces and letters: refused.
fn not_digits() {
    reveal_with_fuel(number, 1);
    let empty = parse_strict_id("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(empty == None::<u32>);
    let plus = parse_strict_id("+0");
    proof {
        reveal_strlit("+0");
        vstd::utf8::is_ascii_chars_encode_utf8("+0"@);
        assert(!is_digit(utf8("+0")[0]));
    }
    assert(plus == None::<u32>);
    let minus = parse_strict_id("-1");
    proof {
        reveal_strlit("-1");
        vstd::utf8::is_ascii_chars_encode_utf8("-1"@);
        assert(!is_digit(utf8("-1")[0]));
    }
    assert(minus == None::<u32>);
    let letters = parse_strict_id("100abc");
    proof {
        reveal_strlit("100abc");
        vstd::utf8::is_ascii_chars_encode_utf8("100abc"@);
        assert(!is_digit(utf8("100abc")[3]));
    }
    assert(letters == None::<u32>);
    let space = parse_strict_id(" 0");
    proof {
        reveal_strlit(" 0");
        vstd::utf8::is_ascii_chars_encode_utf8(" 0"@);
        assert(!is_digit(utf8(" 0")[0]));
    }
    assert(space == None::<u32>);
}

fn main() {
    reveal_with_fuel(number, 5);
    let user = parse_strict_id("1000");
    proof {
        reveal_strlit("1000");
        vstd::utf8::is_ascii_chars_encode_utf8("1000"@);
    }
    assert(user == Some(1000u32));
    accepted();
    too_large();
    not_digits();
}

}
