use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The exact sum, or u64::MAX when it does not fit.
spec fn saturated(out: u64, n: usize) -> int {
    if out as int + n as int > u64::MAX as int { u64::MAX as int } else { out as int + n as int }
}

fn unpack_meter_step(out: u64, over: bool, cap: u64, n: usize) -> (result: (u64, bool))
    ensures
        result.0 as int == saturated(out, n),
        result.0 >= out,
        result.1 == (over || result.0 > cap),
        over ==> result.1,
        !over && saturated(out, n) <= cap ==> !result.1,
        !over && saturated(out, n) > cap ==> result.1,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let start = unpack_meter_step(0, false, 16, 16);
    assert(start == (16u64, false));
    let one_more = unpack_meter_step(16, false, 16, 1);
    assert(one_more == (17u64, true));
    let nothing = unpack_meter_step(16, false, 16, 0);
    assert(nothing == (16u64, false));
    let sticky = unpack_meter_step(0, true, 16, 0);
    assert(sticky == (0u64, true));
    let saturates = unpack_meter_step(u64::MAX - 1, false, u64::MAX, 5);
    assert(saturates == (u64::MAX, false));
    let zero_cap = unpack_meter_step(0, false, 0, 1);
    assert(zero_cap == (1u64, true));
}

}
