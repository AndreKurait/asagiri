use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS:compare */

/* EXECUTABLE_ITEMS:range */

spec fn utf8(s: &str) -> Seq<u8> {
    vstd::utf8::encode_utf8(s@)
}

/// The first `.` at or after `p`, or the end of `s`.
spec fn dot(s: Seq<u8>, p: int) -> int
    decreases s.len() - p,
{
    if p >= s.len() { s.len() as int } else if s[p] == 0x2eu8 { p } else { dot(s, p + 1) }
}

spec fn is_digit(b: u8) -> bool {
    0x30u8 <= b && b <= 0x39u8
}

/// The exact value of the ASCII digits `s[from..to]`; None when one is not a digit.
spec fn digits(s: Seq<u8>, from: int, to: int) -> Option<int>
    decreases to - from,
{
    if to <= from {
        Some(0)
    } else {
        match digits(s, from, to - 1) {
            None => None,
            Some(v) => if is_digit(s[to - 1]) { Some(v * 10 + (s[to - 1] - 0x30u8)) } else { None },
        }
    }
}

/// `s[from..to]` as `parse::<u64>().unwrap_or(u64::MAX)` reads it, and 0
/// when it is empty: an optional `+`, then one or more digits whose value
/// fits u64.
spec fn number(s: Seq<u8>, from: int, to: int) -> int {
    if to <= from {
        0
    } else {
        let k = if s[from] == 0x2bu8 { from + 1 } else { from };
        if k == to {
            u64::MAX as int
        } else {
            match digits(s, k, to) {
                Some(v) => if v <= u64::MAX { v } else { u64::MAX as int },
                None => u64::MAX as int,
            }
        }
    }
}

/// Where the `n`th number (from 0) between the dots of `s` starts; None when
/// `s` has fewer than n + 1 of them (`str::split('.')` gives one more number
/// than there are dots).
spec fn piece_start(s: Seq<u8>, n: nat) -> Option<int>
    decreases n,
{
    if n == 0 {
        Some(0)
    } else {
        match piece_start(s, (n - 1) as nat) {
            None => None,
            Some(p) => if dot(s, p) < s.len() { Some(dot(s, p) + 1) } else { None },
        }
    }
}

/// The `n`th number of `s`, 0 when there is none.
spec fn piece(s: Seq<u8>, n: nat) -> int {
    match piece_start(s, n) {
        None => 0,
        Some(p) => number(s, p, dot(s, p)),
    }
}

spec fn order(x: int, y: int) -> std::cmp::Ordering {
    if x < y { std::cmp::Ordering::Less } else if x > y { std::cmp::Ordering::Greater } else { std::cmp::Ordering::Equal }
}

/// The order of `a` and `b` from their `n`th numbers on: the first pair
/// that differs decides, and when both have run out they are equal. (No
/// version has more numbers than bytes plus one, so the bound on `n` only
/// makes the recursion finite.)
spec fn order_from(a: Seq<u8>, b: Seq<u8>, n: nat) -> std::cmp::Ordering
    decreases a.len() + b.len() + 2 - n,
{
    if n >= a.len() + b.len() + 2 || (piece_start(a, n) is None && piece_start(b, n) is None) {
        std::cmp::Ordering::Equal
    } else if piece(a, n) != piece(b, n) {
        order(piece(a, n), piece(b, n))
    } else {
        order_from(a, b, n + 1)
    }
}

spec fn reverse(o: std::cmp::Ordering) -> std::cmp::Ordering {
    match o {
        std::cmp::Ordering::Less => std::cmp::Ordering::Greater,
        std::cmp::Ordering::Greater => std::cmp::Ordering::Less,
        std::cmp::Ordering::Equal => std::cmp::Ordering::Equal,
    }
}

proof fn dot_bounds(s: Seq<u8>, p: int)
    requires 0 <= p <= s.len(),
    ensures p <= dot(s, p) <= s.len(),
    decreases s.len() - p,
{
    if p < s.len() && s[p] != 0x2eu8 {
        dot_bounds(s, p + 1);
    }
}

/// A number that starts, starts at or after its index and inside `s`.
proof fn piece_start_bounds(s: Seq<u8>, n: nat)
    ensures piece_start(s, n) matches Some(p) ==> n <= p <= s.len(),
    decreases n,
{
    if n > 0 {
        piece_start_bounds(s, (n - 1) as nat);
        if let Some(p) = piece_start(s, (n - 1) as nat) {
            dot_bounds(s, p);
        }
    }
}

proof fn digits_stay_rejected(s: Seq<u8>, from: int, at: int, to: int)
    requires from <= at <= to, digits(s, from, at) is None,
    ensures digits(s, from, to) is None,
    decreases to - at,
{
    if at < to {
        digits_stay_rejected(s, from, at, to - 1);
    }
}

/// Swapping the versions reverses their order.
proof fn order_from_reverses(a: Seq<u8>, b: Seq<u8>, n: nat)
    ensures order_from(b, a, n) == reverse(order_from(a, b, n)),
    decreases a.len() + b.len() + 2 - n,
{
    if !(n >= a.len() + b.len() + 2 || (piece_start(a, n) is None && piece_start(b, n) is None)) && piece(a, n) == piece(b, n) {
        order_from_reverses(a, b, n + 1);
    }
}

/// A version is equal to itself.
proof fn order_from_reflexive(a: Seq<u8>, n: nat)
    ensures order_from(a, a, n) == std::cmp::Ordering::Equal,
    decreases a.len() + a.len() + 2 - n,
{
    if !(n >= a.len() + a.len() + 2 || piece_start(a, n) is None) {
        order_from_reflexive(a, n + 1);
    }
}

