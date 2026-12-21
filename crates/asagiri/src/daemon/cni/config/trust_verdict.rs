//! Whether one path's owner and mode may be trusted, for a trust uid.
//!
//! Official Kubernetes packages (e.g. Debian/Ubuntu `kubernetes-cni`)
//! install `/etc/cni` as `0775 root:root`; group-write on `root:root`
//! grants write access only to root, whereas world-write or non-root
//! group-write would let unprivileged users tamper with CNI plugins.

/// What the owner and mode of one path say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    /// Owned by the trust uid and writable by nobody else.
    Trusted,
    /// Owned by another uid.
    OtherOwner,
    /// Writable by others, or by a group other than root's on a root-trusted path.
    Writable,
}

pub(super) fn trust_verdict(trust_uid: u32, owner: u32, gid: u32, mode: u32) -> Verdict {
    if owner != trust_uid {
        return Verdict::OtherOwner;
    }
    let group_writable_non_root = (mode & 0o020 != 0) && !(trust_uid == 0 && gid == 0);
    if (mode & 0o002 != 0) || group_writable_non_root {
        return Verdict::Writable;
    }
    Verdict::Trusted
}
