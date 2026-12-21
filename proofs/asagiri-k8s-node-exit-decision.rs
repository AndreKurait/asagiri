use vstd::prelude::*;

verus! {

// Status names a container that is not running.
spec fn stopped_status(status: Option<&str>) -> bool {
    match status {
        Some(s) => s@ == "exited"@ || s@ == "dead"@ || s@ == "created"@,
        None => false,
    }
}

// Restarted since the wait began: both counts known, the current one larger.
spec fn restarted(initial: Option<u64>, now: Option<u64>) -> bool {
    match (initial, now) {
        (Some(base), Some(cur)) => cur > base,
        _ => false,
    }
}

fn node_exit_decision(running: Option<bool>, status: Option<&str>, exit_code: i64, initial_restarts: Option<u64>, restarts: Option<u64>) -> (result: Option<i64>)
    ensures
        result == (if running == Some(false) || stopped_status(status) || restarted(initial_restarts, restarts) {
            Some(exit_code)
        } else {
            None::<i64>
        }),
        result matches Some(code) ==> code == exit_code,
        running == Some(true) && !stopped_status(status) && initial_restarts is None ==> result is None,
        running != Some(false) && !stopped_status(status) && (restarts matches Some(cur) && initial_restarts matches Some(base) && cur <= base) ==> result is None,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("exited");
        reveal_strlit("dead");
        reveal_strlit("created");
        reveal_strlit("running");
        reveal_strlit("restarting");
    }
    let exited = node_exit_decision(Some(false), Some("exited"), 137, Some(0), Some(0));
    assert(exited == Some(137i64));
    let not_running = node_exit_decision(Some(false), None, -1, None, None);
    assert(not_running == Some(-1i64));
    let dead = node_exit_decision(None, Some("dead"), 1, None, None);
    assert(dead == Some(1i64));
    let created = node_exit_decision(Some(true), Some("created"), 0, None, None);
    assert(created == Some(0i64));
    let up = node_exit_decision(Some(true), Some("running"), 0, Some(2), Some(2));
    assert(up == None::<i64>);
    let restarting = node_exit_decision(Some(true), Some("restarting"), 0, None, Some(5));
    assert(restarting == None::<i64>);
    let crashed = node_exit_decision(Some(true), Some("running"), 2, Some(2), Some(3));
    assert(crashed == Some(2i64));
    let fewer = node_exit_decision(Some(true), Some("running"), 2, Some(3), Some(2));
    assert(fewer == None::<i64>);
    let top = node_exit_decision(Some(true), Some("running"), i64::MIN, Some(u64::MAX - 1), Some(u64::MAX));
    assert(top == Some(i64::MIN));
    let unknown = node_exit_decision(None, None, 9, Some(0), None);
    assert(unknown == None::<i64>);
}

}
