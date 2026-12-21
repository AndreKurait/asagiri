use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn is_digit(byte: u8) -> bool {
    b'0' <= byte <= b'9'
}

// Every byte of `s` from `from` up to `end` is an ASCII decimal digit.
spec fn all_digits(s: Seq<u8>, from: int, end: int) -> bool
    decreases end - from,
{
    if end <= from {
        true
    } else {
        all_digits(s, from, end - 1) && is_digit(s[end - 1])
    }
}

// The decimal value of the bytes from `from` up to `end`, without any bound.
spec fn value_of(s: Seq<u8>, from: int, end: int) -> int
    decreases end - from,
{
    if end <= from {
        0
    } else {
        value_of(s, from, end - 1) * 10 + (s[end - 1] as int - b'0' as int)
    }
}

// Where `str::parse::<u32>` starts reading digits: after one leading `+`.
spec fn digits_from(s: Seq<u8>) -> int {
    if s.len() > 0 && s[0] == b'+' { 1 } else { 0 }
}

// What `str::parse::<u32>` accepts: one optional `+`, then at least one
// digit and only digits, of a value that fits a u32.
spec fn parses(s: Seq<u8>) -> bool {
    digits_from(s) < s.len() && all_digits(s, digits_from(s), s.len() as int)
        && value_of(s, digits_from(s), s.len() as int) <= u32::MAX as int
}

spec fn parsed(s: Seq<u8>) -> int {
    value_of(s, digits_from(s), s.len() as int)
}

proof fn digits_prefix(s: Seq<u8>, from: int, at: int, end: int)
    requires from <= at <= end, all_digits(s, from, end),
    ensures all_digits(s, from, at), at < end ==> is_digit(s[at]),
    decreases end - at,
{
    if at < end {
        digits_prefix(s, from, at, end - 1);
        if at < end - 1 {
            digits_prefix(s, from, at + 1, end);
        }
    }
}

proof fn value_grows(s: Seq<u8>, from: int, at: int, end: int)
    requires from <= at <= end, all_digits(s, from, end),
    ensures 0 <= value_of(s, from, at) <= value_of(s, from, end),
    decreases end - from,
{
    if at < end {
        value_grows(s, from, at, end - 1);
        value_grows(s, from, end - 1, end - 1);
    } else if end > from {
        value_grows(s, from, end - 1, end - 1);
    }
}

fn sudo_uid_value(raw: &[u8]) -> (result: Option<u32>)
    ensures
        parses(raw@) && parsed(raw@) != 0 && parsed(raw@) != u32::MAX as int ==> result == Some(parsed(raw@) as u32),
        !parses(raw@) ==> result == None::<u32>,
        parses(raw@) && (parsed(raw@) == 0 || parsed(raw@) == u32::MAX as int) ==> result == None::<u32>,
        match result {
            Some(uid) => uid != 0 && uid != u32::MAX,
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    reveal_with_fuel(all_digits, 12);
    reveal_with_fuel(value_of, 12);
    let empty: [u8; 0] = [];
    let got = sudo_uid_value(&empty);
    assert(got == None::<u32>);
    let plus = [b'+'];
    let got = sudo_uid_value(&plus);
    assert(got == None::<u32>);
    let root = [b'0'];
    let got = sudo_uid_value(&root);
    assert(got == None::<u32>);
    let user = [b'1', b'0', b'0', b'0'];
    let got = sudo_uid_value(&user);
    assert(got == Some(1000u32));
    let signed = [b'+', b'1', b'0', b'0', b'0'];
    let got = sudo_uid_value(&signed);
    assert(got == Some(1000u32));
    let minus = [b'-', b'1'];
    let got = sudo_uid_value(&minus);
    assert(got == None::<u32>);
    let twice = [b'+', b'+', b'1'];
    let got = sudo_uid_value(&twice);
    assert(got == None::<u32>);
    let letters = [b'a', b'b', b'c'];
    let got = sudo_uid_value(&letters);
    assert(got == None::<u32>);
    let below_max = [b'4', b'2', b'9', b'4', b'9', b'6', b'7', b'2', b'9', b'4'];
    let got = sudo_uid_value(&below_max);
    assert(got == Some(4294967294u32));
    let max = [b'4', b'2', b'9', b'4', b'9', b'6', b'7', b'2', b'9', b'5'];
    let got = sudo_uid_value(&max);
    assert(got == None::<u32>);
    let over = [b'4', b'2', b'9', b'4', b'9', b'6', b'7', b'2', b'9', b'6'];
    let got = sudo_uid_value(&over);
    assert(got == None::<u32>);
}

}
