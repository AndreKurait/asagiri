//! Where `close_extra_fds`'s fallback sweep stops marking every descriptor
//! close-on-exec: 256 past the highest descriptor in the snapshot (256 when
//! it is empty), saturating at `i32::MAX`, and kept within 1024..=16384.
//! Snapshot descriptors at or above it are marked one by one afterwards.
//! Proved for every snapshot by proofs/asagiri-fdclean-sweep-to.rs.

// The prover reads the hand-written clamp; Ord::clamp has no specification here.
#[allow(clippy::manual_clamp)]
pub(super) fn sweep_to(open_fds: &[i32]) -> i32 {
    let mut highest: Option<i32> = None;
    let mut index = 0;
    while index < open_fds.len() {
        let fd = open_fds[index];
        highest = match highest {
            Some(h) if h >= fd => Some(h),
            _ => Some(fd),
        };
        index += 1;
    }
    let base = highest.unwrap_or(256);
    let to = if base > i32::MAX - 256 { i32::MAX } else { base + 256 };
    if to < 1024 {
        1024
    } else if to > 16_384 {
        16_384
    } else {
        to
    }
}
