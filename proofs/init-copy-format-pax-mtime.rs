use vstd::prelude::*;

verus! {

spec fn digit(d: nat) -> u8 {
    (b'0' + d % 10) as u8
}

spec fn pow10(k: nat) -> nat
    decreases k,
{
    if k == 0 { 1 } else { 10 * pow10((k - 1) as nat) }
}

// The decimal digits of `n`, most significant first, without leading zeros.
spec fn dec(n: nat) -> Seq<u8>
    decreases n,
{
    if n < 10 { seq![digit(n)] } else { dec(n / 10).push(digit(n % 10)) }
}

// The digits of `n`, none for zero.
spec fn decz(n: nat) -> Seq<u8> {
    if n == 0 { Seq::empty() } else { dec(n) }
}

// The last `w` decimal digits of `f`, with leading zeros.
spec fn pad(f: nat, w: nat) -> Seq<u8>
    decreases w,
{
    if w == 0 { Seq::empty() } else { pad(f / 10, (w - 1) as nat).push(digit(f % 10)) }
}

// `s` without its trailing `0` digits.
spec fn trim(s: Seq<u8>) -> Seq<u8>
    decreases s.len(),
{
    if s.len() > 0 && s.last() == b'0' { trim(s.drop_last()) } else { s }
}

spec fn sign(neg: bool) -> Seq<u8> {
    if neg { seq![b'-'] } else { Seq::empty() }
}

spec fn clamped(nsec: i64) -> int {
    if nsec < 0 { 0 } else if nsec > 999_999_999 { 999_999_999 } else { nsec as int }
}

// The instant in nanoseconds.
spec fn instant(sec: i64, nsec: i64) -> int {
    sec * 1_000_000_000 + clamped(nsec)
}

spec fn magnitude(t: int) -> nat {
    (if t < 0 { -t } else { t }) as nat
}

// The record: sign, whole seconds, a dot and the fraction without trailing zeros.
spec fn record(t: int) -> Seq<u8> {
    sign(t < 0) + dec(magnitude(t) / 1_000_000_000) + seq![b'.'] + trim(pad(magnitude(t) % 1_000_000_000, 9))
}

proof fn lemma_dec_len(n: nat, k: nat)
    requires
        k >= 1,
        n < pow10(k),
    ensures
        dec(n).len() <= k,
    decreases n,
{
    if n >= 10 {
        assert(k >= 2) by {
            if k == 1 {
                assert(pow10(1) == 10) by (compute);
            }
        }
        assert(pow10(k) == 10 * pow10((k - 1) as nat));
        assert(n / 10 < pow10((k - 1) as nat));
        lemma_dec_len(n / 10, (k - 1) as nat);
    }
}

fn format_pax_mtime(sec: i64, nsec: i64) -> (result: Option<Vec<u8>>)
    ensures
        result.is_none() == (clamped(nsec) == 0),
        result matches Some(r) ==> r@ == record(instant(sec, nsec)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let whole = format_pax_mtime(0, 0);
    assert(whole.is_none());
    let whole = format_pax_mtime(1_700_000_000, 0);
    assert(whole.is_none());
    let before = format_pax_mtime(-5, 0);
    assert(before.is_none());
    let below = format_pax_mtime(7, -3);
    assert(below.is_none());
    let tick = format_pax_mtime(0, 1);
    assert(record(1) =~= seq![b'0', b'.', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'1']) by (compute);
    assert(tick matches Some(r) && r@ =~= seq![b'0', b'.', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'1']);
    let recent = format_pax_mtime(1_700_000_000, 123_456_000);
    assert(record(1_700_000_000_123_456_000) =~= seq![b'1', b'7', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'.',
        b'1', b'2', b'3', b'4', b'5', b'6']) by (compute);
    assert(recent matches Some(r) && r@ =~= seq![b'1', b'7', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'0', b'.',
        b'1', b'2', b'3', b'4', b'5', b'6']);
    let quarter = format_pax_mtime(-1, 750_000_000);
    assert(record(-250_000_000) =~= seq![b'-', b'0', b'.', b'2', b'5']) by (compute);
    assert(quarter matches Some(r) && r@ =~= seq![b'-', b'0', b'.', b'2', b'5']);
    let earlier = format_pax_mtime(-2, 250_000_000);
    assert(record(-1_750_000_000) =~= seq![b'-', b'1', b'.', b'7', b'5']) by (compute);
    assert(earlier matches Some(r) && r@ =~= seq![b'-', b'1', b'.', b'7', b'5']);
    let last = format_pax_mtime(0, i64::MAX);
    assert(record(999_999_999) =~= seq![b'0', b'.', b'9', b'9', b'9', b'9', b'9', b'9', b'9', b'9', b'9']) by (compute);
    assert(last matches Some(r) && r@ =~= seq![b'0', b'.', b'9', b'9', b'9', b'9', b'9', b'9', b'9', b'9', b'9']);
    let first = format_pax_mtime(i64::MIN, 1);
    assert(first.is_some());
    let latest = format_pax_mtime(i64::MAX, 999_999_999);
    assert(latest.is_some());
}

}
