use vstd::prelude::*;

verus! {

// The number of decimal digits of n ("0" has one).
spec fn digits(n: nat) -> nat
    decreases n,
{
    if n < 10 { 1 } else { 1 + digits(n / 10) }
}

spec fn pow10(k: nat) -> nat
    decreases k,
{
    if k == 0 { 1 } else { 10 * pow10((k - 1) as nat) }
}

// A record of `size` bytes is consistent when its decimal length field and
// the `base` other bytes add up to `size`.
spec fn consistent(base: nat, size: nat) -> bool {
    size == base + digits(size)
}

proof fn lemma_digits_monotone(a: nat, b: nat)
    requires a <= b,
    ensures digits(a) <= digits(b),
    decreases b,
{
    if a >= 10 {
        lemma_digits_monotone(a / 10, b / 10);
    }
}

proof fn lemma_digits_below(n: nat)
    ensures n < pow10(digits(n)), digits(n) >= 1,
    decreases n,
{
    if n >= 10 {
        lemma_digits_below(n / 10);
        assert(pow10(digits(n)) == 10 * pow10(digits(n / 10)));
    } else {
        assert(pow10(1) == 10 * pow10(0));
    }
}

proof fn lemma_digits_at_most(n: nat, k: nat)
    requires k >= 1, n < pow10(k),
    ensures digits(n) <= k,
    decreases n,
{
    if n >= 10 {
        assert(k >= 2) by {
            if k == 1 {
                assert(pow10(1) == 10 * pow10(0));
            }
        }
        assert(pow10(k) == 10 * pow10((k - 1) as nat));
        lemma_digits_at_most(n / 10, (k - 1) as nat);
    }
}

proof fn lemma_pow10_grows(k: nat)
    ensures pow10(k) >= 1, pow10(k + 1) >= pow10(k) + 9 * pow10(k), pow10(k) >= k + 1,
    decreases k,
{
    assert(pow10(k + 1) == 10 * pow10(k));
    if k > 0 {
        lemma_pow10_grows((k - 1) as nat);
    }
}

proof fn lemma_digits_fit(n: nat)
    requires n <= u64::MAX,
    ensures digits(n) <= 20,
{
    assert(pow10(20) == 100000000000000000000nat) by (compute_only);
    lemma_digits_at_most(n, 20);
}

// Go's two steps land on the smallest consistent size.
proof fn lemma_two_steps(base: nat)
    ensures ({
        let first = base + digits(base);
        let size = if digits(first) + base == first { first } else { base + digits(first) };
        &&& consistent(base, size)
        &&& forall|other: nat| consistent(base, other) ==> size <= other
    }),
{
    let k = digits(base);
    let first = base + k;
    lemma_digits_monotone(base, first);
    lemma_digits_below(base);
    lemma_pow10_grows(k);
    // first < 10^(k+1), so it has k or k + 1 digits.
    lemma_digits_at_most(first, k + 1);
    if digits(first) + base != first {
        let size = base + digits(first);
        assert(digits(first) == k + 1);
        assert(size == first + 1);
        lemma_digits_monotone(first, size);
        lemma_digits_at_most(size, k + 1);
        assert forall|other: nat| consistent(base, other) implies size <= other by {
            if other < size {
                lemma_digits_monotone(base, other);
                if digits(other) == k {
                    assert(other == first);
                } else {
                    assert(other > first);
                    lemma_digits_monotone(size, other);
                    assert(false);
                }
            }
        }
    } else {
        assert forall|other: nat| consistent(base, other) implies first <= other by {
            if other < first {
                lemma_digits_monotone(base, other);
            }
        }
    }
}

/* EXECUTABLE_ITEMS */

fn pax_record_len(base: usize) -> (size: usize)
    requires
        base <= usize::MAX - 20,
    ensures
        consistent(base as nat, size as nat),
        forall|other: nat| consistent(base as nat, other) ==> size <= other,
        base < size <= base + 20,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // "13 path=abcd\n": 11 other bytes.
    let a = pax_record_len(11);
    assert(a == 13usize) by {
        assert(consistent(11, 13)) by (compute_only);
        assert(!consistent(11, 12)) by (compute_only);
    }
    // 96 other bytes: 98, still two digits.
    let b = pax_record_len(96);
    assert(b == 98usize) by {
        assert(consistent(96, 98)) by (compute_only);
        assert(!consistent(96, 97)) by (compute_only);
    }
    // 98 other bytes: 100 needs three digits, so 101.
    let c = pax_record_len(98);
    assert(c == 101usize) by {
        assert(consistent(98, 101)) by (compute_only);
        assert(!consistent(98, 100)) by (compute_only);
        assert(!consistent(98, 99)) by (compute_only);
    }
    // 8 other bytes: 9 and 10 are both consistent; Go takes 9.
    let d = pax_record_len(8);
    assert(d == 9usize) by {
        assert(consistent(8, 9)) by (compute_only);
    }
    // 997 other bytes: 1000 has four digits, so 1001.
    let e = pax_record_len(997);
    assert(e == 1001usize) by {
        assert(consistent(997, 1001)) by (compute_only);
        assert(!consistent(997, 1000)) by (compute_only);
        assert(!consistent(997, 999)) by (compute_only);
        assert(!consistent(997, 998)) by (compute_only);
    }
    let big = pax_record_len(usize::MAX - 20);
    assert(big > usize::MAX - 20);
}

}