#[verifier::loop_isolation(false)]
#[verifier::spinoff_prover]
fn compare_versions(a: &str, b: &str) -> (result: std::cmp::Ordering)
    ensures
        result == order_from(utf8(a), utf8(b), 0),
        result == reverse(order_from(utf8(b), utf8(a), 0)),
        utf8(a) == utf8(b) ==> result == std::cmp::Ordering::Equal,
{
/* EXECUTABLE_BODY:compare */
}

/// `1.47` against `1.47`.
proof fn witness_0()
    ensures order_from(utf8("1.47"), utf8("1.47"), 0) == std::cmp::Ordering::Equal,
{
    reveal_strlit("1.47");
    vstd::utf8::is_ascii_chars_encode_utf8("1.47"@);
    assert(utf8("1.47") =~= seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8]);
    assert(order_from(seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8], seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8], 0) == std::cmp::Ordering::Equal) by (compute_only);
}

/// `1.47.0` against `1.47`.
proof fn witness_1()
    ensures order_from(utf8("1.47.0"), utf8("1.47"), 0) == std::cmp::Ordering::Equal,
{
    reveal_strlit("1.47.0");
    vstd::utf8::is_ascii_chars_encode_utf8("1.47.0"@);
    assert(utf8("1.47.0") =~= seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8, 0x2eu8, 0x30u8]);
    reveal_strlit("1.47");
    vstd::utf8::is_ascii_chars_encode_utf8("1.47"@);
    assert(utf8("1.47") =~= seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8]);
    assert(order_from(seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8, 0x2eu8, 0x30u8], seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8], 0) == std::cmp::Ordering::Equal) by (compute_only);
}

/// `1.047` against `1.47`.
proof fn witness_2()
    ensures order_from(utf8("1.047"), utf8("1.47"), 0) == std::cmp::Ordering::Equal,
{
    reveal_strlit("1.047");
    vstd::utf8::is_ascii_chars_encode_utf8("1.047"@);
    assert(utf8("1.047") =~= seq![0x31u8, 0x2eu8, 0x30u8, 0x34u8, 0x37u8]);
    reveal_strlit("1.47");
    vstd::utf8::is_ascii_chars_encode_utf8("1.47"@);
    assert(utf8("1.47") =~= seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8]);
    assert(order_from(seq![0x31u8, 0x2eu8, 0x30u8, 0x34u8, 0x37u8], seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8], 0) == std::cmp::Ordering::Equal) by (compute_only);
}

/// `01.47` against `1.47`.
proof fn witness_3()
    ensures order_from(utf8("01.47"), utf8("1.47"), 0) == std::cmp::Ordering::Equal,
{
    reveal_strlit("01.47");
    vstd::utf8::is_ascii_chars_encode_utf8("01.47"@);
    assert(utf8("01.47") =~= seq![0x30u8, 0x31u8, 0x2eu8, 0x34u8, 0x37u8]);
    reveal_strlit("1.47");
    vstd::utf8::is_ascii_chars_encode_utf8("1.47"@);
    assert(utf8("1.47") =~= seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8]);
    assert(order_from(seq![0x30u8, 0x31u8, 0x2eu8, 0x34u8, 0x37u8], seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8], 0) == std::cmp::Ordering::Equal) by (compute_only);
}

/// `1.47.1` against `1.47`.
proof fn witness_4()
    ensures order_from(utf8("1.47.1"), utf8("1.47"), 0) == std::cmp::Ordering::Greater,
{
    reveal_strlit("1.47.1");
    vstd::utf8::is_ascii_chars_encode_utf8("1.47.1"@);
    assert(utf8("1.47.1") =~= seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8, 0x2eu8, 0x31u8]);
    reveal_strlit("1.47");
    vstd::utf8::is_ascii_chars_encode_utf8("1.47"@);
    assert(utf8("1.47") =~= seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8]);
    assert(order_from(seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8, 0x2eu8, 0x31u8], seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8], 0) == std::cmp::Ordering::Greater) by (compute_only);
}

/// `1.100` against `1.47`.
proof fn witness_5()
    ensures order_from(utf8("1.100"), utf8("1.47"), 0) == std::cmp::Ordering::Greater,
{
    reveal_strlit("1.100");
    vstd::utf8::is_ascii_chars_encode_utf8("1.100"@);
    assert(utf8("1.100") =~= seq![0x31u8, 0x2eu8, 0x31u8, 0x30u8, 0x30u8]);
    reveal_strlit("1.47");
    vstd::utf8::is_ascii_chars_encode_utf8("1.47"@);
    assert(utf8("1.47") =~= seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8]);
    assert(order_from(seq![0x31u8, 0x2eu8, 0x31u8, 0x30u8, 0x30u8], seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8], 0) == std::cmp::Ordering::Greater) by (compute_only);
}

/// `2` against `1.47`.
proof fn witness_6()
    ensures order_from(utf8("2"), utf8("1.47"), 0) == std::cmp::Ordering::Greater,
{
    reveal_strlit("2");
    vstd::utf8::is_ascii_chars_encode_utf8("2"@);
    assert(utf8("2") =~= seq![0x32u8]);
    reveal_strlit("1.47");
    vstd::utf8::is_ascii_chars_encode_utf8("1.47"@);
    assert(utf8("1.47") =~= seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8]);
    assert(order_from(seq![0x32u8], seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8], 0) == std::cmp::Ordering::Greater) by (compute_only);
}

