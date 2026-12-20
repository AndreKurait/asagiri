use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn is_digit(byte: u8) -> bool {
    b'0' <= byte <= b'9'
}

// Where the digits start: after one leading '+' that is not the whole input.
spec fn start(bytes: Seq<u8>) -> int {
    if bytes.len() > 1 && bytes[0] == b'+' { 1 } else { 0 }
}

// The decimal value of bytes[from..end]; None for a non-digit or a value
// beyond u64::MAX. Leading zeroes are valid.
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
                if !is_digit(bytes[end - 1]) || next > u64::MAX {
                    None
                } else {
                    Some(next)
                }
            },
        }
    }
}

proof fn rejected_prefix_stays_rejected(bytes: Seq<u8>, from: int, at: int, end: int)
    requires
        from <= at <= end,
        prefix(bytes, from, at) == None::<int>,
    ensures prefix(bytes, from, end) == None::<int>,
    decreases end - at,
{
    if at < end {
        rejected_prefix_stays_rejected(bytes, from, at, end - 1);
    }
}

// Every accepted byte after the start is a digit.
proof fn accepted_digits(bytes: Seq<u8>, from: int, end: int)
    requires
        from <= end,
        prefix(bytes, from, end) is Some,
    ensures forall|i: int| from <= i < end ==> is_digit(#[trigger] bytes[i]),
    decreases end - from,
{
    if from < end {
        accepted_digits(bytes, from, end - 1);
    }
}

fn decimal_u64(bytes: &[u8]) -> (result: Option<u64>)
    ensures
        // What str::parse::<u64> accepts: a nonempty input, an optional '+'
        // before digits, the exact value when it fits.
        match result {
            Some(value) => bytes@.len() > 0
                && prefix(bytes@, start(bytes@), bytes@.len() as int) == Some(value as int),
            None => bytes@.len() == 0 || prefix(bytes@, start(bytes@), bytes@.len() as int) == None::<int>,
        },
        // An accepted number has at least one digit and every byte after the
        // optional '+' is one.
        result is Some ==> start(bytes@) < bytes@.len(),
{
/* EXECUTABLE_BODY */
}

fn main() {
    reveal_with_fuel(prefix, 4);
    let empty: [u8; 0] = [];
    let parsed = decimal_u64(&empty);
    assert(parsed == None::<u64>);
    let plus: [u8; 1] = [b'+'];
    let parsed = decimal_u64(&plus);
    assert(parsed == None::<u64>);
    let minus: [u8; 2] = [b'-', b'0'];
    let parsed = decimal_u64(&minus);
    assert(parsed == None::<u64>);
    let signed: [u8; 2] = [b'+', b'7'];
    let parsed = decimal_u64(&signed);
    assert(parsed == Some(7u64));
    let twice: [u8; 3] = [b'+', b'+', b'7'];
    let parsed = decimal_u64(&twice);
    assert(parsed == None::<u64>);
    let zeros: [u8; 3] = [b'0', b'4', b'2'];
    let parsed = decimal_u64(&zeros);
    assert(parsed == Some(42u64));
    let space: [u8; 2] = [b'1', b' '];
    let parsed = decimal_u64(&space);
    assert(parsed == None::<u64>);
}

}
