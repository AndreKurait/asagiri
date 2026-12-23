//! A build step's `--ulimit` soft and hard values, as the guest's rlimit
//! takes them: a negative value (Docker writes -1) is RLIM_INFINITY, and a
//! soft limit above the hard one is refused.

/// The (soft, hard) pair with each negative value read as RLIM_INFINITY
/// (`u64::MAX`), or None when the soft limit is above the hard one.
pub(super) fn rlimit_pair(soft: i64, hard: i64) -> Option<(u64, u64)> {
    let soft = if soft < 0 { u64::MAX } else { soft as u64 };
    let hard = if hard < 0 { u64::MAX } else { hard as u64 };
    if soft > hard {
        return None;
    }
    Some((soft, hard))
}
