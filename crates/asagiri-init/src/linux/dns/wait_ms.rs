//! A wait of `nanos` nanoseconds in whole milliseconds for `poll`, rounded
//! up (a wake-up a fraction of a millisecond early would find nothing due
//! and poll again at once) and capped at `i32::MAX`.

pub(super) fn wait_ms_nanos(nanos: u128) -> i32 {
    let mut ms = nanos / 1_000_000;
    if nanos % 1_000_000 != 0 {
        ms += 1;
    }
    ms.min(i32::MAX as u128) as i32
}