/// `1.99999999999999999999` against `1.47`.
proof fn witness_7()
    ensures order_from(utf8("1.99999999999999999999"), utf8("1.47"), 0) == std::cmp::Ordering::Greater,
{
    reveal_strlit("1.99999999999999999999");
    vstd::utf8::is_ascii_chars_encode_utf8("1.99999999999999999999"@);
    assert(utf8("1.99999999999999999999") =~= seq![0x31u8, 0x2eu8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8]);
    reveal_strlit("1.47");
    vstd::utf8::is_ascii_chars_encode_utf8("1.47"@);
    assert(utf8("1.47") =~= seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8]);
    assert(order_from(seq![0x31u8, 0x2eu8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8], seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8], 0) == std::cmp::Ordering::Greater) by (compute_only);
}

/// `99999999999999999999.1` against `1.47`.
proof fn witness_8()
    ensures order_from(utf8("99999999999999999999.1"), utf8("1.47"), 0) == std::cmp::Ordering::Greater,
{
    reveal_strlit("99999999999999999999.1");
    vstd::utf8::is_ascii_chars_encode_utf8("99999999999999999999.1"@);
    assert(utf8("99999999999999999999.1") =~= seq![0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x2eu8, 0x31u8]);
    reveal_strlit("1.47");
    vstd::utf8::is_ascii_chars_encode_utf8("1.47"@);
    assert(utf8("1.47") =~= seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8]);
    assert(order_from(seq![0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x2eu8, 0x31u8], seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8], 0) == std::cmp::Ordering::Greater) by (compute_only);
}

/// `1.9` against `1.24`.
proof fn witness_9()
    ensures order_from(utf8("1.9"), utf8("1.24"), 0) == std::cmp::Ordering::Less,
{
    reveal_strlit("1.9");
    vstd::utf8::is_ascii_chars_encode_utf8("1.9"@);
    assert(utf8("1.9") =~= seq![0x31u8, 0x2eu8, 0x39u8]);
    reveal_strlit("1.24");
    vstd::utf8::is_ascii_chars_encode_utf8("1.24"@);
    assert(utf8("1.24") =~= seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8]);
    assert(order_from(seq![0x31u8, 0x2eu8, 0x39u8], seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8], 0) == std::cmp::Ordering::Less) by (compute_only);
}

/// `1` against `1.24`.
proof fn witness_10()
    ensures order_from(utf8("1"), utf8("1.24"), 0) == std::cmp::Ordering::Less,
{
    reveal_strlit("1");
    vstd::utf8::is_ascii_chars_encode_utf8("1"@);
    assert(utf8("1") =~= seq![0x31u8]);
    reveal_strlit("1.24");
    vstd::utf8::is_ascii_chars_encode_utf8("1.24"@);
    assert(utf8("1.24") =~= seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8]);
    assert(order_from(seq![0x31u8], seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8], 0) == std::cmp::Ordering::Less) by (compute_only);
}

/// `1.` against `1.24`.
proof fn witness_11()
    ensures order_from(utf8("1."), utf8("1.24"), 0) == std::cmp::Ordering::Less,
{
    reveal_strlit("1.");
    vstd::utf8::is_ascii_chars_encode_utf8("1."@);
    assert(utf8("1.") =~= seq![0x31u8, 0x2eu8]);
    reveal_strlit("1.24");
    vstd::utf8::is_ascii_chars_encode_utf8("1.24"@);
    assert(utf8("1.24") =~= seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8]);
    assert(order_from(seq![0x31u8, 0x2eu8], seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8], 0) == std::cmp::Ordering::Less) by (compute_only);
}

/// `.47` against `1.24`.
proof fn witness_12()
    ensures order_from(utf8(".47"), utf8("1.24"), 0) == std::cmp::Ordering::Less,
{
    reveal_strlit(".47");
    vstd::utf8::is_ascii_chars_encode_utf8(".47"@);
    assert(utf8(".47") =~= seq![0x2eu8, 0x34u8, 0x37u8]);
    reveal_strlit("1.24");
    vstd::utf8::is_ascii_chars_encode_utf8("1.24"@);
    assert(utf8("1.24") =~= seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8]);
    assert(order_from(seq![0x2eu8, 0x34u8, 0x37u8], seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8], 0) == std::cmp::Ordering::Less) by (compute_only);
}

/// `.` against `1.24`.
proof fn witness_13()
    ensures order_from(utf8("."), utf8("1.24"), 0) == std::cmp::Ordering::Less,
{
    reveal_strlit(".");
    vstd::utf8::is_ascii_chars_encode_utf8("."@);
    assert(utf8(".") =~= seq![0x2eu8]);
    reveal_strlit("1.24");
    vstd::utf8::is_ascii_chars_encode_utf8("1.24"@);
    assert(utf8("1.24") =~= seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8]);
    assert(order_from(seq![0x2eu8], seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8], 0) == std::cmp::Ordering::Less) by (compute_only);
}

/// `1..47` against `1.24`.
proof fn witness_14()
    ensures order_from(utf8("1..47"), utf8("1.24"), 0) == std::cmp::Ordering::Less,
{
    reveal_strlit("1..47");
    vstd::utf8::is_ascii_chars_encode_utf8("1..47"@);
    assert(utf8("1..47") =~= seq![0x31u8, 0x2eu8, 0x2eu8, 0x34u8, 0x37u8]);
    reveal_strlit("1.24");
    vstd::utf8::is_ascii_chars_encode_utf8("1.24"@);
    assert(utf8("1.24") =~= seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8]);
    assert(order_from(seq![0x31u8, 0x2eu8, 0x2eu8, 0x34u8, 0x37u8], seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8], 0) == std::cmp::Ordering::Less) by (compute_only);
}

