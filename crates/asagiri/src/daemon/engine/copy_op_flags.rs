//! Which copy ops carry the container's mounts, and the flags each sends:
//! only `IN`, `OUT` and `STAT` see volumes and binds, and only `IN` (a write
//! into the container) adds `READONLY_ROOTFS` for a `--read-only` container.
//! `None` means the op carries no mounts and sends its flags unchanged. The
//! values are `asagiri_proto`'s (engine.rs checks them at compile time).
//! Proved for every op, flag word and setting by
//! proofs/asagiri-engine-copy-op-flags.rs.

/// `asagiri_proto::copy_op::IN`.
pub(super) const COPY_IN: u8 = 1;
/// `asagiri_proto::copy_op::OUT`.
pub(super) const COPY_OUT: u8 = 2;
/// `asagiri_proto::copy_op::STAT`.
pub(super) const COPY_STAT: u8 = 3;
/// `asagiri_proto::copy_flags::READONLY_ROOTFS`.
pub(super) const COPY_READONLY_ROOTFS: u32 = 16;

pub(super) fn copy_op_flags(op: u8, flags: u32, readonly_rootfs: bool) -> Option<u32> {
    if !matches!(op, COPY_IN | COPY_OUT | COPY_STAT) {
        return None;
    }
    if op == COPY_IN && readonly_rootfs {
        Some(flags | COPY_READONLY_ROOTFS)
    } else {
        Some(flags)
    }
}
