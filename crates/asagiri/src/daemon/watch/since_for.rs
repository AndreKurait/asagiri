//! Where a new FSEvents stream starts reading the event history.

/// FSEvents' `kFSEventStreamEventIdSinceNow`: only changes from now on.
pub(super) const SINCE_NOW: u64 = u64::MAX;

/// Where a new stream starts: after the last event the old one delivered,
/// or now if it delivered none.
pub(super) fn since_for(last: u64) -> u64 {
    if last == 0 { SINCE_NOW } else { last }
}
