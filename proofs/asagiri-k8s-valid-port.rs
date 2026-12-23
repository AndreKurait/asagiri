use vstd::prelude::*;

verus! {

spec fn is_digit(b: u8) -> bool {
    b'0' <= b <= b'9'
}

// The UTF-8 bytes of `p` (what `str::as_bytes` returns).
spec fn utf8(p: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(p@)
}

// Every byte of s[start..end] is a decimal digit.
spec fn digits(s: Seq<u8>, start: int, end: int) -> bool {
    forall|i: int| start <= i < end ==> is_digit(#[trigger] s[i])
}

// The decimal value of s[start..end], with no bound.
spec fn number(s: Seq<u8>, start: int, end: int) -> int
    decreases end - start,
{
    if end <= start {
        0
    } else {
        number(s, start, end - 1) * 10 + (s[end - 1] as int - b'0' as int)
    }
}

// Where the digits start: after one leading `+` that is not the whole text
// (what str::parse::<u16> skips).
spec fn digits_start(s: Seq<u8>) -> int {
    if s.len() > 1 && s[0] == b'+' { 1 } else { 0 }
}

// The port the text names: one or more digits after the optional `+`, whose
// value is from 1024 to 65535.
spec fn port_of(s: Seq<u8>) -> Option<u16> {
    let start = digits_start(s);
    if start < s.len() && digits(s, start, s.len() as int)
        && 1024 <= number(s, start, s.len() as int) <= 65535 {
        Some(number(s, start, s.len() as int) as u16)
    } else {
        None
    }
}

// More digits never make the value smaller.
proof fn number_grows(s: Seq<u8>, start: int, k: int, end: int)
    requires
        start <= k <= end <= s.len(),
        digits(s, start, end),
    ensures
        number(s, start, k) <= number(s, start, end),
        0 <= number(s, start, k),
    decreases end - k,
{
    if k < end {
        number_grows(s, start, k, end - 1);
        assert(is_digit(s[end - 1]));
    } else {
        number_nonnegative(s, start, k);
    }
}

proof fn number_nonnegative(s: Seq<u8>, start: int, end: int)
    requires
        start <= end <= s.len(),
        digits(s, start, end),
    ensures 0 <= number(s, start, end),
    decreases end - start,
{
    if start < end {
        number_nonnegative(s, start, end - 1);
        assert(is_digit(s[end - 1]));
    }
}

fn valid_port(p: &str) -> (result: Option<u16>)
    ensures
        result == port_of(utf8(p)),
        match result { Some(port) => 1024 <= port, None => true },
        !digits(utf8(p), digits_start(utf8(p)), utf8(p).len() as int) ==> result == None::<u16>,
{
/* EXECUTABLE_BODY */
}

// The test's port and the smallest and largest accepted ones.
fn accepted() {
    reveal_with_fuel(number, 6);
    let api = valid_port("6444");
    proof {
        reveal_strlit("6444");
        vstd::utf8::is_ascii_chars_encode_utf8("6444"@);
    }
    assert(api == Some(6444u16));
    let lowest = valid_port("1024");
    proof {
        reveal_strlit("1024");
        vstd::utf8::is_ascii_chars_encode_utf8("1024"@);
    }
    assert(lowest == Some(1024u16));
    let highest = valid_port("65535");
    proof {
        reveal_strlit("65535");
        vstd::utf8::is_ascii_chars_encode_utf8("65535"@);
    }
    assert(highest == Some(65535u16));
}

// What str::parse also accepts: leading zeroes and one leading plus.
fn parse_quirks() {
    reveal_with_fuel(number, 7);
    let zeros = valid_port("006444");
    proof {
        reveal_strlit("006444");
        vstd::utf8::is_ascii_chars_encode_utf8("006444"@);
    }
    assert(zeros == Some(6444u16));
    let plus = valid_port("+6444");
    proof {
        reveal_strlit("+6444");
        vstd::utf8::is_ascii_chars_encode_utf8("+6444"@);
    }
    assert(plus == Some(6444u16));
}

// Privileged and out of range: refused.
// The witnesses get a prover of their own: checked after a rejected body in the same solver,
// they ran out of its resource limit at 30% of the default budget on x86-64 Linux.
#[verifier::spinoff_prover]
fn out_of_range() {
    reveal_with_fuel(number, 6);
    let http = valid_port("80");
    proof {
        reveal_strlit("80");
        vstd::utf8::is_ascii_chars_encode_utf8("80"@);
    }
    assert(http == None::<u16>);
    let below = valid_port("1023");
    proof {
        reveal_strlit("1023");
        vstd::utf8::is_ascii_chars_encode_utf8("1023"@);
    }
    assert(below == None::<u16>);
    let above = valid_port("65536");
    proof {
        reveal_strlit("65536");
        vstd::utf8::is_ascii_chars_encode_utf8("65536"@);
    }
    assert(above == None::<u16>);
    let zero = valid_port("0");
    proof {
        reveal_strlit("0");
        vstd::utf8::is_ascii_chars_encode_utf8("0"@);
    }
    assert(zero == None::<u16>);
}

// Empty, signs and other bytes: refused.
fn not_digits() {
    reveal_with_fuel(number, 1);
    let empty = valid_port("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(empty == None::<u16>);
    let letter = valid_port("x");
    proof {
        reveal_strlit("x");
        vstd::utf8::is_ascii_chars_encode_utf8("x"@);
        assert(!is_digit(utf8("x")[0]));
    }
    assert(letter == None::<u16>);
    let minus = valid_port("-1");
    proof {
        reveal_strlit("-1");
        vstd::utf8::is_ascii_chars_encode_utf8("-1"@);
        assert(!is_digit(utf8("-1")[0]));
    }
    assert(minus == None::<u16>);
    let sign = valid_port("+");
    proof {
        reveal_strlit("+");
        vstd::utf8::is_ascii_chars_encode_utf8("+"@);
        assert(!is_digit(utf8("+")[0]));
    }
    assert(sign == None::<u16>);
    let twice = valid_port("++6444");
    proof {
        reveal_strlit("++6444");
        vstd::utf8::is_ascii_chars_encode_utf8("++6444"@);
        assert(!is_digit(utf8("++6444")[1]));
    }
    assert(twice == None::<u16>);
    let space = valid_port("6444 ");
    proof {
        reveal_strlit("6444 ");
        vstd::utf8::is_ascii_chars_encode_utf8("6444 "@);
        assert(!is_digit(utf8("6444 ")[4]));
    }
    assert(space == None::<u16>);
}

fn main() {
    reveal_with_fuel(number, 5);
    let api = valid_port("6444");
    proof {
        reveal_strlit("6444");
        vstd::utf8::is_ascii_chars_encode_utf8("6444"@);
    }
    assert(api == Some(6444u16));
    accepted();
    parse_quirks();
    out_of_range();
    not_digits();
}

}
