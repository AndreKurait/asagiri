//! How the guest clock corrects drift toward the host's time (#509).

const CLOCK_SLOP_NS: u64 = 250_000_000;
const CLOCK_STEP_NS: u64 = 1_000_000_000;
const ADJ_MAX_PHASE_US: i64 = 500_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ClockAdjust {
    None,
    /// Smoothly slew `offset_us` microseconds via `adjtimex(ADJ_OFFSET_SINGLESHOT)`.
    Slew(i64),
    /// Hard-step `CLOCK_REALTIME` after large jumps (e.g. VM wake from sleep).
    Step,
}

/// Decides how the guest clock should correct drift toward `target_ns` (Unix ns):
/// ignore `<= 250 ms`, slew `(250 ms, 1 s]` smoothly, and hard-step `> 1 s` (#509).
// The difference is written out because the prover has no model of `u64::abs_diff`.
#[allow(clippy::manual_abs_diff)]
pub(super) fn clock_adjustment(now_ns: u64, target_ns: u64) -> ClockAdjust {
    let diff = if now_ns >= target_ns { now_ns - target_ns } else { target_ns - now_ns };
    if diff <= CLOCK_SLOP_NS {
        return ClockAdjust::None;
    }
    if diff > CLOCK_STEP_NS {
        return ClockAdjust::Step;
    }
    let signed_us = if target_ns >= now_ns { (diff / 1_000) as i64 } else { -((diff / 1_000) as i64) };
    ClockAdjust::Slew(signed_us.clamp(-ADJ_MAX_PHASE_US, ADJ_MAX_PHASE_US))
}
