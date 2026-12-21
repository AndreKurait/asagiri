use vstd::prelude::*;

verus! {

/// The first index in from..to where `s` holds `b`, or `to` when none does.
spec fn find(s: Seq<u8>, b: u8, from: int, to: int) -> int
    decreases to - from,
{
    if from >= to {
        to
    } else if s[from] == b {
        from
    } else {
        find(s, b, from + 1, to)
    }
}

/// The decimal value of the first `n` bytes of `s` (digits '0' 48 to '9' 57).
spec fn dec(s: Seq<u8>, n: int) -> int
    decreases n,
{
    if n <= 0 {
        0
    } else {
        dec(s, n - 1) * 10 + (s[n - 1] - 48)
    }
}

spec fn all_digits(s: Seq<u8>, n: int) -> bool {
    forall|j: int| 0 <= j < n ==> 48 <= #[trigger] s[j] <= 57
}

spec fn no_byte(s: Seq<u8>, b: u8, from: int, to: int) -> bool {
    forall|j: int| from <= j < to ==> #[trigger] s[j] != b
}

/// The record at the start of `rest` (' ' is 32, '=' 61, '\n' 10), as
/// (key start, '=' index, len), or None when it is malformed.
spec fn record(rest: Seq<u8>) -> Option<(int, int, int)> {
    let sp = find(rest, 32, 0, rest.len() as int);
    if sp == rest.len() || sp == 0 || sp > 20 || !all_digits(rest, sp) || dec(rest, sp) > usize::MAX {
        None
    } else {
        let len = dec(rest, sp);
        if len <= sp + 2 || len > rest.len() || rest[len - 1] != 10 {
            None
        } else {
            let eq = find(rest, 61, sp + 1, len - 1);
            if eq == len - 1 || eq == sp + 1 || !no_byte(rest, 10, sp + 1, eq) {
                None
            } else {
                Some((sp + 1, eq, len))
            }
        }
    }
}

proof fn lemma_find(s: Seq<u8>, b: u8, from: int, to: int)
    requires
        0 <= from <= to <= s.len(),
    ensures
        from <= find(s, b, from, to) <= to,
        find(s, b, from, to) < to ==> s[find(s, b, from, to)] == b,
        forall|j: int| from <= j < find(s, b, from, to) ==> s[j] != b,
    decreases to - from,
{
    if from < to && s[from] != b {
        lemma_find(s, b, from + 1, to);
    }
}

/// A run of digits is worth nothing negative.
proof fn lemma_dec_nonneg(s: Seq<u8>, n: int)
    requires
        0 <= n <= s.len(),
        all_digits(s, n),
    ensures
        0 <= dec(s, n),
    decreases n,
{
    if n > 0 {
        lemma_dec_nonneg(s, n - 1);
        assert(48 <= s[n - 1] <= 57);
    }
}

/// A longer run of digits is worth at least as much.
proof fn lemma_dec_grows(s: Seq<u8>, m: int, n: int)
    requires
        0 <= m <= n <= s.len(),
        all_digits(s, n),
    ensures
        0 <= dec(s, m) <= dec(s, n),
    decreases n - m,
{
    lemma_dec_nonneg(s, m);
    if n > m {
        lemma_dec_grows(s, m, n - 1);
        lemma_dec_nonneg(s, n - 1);
        assert(48 <= s[n - 1] <= 57);
    }
}

/* EXECUTABLE_ITEMS */

fn pax_record_bounds(rest: &[u8]) -> (result: Option<(usize, usize, usize)>)
    ensures
        match result {
            Some((key, eq, len)) => record(rest@) == Some((key as int, eq as int, len as int)),
            None => record(rest@) is None,
        },
        match result {
            Some((key, eq, len)) => {
                &&& 2 <= key <= 21
                &&& rest@[key - 1] == 32u8
                &&& key < eq
                &&& eq + 1 < len <= rest@.len()
                &&& rest@[eq as int] == 61u8
                &&& rest@[len - 1] == 10u8
                &&& no_byte(rest@, 10, key as int, eq as int)
                &&& no_byte(rest@, 61, key as int, eq as int)
            },
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_with_fuel(find, 8);
        reveal_with_fuel(dec, 4);
    }
    // "6 k=v\n": key k, value v, nothing after it.
    let one: [u8; 6] = [54, 32, 107, 61, 118, 10];
    let r1 = pax_record_bounds(&one);
    assert(r1 == Some((2usize, 3usize, 6usize)));
    // "5 a=\nXY": an empty value, and the next record's bytes after it.
    let two: [u8; 7] = [53, 32, 97, 61, 10, 88, 89];
    let r2 = pax_record_bounds(&two);
    assert(r2 == Some((2usize, 3usize, 5usize)));
    // "4 =\n": an empty key.
    let empty_key: [u8; 4] = [52, 32, 61, 10];
    let r3 = pax_record_bounds(&empty_key);
    assert(r3 is None);
    // "3 a\n": too short for a key, '=' and newline.
    let short: [u8; 4] = [51, 32, 97, 10];
    let r4 = pax_record_bounds(&short);
    assert(r4 is None);
    // "7 k=v\n": longer than the bytes there are.
    let long: [u8; 6] = [55, 32, 107, 61, 118, 10];
    let r5 = pax_record_bounds(&long);
    assert(r5 is None);
    // "6 k=vX": no newline where the record ends.
    let open: [u8; 6] = [54, 32, 107, 61, 118, 88];
    let r6 = pax_record_bounds(&open);
    assert(r6 is None);
    // "6 \n=v\n": a newline in the key.
    let nl: [u8; 6] = [54, 32, 10, 61, 118, 10];
    let r7 = pax_record_bounds(&nl);
    assert(r7 is None);
    // "+6 k=v\n": a sign is no digit.
    let sign: [u8; 7] = [43, 54, 32, 107, 61, 118, 10];
    let r8 = pax_record_bounds(&sign);
    assert(r8 is None);
    // "06 k=v\n" with a leading zero is 6, which is too short for "06 " and the rest.
    let empty: [u8; 0] = [];
    let r9 = pax_record_bounds(&empty);
    assert(r9 is None);
    // " 6 k=v\n": no digits before the space.
    let nodigits: [u8; 7] = [32, 54, 32, 107, 61, 118, 10];
    let r10 = pax_record_bounds(&nodigits);
    assert(r10 is None);
}

}
