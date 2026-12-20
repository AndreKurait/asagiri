use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The lastSeen from before a showing counts when the check comes at most
// 900_000 ms (15 minutes) after it, the clock not set back; the saved one
// counts otherwise.
spec fn counted(saved: Option<u64>, shown: Option<(Option<u64>, u64)>, now_ms: u64) -> Option<u64> {
    match shown {
        Some((before, at)) => if at <= now_ms && now_ms - at <= 900_000 { before } else { saved },
        None => saved,
    }
}

fn pick(saved: Option<u64>, shown: Option<(Option<u64>, u64)>, now_ms: u64) -> (result: Option<u64>)
    ensures
        GRACE_MS == 900_000,
        result == counted(saved, shown, now_ms),
        shown is None ==> result == saved,
        result == saved || (shown matches Some((before, _)) && result == before),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let t: u64 = 1_800_000_000_000;
    let old = Some(t - 16 * 86_400_000);
    let soon = pick(Some(t), Some((old, t)), t + 2_000);
    assert(soon == old);
    let at_once = pick(Some(t), Some((old, t)), t);
    assert(at_once == old);
    let edge = pick(Some(t), Some((old, t)), t + 900_000);
    assert(edge == old);
    let late = pick(Some(t), Some((old, t)), t + 900_001);
    assert(late == Some(t));
    let back = pick(Some(t), Some((old, t)), t - 1);
    assert(back == Some(t));
    let never = pick(Some(t), Some((None, t)), t + 1);
    assert(never is None);
    let none_shown = pick(Some(t), None, t + 1);
    assert(none_shown == Some(t));
    let nothing = pick(None, None, t);
    assert(nothing is None);
    let far = pick(Some(1), Some((Some(2), 0)), u64::MAX);
    assert(far == Some(1u64));
}

}
