//! One step of the layer unpack meter.

/// The decompressed total after `n` more bytes (saturating at `u64::MAX`)
/// and whether the meter is over its cap: once over, it stays over.
pub(super) fn unpack_meter_step(out: u64, over: bool, cap: u64, n: usize) -> (u64, bool) {
    let out = out.saturating_add(n as u64);
    (out, over || out > cap)
}
