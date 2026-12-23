//! The settings a healthcheck runs with, in nanoseconds: each duration field
//! that is 0 (or negative) takes Docker's default, and retries is Docker's
//! default when not positive and capped at `u32::MAX` otherwise.

/// Docker's interval for a field left at 0: 30 s.
pub(super) const DEFAULT_INTERVAL_NS: u64 = 30_000_000_000;
/// Docker's timeout for a field left at 0: 30 s.
pub(super) const DEFAULT_TIMEOUT_NS: u64 = 30_000_000_000;
/// Docker's start period for a field left at 0: none.
pub(super) const DEFAULT_START_PERIOD_NS: u64 = 0;
/// Docker's start interval for a field left at 0: 5 s.
pub(super) const DEFAULT_START_INTERVAL_NS: u64 = 5_000_000_000;
/// Docker's retries for a field left at 0.
pub(super) const DEFAULT_RETRIES: u32 = 3;

pub(super) fn effective_settings(interval: i64, timeout: i64, start_period: i64, start_interval: i64, retries: i64) -> (u64, u64, u64, u64, u32) {
    let interval_ns = if interval <= 0 { DEFAULT_INTERVAL_NS } else { interval as u64 };
    let timeout_ns = if timeout <= 0 { DEFAULT_TIMEOUT_NS } else { timeout as u64 };
    let start_period_ns = if start_period <= 0 { DEFAULT_START_PERIOD_NS } else { start_period as u64 };
    let start_interval_ns = if start_interval <= 0 { DEFAULT_START_INTERVAL_NS } else { start_interval as u64 };
    let retries = if retries <= 0 {
        DEFAULT_RETRIES
    } else if retries > u32::MAX as i64 {
        u32::MAX
    } else {
        retries as u32
    };
    (interval_ns, timeout_ns, start_period_ns, start_interval_ns, retries)
}
