use vstd::prelude::*;

verus! {

// The whole milliseconds that cover `nanos`: ceil(nanos / 1_000_000).
spec fn ceil_ms(nanos: int) -> int {
    (nanos + 999_999) / 1_000_000
}

fn wait_ms_nanos(nanos: u128) -> (result: i32)
    ensures
        result as int == if ceil_ms(nanos as int) > i32::MAX as int { i32::MAX as int } else { ceil_ms(nanos as int) },
        result >= 0,
        result == 0 <==> nanos == 0,
        result < i32::MAX ==> result as int * 1_000_000 >= nanos as int,
        result > 0 && result < i32::MAX ==> (result as int - 1) * 1_000_000 < nanos as int,
        result == i32::MAX <==> nanos as int > (i32::MAX as int - 1) * 1_000_000,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = wait_ms_nanos(0);
    assert(r == 0);
    let r = wait_ms_nanos(1);
    assert(r == 1);
    let r = wait_ms_nanos(999_000);
    assert(r == 1);
    let r = wait_ms_nanos(1_000_000);
    assert(r == 1);
    let r = wait_ms_nanos(1_000_001);
    assert(r == 2);
    // The largest wait below the cap, and the first that reaches it.
    let r = wait_ms_nanos(2_147_483_646_000_000);
    assert(r == 2_147_483_646);
    let r = wait_ms_nanos(2_147_483_646_000_001);
    assert(r == i32::MAX);
    let r = wait_ms_nanos(2_147_483_647_000_000);
    assert(r == i32::MAX);
    let r = wait_ms_nanos(u128::MAX);
    assert(r == i32::MAX);
}

}
