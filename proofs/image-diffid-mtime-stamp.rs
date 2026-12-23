use vstd::prelude::*;

verus! {

// The signed distance from the epoch in nanoseconds.
spec fn signed_nanos(secs: u64, nanos: u32, before_epoch: bool) -> int {
    if before_epoch { -(secs * 1_000_000_000 + nanos) } else { secs * 1_000_000_000 + nanos }
}

fn mtime_stamp(secs: u64, nanos: u32, before_epoch: bool) -> (result: Option<(i64, u32)>)
    requires
        nanos < 1_000_000_000,
    ensures
        (result is None) == (secs > i64::MAX || (before_epoch && nanos > 0 && secs == i64::MAX)),
        forall|s: i64, n: u32| result == Some((s, n)) ==> n < 1_000_000_000,
        forall|s: i64, n: u32| result == Some((s, n))
            ==> s * 1_000_000_000 + n == signed_nanos(secs, nanos, before_epoch),
        !before_epoch && secs <= i64::MAX ==> result == Some((secs as i64, nanos)),
        before_epoch && nanos == 0 && secs <= i64::MAX ==> result == Some(((-(secs as int)) as i64, 0u32)),
        before_epoch && nanos > 0 && secs < i64::MAX
            ==> result == Some(((-(secs as int) - 1) as i64, (1_000_000_000 - nanos) as u32)),
{
/* EXECUTABLE_BODY */
}

// Two stamps that are equal stand for the same instant.
proof fn same_stamp_same_time(s: int, n: int, t: int, m: int)
    requires
        0 <= n < 1_000_000_000,
        0 <= m < 1_000_000_000,
        s * 1_000_000_000 + n == t * 1_000_000_000 + m,
    ensures
        s == t && n == m,
{
    assert(s == t) by (nonlinear_arith)
        requires
            0 <= n < 1_000_000_000,
            0 <= m < 1_000_000_000,
            s * 1_000_000_000 + n == t * 1_000_000_000 + m;
}

fn main() {
    let epoch = mtime_stamp(0, 0, false);
    assert(epoch == Some((0i64, 0u32)));
    let after = mtime_stamp(5, 7, false);
    assert(after == Some((5i64, 7u32)));
    let before_whole = mtime_stamp(5, 0, true);
    assert(before_whole == Some((-5i64, 0u32)));
    // 1.25 s before the epoch is -2 s + 0.75 s.
    let before_part = mtime_stamp(1, 250_000_000, true);
    assert(before_part == Some((-2i64, 750_000_000u32)));
    let just_before = mtime_stamp(0, 1, true);
    assert(just_before == Some((-1i64, 999_999_999u32)));
    let last = mtime_stamp(9_223_372_036_854_775_807, 999_999_999, false);
    assert(last == Some((9_223_372_036_854_775_807i64, 999_999_999u32)));
    let too_late = mtime_stamp(9_223_372_036_854_775_808, 0, false);
    assert(too_late is None);
    let earliest_whole = mtime_stamp(9_223_372_036_854_775_807, 0, true);
    assert(earliest_whole == Some((-9_223_372_036_854_775_807i64, 0u32)));
    let too_early = mtime_stamp(9_223_372_036_854_775_807, 1, true);
    assert(too_early is None);
    let earliest = mtime_stamp(9_223_372_036_854_775_806, 1, true);
    assert(earliest == Some((-9_223_372_036_854_775_807i64, 999_999_999u32)));
    let far = mtime_stamp(u64::MAX, 0, true);
    assert(far is None);
    proof {
        same_stamp_same_time(-2, 750_000_000, -2, 750_000_000);
    }
}

}