/// `+5` against `5`.
proof fn witness_15()
    ensures order_from(utf8("+5"), utf8("5"), 0) == std::cmp::Ordering::Equal,
{
    reveal_strlit("+5");
    vstd::utf8::is_ascii_chars_encode_utf8("+5"@);
    assert(utf8("+5") =~= seq![0x2bu8, 0x35u8]);
    reveal_strlit("5");
    vstd::utf8::is_ascii_chars_encode_utf8("5"@);
    assert(utf8("5") =~= seq![0x35u8]);
    assert(order_from(seq![0x2bu8, 0x35u8], seq![0x35u8], 0) == std::cmp::Ordering::Equal) by (compute_only);
}

/// `+` against `18446744073709551615`.
proof fn witness_16()
    ensures order_from(utf8("+"), utf8("18446744073709551615"), 0) == std::cmp::Ordering::Equal,
{
    reveal_strlit("+");
    vstd::utf8::is_ascii_chars_encode_utf8("+"@);
    assert(utf8("+") =~= seq![0x2bu8]);
    reveal_strlit("18446744073709551615");
    vstd::utf8::is_ascii_chars_encode_utf8("18446744073709551615"@);
    assert(utf8("18446744073709551615") =~= seq![0x31u8, 0x38u8, 0x34u8, 0x34u8, 0x36u8, 0x37u8, 0x34u8, 0x34u8, 0x30u8, 0x37u8, 0x33u8, 0x37u8, 0x30u8, 0x39u8, 0x35u8, 0x35u8, 0x31u8, 0x36u8, 0x31u8, 0x35u8]);
    assert(order_from(seq![0x2bu8], seq![0x31u8, 0x38u8, 0x34u8, 0x34u8, 0x36u8, 0x37u8, 0x34u8, 0x34u8, 0x30u8, 0x37u8, 0x33u8, 0x37u8, 0x30u8, 0x39u8, 0x35u8, 0x35u8, 0x31u8, 0x36u8, 0x31u8, 0x35u8], 0) == std::cmp::Ordering::Equal) by (compute_only);
}

/// `1.x` against `1.18446744073709551615`.
proof fn witness_17()
    ensures order_from(utf8("1.x"), utf8("1.18446744073709551615"), 0) == std::cmp::Ordering::Equal,
{
    reveal_strlit("1.x");
    vstd::utf8::is_ascii_chars_encode_utf8("1.x"@);
    assert(utf8("1.x") =~= seq![0x31u8, 0x2eu8, 0x78u8]);
    reveal_strlit("1.18446744073709551615");
    vstd::utf8::is_ascii_chars_encode_utf8("1.18446744073709551615"@);
    assert(utf8("1.18446744073709551615") =~= seq![0x31u8, 0x2eu8, 0x31u8, 0x38u8, 0x34u8, 0x34u8, 0x36u8, 0x37u8, 0x34u8, 0x34u8, 0x30u8, 0x37u8, 0x33u8, 0x37u8, 0x30u8, 0x39u8, 0x35u8, 0x35u8, 0x31u8, 0x36u8, 0x31u8, 0x35u8]);
    assert(order_from(seq![0x31u8, 0x2eu8, 0x78u8], seq![0x31u8, 0x2eu8, 0x31u8, 0x38u8, 0x34u8, 0x34u8, 0x36u8, 0x37u8, 0x34u8, 0x34u8, 0x30u8, 0x37u8, 0x33u8, 0x37u8, 0x30u8, 0x39u8, 0x35u8, 0x35u8, 0x31u8, 0x36u8, 0x31u8, 0x35u8], 0) == std::cmp::Ordering::Equal) by (compute_only);
}

/// `18446744073709551615` against `18446744073709551616`.
proof fn witness_18()
    ensures order_from(utf8("18446744073709551615"), utf8("18446744073709551616"), 0) == std::cmp::Ordering::Equal,
{
    reveal_strlit("18446744073709551615");
    vstd::utf8::is_ascii_chars_encode_utf8("18446744073709551615"@);
    assert(utf8("18446744073709551615") =~= seq![0x31u8, 0x38u8, 0x34u8, 0x34u8, 0x36u8, 0x37u8, 0x34u8, 0x34u8, 0x30u8, 0x37u8, 0x33u8, 0x37u8, 0x30u8, 0x39u8, 0x35u8, 0x35u8, 0x31u8, 0x36u8, 0x31u8, 0x35u8]);
    reveal_strlit("18446744073709551616");
    vstd::utf8::is_ascii_chars_encode_utf8("18446744073709551616"@);
    assert(utf8("18446744073709551616") =~= seq![0x31u8, 0x38u8, 0x34u8, 0x34u8, 0x36u8, 0x37u8, 0x34u8, 0x34u8, 0x30u8, 0x37u8, 0x33u8, 0x37u8, 0x30u8, 0x39u8, 0x35u8, 0x35u8, 0x31u8, 0x36u8, 0x31u8, 0x36u8]);
    assert(order_from(seq![0x31u8, 0x38u8, 0x34u8, 0x34u8, 0x36u8, 0x37u8, 0x34u8, 0x34u8, 0x30u8, 0x37u8, 0x33u8, 0x37u8, 0x30u8, 0x39u8, 0x35u8, 0x35u8, 0x31u8, 0x36u8, 0x31u8, 0x35u8], seq![0x31u8, 0x38u8, 0x34u8, 0x34u8, 0x36u8, 0x37u8, 0x34u8, 0x34u8, 0x30u8, 0x37u8, 0x33u8, 0x37u8, 0x30u8, 0x39u8, 0x35u8, 0x35u8, 0x31u8, 0x36u8, 0x31u8, 0x36u8], 0) == std::cmp::Ordering::Equal) by (compute_only);
}

