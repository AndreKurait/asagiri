//! The wait before the next health probe, in nanoseconds: while starting
//! inside the start period, the start interval capped to what remains of the
//! start period (floored at 1 ms so clock skew never spins), and the interval
//! otherwise.

/// The shortest wait inside the start period: 1 ms.
pub(super) const MIN_REMAINING_NS: u64 = 1_000_000;

pub(super) fn next_wait_ns(starting: bool, since_start_ns: u128, start_period_ns: u64, start_interval_ns: u64, interval_ns: u64) -> u64 {
    if starting && since_start_ns < start_period_ns as u128 {
        let remaining = (start_period_ns as u128 - since_start_ns) as u64;
        let floored = if remaining < MIN_REMAINING_NS { MIN_REMAINING_NS } else { remaining };
        if start_interval_ns < floored { start_interval_ns } else { floored }
    } else {
        interval_ns
    }
}
