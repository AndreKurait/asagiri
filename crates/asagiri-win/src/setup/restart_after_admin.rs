//! Whether step 1 ends at the restart (setup.rs's `install_wsl`). Proved
//! for every exit code and every pair of checks by
//! proofs/win-setup-restart-after-admin.rs.

/// Whether step 1 ends at the restart rather than at Choose a Linux, once
/// the elevated run succeeded: Windows asked for one (3010), WSL does not
/// answer yet, or its optional components still read as off (they take
/// effect at the restart). `answers` is asked only without a 3010, and
/// `components_off` only for a WSL that answers.
pub(super) fn restart_after_admin(code: i32, answers: impl FnOnce() -> bool, components_off: impl FnOnce() -> bool) -> bool {
    code == 3010 || !answers() || components_off()
}
