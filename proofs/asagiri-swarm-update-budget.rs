use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The newest new task has been monitored for `monitor` and the update's
// delay has passed: `now` reached their sum, or u64::MAX when it overflows.
spec fn settled(now: u64, last_new: u64, monitor: u64, update_delay: u64) -> bool {
    now as int >= last_new + monitor + update_delay || now == u64::MAX
}

// A batch may begin: nothing in flight and settled, or no new task ran yet.
spec fn may_begin(in_flight: u64, now: u64, last_new: u64, monitor: u64, update_delay: u64) -> bool {
    (in_flight == 0 && settled(now, last_new, monitor, update_delay)) || last_new == 0
}

fn update_budget(active: bool, parallelism: u64, in_flight: u64, now: u64, last_new: u64, monitor: u64, update_delay: u64) -> (result: u64)
    ensures
        !active ==> result == 0,
        active && parallelism == 0 ==> result == u64::MAX,
        active && parallelism > 0 && may_begin(in_flight, now, last_new, monitor, update_delay) && in_flight <= parallelism ==> result == parallelism - in_flight,
        active && parallelism > 0 && may_begin(in_flight, now, last_new, monitor, update_delay) && in_flight > parallelism ==> result == 0,
        active && parallelism > 0 && !may_begin(in_flight, now, last_new, monitor, update_delay) ==> result == 0,
        parallelism > 0 ==> result <= parallelism,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let idle = update_budget(false, 3, 0, 100, 0, 5, 0);
    assert(idle == 0);
    let unlimited = update_budget(true, 0, 7, 0, 50, 5, 0);
    assert(unlimited == u64::MAX);
    let first = update_budget(true, 2, 1, 0, 0, 5, 0);
    assert(first == 1);
    let over = update_budget(true, 2, 3, 0, 0, 5, 0);
    assert(over == 0);
    let monitoring = update_budget(true, 1, 0, 14, 10, 5, 0);
    assert(monitoring == 0);
    let settled_now = update_budget(true, 1, 0, 15, 10, 5, 0);
    assert(settled_now == 1);
    let delayed = update_budget(true, 1, 0, 15, 10, 5, 1);
    assert(delayed == 0);
    let busy = update_budget(true, 2, 1, 1000, 10, 5, 0);
    assert(busy == 0);
    let huge = update_budget(true, 1, 0, u64::MAX - 1, 10, u64::MAX, 0);
    assert(huge == 0);
    let at_max = update_budget(true, 1, 0, u64::MAX, 10, u64::MAX, u64::MAX);
    assert(at_max == 1);
}

}
