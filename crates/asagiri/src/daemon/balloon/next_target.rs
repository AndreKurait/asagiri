//! One balloon sample's target decision, apart from the clock: the guest's
//! working set plus headroom, grown by `GROW` under pressure, shrunk by at
//! most `SHRINK` per sample and only once the quiet period has run out.

/// Memory kept above the larger of the used and working-set samples.
pub(super) const HEADROOM: u64 = 256 << 20;
/// The smallest target, or the ceiling when that is lower.
pub(super) const FLOOR: u64 = 256 << 20;
/// How far one sample under pressure grows the target.
pub(super) const GROW: u64 = 1 << 30;
/// How far one sample may shrink the target.
pub(super) const SHRINK: u64 = 128 << 20;
/// Smaller changes are not worth a balloon request.
pub(super) const MIN_CHANGE: u64 = 64 << 20;

/// The target after a sample of `used` and `working_set` bytes against
/// `ceiling`, from `target`: `(new target, the change to report, whether the
/// quiet period restarts)`. `pressure` is a refault, OOM kill or stall seen
/// by this sample; `quiet` is whether the quiet period is still running.
// The change is written out because the prover has no model of `u64::abs_diff`.
#[allow(clippy::manual_abs_diff)]
pub(super) fn next_target(target: u64, used: u64, working_set: u64, ceiling: u64, pressure: bool, quiet: bool) -> (u64, Option<u64>, bool) {
    let mut want = used.max(working_set).saturating_add(HEADROOM).clamp(FLOOR.min(ceiling), ceiling);
    let mut restart = false;
    if pressure {
        restart = true;
        want = want.max(target.saturating_add(GROW).min(ceiling));
    } else if want > target {
        restart = true;
    }
    if target > ceiling {
        return (ceiling, Some(ceiling), restart);
    }
    if want < target {
        if quiet {
            return (target, None, restart);
        }
        want = want.max(target.saturating_sub(SHRINK));
    }
    let change = if want >= target { want - target } else { target - want };
    if change < MIN_CHANGE {
        return (target, None, restart);
    }
    (want, Some(want), restart)
}
