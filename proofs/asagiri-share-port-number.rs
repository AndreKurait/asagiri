// The runner inserts the production body of crates/asagiri/src/share/port_number.rs,
// adding only the loop invariant and the proof step from
// asagiri-share-port-number-loop.txt and asagiri-share-port-number-overflow.txt.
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
// value is from 1 to 65535 (what `str::parse::<u16>` accepts, without 0).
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

fn port_number(p: &str) -> (result: Option<u16>)
    ensures
        result == port_of(utf8(p)),
        match result { Some(port) => port >= 1, None => true },
        !digits(utf8(p), digits_start(utf8(p)), utf8(p).len() as int) ==> result == None::<u16>,
{
/* EXECUTABLE_BODY */
}

// The test's port and the smallest and largest accepted ones.
fn witness_dev() {
    reveal_with_fuel(number, 5);
    let r = port_number("3000");
    proof {
        reveal_strlit("3000");
        vstd::utf8::is_ascii_chars_encode_utf8("3000"@);
    }
    assert(r == Some(3000u16));
}

fn witness_lowest() {
    reveal_with_fuel(number, 2);
    let r = port_number("1");
    proof {
        reveal_strlit("1");
        vstd::utf8::is_ascii_chars_encode_utf8("1"@);
    }
    assert(r == Some(1u16));
}

fn witness_highest() {
    reveal_with_fuel(number, 6);
    let r = port_number("65535");
    proof {
        reveal_strlit("65535");
        vstd::utf8::is_ascii_chars_encode_utf8("65535"@);
    }
    assert(r == Some(65535u16));
}

// What str::parse also accepts: leading zeroes and one leading plus.
fn witness_zeros_first() {
    reveal_with_fuel(number, 7);
    let r = port_number("008080");
    proof {
        reveal_strlit("008080");
        vstd::utf8::is_ascii_chars_encode_utf8("008080"@);
    }
    assert(r == Some(8080u16));
}

fn witness_plus() {
    reveal_with_fuel(number, 6);
    let r = port_number("+8080");
    proof {
        reveal_strlit("+8080");
        vstd::utf8::is_ascii_chars_encode_utf8("+8080"@);
    }
    assert(r == Some(8080u16));
}

// Zero and out of range: refused.
fn witness_zero() {
    reveal_with_fuel(number, 2);
    let r = port_number("0");
    proof {
        reveal_strlit("0");
        vstd::utf8::is_ascii_chars_encode_utf8("0"@);
    }
    assert(r == None::<u16>);
}

fn witness_all_zeros() {
    reveal_with_fuel(number, 4);
    let r = port_number("000");
    proof {
        reveal_strlit("000");
        vstd::utf8::is_ascii_chars_encode_utf8("000"@);
    }
    assert(r == None::<u16>);
}

fn witness_above() {
    reveal_with_fuel(number, 6);
    let r = port_number("65536");
    proof {
        reveal_strlit("65536");
        vstd::utf8::is_ascii_chars_encode_utf8("65536"@);
    }
    assert(r == None::<u16>);
}

fn witness_far() {
    reveal_with_fuel(number, 6);
    let r = port_number("99999");
    proof {
        reveal_strlit("99999");
        vstd::utf8::is_ascii_chars_encode_utf8("99999"@);
    }
    assert(r == None::<u16>);
}

// Empty, signs and other bytes: refused.
fn witness_empty() {
    reveal_with_fuel(number, 1);
    let r = port_number("");
    proof {
        reveal_strlit("");
        vstd::utf8::is_ascii_chars_encode_utf8(""@);
    }
    assert(r == None::<u16>);
}

fn witness_letter() {
    reveal_with_fuel(number, 1);
    let r = port_number("x");
    proof {
        reveal_strlit("x");
        vstd::utf8::is_ascii_chars_encode_utf8("x"@);
        assert(!is_digit(utf8("x")[0]));
    }
    assert(r == None::<u16>);
}

fn witness_minus() {
    reveal_with_fuel(number, 1);
    let r = port_number("-1");
    proof {
        reveal_strlit("-1");
        vstd::utf8::is_ascii_chars_encode_utf8("-1"@);
        assert(!is_digit(utf8("-1")[0]));
    }
    assert(r == None::<u16>);
}

fn witness_sign() {
    reveal_with_fuel(number, 1);
    let r = port_number("+");
    proof {
        reveal_strlit("+");
        vstd::utf8::is_ascii_chars_encode_utf8("+"@);
        assert(!is_digit(utf8("+")[0]));
    }
    assert(r == None::<u16>);
}

fn witness_twice() {
    reveal_with_fuel(number, 1);
    let r = port_number("++80");
    proof {
        reveal_strlit("++80");
        vstd::utf8::is_ascii_chars_encode_utf8("++80"@);
        assert(!is_digit(utf8("++80")[1]));
    }
    assert(r == None::<u16>);
}

fn witness_space() {
    reveal_with_fuel(number, 1);
    let r = port_number("80 ");
    proof {
        reveal_strlit("80 ");
        vstd::utf8::is_ascii_chars_encode_utf8("80 "@);
        assert(!is_digit(utf8("80 ")[2]));
    }
    assert(r == None::<u16>);
}

fn main() {
    reveal_with_fuel(number, 5);
    let dev = port_number("3000");
    proof {
        reveal_strlit("3000");
        vstd::utf8::is_ascii_chars_encode_utf8("3000"@);
    }
    assert(dev == Some(3000u16));
    witness_dev();
    witness_lowest();
    witness_highest();
    witness_zeros_first();
    witness_plus();
    witness_zero();
    witness_all_zeros();
    witness_above();
    witness_far();
    witness_empty();
    witness_letter();
    witness_minus();
    witness_sign();
    witness_twice();
    witness_space();
}

}
