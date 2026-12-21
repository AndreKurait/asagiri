//! Whether a guest PSI stall is a real memory shortage (`Event::Pressure`).
//! Proved for every input by proofs/asagiri-engine-pressure-is-shortage.rs.

/// `MemAvailable` headroom under which a guest PSI stall counts as a
/// shortage (Kiri-1319): `H(C) = (C / 4).clamp(512 MiB, 2 GiB)`. The target
/// itself comes from `super::balloon`.
pub(super) const MEMORY_HEADROOM_MIN: u64 = 512 << 20;
pub(super) const MEMORY_HEADROOM_MAX: u64 = 2 << 30;
/// `MemAvailable` under which a PSI stall grows the balloon even inside
/// `SHRINK_SETTLE` (or half the headroom, when that is larger): the guest is
/// close enough to the OOM killer that no heuristic may make it wait.
pub(super) const PRESSURE_CRITICAL_AVAIL: u64 = 256 << 20;

/// Whether a PSI stall at `avail` bytes of `MemAvailable`, with `mem_stall` the
/// guest's PSI `full avg10`, means a real shortage while the balloon shrank
/// `settling` (`SHRINK_SETTLE`) ago.
///
/// Under the headroom the balloon keeps, the guest is short. Inside the settle
/// window a stall is usually the shrink's own page-cache reclaim, so only a
/// stall that is clearly not mild counts: `MemAvailable` under
/// [`PRESSURE_CRITICAL_AVAIL`] (or half the headroom, whichever is larger), or
/// any full stall, which is the guest's own tasks waiting rather than the
/// balloon's reclaim.
pub(super) fn pressure_is_shortage(ceiling: u64, avail: u64, mem_stall: u64, settling: bool) -> bool {
    let headroom = (ceiling / 4).clamp(MEMORY_HEADROOM_MIN, MEMORY_HEADROOM_MAX);
    if avail >= headroom {
        return false;
    }
    let critical = PRESSURE_CRITICAL_AVAIL.max(headroom / 2);
    !settling || avail < critical || mem_stall > 0
}
