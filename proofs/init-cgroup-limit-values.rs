use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// `max` for no limit (zero), the number otherwise.
spec fn max_or(n: int) -> Limit {
    if n == 0 { Limit::Max } else { Limit::Value(n as u64) }
}

// `--memory-swap` asks for memory plus swap; it needs a memory limit no larger than itself.
spec fn swap_refused(memory_max: u64, memory_swap: i64) -> bool {
    memory_swap > 0 && (memory_max == 0 || (memory_swap as int) < (memory_max as int))
}

spec fn swap_limit(memory_max: u64, memory_swap: i64) -> Limit {
    if memory_swap < 0 || (memory_swap == 0 && memory_max == 0) {
        Limit::Max
    } else if memory_swap == 0 {
        Limit::Value(memory_max)
    } else {
        Limit::Value((memory_swap - memory_max) as u64)
    }
}

spec fn weight(cpu_weight: u32) -> u32 {
    if cpu_weight == 0 { 100 } else if cpu_weight > 10_000 { 10_000 } else { cpu_weight }
}

fn limit_values(memory_max: u64, memory_swap: i64, cpu_quota: u64, cpu_period: u32, cpu_weight: u32, pids_max: u32) -> (result: Option<LimitValues>)
    ensures
        result.is_none() == swap_refused(memory_max, memory_swap),
        result matches Some(v) ==> v.memory_max == max_or(memory_max as int),
        result matches Some(v) ==> v.memory_swap_max == swap_limit(memory_max, memory_swap),
        result matches Some(v) ==> v.cpu_quota == max_or(cpu_quota as int),
        result matches Some(v) ==> v.cpu_period == (if cpu_period == 0 { 100_000u32 } else { cpu_period }),
        result matches Some(v) ==> v.cpu_weight == weight(cpu_weight),
        result matches Some(v) ==> v.pids_max == max_or(pids_max as int),
        result matches Some(v) ==> 1 <= v.cpu_weight <= 10_000 && v.cpu_period > 0,
        // A swap allowance on top of a memory limit adds up to exactly the request.
        memory_swap > 0 ==> (result matches Some(v) ==> memory_max > 0 && memory_swap as int >= memory_max as int
            && v.memory_swap_max == Limit::Value((memory_swap - memory_max) as u64)
            && memory_max as int + (memory_swap - memory_max) == memory_swap as int),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let none = limit_values(0, 0, 0, 0, 0, 0);
    assert(none == Some(LimitValues {
        memory_max: Limit::Max, memory_swap_max: Limit::Max, cpu_quota: Limit::Max,
        cpu_period: 100_000, cpu_weight: 100, pids_max: Limit::Max,
    }));
    let docker = limit_values(64, 128, 50_000, 100_000, 250, 64);
    assert(docker == Some(LimitValues {
        memory_max: Limit::Value(64), memory_swap_max: Limit::Value(64), cpu_quota: Limit::Value(50_000),
        cpu_period: 100_000, cpu_weight: 250, pids_max: Limit::Value(64),
    }));
    let no_swap = limit_values(64, 64, 0, 0, 1, 0);
    assert(no_swap matches Some(v) && v.memory_swap_max == Limit::Value(0) && v.cpu_weight == 1);
    let default_swap = limit_values(64, 0, 0, 0, 10_000, 0);
    assert(default_swap matches Some(v) && v.memory_swap_max == Limit::Value(64) && v.cpu_weight == 10_000);
    let unlimited = limit_values(64, -1, 0, 0, 10_001, u32::MAX);
    assert(unlimited matches Some(v) && v.memory_swap_max == Limit::Max && v.cpu_weight == 10_000
        && v.pids_max == Limit::Value(4_294_967_295));
    let widest = limit_values(1, i64::MAX, u64::MAX, u32::MAX, u32::MAX, 1);
    assert(widest matches Some(v) && v.memory_swap_max == Limit::Value(9_223_372_036_854_775_806)
        && v.cpu_quota == Limit::Value(u64::MAX) && v.cpu_period == u32::MAX);
    let below = limit_values(64, 63, 0, 0, 0, 0);
    assert(below.is_none());
    let without_memory = limit_values(0, 1, 0, 0, 0, 0);
    assert(without_memory.is_none());
    let huge_memory = limit_values(u64::MAX, i64::MAX, 0, 0, 0, 0);
    assert(huge_memory.is_none());
}

}
