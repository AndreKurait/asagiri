use vstd::prelude::*;

verus! {

fn memory_swap_reported(memory_max: u64, memory_swap: i64) -> (result: i64)
    ensures
        memory_max > 0 && memory_swap == 0 && 2 * memory_max <= i64::MAX ==> result == 2 * memory_max,
        memory_max > 0 && memory_swap == 0 && 2 * memory_max > i64::MAX ==> result == i64::MAX,
        !(memory_max > 0 && memory_swap == 0) ==> result == memory_swap,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let unset = memory_swap_reported(0, 0);
    assert(unset == 0);
    let doubled = memory_swap_reported(1_073_741_824, 0);
    assert(doubled == 2_147_483_648);
    let unlimited = memory_swap_reported(1_073_741_824, -1);
    assert(unlimited == -1);
    let given = memory_swap_reported(1_073_741_824, 3_221_225_472);
    assert(given == 3_221_225_472);
    let no_memory = memory_swap_reported(0, 5);
    assert(no_memory == 5);
    let largest_doubled = memory_swap_reported(0x3fff_ffff_ffff_ffff, 0);
    assert(largest_doubled == 0x7fff_ffff_ffff_fffe);
    let saturated = memory_swap_reported(0x4000_0000_0000_0000, 0);
    assert(saturated == i64::MAX);
    let beyond_i64 = memory_swap_reported(u64::MAX, 0);
    assert(beyond_i64 == i64::MAX);
}

}
