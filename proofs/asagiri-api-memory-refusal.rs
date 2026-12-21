use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// Which of Docker's memory rules the request breaks first: 0 for none,
/// 1 a memory limit under 6 MiB (or negative), 2 a swap limit under the
/// memory limit, 3 a swap limit with no memory limit on a create, 4 a
/// reservation under 6 MiB, 5 a reservation above the memory limit.
spec fn rule(memory: i64, swap: i64, reservation: i64, update: bool) -> int {
    if memory != 0 && memory < 6 * 1024 * 1024 {
        1
    } else if memory > 0 && swap > 0 && swap < memory {
        2
    } else if memory == 0 && swap > 0 && !update {
        3
    } else if reservation > 0 && reservation < 6 * 1024 * 1024 {
        4
    } else if memory > 0 && reservation > memory {
        5
    } else {
        0
    }
}

spec fn named(result: Option<&'static str>, text: &'static str) -> bool {
    result.is_some() && result.unwrap()@ == text@
}

fn memory_refusal(memory: i64, swap: i64, reservation: i64, update: bool) -> (result: Option<&'static str>)
    ensures
        result.is_none() <==> rule(memory, swap, reservation, update) == 0,
        rule(memory, swap, reservation, update) == 1 ==> named(result, "Minimum memory limit allowed is 6MB"),
        rule(memory, swap, reservation, update) == 2 ==> named(result, "Minimum memoryswap limit should be larger than memory limit, see usage"),
        rule(memory, swap, reservation, update) == 3 ==> named(result, "You should always set the Memory limit when using Memoryswap limit, see usage"),
        rule(memory, swap, reservation, update) == 4 ==> named(result, "Minimum memory reservation allowed is 6MB"),
        rule(memory, swap, reservation, update) == 5 ==> named(result, "Minimum memory limit can not be less than memory reservation limit, see usage"),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("Minimum memory limit allowed is 6MB");
        reveal_strlit("Minimum memoryswap limit should be larger than memory limit, see usage");
        reveal_strlit("You should always set the Memory limit when using Memoryswap limit, see usage");
        reveal_strlit("Minimum memory reservation allowed is 6MB");
        reveal_strlit("Minimum memory limit can not be less than memory reservation limit, see usage");
    }
    const MIB: i64 = 1024 * 1024;
    // Nothing asked for, and the smallest memory limit.
    let r = memory_refusal(0, 0, 0, false);
    assert(r.is_none());
    let r = memory_refusal(6 * MIB, 0, 0, false);
    assert(r.is_none());
    // One byte under 6 MiB, and any negative limit, are refused.
    let r = memory_refusal(6 * MIB - 1, 0, 0, false);
    assert(named(r, "Minimum memory limit allowed is 6MB"));
    let r = memory_refusal(-1, 0, 0, false);
    assert(named(r, "Minimum memory limit allowed is 6MB"));
    let r = memory_refusal(i64::MIN, 0, 0, false);
    assert(named(r, "Minimum memory limit allowed is 6MB"));
    // Swap equal to the memory is taken, one byte less is not; -1 is unlimited.
    let r = memory_refusal(64 * MIB, 64 * MIB, 0, false);
    assert(r.is_none());
    let r = memory_refusal(64 * MIB, 64 * MIB - 1, 0, false);
    assert(named(r, "Minimum memoryswap limit should be larger than memory limit, see usage"));
    let r = memory_refusal(64 * MIB, -1, 0, false);
    assert(r.is_none());
    // Swap without memory: refused on a create, taken on an update.
    let r = memory_refusal(0, 64 * MIB, 0, false);
    assert(named(r, "You should always set the Memory limit when using Memoryswap limit, see usage"));
    let r = memory_refusal(0, 64 * MIB, 0, true);
    assert(r.is_none());
    // A reservation: 6 MiB at least, none when negative, not above the memory.
    let r = memory_refusal(0, 0, 6 * MIB - 1, false);
    assert(named(r, "Minimum memory reservation allowed is 6MB"));
    let r = memory_refusal(0, 0, 6 * MIB, false);
    assert(r.is_none());
    let r = memory_refusal(0, 0, -1, false);
    assert(r.is_none());
    let r = memory_refusal(64 * MIB, 0, 64 * MIB, false);
    assert(r.is_none());
    let r = memory_refusal(64 * MIB, 0, 64 * MIB + 1, false);
    assert(named(r, "Minimum memory limit can not be less than memory reservation limit, see usage"));
    let r = memory_refusal(0, 0, i64::MAX, false);
    assert(r.is_none());
    // The first broken rule is named.
    let r = memory_refusal(1, 0, 1, true);
    assert(named(r, "Minimum memory limit allowed is 6MB"));
    let r = memory_refusal(64 * MIB, 8 * MIB, 128 * MIB, false);
    assert(named(r, "Minimum memoryswap limit should be larger than memory limit, see usage"));
}

}
