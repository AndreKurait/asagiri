use vstd::prelude::*;

verus! {

// A product or sum that does not fit in u64 stands at u64::MAX.
pub open spec fn saturate(x: int) -> int {
    if x > u64::MAX as int { u64::MAX as int } else { x }
}

// The working set in bytes, saturated.
pub open spec fn working_bytes(working_kib: u64) -> int {
    saturate(working_kib as int * 1024)
}

// The pages outside MemTotal: the ceiling above the reported total, or nothing.
pub open spec fn outside_total(total_kib: u64, ceiling: u64) -> int {
    let total = saturate(total_kib as int * 1024);
    if ceiling as int > total { ceiling as int - total } else { 0 }
}

pub fn working_set_target(working_kib: u64, total_kib: u64, ceiling: u64) -> (result: u64)
    ensures
        working_bytes(working_kib) == 0 ==> result as int == 0,
        total_kib == 0 ==> result as int == working_bytes(working_kib),
        working_bytes(working_kib) != 0 && total_kib != 0
            ==> result as int == saturate(working_bytes(working_kib) + outside_total(total_kib, ceiling)),
        result as int >= working_bytes(working_kib),
        total_kib as int * 1024 >= ceiling as int ==> result as int == working_bytes(working_kib),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let gib: u64 = 1073741824;
    let ceiling: u64 = 8 * gib;
    let ordinary = working_set_target(544_764, 8_211_244, ceiling);
    assert(ordinary == 544_764u64 * 1024 + ceiling - 8_211_244u64 * 1024);
    let no_total = working_set_target(544_764, 0, ceiling);
    assert(no_total == 544_764u64 * 1024);
    let no_working = working_set_target(0, 8_211_244, ceiling);
    assert(no_working == 0);
    let huge_total = working_set_target(544_764, u64::MAX, ceiling);
    assert(huge_total == 544_764u64 * 1024);
    let above_ceiling = working_set_target(1, 9 * 1024 * 1024, ceiling);
    assert(above_ceiling == 1024);
    let one_kib_short = working_set_target(1, 8 * 1024 * 1024 - 1, ceiling);
    assert(one_kib_short == 2048);
    let huge_working = working_set_target(u64::MAX, 1, u64::MAX);
    assert(huge_working == u64::MAX);
    let sum_overflows = working_set_target(u64::MAX / 1024, 1, u64::MAX);
    assert(sum_overflows == u64::MAX);
}

}
