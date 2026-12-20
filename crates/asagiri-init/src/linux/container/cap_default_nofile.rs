//! Caps the default `nofile` limit to the engine's own hard limit.
//!
//! `RLIMIT_NOFILE` is Linux's; `container.rs` checks it against `libc` at compile time.

/// Linux `RLIMIT_NOFILE`.
pub(super) const RLIMIT_NOFILE: u32 = 7;
/// The `nofile` limit a container gets by default, soft and hard.
pub(super) const DEFAULT_NOFILE: u64 = 1_048_576;
/// The soft `nofile` limit of a build step (hard stays `DEFAULT_NOFILE`).
pub(super) const STEP_DEFAULT_NOFILE_SOFT: u64 = 1024;

/// Caps the default `nofile` limit (`1048576:1048576`) to `rlim_max` when the
/// engine's own hard limit is lower (as in a user namespace or a nested
/// container with a `524288` ceiling, where raising past it is refused). An
/// explicit `--ulimit nofile=...` is left as given, so a lower value applies
/// and one above `rlim_max` still fails with the kernel's error.
pub(super) fn cap_default_nofile(rlimits: &mut [(u32, u64, u64)], rlim_max: u64) -> bool {
    let mut capped = false;
    if rlim_max > 0 && rlim_max < DEFAULT_NOFILE {
        let mut i = 0;
        while i < rlimits.len() {
            let (res, mut soft, hard) = rlimits[i];
            if res == RLIMIT_NOFILE && hard == DEFAULT_NOFILE && (soft == DEFAULT_NOFILE || soft == STEP_DEFAULT_NOFILE_SOFT) {
                if soft > rlim_max {
                    soft = rlim_max;
                }
                rlimits[i] = (res, soft, rlim_max);
                capped = true;
            }
            i += 1;
        }
    }
    capped
}
