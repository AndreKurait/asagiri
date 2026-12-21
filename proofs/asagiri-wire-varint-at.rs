use vstd::prelude::*;
use vstd::arithmetic::power2::pow2;

verus! {

/* EXECUTABLE_ITEMS */

// The seven value bits of one byte.
spec fn digit(b: u8) -> int {
    b as int % 128
}

// The value of the n bytes from `a`: the sum of their digits, the i-th times 2^(7 i).
spec fn val(s: Seq<u8>, a: int, n: nat) -> int
    decreases n,
{
    if n == 0 { 0 } else { val(s, a, (n - 1) as nat) + digit(s[a + n - 1]) * pow2((7 * (n - 1)) as nat) as int }
}

// The n bytes from `a` all carry the continuation bit.
spec fn more(s: Seq<u8>, a: int, n: int) -> bool {
    forall|i: int| a <= i < a + n ==> #[trigger] s[i] >= 128
}

proof fn lemma_weights(k: nat)
    requires k <= 9,
    ensures
        k <= 8 ==> pow2((7 * (k + 1)) as nat) == 128 * pow2((7 * k) as nat),
        k <= 8 ==> pow2((7 * k) as nat) <= 0x100_0000_0000_0000,
        k == 9 ==> pow2((7 * k) as nat) == 0x8000_0000_0000_0000,
        pow2((7 * k) as nat) > 0,
{
    vstd::arithmetic::power2::lemma2_to64();
    vstd::arithmetic::power2::lemma2_to64_rest();
    if k == 0 {
        assert((7 * k) as nat == 0 && (7 * (k + 1)) as nat == 7);
    } else if k == 1 {
        assert((7 * k) as nat == 7 && (7 * (k + 1)) as nat == 14);
    } else if k == 2 {
        assert((7 * k) as nat == 14 && (7 * (k + 1)) as nat == 21);
    } else if k == 3 {
        assert((7 * k) as nat == 21 && (7 * (k + 1)) as nat == 28);
    } else if k == 4 {
        assert((7 * k) as nat == 28 && (7 * (k + 1)) as nat == 35);
    } else if k == 5 {
        assert((7 * k) as nat == 35 && (7 * (k + 1)) as nat == 42);
    } else if k == 6 {
        assert((7 * k) as nat == 42 && (7 * (k + 1)) as nat == 49);
    } else if k == 7 {
        assert((7 * k) as nat == 49 && (7 * (k + 1)) as nat == 56);
    } else if k == 8 {
        assert((7 * k) as nat == 56 && (7 * (k + 1)) as nat == 63);
    } else {
        assert(k == 9);
        assert((7 * k) as nat == 63);
    }
}

// Adding the next digit at bit `s`: the bits are disjoint, so `|` is `+`.
proof fn lemma_digit(x: u64, d: u64, s: u32, k: nat)
    requires
        k <= 9, s == 7 * k,
        x < pow2(s as nat),
        d < 128,
        k == 9 ==> d <= 1,
    ensures
        (x | (d << s)) as int == x as int + d as int * pow2(s as nat) as int,
        k <= 8 ==> (x | (d << s)) < pow2((s + 7) as nat),
{
    lemma_weights(k);
    let p = pow2(s as nat);
    assert(d * p <= 127 * p) by (nonlinear_arith) requires d < 128, p > 0;
    if k == 9 {
        assert(d * p <= p) by (nonlinear_arith) requires d <= 1, p > 0;
    }
    assert(d * p <= u64::MAX);
    vstd::bits::lemma_u64_shl_is_mul(d, s as u64);
    vstd::bits::lemma_u64_shl_is_mul(1u64, s as u64);
    assert(x < (1u64 << s));
    assert((x | (d << s)) == x + (d << s) && x + (d << s) >= x) by (bit_vector)
        requires x < (1u64 << s), s < 64u32;
}

fn varint_at(input: &[u8], at: &mut usize) -> (result: Result<u64, VarintFault>)
    ensures
        // A value: 1 to 10 bytes read, all but the last with the continuation bit,
        // a 10th byte of at most 1, and the exact sum of the digits.
        match result {
            Ok(v) => {
                let a = *old(at) as int;
                let n = *final(at) as int - a;
                1 <= n <= 10 && *final(at) <= input@.len() && more(input@, a, n - 1) && input@[*final(at) - 1] < 128
                    && (n == 10 ==> input@[*final(at) - 1] <= 1) && v as int == val(input@, a, n as nat)
            },
            Err(VarintFault::Truncated) => {
                let a = *old(at) as int;
                (a >= input@.len() && *final(at) as int == a)
                    || (a < input@.len() && *final(at) == input@.len() && input@.len() - a <= 9 && more(input@, a, input@.len() - a))
            },
            Err(VarintFault::Overflow) => {
                let a = *old(at) as int;
                *final(at) as int == a + 10 && *final(at) <= input@.len() && more(input@, a, 9) && input@[a + 9] > 1
            },
        },
        // Never past the input, never backwards.
        *old(at) <= *final(at),
        *final(at) > *old(at) ==> *final(at) <= input@.len(),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        vstd::arithmetic::power2::lemma2_to64();
        vstd::arithmetic::power2::lemma2_to64_rest();
    }
    let zero: &[u8] = &[0];
    let mut at = 0usize;
    let r = varint_at(zero, &mut at);
    assert(val(zero@, 0, 1) == 0) by { reveal_with_fuel(val, 2); };
    assert(r == Ok::<u64, VarintFault>(0) && at == 1);
    let two: &[u8] = &[7, 0xac, 0x02];
    let mut at = 1usize;
    let r = varint_at(two, &mut at);
    assert(val(two@, 1, 2) == 300) by { reveal_with_fuel(val, 3); };
    assert(r == Ok::<u64, VarintFault>(300) && at == 3);
    let cut: &[u8] = &[0x80, 0x80];
    let mut at = 0usize;
    let r = varint_at(cut, &mut at);
    assert(r == Err::<u64, VarintFault>(VarintFault::Truncated) && at == 2);
    let past: &[u8] = &[1];
    let mut at = 1usize;
    let r = varint_at(past, &mut at);
    assert(r == Err::<u64, VarintFault>(VarintFault::Truncated) && at == 1);
    let big: &[u8] = &[255, 255, 255, 255, 255, 255, 255, 255, 255, 2];
    let mut at = 0usize;
    let r = varint_at(big, &mut at);
    assert(r == Err::<u64, VarintFault>(VarintFault::Overflow) && at == 10);
    let max: &[u8] = &[255, 255, 255, 255, 255, 255, 255, 255, 255, 1];
    let mut at = 0usize;
    let r = varint_at(max, &mut at);
    assert(at == 10);
    assert(r is Ok);
}

}
