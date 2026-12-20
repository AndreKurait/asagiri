use vstd::prelude::*;

verus! {

fn swap_limit_refused(memory_max: u64, memory_swap: i64) -> (result: bool)
    ensures
        memory_swap <= 0 ==> !result,
        memory_swap > 0 && memory_max == 0 ==> result,
        memory_swap > 0 && memory_max > 0 ==> (result <==> (memory_swap as int) < (memory_max as int)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let unset = swap_limit_refused(0, 0);
    assert(!unset);
    let unlimited = swap_limit_refused(0, -1);
    assert(!unlimited);
    let lowest = swap_limit_refused(1_073_741_824, i64::MIN);
    assert(!lowest);
    let without_memory = swap_limit_refused(0, 1);
    assert(without_memory);
    let below = swap_limit_refused(1_073_741_824, 1_073_741_823);
    assert(below);
    let equal = swap_limit_refused(1_073_741_824, 1_073_741_824);
    assert(!equal);
    let above = swap_limit_refused(1_073_741_824, 2_147_483_648);
    assert(!above);
    let largest = swap_limit_refused(u64::MAX, i64::MAX);
    assert(largest);
}

}