/// `18446744073709551614` against `18446744073709551615`.
proof fn witness_19()
    ensures order_from(utf8("18446744073709551614"), utf8("18446744073709551615"), 0) == std::cmp::Ordering::Less,
{
    reveal_strlit("18446744073709551614");
    vstd::utf8::is_ascii_chars_encode_utf8("18446744073709551614"@);
    assert(utf8("18446744073709551614") =~= seq![0x31u8, 0x38u8, 0x34u8, 0x34u8, 0x36u8, 0x37u8, 0x34u8, 0x34u8, 0x30u8, 0x37u8, 0x33u8, 0x37u8, 0x30u8, 0x39u8, 0x35u8, 0x35u8, 0x31u8, 0x36u8, 0x31u8, 0x34u8]);
    reveal_strlit("18446744073709551615");
    vstd::utf8::is_ascii_chars_encode_utf8("18446744073709551615"@);
    assert(utf8("18446744073709551615") =~= seq![0x31u8, 0x38u8, 0x34u8, 0x34u8, 0x36u8, 0x37u8, 0x34u8, 0x34u8, 0x30u8, 0x37u8, 0x33u8, 0x37u8, 0x30u8, 0x39u8, 0x35u8, 0x35u8, 0x31u8, 0x36u8, 0x31u8, 0x35u8]);
    assert(order_from(seq![0x31u8, 0x38u8, 0x34u8, 0x34u8, 0x36u8, 0x37u8, 0x34u8, 0x34u8, 0x30u8, 0x37u8, 0x33u8, 0x37u8, 0x30u8, 0x39u8, 0x35u8, 0x35u8, 0x31u8, 0x36u8, 0x31u8, 0x34u8], seq![0x31u8, 0x38u8, 0x34u8, 0x34u8, 0x36u8, 0x37u8, 0x34u8, 0x34u8, 0x30u8, 0x37u8, 0x33u8, 0x37u8, 0x30u8, 0x39u8, 0x35u8, 0x35u8, 0x31u8, 0x36u8, 0x31u8, 0x35u8], 0) == std::cmp::Ordering::Less) by (compute_only);
}

/// `` against `0`.
proof fn witness_20()
    ensures order_from(utf8(""), utf8("0"), 0) == std::cmp::Ordering::Equal,
{
    reveal_strlit("");
    vstd::utf8::is_ascii_chars_encode_utf8(""@);
    assert(utf8("") =~= Seq::<u8>::empty());
    reveal_strlit("0");
    vstd::utf8::is_ascii_chars_encode_utf8("0"@);
    assert(utf8("0") =~= seq![0x30u8]);
    assert(order_from(Seq::<u8>::empty(), seq![0x30u8], 0) == std::cmp::Ordering::Equal) by (compute_only);
}

/// Where a version falls between `min` and `max`, both included, for every
/// version, given a `compare` that is `compare_versions`.
fn version_range(version: &str, min: &str, max: &str, compare: impl Fn(&str, &str) -> std::cmp::Ordering) -> (result: VersionRange)
    requires
        forall|x: &str, y: &str| compare.requires((x, y)),
        forall|x: &str, y: &str, r: std::cmp::Ordering| #[trigger] compare.ensures((x, y), r) ==> r == order_from(utf8(x), utf8(y), 0),
    ensures
        order_from(utf8(version), utf8(min), 0) == std::cmp::Ordering::Less ==> result == VersionRange::TooOld,
        order_from(utf8(version), utf8(min), 0) != std::cmp::Ordering::Less
            && order_from(utf8(version), utf8(max), 0) == std::cmp::Ordering::Greater ==> result == VersionRange::TooNew,
        order_from(utf8(version), utf8(min), 0) != std::cmp::Ordering::Less
            && order_from(utf8(version), utf8(max), 0) != std::cmp::Ordering::Greater ==> result == VersionRange::Supported,
{
/* EXECUTABLE_BODY:range */
}

/// `1.23` against the range 1.24 to 1.48.
proof fn range_witness_0()
    ensures
        order_from(utf8("1.23"), utf8("1.24"), 0) == std::cmp::Ordering::Less,
{
    reveal_strlit("1.23");
    vstd::utf8::is_ascii_chars_encode_utf8("1.23"@);
    assert(utf8("1.23") =~= seq![0x31u8, 0x2eu8, 0x32u8, 0x33u8]);
    reveal_strlit("1.24");
    vstd::utf8::is_ascii_chars_encode_utf8("1.24"@);
    assert(utf8("1.24") =~= seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8]);
    reveal_strlit("1.48");
    vstd::utf8::is_ascii_chars_encode_utf8("1.48"@);
    assert(utf8("1.48") =~= seq![0x31u8, 0x2eu8, 0x34u8, 0x38u8]);
    assert(order_from(seq![0x31u8, 0x2eu8, 0x32u8, 0x33u8], seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8], 0) == std::cmp::Ordering::Less) by (compute_only);
}

