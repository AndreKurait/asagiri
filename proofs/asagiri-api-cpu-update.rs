use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn positive(v: Option<i64>) -> bool {
    v matches Some(x) && x > 0
}

/// NanoCpus left: a positive one is taken, a negative quota clears it.
spec fn new_nano(nano: Option<i64>, quota: Option<i64>, nano_cpus: i64) -> i64 {
    if quota matches Some(q) && q < 0 {
        0
    } else if positive(nano) {
        nano->Some_0
    } else {
        nano_cpus
    }
}

/// The quota left: a nonzero one as given, else 0 after a positive NanoCpus.
spec fn new_quota(nano: Option<i64>, quota: Option<i64>, cpu_quota: i64) -> i64 {
    if quota matches Some(q) && q != 0 {
        quota->Some_0
    } else if positive(nano) {
        0
    } else {
        cpu_quota
    }
}

/// The period left: a positive one, else 0 after a positive NanoCpus.
spec fn new_period(nano: Option<i64>, period: Option<u64>, cpu_period: u32) -> int {
    if period matches Some(p) && p > 0 {
        period->Some_0 as int
    } else if positive(nano) {
        0
    } else {
        cpu_period as int
    }
}

fn cpu_update(nano: Option<i64>, quota: Option<i64>, period: Option<u64>, nano_cpus: i64, cpu_quota: i64, cpu_period: u32) -> (result: Result<(i64, i64, u32), &'static str>)
    ensures
        (period matches Some(p) && p > u32::MAX) <==> result is Err,
        result is Err ==> result->Err_0@ == "CpuPeriod is too large"@,
        result matches Ok((n, q, p)) ==> n == new_nano(nano, quota, nano_cpus)
            && q == new_quota(nano, quota, cpu_quota)
            && p as int == new_period(nano, period, cpu_period),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("CpuPeriod is too large");
    }
    // Nothing asked for, or zeros, keep what was saved.
    let r = cpu_update(None, None, None, 7, 8, 9);
    assert(r == Ok::<(i64, i64, u32), &'static str>((7, 8, 9)));
    let r = cpu_update(Some(0), Some(0), Some(0), 7, 8, 9);
    assert(r == Ok::<(i64, i64, u32), &'static str>((7, 8, 9)));
    let r = cpu_update(Some(-3), None, None, 7, 8, 9);
    assert(r == Ok::<(i64, i64, u32), &'static str>((7, 8, 9)));
    // NanoCpus replaces the quota and period.
    let r = cpu_update(Some(1_500_000_000), None, None, 0, 20000, 50000);
    assert(r == Ok::<(i64, i64, u32), &'static str>((1_500_000_000, 0, 0)));
    // A positive quota is set; a negative one is kept and clears NanoCpus.
    let r = cpu_update(None, Some(15_000), None, 0, -1, 60_000);
    assert(r == Ok::<(i64, i64, u32), &'static str>((0, 15_000, 60_000)));
    let r = cpu_update(None, Some(-1), None, 1_500_000_000, 0, 0);
    assert(r == Ok::<(i64, i64, u32), &'static str>((0, -1i64, 0)));
    // A period alone keeps the quota; it must fit in u32.
    let r = cpu_update(None, None, Some(50_000), 0, 30_000, 60_000);
    assert(r == Ok::<(i64, i64, u32), &'static str>((0, 30_000, 50_000)));
    let r = cpu_update(None, None, Some(4_294_967_295), 0, 0, 0);
    assert(r == Ok::<(i64, i64, u32), &'static str>((0, 0, u32::MAX)));
    let r = cpu_update(None, None, Some(4_294_967_296), 0, 0, 0);
    assert(r is Err);
    let r = cpu_update(Some(1), Some(2), Some(3), 0, 0, 0);
    assert(r == Ok::<(i64, i64, u32), &'static str>((1, 2, 3)));
}

}
