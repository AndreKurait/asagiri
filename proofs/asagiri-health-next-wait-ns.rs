use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn min_int(a: int, b: int) -> int {
    if a <= b { a } else { b }
}

spec fn max_int(a: int, b: int) -> int {
    if a >= b { a } else { b }
}

/// Still in the start grace: starting, and strictly before its end.
spec fn in_grace(starting: bool, since_start_ns: u128, start_period_ns: u64) -> bool {
    starting && (since_start_ns as int) < (start_period_ns as int)
}

fn next_wait_ns(starting: bool, since_start_ns: u128, start_period_ns: u64, start_interval_ns: u64, interval_ns: u64) -> (result: u64)
    ensures
        in_grace(starting, since_start_ns, start_period_ns) ==> result as int == min_int(
            start_interval_ns as int,
            max_int(start_period_ns as int - since_start_ns as int, 1_000_000),
        ),
        !in_grace(starting, since_start_ns, start_period_ns) ==> result == interval_ns,
        result as int <= max_int(start_interval_ns as int, interval_ns as int),
        result == 0 ==> start_interval_ns == 0 || interval_ns == 0,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // Start period 10 s, start interval 1 s, interval 30 s.
    let early = next_wait_ns(true, 3_000_000_000, 10_000_000_000, 1_000_000_000, 30_000_000_000);
    assert(early == 1_000_000_000u64);
    let near_end = next_wait_ns(true, 9_400_000_000, 10_000_000_000, 1_000_000_000, 30_000_000_000);
    assert(near_end == 600_000_000u64);
    let sub_ms = next_wait_ns(true, 9_999_999_900, 10_000_000_000, 1_000_000_000, 30_000_000_000);
    assert(sub_ms == 1_000_000u64);
    let at_end = next_wait_ns(true, 10_000_000_000, 10_000_000_000, 1_000_000_000, 30_000_000_000);
    assert(at_end == 30_000_000_000u64);
    let healthy = next_wait_ns(false, 2_000_000_000, 10_000_000_000, 1_000_000_000, 30_000_000_000);
    assert(healthy == 30_000_000_000u64);
    // A default 5 s start interval is capped by a 2 s start period.
    let capped = next_wait_ns(true, 0, 2_000_000_000, 5_000_000_000, 2_000_000_000);
    assert(capped == 2_000_000_000u64);
    let no_period = next_wait_ns(true, 0, 0, 1_000_000_000, 12_000_000_000);
    assert(no_period == 12_000_000_000u64);
    let widest = next_wait_ns(true, 0, u64::MAX, u64::MAX, 0);
    assert(widest == u64::MAX);
    let far = next_wait_ns(true, u128::MAX, u64::MAX, 1, 7);
    assert(far == 7u64);
}

}