/// `1.24` against the range 1.24 to 1.48.
proof fn range_witness_1()
    ensures
        order_from(utf8("1.24"), utf8("1.24"), 0) == std::cmp::Ordering::Equal,
        order_from(utf8("1.24"), utf8("1.48"), 0) == std::cmp::Ordering::Less,
{
    reveal_strlit("1.24");
    vstd::utf8::is_ascii_chars_encode_utf8("1.24"@);
    assert(utf8("1.24") =~= seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8]);
    reveal_strlit("1.48");
    vstd::utf8::is_ascii_chars_encode_utf8("1.48"@);
    assert(utf8("1.48") =~= seq![0x31u8, 0x2eu8, 0x34u8, 0x38u8]);
    assert(order_from(seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8], seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8], 0) == std::cmp::Ordering::Equal) by (compute_only);
    assert(order_from(seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8], seq![0x31u8, 0x2eu8, 0x34u8, 0x38u8], 0) == std::cmp::Ordering::Less) by (compute_only);
}

/// `1.24.0` against the range 1.24 to 1.48.
proof fn range_witness_2()
    ensures
        order_from(utf8("1.24.0"), utf8("1.24"), 0) == std::cmp::Ordering::Equal,
        order_from(utf8("1.24.0"), utf8("1.48"), 0) == std::cmp::Ordering::Less,
{
    reveal_strlit("1.24.0");
    vstd::utf8::is_ascii_chars_encode_utf8("1.24.0"@);
    assert(utf8("1.24.0") =~= seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8, 0x2eu8, 0x30u8]);
    reveal_strlit("1.24");
    vstd::utf8::is_ascii_chars_encode_utf8("1.24"@);
    assert(utf8("1.24") =~= seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8]);
    reveal_strlit("1.48");
    vstd::utf8::is_ascii_chars_encode_utf8("1.48"@);
    assert(utf8("1.48") =~= seq![0x31u8, 0x2eu8, 0x34u8, 0x38u8]);
    assert(order_from(seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8, 0x2eu8, 0x30u8], seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8], 0) == std::cmp::Ordering::Equal) by (compute_only);
    assert(order_from(seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8, 0x2eu8, 0x30u8], seq![0x31u8, 0x2eu8, 0x34u8, 0x38u8], 0) == std::cmp::Ordering::Less) by (compute_only);
}

/// `1.47.0` against the range 1.24 to 1.48.
proof fn range_witness_3()
    ensures
        order_from(utf8("1.47.0"), utf8("1.24"), 0) == std::cmp::Ordering::Greater,
        order_from(utf8("1.47.0"), utf8("1.48"), 0) == std::cmp::Ordering::Less,
{
    reveal_strlit("1.47.0");
    vstd::utf8::is_ascii_chars_encode_utf8("1.47.0"@);
    assert(utf8("1.47.0") =~= seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8, 0x2eu8, 0x30u8]);
    reveal_strlit("1.24");
    vstd::utf8::is_ascii_chars_encode_utf8("1.24"@);
    assert(utf8("1.24") =~= seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8]);
    reveal_strlit("1.48");
    vstd::utf8::is_ascii_chars_encode_utf8("1.48"@);
    assert(utf8("1.48") =~= seq![0x31u8, 0x2eu8, 0x34u8, 0x38u8]);
    assert(order_from(seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8, 0x2eu8, 0x30u8], seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8], 0) == std::cmp::Ordering::Greater) by (compute_only);
    assert(order_from(seq![0x31u8, 0x2eu8, 0x34u8, 0x37u8, 0x2eu8, 0x30u8], seq![0x31u8, 0x2eu8, 0x34u8, 0x38u8], 0) == std::cmp::Ordering::Less) by (compute_only);
}

/// `1.48` against the range 1.24 to 1.48.
proof fn range_witness_4()
    ensures
        order_from(utf8("1.48"), utf8("1.24"), 0) == std::cmp::Ordering::Greater,
        order_from(utf8("1.48"), utf8("1.48"), 0) == std::cmp::Ordering::Equal,
{
    reveal_strlit("1.48");
    vstd::utf8::is_ascii_chars_encode_utf8("1.48"@);
    assert(utf8("1.48") =~= seq![0x31u8, 0x2eu8, 0x34u8, 0x38u8]);
    reveal_strlit("1.24");
    vstd::utf8::is_ascii_chars_encode_utf8("1.24"@);
    assert(utf8("1.24") =~= seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8]);
    assert(order_from(seq![0x31u8, 0x2eu8, 0x34u8, 0x38u8], seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8], 0) == std::cmp::Ordering::Greater) by (compute_only);
    assert(order_from(seq![0x31u8, 0x2eu8, 0x34u8, 0x38u8], seq![0x31u8, 0x2eu8, 0x34u8, 0x38u8], 0) == std::cmp::Ordering::Equal) by (compute_only);
}

