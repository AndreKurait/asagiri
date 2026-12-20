//! Whether one balloon sample shows memory pressure.

/// Refaults between two samples that count as file-cache thrashing.
pub(super) const REFAULT_THRESHOLD: u64 = 256;

/// Whether a sample with `refaults` and `oom_kills` counters and `stall` (PSI,
/// hundredths of a percent) is under pressure, given the counters of the
/// previous sample (`None` before the first one). A counter that went down
/// (a reset) is no pressure; material refaults also catch file-cache
/// thrashing before the guest reaches full-stall PSI.
pub(super) fn under_pressure(previous_refaults: Option<u64>, refaults: u64, previous_oom_kills: Option<u64>, oom_kills: u64, stall: u64) -> bool {
    let refaulting = match previous_refaults {
        Some(previous) => refaults.saturating_sub(previous) >= REFAULT_THRESHOLD,
        None => false,
    };
    let killed = match previous_oom_kills {
        Some(previous) => oom_kills > previous,
        None => false,
    };
    refaulting || killed || stall >= 100
}
