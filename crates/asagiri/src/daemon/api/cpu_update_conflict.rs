//! Why Docker refuses an update that mixes `--cpus` with a quota or period:
//! each replaces the other in the kernel, so the saved one would be wrong.
//! `nano`, `period` and `quota` are the request's `NanoCpus`, `CpuPeriod` and
//! `CpuQuota` as integers (None when absent or not an integer); a field asks
//! for a change only when it is above zero. The `saved_*` values are the
//! container's saved limits. The first conflict in Docker's order is named.

pub(super) fn cpu_update_conflict(nano: Option<i64>, period: Option<i64>, quota: Option<i64>, saved_period: u32, saved_quota: i64, saved_nano: i64) -> Option<&'static str> {
    let sets_nano = matches!(nano, Some(v) if v > 0);
    let sets_period = matches!(period, Some(v) if v > 0);
    let sets_quota = matches!(quota, Some(v) if v > 0);
    if sets_nano && saved_period > 0 {
        Some("Nano CPUs cannot be updated as CPU Period has already been set")
    } else if sets_nano && saved_quota > 0 {
        Some("Nano CPUs cannot be updated as CPU Quota has already been set")
    } else if sets_period && saved_nano > 0 {
        Some("CPU Period cannot be updated as NanoCPUs has already been set")
    } else if sets_quota && saved_nano > 0 {
        Some("CPU Quota cannot be updated as NanoCPUs has already been set")
    } else {
        None
    }
}
