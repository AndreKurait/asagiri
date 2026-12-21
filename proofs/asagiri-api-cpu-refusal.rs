use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The rules checked before the CPUs are counted, in Docker's order.
spec fn before_count(nano: i64, quota: i64, period: i64, pids: i64) -> Option<CpuRefusal> {
    if pids > 4_294_967_295 {
        Some(CpuRefusal::PidsTooLarge)
    } else if nano > 0 && period > 0 {
        Some(CpuRefusal::NanoAndPeriod)
    } else if nano > 0 && quota > 0 {
        Some(CpuRefusal::NanoAndQuota)
    } else {
        None
    }
}

/// The rules checked after the CPUs are counted (or not needed).
spec fn after_count(quota: i64, period: i64, shares: i64) -> Option<CpuRefusal> {
    if shares < 0 {
        Some(CpuRefusal::NegativeShares)
    } else if period != 0 && (period < 1000 || period > 1_000_000) {
        Some(CpuRefusal::PeriodRange)
    } else if quota > 0 && quota < 1000 {
        Some(CpuRefusal::QuotaTooSmall)
    } else {
        None
    }
}

/// NanoCpus is from 0 to this many CPUs, in billionths, exactly.
spec fn nano_fits(nano: i64, count: usize) -> bool {
    0 <= nano && nano <= count * 1_000_000_000
}

/// The whole decision once the CPUs counted are `count`.
spec fn refusal(nano: i64, quota: i64, period: i64, shares: i64, pids: i64, count: usize) -> Option<CpuRefusal> {
    if before_count(nano, quota, period, pids) is Some {
        before_count(nano, quota, period, pids)
    } else if nano != 0 && !nano_fits(nano, count) {
        Some(CpuRefusal::NanoRange(count))
    } else {
        after_count(quota, period, shares)
    }
}

fn cpu_refusal(nano: i64, quota: i64, period: i64, shares: i64, pids: i64, cpus: impl FnOnce() -> usize) -> (result: Option<CpuRefusal>)
    requires
        cpus.requires(()),
    ensures
        before_count(nano, quota, period, pids) is Some ==> result == before_count(nano, quota, period, pids),
        before_count(nano, quota, period, pids) is None && nano == 0 ==> result == after_count(quota, period, shares),
        before_count(nano, quota, period, pids) is None && nano != 0
            ==> exists|count: usize| #[trigger] cpus.ensures((), count) && result == refusal(nano, quota, period, shares, pids, count),
        result matches Some(CpuRefusal::NanoRange(count)) ==> nano != 0 && cpus.ensures((), count) && !nano_fits(nano, count),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let two = || -> (r: usize) ensures r == 2 { 2usize };
    let twelve = || -> (r: usize) ensures r == 12 { 12usize };
    // Nothing asked for, and the largest PID limit.
    let r = cpu_refusal(0, 0, 0, 0, 0, two);
    assert(r == None::<CpuRefusal>);
    let r = cpu_refusal(0, 0, 0, 0, 4_294_967_295, two);
    assert(r == None::<CpuRefusal>);
    let r = cpu_refusal(0, 0, 0, 0, -1, two);
    assert(r == None::<CpuRefusal>);
    let r = cpu_refusal(0, 0, 0, 0, 4_294_967_296, two);
    assert(r == Some(CpuRefusal::PidsTooLarge));
    // NanoCpus with a period or a quota; zero or negative ones are not set.
    let r = cpu_refusal(1, 0, 1, 0, 0, two);
    assert(r == Some(CpuRefusal::NanoAndPeriod));
    let r = cpu_refusal(1, 1, 1, 0, 0, two);
    assert(r == Some(CpuRefusal::NanoAndPeriod));
    let r = cpu_refusal(1, 1, 0, 0, 0, two);
    assert(r == Some(CpuRefusal::NanoAndQuota));
    let r = cpu_refusal(1_000_000_000, -1, 0, 0, 0, two);
    assert(r == None::<CpuRefusal>);
    // The range of NanoCpus: up to the CPUs given, exactly.
    let r = cpu_refusal(12_000_000_000, 0, 0, 0, 0, twelve);
    assert(r == None::<CpuRefusal>);
    let r = cpu_refusal(12_000_000_001, 0, 0, 0, 0, twelve);
    assert(r == Some(CpuRefusal::NanoRange(12)));
    let r = cpu_refusal(-1, 0, 0, 0, 0, twelve);
    assert(r == Some(CpuRefusal::NanoRange(12)));
    let r = cpu_refusal(i64::MIN, 0, 0, 0, 0, two);
    assert(r == Some(CpuRefusal::NanoRange(2)));
    let r = cpu_refusal(i64::MAX, 0, 0, 0, 0, two);
    assert(r == Some(CpuRefusal::NanoRange(2)));
    let r = cpu_refusal(1, 0, 0, 0, 0, two);
    assert(r == None::<CpuRefusal>);
    // Shares, period and quota bounds.
    let r = cpu_refusal(0, 0, 0, -1, 0, two);
    assert(r == Some(CpuRefusal::NegativeShares));
    let r = cpu_refusal(0, 0, 999, 0, 0, two);
    assert(r == Some(CpuRefusal::PeriodRange));
    let r = cpu_refusal(0, 0, 1000, 0, 0, two);
    assert(r == None::<CpuRefusal>);
    let r = cpu_refusal(0, 0, 1_000_000, 0, 0, two);
    assert(r == None::<CpuRefusal>);
    let r = cpu_refusal(0, 0, 1_000_001, 0, 0, two);
    assert(r == Some(CpuRefusal::PeriodRange));
    let r = cpu_refusal(0, 0, -1, 0, 0, two);
    assert(r == Some(CpuRefusal::PeriodRange));
    let r = cpu_refusal(0, 999, 0, 0, 0, two);
    assert(r == Some(CpuRefusal::QuotaTooSmall));
    let r = cpu_refusal(0, 1000, 0, 0, 0, two);
    assert(r == None::<CpuRefusal>);
    let r = cpu_refusal(0, -1, 0, 0, 0, two);
    assert(r == None::<CpuRefusal>);
    // The first broken rule is named.
    let r = cpu_refusal(-1, 0, 999, -1, 0, two);
    assert(r == Some(CpuRefusal::NanoRange(2)));
    let r = cpu_refusal(0, 999, 999, -1, 4_294_967_296, two);
    assert(r == Some(CpuRefusal::PidsTooLarge));
}

}
