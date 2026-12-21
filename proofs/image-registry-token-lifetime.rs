use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The registry's lifetime capped at one hour.
spec fn capped(ttl: u128) -> int {
    if ttl > 3_600_000_000_000u128 { 3_600_000_000_000int } else { ttl as int }
}

fn token_lifetime_nanos(ttl: u128) -> (result: u64)
    ensures
        result == capped(ttl) - capped(ttl) / 10,
        result <= 3_240_000_000_000u64,
        result as u128 <= ttl,
        ttl >= 3_600_000_000_000u128 ==> result == 3_240_000_000_000u64,
        ttl == 0 ==> result == 0,
        result as int * 10 >= capped(ttl) * 9,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let zero = token_lifetime_nanos(0);
    assert(zero == 0);
    let tiny = token_lifetime_nanos(9);
    assert(tiny == 9);
    let ten = token_lifetime_nanos(10);
    assert(ten == 9);
    let minute = token_lifetime_nanos(60_000_000_000);
    assert(minute == 54_000_000_000);
    let five = token_lifetime_nanos(300_000_000_000);
    assert(five == 270_000_000_000);
    let below = token_lifetime_nanos(3_599_999_999_999);
    assert(below == 3_240_000_000_000);
    let lower = token_lifetime_nanos(3_599_999_999_990);
    assert(lower == 3_239_999_999_991);
    let hour = token_lifetime_nanos(3_600_000_000_000);
    assert(hour == 3_240_000_000_000);
    let above = token_lifetime_nanos(3_600_000_000_001);
    assert(above == 3_240_000_000_000);
    // u64::MAX seconds, and Duration::MAX (u64::MAX s + 999_999_999 ns).
    let max_secs = token_lifetime_nanos(18_446_744_073_709_551_615_000_000_000);
    assert(max_secs == 3_240_000_000_000);
    let max_duration = token_lifetime_nanos(18_446_744_073_709_551_615_999_999_999);
    assert(max_duration == 3_240_000_000_000);
    let top = token_lifetime_nanos(u128::MAX);
    assert(top == 3_240_000_000_000);
}

}
