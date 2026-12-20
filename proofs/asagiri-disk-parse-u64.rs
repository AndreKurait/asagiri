use vstd::prelude::*;

verus! {

/// Where the digits start: after one leading `+`, if there is one.
spec fn digits_start(bytes: Seq<u8>) -> int {
    if bytes.len() > 0 && bytes[0] == b'+' { 1 } else { 0 }
}

/// The decimal value of `bytes[from..end]`; None when one of those bytes is
/// not an ASCII digit or some prefix of them exceeds u64::MAX.
spec fn decimal(bytes: Seq<u8>, from: int, end: int) -> Option<int>
    decreases end - from,
{
    if end <= from {
        Some(0)
    } else {
        match decimal(bytes, from, end - 1) {
            None => None,
            Some(previous) => {
                let byte = bytes[end - 1];
                let next = previous * 10 + (byte as int - b'0' as int);
                if !(b'0' <= byte <= b'9') || next > u64::MAX {
                    None
                } else {
                    Some(next)
                }
            },
        }
    }
}

/// What `str::parse::<u64>` returns for these bytes.
spec fn std_parse(bytes: Seq<u8>) -> Option<int> {
    let from = digits_start(bytes);
    if from >= bytes.len() {
        None
    } else {
        decimal(bytes, from, bytes.len() as int)
    }
}

proof fn rejected_prefix_stays_rejected(bytes: Seq<u8>, from: int, at: int, end: int)
    requires
        from <= at <= end,
        decimal(bytes, from, at) == None::<int>,
    ensures decimal(bytes, from, end) == None::<int>,
    decreases end - at,
{
    if at < end {
        rejected_prefix_stays_rejected(bytes, from, at, end - 1);
    }
}

fn parse_u64(bytes: &[u8]) -> (result: Option<u64>)
    ensures
        match result {
            Some(value) => std_parse(bytes@) == Some(value as int),
            None => std_parse(bytes@) == None::<int>,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    reveal_with_fuel(decimal, 4);
    let empty: [u8; 0] = [];
    let parsed = parse_u64(&empty);
    assert(parsed == None::<u64>);
    let plus = [b'+'];
    let parsed = parse_u64(&plus);
    assert(parsed == None::<u64>);
    let signed = [b'+', b'7'];
    let parsed = parse_u64(&signed);
    assert(parsed == Some(7u64));
    let twice = [b'+', b'+', b'7'];
    let parsed = parse_u64(&twice);
    assert(parsed == None::<u64>);
    let negative = [b'-', b'7'];
    let parsed = parse_u64(&negative);
    assert(parsed == None::<u64>);
    let padded = [b'0', b'6', b'4'];
    let parsed = parse_u64(&padded);
    assert(parsed == Some(64u64));
    let suffix = [b'6', b'4', b'G'];
    let parsed = parse_u64(&suffix);
    assert(parsed == None::<u64>);
}

}
