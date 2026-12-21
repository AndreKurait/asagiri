use vstd::prelude::*;

verus! {

/// The swap asked for: zero asks for nothing.
spec fn asked_swap(swap: Option<i64>) -> Option<i64> {
    if swap == Some(0i64) { None } else { swap }
}

/// The memory limit the request leaves.
spec fn new_max(memory: Option<u64>, memory_max: u64) -> u64 {
    match memory {
        Some(m) => if m > 0 { m } else { memory_max },
        None => memory_max,
    }
}

/// Which of Docker's rules the request breaks first: 0 none, 1 a larger
/// memory limit than the saved combined limit with no new swap, 2 a swap
/// limit with no memory limit, 3 a swap limit under the memory limit.
spec fn rule(memory: Option<u64>, swap: Option<i64>, memory_max: u64, memory_swap: i64) -> int {
    let max = new_max(memory, memory_max);
    if (memory matches Some(m) && m > 0 && asked_swap(swap) is None && memory_swap > 0 && m > memory_swap) {
        1
    } else if (asked_swap(swap) matches Some(s) && s > 0 && max == 0) {
        2
    } else if (asked_swap(swap) matches Some(s) && s > 0 && s < max) {
        3
    } else {
        0
    }
}

/// The combined limit the request leaves: as given, at least -1.
spec fn new_total(swap: Option<i64>, memory_swap: i64) -> i64 {
    match asked_swap(swap) {
        Some(s) => if s < -1 { -1i64 } else { s },
        None => memory_swap,
    }
}

spec fn refused(result: Result<(u64, i64), &'static str>, text: &'static str) -> bool {
    result is Err && result->Err_0@ == text@
}

fn memory_update(memory: Option<u64>, swap: Option<i64>, memory_max: u64, memory_swap: i64) -> (result: Result<(u64, i64), &'static str>)
    ensures
        rule(memory, swap, memory_max, memory_swap) == 0
            <==> result == Ok::<(u64, i64), &'static str>((new_max(memory, memory_max), new_total(swap, memory_swap))),
        rule(memory, swap, memory_max, memory_swap) == 1
            ==> refused(result, "Memory limit should be smaller than already set memoryswap limit, update the memoryswap at the same time"),
        rule(memory, swap, memory_max, memory_swap) == 2
            ==> refused(result, "You should always set the Memory limit when using Memoryswap limit, see usage"),
        rule(memory, swap, memory_max, memory_swap) == 3
            ==> refused(result, "Minimum memoryswap limit should be larger than memory limit, see usage"),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("Memory limit should be smaller than already set memoryswap limit, update the memoryswap at the same time");
        reveal_strlit("You should always set the Memory limit when using Memoryswap limit, see usage");
        reveal_strlit("Minimum memoryswap limit should be larger than memory limit, see usage");
    }
    // Nothing asked for keeps what was saved; zero is nothing.
    let r = memory_update(None, None, 100, 200);
    assert(r == Ok::<(u64, i64), &'static str>((100, 200)));
    let r = memory_update(Some(0), Some(0), 100, 200);
    assert(r == Ok::<(u64, i64), &'static str>((100, 200)));
    // A memory limit up to the saved combined limit; above it only with swap.
    let r = memory_update(Some(200), None, 100, 200);
    assert(r == Ok::<(u64, i64), &'static str>((200, 200)));
    let r = memory_update(Some(201), None, 100, 200);
    assert(refused(r, "Memory limit should be smaller than already set memoryswap limit, update the memoryswap at the same time"));
    let r = memory_update(Some(201), Some(300), 100, 200);
    assert(r == Ok::<(u64, i64), &'static str>((201, 300)));
    let r = memory_update(Some(u64::MAX), None, 100, -1);
    assert(r == Ok::<(u64, i64), &'static str>((u64::MAX, -1i64)));
    // Swap needs a memory limit and is at least it; -1 and below are unlimited.
    let r = memory_update(None, Some(300), 0, 0);
    assert(refused(r, "You should always set the Memory limit when using Memoryswap limit, see usage"));
    let r = memory_update(Some(100), Some(99), 0, 0);
    assert(refused(r, "Minimum memoryswap limit should be larger than memory limit, see usage"));
    let r = memory_update(Some(100), Some(100), 0, 0);
    assert(r == Ok::<(u64, i64), &'static str>((100, 100)));
    let r = memory_update(None, Some(-5), 0, 0);
    assert(r == Ok::<(u64, i64), &'static str>((0, -1i64)));
    let r = memory_update(None, Some(i64::MIN), 100, 200);
    assert(r == Ok::<(u64, i64), &'static str>((100, -1i64)));
    let r = memory_update(None, Some(i64::MAX), u64::MAX, 0);
    assert(refused(r, "Minimum memoryswap limit should be larger than memory limit, see usage"));
}

}
