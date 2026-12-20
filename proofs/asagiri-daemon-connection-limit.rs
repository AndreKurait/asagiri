use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn is_digit(byte: u8) -> bool {
    b'0' <= byte <= b'9'
}

// Every one of the first `end` bytes is an ASCII decimal digit.
spec fn all_digits(s: Seq<u8>, end: int) -> bool
    decreases end,
{
    if end <= 0 {
        true
    } else {
        all_digits(s, end - 1) && is_digit(s[end - 1])
    }
}

// The decimal value of the first `end` bytes, without any bound.
spec fn value_of(s: Seq<u8>, end: int) -> int
    decreases end,
{
    if end <= 0 {
        0
    } else {
        value_of(s, end - 1) * 10 + (s[end - 1] as int - b'0' as int)
    }
}

// The limit a set variable names: all digits, value 1 to 4096.
spec fn accepted(s: Seq<u8>) -> bool {
    all_digits(s, s.len() as int) && 1 <= value_of(s, s.len() as int) <= 4096
}

proof fn digits_prefix(s: Seq<u8>, at: int, end: int)
    requires 0 <= at <= end, all_digits(s, end),
    ensures all_digits(s, at), at < end ==> is_digit(s[at]),
    decreases end - at,
{
    if at < end {
        digits_prefix(s, at, end - 1);
        if at < end - 1 {
            digits_prefix(s, at + 1, end);
        }
    }
}

proof fn value_grows(s: Seq<u8>, at: int, end: int)
    requires 0 <= at <= end, all_digits(s, end),
    ensures 0 <= value_of(s, at) <= value_of(s, end),
    decreases end,
{
    if at < end {
        value_grows(s, at, end - 1);
        value_grows(s, end - 1, end - 1);
    } else if end > 0 {
        value_grows(s, end - 1, end - 1);
    }
}

fn connection_limit_value(value: Option<&[u8]>) -> (result: Option<usize>)
    ensures
        value == None::<&[u8]> ==> result == Some(2048usize),
        match value {
            Some(v) => accepted(v@) ==> result == Some(value_of(v@, v@.len() as int) as usize),
            None => true,
        },
        match value {
            Some(v) => !accepted(v@) ==> result == None::<usize>,
            None => true,
        },
        match result {
            Some(n) => 1 <= n <= 4096,
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    reveal_with_fuel(all_digits, 8);
    reveal_with_fuel(value_of, 8);
    let unset = connection_limit_value(None);
    assert(unset == Some(2048usize));
    let empty: [u8; 0] = [];
    let got = connection_limit_value(Some(&empty));
    assert(got == None::<usize>);
    let zero = [b'0'];
    let got = connection_limit_value(Some(&zero));
    assert(got == None::<usize>);
    let one = [b'1'];
    let got = connection_limit_value(Some(&one));
    assert(got == Some(1usize));
    let top = [b'4', b'0', b'9', b'6'];
    let got = connection_limit_value(Some(&top));
    assert(got == Some(4096usize));
    let padded = [b'0', b'0', b'4', b'0', b'9', b'6'];
    let got = connection_limit_value(Some(&padded));
    assert(got == Some(4096usize));
    let over = [b'4', b'0', b'9', b'7'];
    let got = connection_limit_value(Some(&over));
    assert(got == None::<usize>);
    let sign = [b'+', b'1'];
    let got = connection_limit_value(Some(&sign));
    assert(got == None::<usize>);
    let trailing = [b'2', b'5', b'6', b' '];
    let got = connection_limit_value(Some(&trailing));
    assert(got == None::<usize>);
}

}
