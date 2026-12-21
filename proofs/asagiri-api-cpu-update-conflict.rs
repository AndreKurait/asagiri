use vstd::prelude::*;

verus! {

// A request field asks for a change exactly when it is an integer above zero.
spec fn sets(v: Option<i64>) -> bool {
    match v {
        Some(x) => x > 0,
        None => false,
    }
}

spec fn named(result: Option<&'static str>, text: &'static str) -> bool {
    result.is_some() && result.unwrap()@ == text@
}

fn cpu_update_conflict(nano: Option<i64>, period: Option<i64>, quota: Option<i64>, saved_period: u32, saved_quota: i64, saved_nano: i64) -> (result: Option<&'static str>)
    ensures
        sets(nano) && saved_period > 0
            ==> named(result, "Nano CPUs cannot be updated as CPU Period has already been set"),
        sets(nano) && saved_period == 0 && saved_quota > 0
            ==> named(result, "Nano CPUs cannot be updated as CPU Quota has already been set"),
        !(sets(nano) && (saved_period > 0 || saved_quota > 0)) && sets(period) && saved_nano > 0
            ==> named(result, "CPU Period cannot be updated as NanoCPUs has already been set"),
        !(sets(nano) && (saved_period > 0 || saved_quota > 0)) && !(sets(period) && saved_nano > 0) && sets(quota) && saved_nano > 0
            ==> named(result, "CPU Quota cannot be updated as NanoCPUs has already been set"),
        result.is_none() <==> (
            !(sets(nano) && (saved_period > 0 || saved_quota > 0))
            && !((sets(period) || sets(quota)) && saved_nano > 0)
        ),
        saved_nano <= 0 && !sets(nano) ==> result.is_none(),
        !sets(nano) && !sets(period) && !sets(quota) ==> result.is_none(),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("Nano CPUs cannot be updated as CPU Period has already been set");
        reveal_strlit("Nano CPUs cannot be updated as CPU Quota has already been set");
        reveal_strlit("CPU Period cannot be updated as NanoCPUs has already been set");
        reveal_strlit("CPU Quota cannot be updated as NanoCPUs has already been set");
    }
    // Saved --cpus: a quota or a period is refused; -1 and 0 ask for nothing.
    let r = cpu_update_conflict(None, None, Some(20000), 0, 0, 1_500_000_000);
    assert(named(r, "CPU Quota cannot be updated as NanoCPUs has already been set"));
    let r = cpu_update_conflict(None, Some(50000), None, 0, 0, 1_500_000_000);
    assert(named(r, "CPU Period cannot be updated as NanoCPUs has already been set"));
    let r = cpu_update_conflict(None, Some(1), Some(1), 0, 0, 1);
    assert(named(r, "CPU Period cannot be updated as NanoCPUs has already been set"));
    let r = cpu_update_conflict(Some(2_000_000_000), Some(0), Some(-1), 0, 0, 1_500_000_000);
    assert(r.is_none());
    // Saved quota: --cpus is refused, a quota and period are not.
    let r = cpu_update_conflict(Some(1_000_000_000), None, None, 0, 20000, 0);
    assert(named(r, "Nano CPUs cannot be updated as CPU Quota has already been set"));
    let r = cpu_update_conflict(None, Some(50000), Some(30000), 0, 20000, 0);
    assert(r.is_none());
    // Saved period wins over saved quota.
    let r = cpu_update_conflict(Some(1), None, None, 60000, 15000, 0);
    assert(named(r, "Nano CPUs cannot be updated as CPU Period has already been set"));
    let r = cpu_update_conflict(Some(1), None, None, 1, -1, 0);
    assert(named(r, "Nano CPUs cannot be updated as CPU Period has already been set"));
    // Nothing set or nothing saved.
    let r = cpu_update_conflict(None, None, None, u32::MAX, i64::MAX, i64::MAX);
    assert(r.is_none());
    let r = cpu_update_conflict(Some(i64::MAX), Some(i64::MAX), Some(i64::MAX), 0, 0, 0);
    assert(r.is_none());
    let r = cpu_update_conflict(Some(i64::MIN), Some(0), Some(i64::MIN), u32::MAX, i64::MAX, i64::MAX);
    assert(r.is_none());
    assert("CPU Period cannot be updated as NanoCPUs has already been set"@ != "CPU Quota cannot be updated as NanoCPUs has already been set"@);
    assert("Nano CPUs cannot be updated as CPU Period has already been set"@ != "Nano CPUs cannot be updated as CPU Quota has already been set"@);
}

}
