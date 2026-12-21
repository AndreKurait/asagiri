//! The setup step for what WSL answered (setup.rs's `step_from`), with the
//! PC's checks passed in and asked only when the decision reaches them.

/// What `wsl.exe --version` said.
#[derive(Debug, PartialEq)]
pub(super) enum Wsl {
    /// It answered: WSL is installed.
    There,
    /// It failed, or there is no wsl.exe: WSL is not installed.
    Missing,
    /// It ran past its limit (killed): WSL is there, only not answering;
    /// the text says so.
    Silent(String),
}

/// Where setup goes, before step_from names the step.
#[derive(Debug, PartialEq)]
pub(super) enum WslStep {
    /// Step 1: install WSL, or turn its components on.
    Welcome,
    /// Step 1, saying the components setup turned on are still off after the restart.
    StillOff,
    /// Waiting for the restart an install asked for.
    Restart,
    /// Choose a Linux, saying why WSL did not answer.
    Choose(String),
    /// WSL is ready: the step its distros call for.
    Ready,
}

/// `restarted` (since a time) is asked for a pending restart, then for the
/// time setup turned the components on, and `components_off` only for a WSL
/// that answers once no restart is pending.
pub(super) fn wsl_step(answer: Wsl, restart_after: Option<u64>, components_on_at: Option<u64>, restarted: impl Fn(u64) -> bool, components_off: impl FnOnce() -> bool) -> WslStep {
    let silent = match answer {
        Wsl::Missing => return WslStep::Welcome,
        Wsl::There => None,
        Wsl::Silent(why) => Some(why),
    };
    let waiting = match restart_after {
        Some(at) => !restarted(at),
        None => false,
    };
    if waiting {
        return WslStep::Restart;
    }
    // Not answering is not missing: Choose a Linux, saying why, rather than
    // Install WSL (or asking for its distros, which would hang too).
    if let Some(why) = silent {
        return WslStep::Choose(why);
    }
    // wsl.exe answers, but WSL's optional component is off (a setup before
    // this one turned on Virtual Machine Platform alone, or the MSI was
    // installed while the component was off): no distro would import, so
    // step 1 again, which turns the components on, keeping an approved
    // restart. When setup turned them on already and Windows has restarted
    // since, step 1 says so rather than only asking again.
    if components_off() {
        let restarted_since_on = match components_on_at {
            Some(at) => restarted(at),
            None => false,
        };
        if restarted_since_on {
            return WslStep::StillOff;
        }
        return WslStep::Welcome;
    }
    WslStep::Ready
}
