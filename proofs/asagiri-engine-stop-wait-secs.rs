use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn stop_wait_secs(secs: i64) -> (result: u64)
    ensures
        secs < 0 ==> result == 31_536_000,
        0 <= secs <= 31_536_000 ==> result == secs,
        secs > 31_536_000 ==> result == 31_536_000,
        result <= 31_536_000,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let negative = stop_wait_secs(-1);
    assert(negative == 31_536_000);
    let lowest = stop_wait_secs(i64::MIN);
    assert(lowest == 31_536_000);
    let zero = stop_wait_secs(0);
    assert(zero == 0);
    let default = stop_wait_secs(10);
    assert(default == 10);
    let year = stop_wait_secs(31_536_000);
    assert(year == 31_536_000);
    let over = stop_wait_secs(31_536_001);
    assert(over == 31_536_000);
    let highest = stop_wait_secs(i64::MAX);
    assert(highest == 31_536_000);
}

}
