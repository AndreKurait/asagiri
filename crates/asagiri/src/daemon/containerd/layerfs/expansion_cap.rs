//! The most a layer may expand to while it is read (as the agent's cap):
//! 256 times its compressed size, saturating, clamped to [1 GiB, 64 GiB].

// The prover reads the comparisons directly; `clamp` has no specification there.
#[allow(clippy::manual_clamp)]
pub(super) fn expansion_cap(compressed: u64) -> u64 {
    // A small layer still gets 1 GiB; no layer gets more than 64 GiB.
    let expanded = compressed.saturating_mul(256);
    if expanded < 1 << 30 {
        1 << 30
    } else if expanded > 64 << 30 {
        64 << 30
    } else {
        expanded
    }
}
