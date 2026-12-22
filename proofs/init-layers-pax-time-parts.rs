use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn is_digit(c: u8) -> bool {
    b'0' <= c <= b'9'
}

spec fn digits(b: Seq<u8>, s: int, e: int) -> bool {
    forall|k: int| s <= k < e ==> is_digit(#[trigger] b[k])
}

// The decimal value of b[s..e].
spec fn decimal(b: Seq<u8>, s: int, e: int) -> int
    decreases e - s,
{
    if e <= s { 0 } else { decimal(b, s, e - 1) * 10 + (b[e - 1] - b'0') }
}

spec fn pow10(n: nat) -> int
    decreases n,
{
    if n == 0 { 1 } else { 10 * pow10((n - 1) as nat) }
}

// The first '.' at or after i, or the length (`split_once('.')`).
spec fn dot_at(b: Seq<u8>, i: int) -> int
    decreases b.len() - i,
{
    if i < 0 || i >= b.len() { b.len() as int } else if b[i] == b'.' { i } else { dot_at(b, i + 1) }
}

// One leading '+' or '-' of the whole part.
spec fn sign_len(b: Seq<u8>, dot: int) -> int {
    if dot > 0 && (b[0] == b'-' || b[0] == b'+') { 1 } else { 0 }
}

// `str::parse::<i64>` of b[0..dot]: an optional sign, then one or more
// ASCII digits and nothing else, within i64.
spec fn whole_value(b: Seq<u8>, dot: int) -> Option<int> {
    let s = sign_len(b, dot);
    if s < dot && digits(b, s, dot) {
        let w = if b[0] == b'-' { -decimal(b, s, dot) } else { decimal(b, s, dot) };
        if i64::MIN <= w <= i64::MAX { Some(w) } else { None }
    } else {
        None
    }
}

spec fn min9(n: int) -> int {
    if n < 9 { n } else { 9 }
}

// Where the fraction starts: after the '.', or nothing when there is none.
spec fn frac_start(b: Seq<u8>, dot: int) -> int {
    if dot < b.len() { dot + 1 } else { b.len() as int }
}

// The fraction in nanoseconds: its first nine digits, scaled when fewer.
spec fn frac_value(b: Seq<u8>, start: int) -> int {
    let k = min9(b.len() - start);
    decimal(b, start, start + k) * pow10((9 - k) as nat)
}

// The PAX timestamp `[+|-]<digits>[.<digits>]` as (tv_sec, tv_nsec), the
// nanoseconds nonnegative, or None.
spec fn pax_time(b: Seq<u8>) -> Option<(int, int)> {
    let dot = dot_at(b, 0);
    let start = frac_start(b, dot);
    match whole_value(b, dot) {
        None => None,
        Some(w) => if !digits(b, start, b.len() as int) {
            None
        } else {
            let f = frac_value(b, start);
            if b[0] == b'-' && f != 0 {
                if w - 1 < i64::MIN { None } else { Some((w - 1, 1_000_000_000 - f)) }
            } else {
                Some((w, f))
            }
        },
    }
}

proof fn lemma_decimal_nonneg(b: Seq<u8>, d: int, e: int)
    requires
        digits(b, d, e),
    ensures
        decimal(b, d, e) >= 0,
    decreases e - d,
{
    if e > d {
        lemma_decimal_nonneg(b, d, e - 1);
    }
}

// More digits never make the number smaller.
proof fn lemma_decimal_grows(b: Seq<u8>, d: int, m: int, e: int)
    requires
        d <= m <= e,
        digits(b, d, e),
    ensures
        decimal(b, d, m) <= decimal(b, d, e),
    decreases e - m,
{
    if m < e {
        lemma_decimal_grows(b, d, m, e - 1);
        lemma_decimal_nonneg(b, d, e - 1);
    }
}

proof fn lemma_pow10_pos(n: nat)
    ensures
        pow10(n) >= 1,
    decreases n,
{
    if n > 0 {
        lemma_pow10_pos((n - 1) as nat);
    }
}

proof fn lemma_pow10_le(a: nat, c: nat)
    requires
        a <= c,
    ensures
        pow10(a) <= pow10(c),
    decreases c,
{
    if a < c {
        lemma_pow10_le(a, (c - 1) as nat);
        lemma_pow10_pos((c - 1) as nat);
    }
}

proof fn lemma_pow10_8()
    ensures
        pow10(8) == 100_000_000,
        pow10(9) == 1_000_000_000,
{
    reveal_with_fuel(pow10, 10);
}

fn pax_time_parts(value: &[u8]) -> (result: Option<(i64, i32)>)
    ensures
        result matches Some((s, n)) ==> pax_time(value@) == Some((s as int, n as int)),
        result is None ==> pax_time(value@) is None,
        result matches Some((s, n)) ==> 0 <= n < 1_000_000_000,
{
/* EXECUTABLE_BODY */
}

fn witness_plus() {
    let v: [u8; 5] = [b'+', b'1', b'.', b'2', b'5'];
    let r = pax_time_parts(&v);
    proof {
        reveal_with_fuel(dot_at, 4);
        reveal_with_fuel(decimal, 3);
        reveal_with_fuel(pow10, 8);
        assert(dot_at(v@, 0) == 2);
        assert(whole_value(v@, 2) == Some(1int));
        assert(digits(v@, 3, 5));
        assert(decimal(v@, 3, 5) == 25);
        lemma_pow10_8();
        assert(pow10(7) == 10_000_000);
        assert(v@.len() == 5);
        assert(min9(v@.len() - 3) == 2);
        assert(decimal(v@, 3, 3 + min9(v@.len() - 3)) * pow10((9 - min9(v@.len() - 3)) as nat) == 25 * 10_000_000);
        assert(frac_value(v@, 3) == 250_000_000);
        assert(pax_time(v@) == Some((1int, 250_000_000int)));
    }
    assert(r == Some((1i64, 250_000_000i32)));
}

fn witness_trailing_dot() {
    let v: [u8; 2] = [b'1', b'.'];
    let r = pax_time_parts(&v);
    proof {
        reveal_with_fuel(dot_at, 3);
        reveal_with_fuel(decimal, 2);
        reveal_with_fuel(pow10, 10);
        assert(dot_at(v@, 0) == 1);
        assert(whole_value(v@, 1) == Some(1int));
        assert(frac_value(v@, 2) == 0);
        assert(pax_time(v@) == Some((1int, 0int)));
    }
    assert(r == Some((1i64, 0i32)));
}

fn witness_negative() {
    let v: [u8; 5] = [b'-', b'1', b'.', b'2', b'5'];
    let r = pax_time_parts(&v);
    proof {
        reveal_with_fuel(dot_at, 4);
        reveal_with_fuel(decimal, 3);
        reveal_with_fuel(pow10, 8);
        assert(dot_at(v@, 0) == 2);
        assert(whole_value(v@, 2) == Some(-1int));
        assert(digits(v@, 3, 5));
        assert(decimal(v@, 3, 5) == 25);
        lemma_pow10_8();
        assert(pow10(7) == 10_000_000);
        assert(v@.len() == 5);
        assert(min9(v@.len() - 3) == 2);
        assert(decimal(v@, 3, 3 + min9(v@.len() - 3)) * pow10((9 - min9(v@.len() - 3)) as nat) == 25 * 10_000_000);
        assert(frac_value(v@, 3) == 250_000_000);
        assert(pax_time(v@) == Some((-2int, 750_000_000int)));
    }
    assert(r == Some((-2i64, 750_000_000i32)));
}

fn witness_one_nano_before_epoch() {
    let v: [u8; 12] = [b'-', b'0', b'.', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'1'];
    let r = pax_time_parts(&v);
    proof {
        reveal_with_fuel(dot_at, 4);
        reveal_with_fuel(decimal, 10);
        reveal_with_fuel(pow10, 2);
        assert(dot_at(v@, 0) == 2);
        assert(whole_value(v@, 2) == Some(0int));
        assert(digits(v@, 3, 12));
        assert(decimal(v@, 3, 12) == 1);
        assert(frac_value(v@, 3) == 1);
        assert(pax_time(v@) == Some((-1int, 999_999_999int)));
    }
    assert(r == Some((-1i64, 999_999_999i32)));
}

fn witness_truncated() {
    // "-0.0000000009": the tenth digit is dropped, so no second is borrowed.
    let v: [u8; 13] = [b'-', b'0', b'.', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'9'];
    let r = pax_time_parts(&v);
    proof {
        reveal_with_fuel(dot_at, 4);
        reveal_with_fuel(decimal, 10);
        reveal_with_fuel(pow10, 2);
        assert(dot_at(v@, 0) == 2);
        assert(whole_value(v@, 2) == Some(0int));
        assert(digits(v@, 3, 13));
        assert(decimal(v@, 3, 12) == 0);
        assert(frac_value(v@, 3) == 0);
        assert(pax_time(v@) == Some((0int, 0int)));
    }
    assert(r == Some((0i64, 0i32)));
}

fn witness_max() {
    // "9223372036854775807.999999999"
    let v: [u8; 29] = [b'9', b'2', b'2', b'3', b'3', b'7', b'2', b'0', b'3', b'6', b'8', b'5', b'4', b'7', b'7',
        b'5', b'8', b'0', b'7', b'.', b'9', b'9', b'9', b'9', b'9', b'9', b'9', b'9', b'9'];
    let r = pax_time_parts(&v);
    proof {
        reveal_with_fuel(dot_at, 21);
        reveal_with_fuel(decimal, 20);
        reveal_with_fuel(pow10, 2);
        assert(dot_at(v@, 0) == 19);
        assert(digits(v@, 0, 19));
        assert(decimal(v@, 0, 19) == 9223372036854775807);
        assert(whole_value(v@, 19) == Some(9223372036854775807int));
        assert(digits(v@, 20, 29));
        assert(decimal(v@, 20, 29) == 999_999_999);
        assert(pax_time(v@) == Some((9223372036854775807int, 999_999_999int)));
    }
    assert(r == Some((i64::MAX, 999_999_999i32)));
}

fn witness_min() {
    // "-9223372036854775808"
    let v: [u8; 20] = [b'-', b'9', b'2', b'2', b'3', b'3', b'7', b'2', b'0', b'3', b'6', b'8', b'5', b'4', b'7',
        b'7', b'5', b'8', b'0', b'8'];
    let r = pax_time_parts(&v);
    proof {
        reveal_with_fuel(dot_at, 21);
        reveal_with_fuel(decimal, 20);
        reveal_with_fuel(pow10, 10);
        assert(dot_at(v@, 0) == 20);
        assert(digits(v@, 1, 20));
        assert(decimal(v@, 1, 20) == 9223372036854775808);
        assert(whole_value(v@, 20) == Some(-9223372036854775808int));
        assert(frac_value(v@, 20) == 0);
        assert(pax_time(v@) == Some((-9223372036854775808int, 0int)));
    }
    assert(r == Some((i64::MIN, 0i32)));
}

fn witness_above_max() {
    // "9223372036854775808"
    let v: [u8; 19] = [b'9', b'2', b'2', b'3', b'3', b'7', b'2', b'0', b'3', b'6', b'8', b'5', b'4', b'7', b'7',
        b'5', b'8', b'0', b'8'];
    let r = pax_time_parts(&v);
    proof {
        reveal_with_fuel(dot_at, 20);
        reveal_with_fuel(decimal, 20);
        assert(dot_at(v@, 0) == 19);
        assert(decimal(v@, 0, 19) == 9223372036854775808);
        assert(whole_value(v@, 19) is None);
    }
    assert(r is None);
}

fn witness_below_min() {
    // "-9223372036854775809"
    let v: [u8; 20] = [b'-', b'9', b'2', b'2', b'3', b'3', b'7', b'2', b'0', b'3', b'6', b'8', b'5', b'4', b'7',
        b'7', b'5', b'8', b'0', b'9'];
    let r = pax_time_parts(&v);
    proof {
        reveal_with_fuel(dot_at, 21);
        reveal_with_fuel(decimal, 20);
        assert(dot_at(v@, 0) == 20);
        assert(decimal(v@, 1, 20) == 9223372036854775809);
        assert(whole_value(v@, 20) is None);
    }
    assert(r is None);
}

fn witness_min_with_fraction() {
    // "-9223372036854775808.1": one second less does not fit.
    let v: [u8; 22] = [b'-', b'9', b'2', b'2', b'3', b'3', b'7', b'2', b'0', b'3', b'6', b'8', b'5', b'4', b'7',
        b'7', b'5', b'8', b'0', b'8', b'.', b'1'];
    let r = pax_time_parts(&v);
    proof {
        reveal_with_fuel(dot_at, 22);
        reveal_with_fuel(decimal, 20);
        reveal_with_fuel(pow10, 10);
        assert(dot_at(v@, 0) == 20);
        assert(digits(v@, 1, 20));
        assert(decimal(v@, 1, 20) == 9223372036854775808);
        assert(whole_value(v@, 20) == Some(-9223372036854775808int));
        assert(digits(v@, 21, 22));
        assert(decimal(v@, 21, 22) == 1);
        lemma_pow10_8();
        assert(v@.len() == 22);
        assert(min9(v@.len() - 21) == 1);
        assert(decimal(v@, 21, 21 + min9(v@.len() - 21)) * pow10((9 - min9(v@.len() - 21)) as nat) == 1 * 100_000_000);
        assert(frac_value(v@, 21) == 100_000_000);
        assert(pax_time(v@) is None);
    }
    assert(r is None);
}

fn witness_refused() {
    let no_whole: [u8; 3] = [b'.', b'2', b'5'];
    let r = pax_time_parts(&no_whole);
    proof {
        assert(dot_at(no_whole@, 0) == 0);
        assert(pax_time(no_whole@) is None);
    }
    assert(r is None);
    let sign_only: [u8; 3] = [b'-', b'.', b'5'];
    let r = pax_time_parts(&sign_only);
    proof {
        reveal_with_fuel(dot_at, 3);
        assert(dot_at(sign_only@, 0) == 1);
        assert(pax_time(sign_only@) is None);
    }
    assert(r is None);
    let two_dots: [u8; 5] = [b'1', b'.', b'2', b'.', b'3'];
    let r = pax_time_parts(&two_dots);
    proof {
        reveal_with_fuel(dot_at, 3);
        assert(dot_at(two_dots@, 0) == 1);
        assert(!is_digit(two_dots@[3]));
        assert(pax_time(two_dots@) is None);
    }
    assert(r is None);
    let exponent: [u8; 3] = [b'1', b'e', b'9'];
    let r = pax_time_parts(&exponent);
    proof {
        reveal_with_fuel(dot_at, 5);
        assert(dot_at(exponent@, 0) == 3);
        assert(!is_digit(exponent@[1]));
        assert(pax_time(exponent@) is None);
    }
    assert(r is None);
    let space: [u8; 2] = [b' ', b'1'];
    let r = pax_time_parts(&space);
    proof {
        reveal_with_fuel(dot_at, 4);
        assert(dot_at(space@, 0) == 2);
        assert(!is_digit(space@[0]));
        assert(pax_time(space@) is None);
    }
    assert(r is None);
    let not_utf8: [u8; 3] = [b'1', b'.', 0xffu8];
    let r = pax_time_parts(&not_utf8);
    proof {
        reveal_with_fuel(dot_at, 3);
        assert(dot_at(not_utf8@, 0) == 1);
        assert(!is_digit(not_utf8@[2]));
        assert(pax_time(not_utf8@) is None);
    }
    assert(r is None);
}

fn main() {
    witness_plus();
    witness_trailing_dot();
    witness_negative();
    witness_one_nano_before_epoch();
    witness_truncated();
    witness_max();
    witness_min();
    witness_above_max();
    witness_below_min();
    witness_min_with_fraction();
    witness_refused();
    let empty: [u8; 0] = [];
    let r = pax_time_parts(&empty);
    proof {
        assert(dot_at(empty@, 0) == 0);
        assert(pax_time(empty@) is None);
    }
    assert(r is None);
}

}
