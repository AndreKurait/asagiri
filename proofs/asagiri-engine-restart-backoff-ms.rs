use vstd::prelude::*;
use vstd::arithmetic::power2::{pow2, lemma2_to64};

verus! {

/* EXECUTABLE_ITEMS */

/// The delay before attempt `attempt`: 100 ms * 2^attempt below ten attempts,
/// one minute from then on (100 ms * 2^10 = 102.4 s is over the cap).
spec fn backoff(attempt: u32) -> int {
    if attempt < 10 { 100 * pow2(attempt as nat) as int } else { 60_000 }
}

fn restart_backoff_ms(attempt: u32) -> (result: u64)
    ensures
        result == backoff(attempt),
        attempt >= 10 ==> result == 60_000,
        attempt < 10 ==> result == 100 * pow2(attempt as nat),
        100 <= result <= 60_000,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof { lemma2_to64(); }
    let first = restart_backoff_ms(0);
    assert(first == 100);
    let second = restart_backoff_ms(1);
    assert(second == 200);
    let third = restart_backoff_ms(2);
    assert(third == 400);
    let last_doubling = restart_backoff_ms(9);
    assert(last_doubling == 51_200);
    let capped = restart_backoff_ms(10);
    assert(capped == 60_000);
    let far = restart_backoff_ms(u32::MAX);
    assert(far == 60_000);
}

}
