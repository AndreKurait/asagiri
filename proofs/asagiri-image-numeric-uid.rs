use vstd::prelude::*;

verus! {

spec fn is_digit(byte: u8) -> bool {
    b'0' <= byte <= b'9'
}

// Every byte before `end` is an ASCII digit.
spec fn all_digits(bytes: Seq<u8>, end: int) -> bool {
    forall|i: int| 0 <= i < end ==> is_digit(#[trigger] bytes[i])
}

// The unbounded decimal value of the first `end` bytes (meaningful when they are digits).
spec fn decimal(bytes: Seq<u8>, end: int) -> int
    decreases end,
{
    if end <= 0 {
        0
    } else {
        decimal(bytes, end - 1) * 10 + (bytes[end - 1] as int - b'0' as int)
    }
}

// Appending digits never makes the value smaller.
proof fn decimal_grows(bytes: Seq<u8>, at: int, end: int)
    requires
        0 <= at <= end <= bytes.len(),
        all_digits(bytes, end),
    ensures decimal(bytes, at) <= decimal(bytes, end),
          decimal(bytes, at) >= 0,
    decreases end - at,
{
    decimal_nonneg(bytes, at);
    if at < end {
        decimal_grows(bytes, at, end - 1);
        decimal_nonneg(bytes, end - 1);
        assert(is_digit(bytes[end - 1]));
    }
}

proof fn decimal_nonneg(bytes: Seq<u8>, end: int)
    requires
        0 <= end <= bytes.len(),
        all_digits(bytes, end),
    ensures decimal(bytes, end) >= 0,
    decreases end,
{
    if end > 0 {
        decimal_nonneg(bytes, end - 1);
        assert(is_digit(bytes[end - 1]));
    }
}

fn numeric_uid(field: &[u8]) -> (result: Option<u32>)
    ensures
        result.is_some() <==> (field@.len() > 0 && all_digits(field@, field@.len() as int)
            && decimal(field@, field@.len() as int) < u32::MAX as int),
        match result {
            Some(uid) => uid as int == decimal(field@, field@.len() as int) && uid < u32::MAX,
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    reveal_with_fuel(decimal, 11);
    let empty: [u8; 0] = [];
    let r = numeric_uid(&empty);
    assert(r == None::<u32>);
    let zero = [b'0'];
    let r = numeric_uid(&zero);
    assert(r == Some(0u32));
    let padded = [b'0', b'0', b'7'];
    let r = numeric_uid(&padded);
    assert(r == Some(7u32));
    let minus = [b'-', b'1'];
    let r = numeric_uid(&minus);
    assert(minus@[0] == b'-');
    assert(r == None::<u32>);
    let plus = [b'+', b'0'];
    let r = numeric_uid(&plus);
    assert(plus@[0] == b'+');
    assert(r == None::<u32>);
    // 4294967294 = u32::MAX - 1: the largest numeric uid.
    let top = [b'4', b'2', b'9', b'4', b'9', b'6', b'7', b'2', b'9', b'4'];
    let r = numeric_uid(&top);
    assert(decimal(top@, 10) == 4294967294);
    assert(r == Some(4294967294u32));
    // 4294967295 = u32::MAX: refused.
    let max = [b'4', b'2', b'9', b'4', b'9', b'6', b'7', b'2', b'9', b'5'];
    let r = numeric_uid(&max);
    assert(decimal(max@, 10) == 4294967295);
    assert(r == None::<u32>);
}

}
