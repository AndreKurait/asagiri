use vstd::prelude::*;

verus! {

/// The largest `Duration::as_nanos`: u64::MAX seconds and 999,999,999 ns.
spec fn max_duration_ns() -> int {
    18_446_744_073_709_551_615int * 1_000_000_000int + 999_999_999int
}

/* EXECUTABLE_ITEMS */

fn gave_up_ns(waited_ns: u128) -> (result: bool)
    requires
        waited_ns <= max_duration_ns(),
    ensures
        result <==> waited_ns > 9_500_000_000,
        BRIDGE_WAIT_MS == 10_000,
        BRIDGE_RETRY_MS == 500,
        BRIDGE_WAIT_MS / BRIDGE_RETRY_MS == 20,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let at_once = gave_up_ns(0);
    assert(!at_once);
    let early = gave_up_ns(30_000_000);
    assert(!early);
    let half = gave_up_ns(5_000_000_000);
    assert(!half);
    let edge = gave_up_ns(9_500_000_000);
    assert(!edge);
    let past_edge = gave_up_ns(9_500_000_001);
    assert(past_edge);
    let full = gave_up_ns(10_000_000_000);
    assert(full);
    let longest = gave_up_ns(18_446_744_073_709_551_615 * 1_000_000_000 + 999_999_999);
    assert(longest);
}

}
