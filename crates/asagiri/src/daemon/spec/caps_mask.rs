//! The engine capability mask of a lowered OCI spec: 0 (the engine's
//! encoding for the default set, which a privileged container widens to
//! all) only when privileged, the 1 << 63 "no capabilities" mark when
//! nothing is kept, and otherwise exactly the kept capabilities.

pub(super) fn caps_mask(privileged: bool, keep: u64) -> u64 {
    if privileged { 0 } else if keep == 0 { 1u64 << 63 } else { keep }
}
