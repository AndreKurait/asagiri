use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn next_backoff(failed_before: bool, was: u64) -> (result: (u64, bool))
    ensures
        // A start after one that did not fail: the first back-off again.
        !failed_before ==> result.0 == RETRY_AFTER_SECS,
        // A start after a failed one: double the back-off, never above the longest.
        failed_before && 2 * was <= RETRY_MOST_SECS ==> result.0 == 2 * was,
        failed_before && 2 * was > RETRY_MOST_SECS ==> result.0 == RETRY_MOST_SECS,
        // From any back-off in range the next one stays in range.
        RETRY_AFTER_SECS <= was <= RETRY_MOST_SECS ==> RETRY_AFTER_SECS <= result.0 <= RETRY_MOST_SECS,
        // The "keeps failing" note: exactly when the longest back-off is first reached.
        result.1 == (result.0 == RETRY_MOST_SECS && was < RETRY_MOST_SECS),
{
/* EXECUTABLE_BODY */
}

fn main() {
    assert(RETRY_AFTER_SECS == 5 && RETRY_MOST_SECS == 300);
    // Failed starts in a row from the first back-off: 5, 10, 20, 40, 80, 160, 300, 300.
    let (b, n) = next_backoff(true, 5);
    assert(b == 10 && !n);
    let (b, n) = next_backoff(true, b);
    assert(b == 20 && !n);
    let (b, n) = next_backoff(true, b);
    assert(b == 40 && !n);
    let (b, n) = next_backoff(true, b);
    assert(b == 80 && !n);
    let (b, n) = next_backoff(true, b);
    assert(b == 160 && !n);
    let (b, n) = next_backoff(true, b);
    assert(b == 300 && n);
    let (b, n) = next_backoff(true, b);
    assert(b == 300 && !n);
    // The doubling boundary: 150 doubles to exactly the longest, 151 is held there.
    let (b, n) = next_backoff(true, 150);
    assert(b == 300 && n);
    let (b, n) = next_backoff(true, 151);
    assert(b == 300 && n);
    // No overflow far above the range.
    let (b, n) = next_backoff(true, u64::MAX);
    assert(b == 300 && !n);
    // A start that did not follow a failure resets, wherever the back-off was.
    let (b, n) = next_backoff(false, 300);
    assert(b == 5 && !n);
    let (b, n) = next_backoff(false, 0);
    assert(b == 5 && !n);
    let (b, n) = next_backoff(true, 0);
    assert(b == 0 && !n);
}

}
