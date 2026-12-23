use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The value of the decimal digits s[start..end]; None when one is not a
/// digit or a prefix exceeds u64::MAX (leading zeroes are allowed).
spec fn decimal(s: Seq<u8>, start: int, end: int) -> Option<int>
    decreases end - start,
{
    if end <= start {
        Some(0)
    } else {
        match decimal(s, start, end - 1) {
            None => None,
            Some(previous) => {
                let byte = s[end - 1];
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

/// u64's FromStr skips one leading '+'.
spec fn sign_len(s: Seq<u8>) -> int {
    if s.len() > 0 && s[0] == b'+' { 1 } else { 0 }
}

/// What `str::parse::<u64>` gives for these bytes: an optional '+', then at
/// least one digit, all of them digits, the value at most u64::MAX.
spec fn parsed(s: Seq<u8>) -> Option<int> {
    if sign_len(s) >= s.len() {
        None
    } else {
        decimal(s, sign_len(s), s.len() as int)
    }
}

proof fn rejected_stays_rejected(s: Seq<u8>, start: int, at: int, end: int)
    requires
        start <= at <= end,
        decimal(s, start, at) == None::<int>,
    ensures decimal(s, start, end) == None::<int>,
    decreases end - at,
{
    if at < end {
        rejected_stays_rejected(s, start, at, end - 1);
    }
}

fn link_number(bytes: &[u8]) -> (result: Option<u64>)
    ensures
        match result {
            Some(value) => value > 0 && parsed(bytes@) == Some(value as int),
            None => parsed(bytes@) == None::<int> || parsed(bytes@) == Some(0int),
        },
        result != Some(0u64),
{
/* EXECUTABLE_BODY */
}

// u64::MAX, twenty digits, is the largest number read (one digit per step).
fn largest() {
    let max = [b'1', b'8', b'4', b'4', b'6', b'7', b'4', b'4', b'0', b'7', b'3', b'7', b'0', b'9', b'5', b'5', b'1', b'6', b'1', b'5'];
    proof {
        reveal_with_fuel(decimal, 2);
        assert(decimal(max@, 0, 1) == Some(1int));
        assert(decimal(max@, 0, 2) == Some(18int));
        assert(decimal(max@, 0, 3) == Some(184int));
        assert(decimal(max@, 0, 4) == Some(1844int));
        assert(decimal(max@, 0, 5) == Some(18446int));
        assert(decimal(max@, 0, 6) == Some(184467int));
        assert(decimal(max@, 0, 7) == Some(1844674int));
        assert(decimal(max@, 0, 8) == Some(18446744int));
        assert(decimal(max@, 0, 9) == Some(184467440int));
        assert(decimal(max@, 0, 10) == Some(1844674407int));
        assert(decimal(max@, 0, 11) == Some(18446744073int));
        assert(decimal(max@, 0, 12) == Some(184467440737int));
        assert(decimal(max@, 0, 13) == Some(1844674407370int));
        assert(decimal(max@, 0, 14) == Some(18446744073709int));
        assert(decimal(max@, 0, 15) == Some(184467440737095int));
        assert(decimal(max@, 0, 16) == Some(1844674407370955int));
        assert(decimal(max@, 0, 17) == Some(18446744073709551int));
        assert(decimal(max@, 0, 18) == Some(184467440737095516int));
        assert(decimal(max@, 0, 19) == Some(1844674407370955161int));
        assert(decimal(max@, 0, 20) == Some(18446744073709551615int));
    }
    let parsed = link_number(&max);
    assert(parsed == Some(18446744073709551615u64));
}

// One more is refused.
fn above_largest() {
    let above = [b'1', b'8', b'4', b'4', b'6', b'7', b'4', b'4', b'0', b'7', b'3', b'7', b'0', b'9', b'5', b'5', b'1', b'6', b'1', b'6'];
    proof {
        reveal_with_fuel(decimal, 2);
        assert(decimal(above@, 0, 1) == Some(1int));
        assert(decimal(above@, 0, 2) == Some(18int));
        assert(decimal(above@, 0, 3) == Some(184int));
        assert(decimal(above@, 0, 4) == Some(1844int));
        assert(decimal(above@, 0, 5) == Some(18446int));
        assert(decimal(above@, 0, 6) == Some(184467int));
        assert(decimal(above@, 0, 7) == Some(1844674int));
        assert(decimal(above@, 0, 8) == Some(18446744int));
        assert(decimal(above@, 0, 9) == Some(184467440int));
        assert(decimal(above@, 0, 10) == Some(1844674407int));
        assert(decimal(above@, 0, 11) == Some(18446744073int));
        assert(decimal(above@, 0, 12) == Some(184467440737int));
        assert(decimal(above@, 0, 13) == Some(1844674407370int));
        assert(decimal(above@, 0, 14) == Some(18446744073709int));
        assert(decimal(above@, 0, 15) == Some(184467440737095int));
        assert(decimal(above@, 0, 16) == Some(1844674407370955int));
        assert(decimal(above@, 0, 17) == Some(18446744073709551int));
        assert(decimal(above@, 0, 18) == Some(184467440737095516int));
        assert(decimal(above@, 0, 19) == Some(1844674407370955161int));
        assert(decimal(above@, 0, 20) == None::<int>);
    }
    let parsed = link_number(&above);
    assert(parsed == None::<u64>);
}

fn main() {
    reveal_with_fuel(decimal, 4);
    let one = [b'1'];
    let parsed = link_number(&one);
    assert(parsed == Some(1u64));
    let forty_two = [b'4', b'2'];
    let parsed = link_number(&forty_two);
    assert(parsed == Some(42u64));
    let plus = [b'+', b'5'];
    let parsed = link_number(&plus);
    assert(parsed == Some(5u64));
    let padded = [b'0', b'0', b'7'];
    let parsed = link_number(&padded);
    assert(parsed == Some(7u64));
    let zero = [b'0'];
    let parsed = link_number(&zero);
    assert(parsed == None::<u64>);
    let zeros = [b'+', b'0', b'0'];
    let parsed = link_number(&zeros);
    assert(parsed == None::<u64>);
    let empty: [u8; 0] = [];
    let parsed = link_number(&empty);
    assert(parsed == None::<u64>);
    let sign = [b'+'];
    let parsed = link_number(&sign);
    assert(parsed == None::<u64>);
    let signs = [b'+', b'+', b'1'];
    let parsed = link_number(&signs);
    assert(parsed == None::<u64>);
    let word = [b'o', b'n', b'e'];
    let parsed = link_number(&word);
    assert(parsed == None::<u64>);
    let negative = [b'-', b'1'];
    let parsed = link_number(&negative);
    assert(parsed == None::<u64>);
    let inner = [b'4', b' ', b'2'];
    let parsed = link_number(&inner);
    assert(parsed == None::<u64>);
    largest();
    above_largest();
}

}
