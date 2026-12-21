//! Docker's checks of a create or update request's PID and CPU limits, in
//! its order: `nano`, `quota`, `period`, `shares` and `pids` are the
//! request's `NanoCpus`, `CpuQuota`, `CpuPeriod`, `CpuShares` and
//! `PidsLimit` (0 when absent). `cpus` gives how many CPUs a container can
//! use; it is asked only for a request that sets NanoCpus, after the rules
//! before it held: the answer costs system calls. The first rule the
//! request breaks is named; None when it breaks none.

/// The largest PID limit pids.max holds: u32::MAX.
const PIDS_MAX: i64 = 4_294_967_295;

/// The rule of Docker's a request's PID or CPU limits break.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CpuRefusal {
    /// PidsLimit above what pids.max holds.
    PidsTooLarge,
    /// NanoCpus with a CpuPeriod.
    NanoAndPeriod,
    /// NanoCpus with a CpuQuota.
    NanoAndQuota,
    /// NanoCpus negative or above this many CPUs (the count `cpus` gave).
    NanoRange(usize),
    /// Negative CpuShares.
    NegativeShares,
    /// CpuPeriod outside 1 ms to 1 s.
    PeriodRange,
    /// CpuQuota under 1 ms.
    QuotaTooSmall,
}

pub(super) fn cpu_refusal(nano: i64, quota: i64, period: i64, shares: i64, pids: i64, cpus: impl FnOnce() -> usize) -> Option<CpuRefusal> {
    if pids > PIDS_MAX {
        return Some(CpuRefusal::PidsTooLarge);
    }
    if nano > 0 && period > 0 {
        return Some(CpuRefusal::NanoAndPeriod);
    }
    if nano > 0 && quota > 0 {
        return Some(CpuRefusal::NanoAndQuota);
    }
    if nano != 0 {
        let count = cpus();
        if nano < 0 || nano as u128 > count as u128 * 1_000_000_000 {
            return Some(CpuRefusal::NanoRange(count));
        }
    }
    if shares < 0 {
        return Some(CpuRefusal::NegativeShares);
    }
    if period != 0 && !matches!(period, 1000..=1_000_000) {
        return Some(CpuRefusal::PeriodRange);
    }
    if quota > 0 && quota < 1000 {
        return Some(CpuRefusal::QuotaTooSmall);
    }
    None
}
