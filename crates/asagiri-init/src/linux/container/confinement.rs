//! What a container's or exec's flag word and capability mask decide about
//! its confinement.
//!
//! The flag values are `asagiri_proto::run_flags`'; `container.rs` checks each
//! against them at compile time.

/// `run_flags::PRIVILEGED`.
pub(super) const PRIVILEGED: u32 = 64;
/// `run_flags::NO_SECCOMP`.
pub(super) const NO_SECCOMP: u32 = 128;
/// `run_flags::NO_NEW_PRIVS`.
pub(super) const NO_NEW_PRIVS: u32 = 256;

/// Whether the process is privileged, gets the seccomp filter and
/// no-new-privileges, and the capabilities it keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Confinement {
    pub privileged: bool,
    pub seccomp: bool,
    pub no_new_privs: bool,
    pub caps: u64,
}

/// A privileged process and one started with `NO_SECCOMP` get no seccomp
/// filter; a zero mask means Docker's default set (`default_caps`), and any
/// other mask is kept exactly.
pub(super) fn confinement(flags: u32, caps: u64, default_caps: u64) -> Confinement {
    Confinement {
        privileged: flags & PRIVILEGED != 0,
        seccomp: flags & (PRIVILEGED | NO_SECCOMP) == 0,
        no_new_privs: flags & NO_NEW_PRIVS != 0,
        caps: if caps == 0 { default_caps } else { caps },
    }
}
