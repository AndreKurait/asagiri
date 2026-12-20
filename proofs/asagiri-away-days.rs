use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// None without a record, when the clock went back, or when fewer than
// 14 days (1_209_600_000 ms) passed; otherwise the whole days elapsed.
spec fn away_days(last_seen_ms: Option<u64>, now_ms: u64) -> Option<u64> {
    match last_seen_ms {
        None => None,
        Some(seen) => if now_ms < seen {
            None
        } else if now_ms - seen < 1_209_600_000 {
            None
        } else {
            Some(((now_ms - seen) as int / 86_400_000) as u64)
        },
    }
}

fn days(last_seen_ms: Option<u64>, now_ms: u64) -> (result: Option<u64>)
    ensures
        AFTER_MS == 1_209_600_000,
        DAY_MS == 86_400_000,
        result == away_days(last_seen_ms, now_ms),
        last_seen_ms is None ==> result is None,
        result matches Some(whole) ==> 14 <= whole,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let t: u64 = 1_800_000_000_000;
    let never = days(None, t);
    assert(never is None);
    let back = days(Some(t + 1), t);
    assert(back is None);
    let same = days(Some(t), t);
    assert(same is None);
    let short = days(Some(t), t + 1_209_599_999);
    assert(short is None);
    let exact = days(Some(t), t + 1_209_600_000);
    assert(exact == Some(14u64));
    let almost_fifteen = days(Some(t), t + 1_209_600_000 + 86_399_999);
    assert(almost_fifteen == Some(14u64));
    let thirty = days(Some(t), t + 30 * 86_400_000 + 5);
    assert(thirty == Some(30u64));
    let widest = days(Some(0), u64::MAX);
    assert(widest == Some((u64::MAX / 86_400_000) as u64));
    let backwards_far = days(Some(u64::MAX), 0);
    assert(backwards_far is None);
}

}
