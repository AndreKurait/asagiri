use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The restart condition lets this ending be restarted.
spec fn condition_allows(condition: &str, last_state: &str) -> bool {
    if condition@ == "none"@ {
        false
    } else if condition@ == "on-failure"@ {
        last_state@ != "complete"@
    } else {
        true
    }
}

// The delay since the task ended has passed (its end saturating at u64::MAX).
spec fn delay_over(now: u64, ended_at: u64, delay: u64) -> bool {
    now as int >= ended_at + delay || now == u64::MAX
}

fn restart_due(last_state: &str, condition: &str, attempts: u64, max_attempts: u64, now: u64, ended_at: u64, delay: u64) -> (result: bool)
    ensures
        last_state@ == "shutdown"@ ==> result,
        last_state@ != "shutdown"@ ==> (result <==> (condition_allows(condition, last_state) && (max_attempts == 0 || attempts < max_attempts) && delay_over(now, ended_at, delay))),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("shutdown");
        reveal_strlit("failed");
        reveal_strlit("complete");
        reveal_strlit("none");
        reveal_strlit("on-failure");
        reveal_strlit("any");
        reveal_strlit("");
    }
    let on_purpose = restart_due("shutdown", "none", 9, 1, 0, u64::MAX, u64::MAX);
    assert(on_purpose);
    let none = restart_due("failed", "none", 0, 0, 100, 0, 0);
    assert(!none);
    let failed = restart_due("failed", "on-failure", 0, 0, 100, 0, 0);
    assert(failed);
    let completed = restart_due("complete", "on-failure", 0, 0, 100, 0, 0);
    assert(!completed);
    let any = restart_due("complete", "any", 0, 0, 100, 0, 0);
    assert(any);
    let unknown = restart_due("complete", "", 0, 0, 100, 0, 0);
    assert(unknown);
    let last_try = restart_due("failed", "any", 2, 3, 100, 0, 0);
    assert(last_try);
    let used_up = restart_due("failed", "any", 3, 3, 100, 0, 0);
    assert(!used_up);
    let unlimited = restart_due("failed", "any", u64::MAX, 0, 100, 0, 0);
    assert(unlimited);
    let early = restart_due("failed", "any", 0, 0, 14, 10, 5);
    assert(!early);
    let on_time = restart_due("failed", "any", 0, 0, 15, 10, 5);
    assert(on_time);
    let huge = restart_due("failed", "any", 0, 0, u64::MAX - 1, 10, u64::MAX);
    assert(!huge);
    let at_max = restart_due("failed", "any", 0, 0, u64::MAX, 10, u64::MAX);
    assert(at_max);
}

}
