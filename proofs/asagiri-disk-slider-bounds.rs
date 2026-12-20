use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn slider_bounds(current_gb: u64, effective_gb: u64, floor_gb: u64, ceiling_gb: u64) -> (result: (u64, u64))
    ensures
        // The minimum is the least value at or above both the current disk and the floor.
        result.0 >= current_gb,
        result.0 >= floor_gb,
        result.0 == current_gb || result.0 == floor_gb,
        // The maximum is the least value at or above the ceiling, the minimum and the effective size.
        result.1 >= ceiling_gb,
        result.1 >= result.0,
        result.1 >= effective_gb,
        result.1 == ceiling_gb || result.1 == result.0 || result.1 == effective_gb,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // The Settings values: floor 64 GiB, ceiling 1024 GiB.
    let fresh = slider_bounds(64, 64, 64, 1024);
    assert(fresh == (64u64, 1024u64));
    let grown = slider_bounds(128, 256, 64, 1024);
    assert(grown == (128u64, 1024u64));
    let large_effective = slider_bounds(64, 2048, 64, 1024);
    assert(large_effective == (64u64, 2048u64));
    let large_current = slider_bounds(1536, 1536, 64, 1024);
    assert(large_current == (1536u64, 1536u64));
    let small_current = slider_bounds(32, 16, 64, 1024);
    assert(small_current == (64u64, 1024u64));
    let largest = slider_bounds(u64::MAX, 0, 64, 1024);
    assert(largest == (u64::MAX, u64::MAX));
}

}
