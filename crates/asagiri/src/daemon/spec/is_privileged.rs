//! Whether a lowered OCI spec is `docker run --privileged`: it is exactly
//! when every one of the five marks of a privileged spec is there. No
//! masked paths, no read-only paths, a rule allowing every device, the
//! CAP_SYS_ADMIN bit (`sys_admin`) in the kept capabilities, and no
//! seccomp profile or an allow-all one. Any one missing leaves the
//! container unprivileged.

pub(super) fn is_privileged(masked_empty: bool, readonly_empty: bool, allow_all_dev: bool, keep: u64, sys_admin: u64, seccomp_open: bool) -> bool {
    masked_empty && readonly_empty && allow_all_dev && keep & sys_admin != 0 && seccomp_open
}
