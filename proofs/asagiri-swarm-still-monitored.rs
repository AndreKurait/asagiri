use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn still_monitored(now: u64, running_since: Option<u64>, monitor: u64) -> (result: bool)
    ensures
        running_since is None ==> result,
        forall|since: u64| running_since == Some(since) && (since + monitor) as int <= u64::MAX ==> (result <==> (now as int) < since + monitor),
        forall|since: u64| running_since == Some(since) && (since + monitor) as int > u64::MAX ==> (result <==> now < u64::MAX),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let waiting = still_monitored(0, None, 0);
    assert(waiting);
    let inside = still_monitored(14, Some(10), 5);
    assert(inside);
    let at_end = still_monitored(15, Some(10), 5);
    assert(!at_end);
    let no_monitor = still_monitored(10, Some(10), 0);
    assert(!no_monitor);
    let huge = still_monitored(u64::MAX - 1, Some(1_700_000_000_000_000_000), u64::MAX);
    assert(huge);
    let at_max = still_monitored(u64::MAX, Some(1_700_000_000_000_000_000), u64::MAX);
    assert(!at_max);
}

}
