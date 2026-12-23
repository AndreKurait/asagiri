use vstd::prelude::*;

verus! {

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

/// What `str::parse::<u64>` returns for these bytes when they carry no sign;
/// a sign, as every other non-digit, gives None.
spec fn unsigned_parse(bytes: Seq<u8>) -> Option<int> {
    if bytes.len() == 0 {
        None
    } else {
        decimal(bytes, 0, bytes.len() as int)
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

/// A leading `+` (or any other non-digit first byte) makes the whole text
/// unparsable, so the contract above refuses every signed value.
proof fn signed_text_is_refused(bytes: Seq<u8>)
    requires
        bytes.len() > 0,
        !(b'0' <= bytes[0] <= b'9'),
    ensures unsigned_parse(bytes) == None::<int>,
{
    reveal_with_fuel(decimal, 2);
    assert(decimal(bytes, 0, 1) == None::<int>);
    rejected_prefix_stays_rejected(bytes, 0, 1, bytes.len() as int);
}

fn parse_u64(bytes: &[u8]) -> (result: Option<u64>)
    ensures
        match result {
            Some(value) => unsigned_parse(bytes@) == Some(value as int),
            None => unsigned_parse(bytes@) == None::<int>,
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
    assert(parsed == None::<u64>);
    let seven = [b'7'];
    let parsed = parse_u64(&seven);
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
    max_witnesses();
}

// The largest value, and one more: the overflow edge.
fn max_witnesses() {
    reveal_with_fuel(decimal, 21);
    let largest = [b'1', b'8', b'4', b'4', b'6', b'7', b'4', b'4', b'0', b'7', b'3', b'7', b'0', b'9', b'5', b'5', b'1', b'6', b'1', b'5'];
    let parsed = parse_u64(&largest);
    assert(parsed == Some(u64::MAX));
    let past = [b'1', b'8', b'4', b'4', b'6', b'7', b'4', b'4', b'0', b'7', b'3', b'7', b'0', b'9', b'5', b'5', b'1', b'6', b'1', b'6'];
    let parsed = parse_u64(&past);
    assert(parsed == None::<u64>);
}

}