/// `1.48.1` against the range 1.24 to 1.48.
proof fn range_witness_5()
    ensures
        order_from(utf8("1.48.1"), utf8("1.24"), 0) == std::cmp::Ordering::Greater,
        order_from(utf8("1.48.1"), utf8("1.48"), 0) == std::cmp::Ordering::Greater,
{
    reveal_strlit("1.48.1");
    vstd::utf8::is_ascii_chars_encode_utf8("1.48.1"@);
    assert(utf8("1.48.1") =~= seq![0x31u8, 0x2eu8, 0x34u8, 0x38u8, 0x2eu8, 0x31u8]);
    reveal_strlit("1.24");
    vstd::utf8::is_ascii_chars_encode_utf8("1.24"@);
    assert(utf8("1.24") =~= seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8]);
    reveal_strlit("1.48");
    vstd::utf8::is_ascii_chars_encode_utf8("1.48"@);
    assert(utf8("1.48") =~= seq![0x31u8, 0x2eu8, 0x34u8, 0x38u8]);
    assert(order_from(seq![0x31u8, 0x2eu8, 0x34u8, 0x38u8, 0x2eu8, 0x31u8], seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8], 0) == std::cmp::Ordering::Greater) by (compute_only);
    assert(order_from(seq![0x31u8, 0x2eu8, 0x34u8, 0x38u8, 0x2eu8, 0x31u8], seq![0x31u8, 0x2eu8, 0x34u8, 0x38u8], 0) == std::cmp::Ordering::Greater) by (compute_only);
}

/// `1.` against the range 1.24 to 1.48.
proof fn range_witness_6()
    ensures
        order_from(utf8("1."), utf8("1.24"), 0) == std::cmp::Ordering::Less,
{
    reveal_strlit("1.");
    vstd::utf8::is_ascii_chars_encode_utf8("1."@);
    assert(utf8("1.") =~= seq![0x31u8, 0x2eu8]);
    reveal_strlit("1.24");
    vstd::utf8::is_ascii_chars_encode_utf8("1.24"@);
    assert(utf8("1.24") =~= seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8]);
    reveal_strlit("1.48");
    vstd::utf8::is_ascii_chars_encode_utf8("1.48"@);
    assert(utf8("1.48") =~= seq![0x31u8, 0x2eu8, 0x34u8, 0x38u8]);
    assert(order_from(seq![0x31u8, 0x2eu8], seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8], 0) == std::cmp::Ordering::Less) by (compute_only);
}

/// `1` against the range 1.24 to 1.48.
proof fn range_witness_7()
    ensures
        order_from(utf8("1"), utf8("1.24"), 0) == std::cmp::Ordering::Less,
{
    reveal_strlit("1");
    vstd::utf8::is_ascii_chars_encode_utf8("1"@);
    assert(utf8("1") =~= seq![0x31u8]);
    reveal_strlit("1.24");
    vstd::utf8::is_ascii_chars_encode_utf8("1.24"@);
    assert(utf8("1.24") =~= seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8]);
    reveal_strlit("1.48");
    vstd::utf8::is_ascii_chars_encode_utf8("1.48"@);
    assert(utf8("1.48") =~= seq![0x31u8, 0x2eu8, 0x34u8, 0x38u8]);
    assert(order_from(seq![0x31u8], seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8], 0) == std::cmp::Ordering::Less) by (compute_only);
}

/// `2` against the range 1.24 to 1.48.
proof fn range_witness_8()
    ensures
        order_from(utf8("2"), utf8("1.24"), 0) == std::cmp::Ordering::Greater,
        order_from(utf8("2"), utf8("1.48"), 0) == std::cmp::Ordering::Greater,
{
    reveal_strlit("2");
    vstd::utf8::is_ascii_chars_encode_utf8("2"@);
    assert(utf8("2") =~= seq![0x32u8]);
    reveal_strlit("1.24");
    vstd::utf8::is_ascii_chars_encode_utf8("1.24"@);
    assert(utf8("1.24") =~= seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8]);
    reveal_strlit("1.48");
    vstd::utf8::is_ascii_chars_encode_utf8("1.48"@);
    assert(utf8("1.48") =~= seq![0x31u8, 0x2eu8, 0x34u8, 0x38u8]);
    assert(order_from(seq![0x32u8], seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8], 0) == std::cmp::Ordering::Greater) by (compute_only);
    assert(order_from(seq![0x32u8], seq![0x31u8, 0x2eu8, 0x34u8, 0x38u8], 0) == std::cmp::Ordering::Greater) by (compute_only);
}

/// `1.99999999999999999999` against the range 1.24 to 1.48.
proof fn range_witness_9()
    ensures
        order_from(utf8("1.99999999999999999999"), utf8("1.24"), 0) == std::cmp::Ordering::Greater,
        order_from(utf8("1.99999999999999999999"), utf8("1.48"), 0) == std::cmp::Ordering::Greater,
{
    reveal_strlit("1.99999999999999999999");
    vstd::utf8::is_ascii_chars_encode_utf8("1.99999999999999999999"@);
    assert(utf8("1.99999999999999999999") =~= seq![0x31u8, 0x2eu8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8]);
    reveal_strlit("1.24");
    vstd::utf8::is_ascii_chars_encode_utf8("1.24"@);
    assert(utf8("1.24") =~= seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8]);
    reveal_strlit("1.48");
    vstd::utf8::is_ascii_chars_encode_utf8("1.48"@);
    assert(utf8("1.48") =~= seq![0x31u8, 0x2eu8, 0x34u8, 0x38u8]);
    assert(order_from(seq![0x31u8, 0x2eu8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8], seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8], 0) == std::cmp::Ordering::Greater) by (compute_only);
    assert(order_from(seq![0x31u8, 0x2eu8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8, 0x39u8], seq![0x31u8, 0x2eu8, 0x34u8, 0x38u8], 0) == std::cmp::Ordering::Greater) by (compute_only);
}

