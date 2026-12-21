use vstd::prelude::*;

verus! {

spec fn is_digit(b: u8) -> bool {
    b'0' <= b <= b'9'
}

// The UTF-8 bytes of `p` (what `str::as_bytes` returns).
spec fn utf8(v: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(v@)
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
// value is from 1 to 65535.
spec fn port_of(s: Seq<u8>) -> Option<u16> {
    let start = digits_start(s);
    if start < s.len() && digits(s, start, s.len() as int)
        && 1 <= number(s, start, s.len() as int) <= 65535 {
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

fn port_value(v: &str) -> (result: Option<u16>)
    ensures
        result == port_of(utf8(v)),
        match result { Some(port) => 1 <= port, None => true },
        !digits(utf8(v), digits_start(utf8(v)), utf8(v).len() as int) ==> result == None::<u16>,
{
/* EXECUTABLE_BODY */
}

// The smallest and largest ports, and the usual ones.
fn accepted() {
    reveal_with_fuel(number, 6);
    let r = port_value("1");
    proof {
        reveal_strlit("1");
        vstd::utf8::is_ascii_chars_encode_utf8("1"@);
    }
    assert(r == Some(1u16));
    let r = port_value("80");
    proof {
        reveal_strlit("80");
        vstd::utf8::is_ascii_chars_encode_utf8("80"@);
    }
    assert(r == Some(80u16));
    let r = port_value("65535");
    proof {
        reveal_strlit("65535");
        vstd::utf8::is_ascii_chars_encode_utf8("65535"@);
    }
    assert(r == Some(65535u16));
}

// What str::parse also accepts: leading zeroes and one leading plus.
fn parse_quirks() {
    reveal_with_fuel(number, 7);
    let r = port_value("0080");
    proof {
        reveal_strlit("0080");
        vstd::utf8::is_ascii_chars_encode_utf8("0080"@);
    }
    assert(r == Some(80u16));
    let r = port_value("+443");
    proof {
        reveal_strlit("+443");
        vstd::utf8::is_ascii_chars_encode_utf8("+443"@);
    }
    assert(r == Some(443u16));
    let r = port_value("000001");
    proof {
        reveal_strlit("000001");
        vstd::utf8::is_ascii_chars_encode_utf8("000001"@);
    }
    assert(r == Some(1u16));
}

// Zero and out of range: refused (the test's 0 and 70000 among them).
fn out_of_range() {
    reveal_with_fuel(number, 6);
    let r = port_value("0");
    proof {
        reveal_strlit("0");
        vstd::utf8::is_ascii_chars_encode_utf8("0"@);
    }
    assert(r == None::<u16>);
    let r = port_value("00");
    proof {
        reveal_strlit("00");
        vstd::utf8::is_ascii_chars_encode_utf8("00"@);
    }
    assert(r == None::<u16>);
    let r = port_value("65536");
    proof {
        reveal_strlit("65536");
        vstd::utf8::is_ascii_chars_encode_utf8("65536"@);
    }
    assert(r == None::<u16>);
    let r = port_value("70000");
    proof {
        reveal_strlit("70000");
        vstd::utf8::is_ascii_chars_encode_utf8("70000"@);
    }
    assert(r == None::<u16>);
    let r = port_value("+0");
    proof {
        reveal_strlit("+0");
        vstd::utf8::is_ascii_chars_encode_utf8("+0"@);
    }
    assert(r == None::<u16>);
}

// Empty, signs and other bytes: refused.
fn not_digits() {
    reveal_with_fuel(number, 1);
    let r = port_value("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(r == None::<u16>);
    let r = port_value("x");
    proof {
        reveal_strlit("x");
        vstd::utf8::is_ascii_chars_encode_utf8("x"@);
        assert(!is_digit(utf8("x")[0]));
    }
    assert(r == None::<u16>);
    let r = port_value("-1");
    proof {
        reveal_strlit("-1");
        vstd::utf8::is_ascii_chars_encode_utf8("-1"@);
        assert(!is_digit(utf8("-1")[0]));
    }
    assert(r == None::<u16>);
    let r = port_value("+");
    proof {
        reveal_strlit("+");
        vstd::utf8::is_ascii_chars_encode_utf8("+"@);
        assert(!is_digit(utf8("+")[0]));
    }
    assert(r == None::<u16>);
    let r = port_value("++80");
    proof {
        reveal_strlit("++80");
        vstd::utf8::is_ascii_chars_encode_utf8("++80"@);
        assert(!is_digit(utf8("++80")[1]));
    }
    assert(r == None::<u16>);
    let r = port_value("80 ");
    proof {
        reveal_strlit("80 ");
        vstd::utf8::is_ascii_chars_encode_utf8("80 "@);
        assert(!is_digit(utf8("80 ")[2]));
    }
    assert(r == None::<u16>);
    let r = port_value(" 80");
    proof {
        reveal_strlit(" 80");
        vstd::utf8::is_ascii_chars_encode_utf8(" 80"@);
        assert(!is_digit(utf8(" 80")[0]));
    }
    assert(r == None::<u16>);
}

fn main() {
    reveal_with_fuel(number, 5);
    let http = port_value("8080");
    proof {
        reveal_strlit("8080");
        vstd::utf8::is_ascii_chars_encode_utf8("8080"@);
    }
    assert(http == Some(8080u16));
    accepted();
    parse_quirks();
    out_of_range();
    not_digits();
}

}
