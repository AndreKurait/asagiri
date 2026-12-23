use vstd::prelude::*;

verus! {

/// Where the digits start: after a leading '+' (43), if there is one.
spec fn start(s: Seq<u8>) -> int {
    if s.len() > 0 && s[0] == 43 { 1 } else { 0 }
}

/// The bytes from..to are octal digits ('0' 48 to '7' 55).
spec fn octal_run(s: Seq<u8>, from: int, to: int) -> bool {
    forall|j: int| from <= j < to ==> 48 <= #[trigger] s[j] <= 55
}

/// The octal value of the bytes from..n.
spec fn oct(s: Seq<u8>, from: int, n: int) -> int
    decreases n - from,
{
    if n <= from {
        0
    } else {
        oct(s, from, n - 1) * 8 + (s[n - 1] - 48)
    }
}

/// What from_str_radix(s, 8) gives for a u64.
spec fn radix8(s: Seq<u8>) -> Option<int> {
    if start(s) == s.len() || !octal_run(s, start(s), s.len() as int) || oct(s, start(s), s.len() as int) > u64::MAX {
        None
    } else {
        Some(oct(s, start(s), s.len() as int))
    }
}

proof fn lemma_oct_nonneg(s: Seq<u8>, from: int, n: int)
    requires
        0 <= from <= n <= s.len(),
        octal_run(s, from, n),
    ensures
        0 <= oct(s, from, n),
    decreases n - from,
{
    if n > from {
        lemma_oct_nonneg(s, from, n - 1);
        assert(48 <= s[n - 1] <= 55);
    }
}

/// When every byte to the end is a digit, the value read so far is at most
/// the whole value.
proof fn lemma_oct_grows(s: Seq<u8>, from: int, m: int, n: int)
    requires
        0 <= from <= m <= n <= s.len(),
        octal_run(s, from, n),
    ensures
        0 <= oct(s, from, m) <= oct(s, from, n),
    decreases n - m,
{
    lemma_oct_nonneg(s, from, m);
    if n > m {
        lemma_oct_grows(s, from, m, n - 1);
        lemma_oct_nonneg(s, from, n - 1);
        assert(48 <= s[n - 1] <= 55);
    }
}

/// If the run to `m` is digits and the value at `m` is too large, so is the
/// whole value, or a later byte is no digit.
proof fn lemma_oct_upto(s: Seq<u8>, from: int, m: int)
    requires
        from == start(s),
        0 <= from <= m <= s.len(),
        octal_run(s, from, m),
    ensures
        oct(s, from, m) > u64::MAX ==> radix8(s) is None,
{
    if octal_run(s, from, s.len() as int) {
        lemma_oct_grows(s, from, m, s.len() as int);
    }
}

/* EXECUTABLE_ITEMS */

fn octal_digits(text: &[u8]) -> (result: Option<u64>)
    ensures
        match result {
            Some(v) => radix8(text@) == Some(v as int),
            None => radix8(text@) is None,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_with_fuel(oct, 4);
    }
    // "755" and "+755".
    let plain: [u8; 3] = [55, 53, 53];
    let a = octal_digits(&plain);
    assert(a == Some(493u64));
    let signed: [u8; 4] = [43, 55, 53, 53];
    let b = octal_digits(&signed);
    assert(b == Some(493u64));
    // Nothing, a sign alone, "-7", "8" and " 7" are no number.
    let empty: [u8; 0] = [];
    let c = octal_digits(&empty);
    assert(c is None);
    let sign: [u8; 1] = [43];
    let d = octal_digits(&sign);
    assert(d is None);
    let minus: [u8; 2] = [45, 55];
    let e = octal_digits(&minus);
    assert(e is None);
    let eight: [u8; 1] = [56];
    let f = octal_digits(&eight);
    assert(f is None);
    let space: [u8; 2] = [32, 55];
    let g = octal_digits(&space);
    assert(g is None);
    // "00" is 0.
    let zeros: [u8; 2] = [48, 48];
    let h = octal_digits(&zeros);
    assert(h == Some(0u64));
    // u64::MAX is 1 and 21 sevens; 2 and 21 zeros is one more.
    let max: [u8; 22] = [49, 55, 55, 55, 55, 55, 55, 55, 55, 55, 55, 55, 55, 55, 55, 55, 55, 55, 55, 55, 55, 55];
    proof {
        reveal_with_fuel(oct, 23);
    }
    let top = octal_digits(&max);
    assert(top == Some(u64::MAX));
    let over: [u8; 22] = [50, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48, 48];
    let past = octal_digits(&over);
    assert(past is None);
}

}
