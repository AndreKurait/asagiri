// The runner inserts the production body of crates/asagiri/src/share/backoff_micros.rs,
// adding only the proof step from asagiri-share-backoff-micros-base.txt.
use vstd::prelude::*;

verus! {

/// 500 ms doubled `d` times (d <= 6).
spec fn base_before_cap(d: int) -> int
    decreases d,
{
    if d <= 0 { 500 } else { 2 * base_before_cap(d - 1) }
}

/// The delay before jitter: 500 ms * 2^min(attempt, 6), at most 30 000 ms.
spec fn spec_base_ms(attempt: int) -> int {
    let d = if attempt < 6 { attempt } else { 6 };
    if base_before_cap(d) < 30000 { base_before_cap(d) } else { 30000 }
}

proof fn lemma_base_table()
    ensures
        spec_base_ms(0) == 500, spec_base_ms(1) == 1000, spec_base_ms(2) == 2000, spec_base_ms(3) == 4000,
        spec_base_ms(4) == 8000, spec_base_ms(5) == 16000,
        forall|a: int| a >= 6 ==> spec_base_ms(a) == 30000,
{
    reveal_with_fuel(base_before_cap, 7);
}

/// The base delay never shrinks as attempts grow.
proof fn lemma_base_nondecreasing(a: int, b: int)
    requires 0 <= a <= b,
    ensures spec_base_ms(a) <= spec_base_ms(b),
{
    lemma_base_table();
}

fn backoff_micros(attempt: u32, hash: u64) -> (result: u64)
    ensures
        result == spec_base_ms(attempt as int) * (500 + hash % 1000),
        spec_base_ms(attempt as int) * 500 <= result < spec_base_ms(attempt as int) * 1500,
        250_000 <= result <= 44_970_000,
        attempt == 0 ==> 250_000 <= result <= 749_500,
        attempt >= 6 ==> 15_000_000 <= result <= 44_970_000,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        lemma_base_table();
        lemma_base_nondecreasing(0, 6);
    }
    let r = backoff_micros(0, 0);
    assert(r == 250_000);
    let r = backoff_micros(0, 999);
    assert(r == 749_500);
    let r = backoff_micros(1, 1000);
    assert(r == 500_000);
    let r = backoff_micros(5, 500);
    assert(r == 16_000_000);
    let r = backoff_micros(6, 0);
    assert(r == 15_000_000);
    let r = backoff_micros(u32::MAX, u64::MAX);
    assert(u64::MAX % 1000 == 615);
    assert(r == 33_450_000);
}

}