/// `` against the range 1.24 to 1.48.
proof fn range_witness_10()
    ensures
        order_from(utf8(""), utf8("1.24"), 0) == std::cmp::Ordering::Less,
{
    reveal_strlit("");
    vstd::utf8::is_ascii_chars_encode_utf8(""@);
    assert(utf8("") =~= Seq::<u8>::empty());
    reveal_strlit("1.24");
    vstd::utf8::is_ascii_chars_encode_utf8("1.24"@);
    assert(utf8("1.24") =~= seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8]);
    reveal_strlit("1.48");
    vstd::utf8::is_ascii_chars_encode_utf8("1.48"@);
    assert(utf8("1.48") =~= seq![0x31u8, 0x2eu8, 0x34u8, 0x38u8]);
    assert(order_from(Seq::<u8>::empty(), seq![0x31u8, 0x2eu8, 0x32u8, 0x34u8], 0) == std::cmp::Ordering::Less) by (compute_only);
}
#[verifier::spinoff_prover]
fn main() {
    let r = compare_versions("1.47", "1.47");
    proof { witness_0(); }
    assert(r == std::cmp::Ordering::Equal);
    let r = compare_versions("1.47.0", "1.47");
    proof { witness_1(); }
    assert(r == std::cmp::Ordering::Equal);
    let r = compare_versions("1.047", "1.47");
    proof { witness_2(); }
    assert(r == std::cmp::Ordering::Equal);
    let r = compare_versions("01.47", "1.47");
    proof { witness_3(); }
    assert(r == std::cmp::Ordering::Equal);
    let r = compare_versions("1.47.1", "1.47");
    proof { witness_4(); }
    assert(r == std::cmp::Ordering::Greater);
    let r = compare_versions("1.100", "1.47");
    proof { witness_5(); }
    assert(r == std::cmp::Ordering::Greater);
    let r = compare_versions("2", "1.47");
    proof { witness_6(); }
    assert(r == std::cmp::Ordering::Greater);
    let r = compare_versions("1.99999999999999999999", "1.47");
    proof { witness_7(); }
    assert(r == std::cmp::Ordering::Greater);
    let r = compare_versions("99999999999999999999.1", "1.47");
    proof { witness_8(); }
    assert(r == std::cmp::Ordering::Greater);
    let r = compare_versions("1.9", "1.24");
    proof { witness_9(); }
    assert(r == std::cmp::Ordering::Less);
    let r = compare_versions("1", "1.24");
    proof { witness_10(); }
    assert(r == std::cmp::Ordering::Less);
    let r = compare_versions("1.", "1.24");
    proof { witness_11(); }
    assert(r == std::cmp::Ordering::Less);
    let r = compare_versions(".47", "1.24");
    proof { witness_12(); }
    assert(r == std::cmp::Ordering::Less);
    let r = compare_versions(".", "1.24");
    proof { witness_13(); }
    assert(r == std::cmp::Ordering::Less);
    let r = compare_versions("1..47", "1.24");
    proof { witness_14(); }
    assert(r == std::cmp::Ordering::Less);
    let r = compare_versions("+5", "5");
    proof { witness_15(); }
    assert(r == std::cmp::Ordering::Equal);
    let r = compare_versions("+", "18446744073709551615");
    proof { witness_16(); }
    assert(r == std::cmp::Ordering::Equal);
    let r = compare_versions("1.x", "1.18446744073709551615");
    proof { witness_17(); }
    assert(r == std::cmp::Ordering::Equal);
    let r = compare_versions("18446744073709551615", "18446744073709551616");
    proof { witness_18(); }
    assert(r == std::cmp::Ordering::Equal);
    let r = compare_versions("18446744073709551614", "18446744073709551615");
    proof { witness_19(); }
    assert(r == std::cmp::Ordering::Less);
    let r = compare_versions("", "0");
    proof { witness_20(); }
    assert(r == std::cmp::Ordering::Equal);
    let r = version_range("1.23", "1.24", "1.48", compare_versions);
    proof { range_witness_0(); }
    assert(r == VersionRange::TooOld);
    let r = version_range("1.24", "1.24", "1.48", compare_versions);
    proof { range_witness_1(); }
    assert(r == VersionRange::Supported);
    let r = version_range("1.24.0", "1.24", "1.48", compare_versions);
    proof { range_witness_2(); }
    assert(r == VersionRange::Supported);
    let r = version_range("1.47.0", "1.24", "1.48", compare_versions);
    proof { range_witness_3(); }
    assert(r == VersionRange::Supported);
    let r = version_range("1.48", "1.24", "1.48", compare_versions);
    proof { range_witness_4(); }
    assert(r == VersionRange::Supported);
    let r = version_range("1.48.1", "1.24", "1.48", compare_versions);
    proof { range_witness_5(); }
    assert(r == VersionRange::TooNew);
    let r = version_range("1.", "1.24", "1.48", compare_versions);
    proof { range_witness_6(); }
    assert(r == VersionRange::TooOld);
    let r = version_range("1", "1.24", "1.48", compare_versions);
    proof { range_witness_7(); }
    assert(r == VersionRange::TooOld);
    let r = version_range("2", "1.24", "1.48", compare_versions);
    proof { range_witness_8(); }
    assert(r == VersionRange::TooNew);
    let r = version_range("1.99999999999999999999", "1.24", "1.48", compare_versions);
    proof { range_witness_9(); }
    assert(r == VersionRange::TooNew);
    let r = version_range("", "1.24", "1.48", compare_versions);
    proof { range_witness_10(); }
    assert(r == VersionRange::TooOld);
}

}
