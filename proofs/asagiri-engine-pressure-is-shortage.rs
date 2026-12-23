use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// `H(C) = (C / 4).clamp(512 MiB, 2 GiB)`.
spec fn headroom(ceiling: u64) -> int {
    let quarter = ceiling as int / 4;
    if quarter < 536_870_912 { 536_870_912 } else if quarter > 2_147_483_648 { 2_147_483_648 } else { quarter }
}

/// The settle window's floor: the larger of 256 MiB and half the headroom.
spec fn critical(ceiling: u64) -> int {
    let half = headroom(ceiling) / 2;
    if half > 268_435_456 { half } else { 268_435_456 }
}

fn pressure_is_shortage(ceiling: u64, avail: u64, mem_stall: u64, settling: bool) -> (result: bool)
    ensures
        avail >= headroom(ceiling) ==> !result,
        avail < headroom(ceiling) && !settling ==> result,
        avail < headroom(ceiling) && settling ==> result == (avail < critical(ceiling) || mem_stall > 0),
        result ==> avail < 2_147_483_648,
        avail < 268_435_456 ==> result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let gib: u64 = 1_073_741_824;
    let ceiling = 8 * gib;
    let headroom_now = pressure_is_shortage(ceiling, 2 * gib, 0, false);
    assert(!headroom_now);
    let plenty = pressure_is_shortage(ceiling, 3 * gib, 0, false);
    assert(!plenty);
    let short = pressure_is_shortage(ceiling, 2 * gib - 1, 0, false);
    assert(short);
    let mild = pressure_is_shortage(ceiling, gib + 1, 0, true);
    assert(!mild);
    let half = pressure_is_shortage(ceiling, gib, 0, true);
    assert(!half);
    let under_half = pressure_is_shortage(ceiling, gib - 1, 0, true);
    assert(under_half);
    let small_floor = pressure_is_shortage(gib, 268_435_456, 0, true);
    assert(!small_floor);
    let small_under = pressure_is_shortage(gib, (268_435_456) - 1, 0, true);
    assert(small_under);
    let full_stall = pressure_is_shortage(ceiling, gib + 1, 1, true);
    assert(full_stall);
    let tiny_ceiling = pressure_is_shortage(0, 536_870_912 - 1, 0, false);
    assert(tiny_ceiling);
    let tiny_ceiling_at = pressure_is_shortage(0, 536_870_912, 0, false);
    assert(!tiny_ceiling_at);
    let huge = pressure_is_shortage(u64::MAX, u64::MAX, u64::MAX, true);
    assert(!huge);
}

}
