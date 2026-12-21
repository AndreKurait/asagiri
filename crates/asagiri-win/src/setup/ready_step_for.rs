//! The step for a WSL that is ready (setup.rs's `ready_step`). Proved for
//! every distro, listing and test result by proofs/win-setup-ready-step-for.rs.

/// The engine or the tools once setup's `distro` is one of the names WSL
/// `listed` (compared exactly): the tools when the test container passed
/// (`test_failed` is false) and the engine answers, otherwise the engine.
/// Without a distro, a listing, or the distro in it: Choose a Linux.
/// `alive` is asked only for a listed distro whose test passed.
pub(super) fn ready_step_for(distro: Option<&str>, listed: Option<&[String]>, test_failed: bool, alive: impl FnOnce() -> bool) -> &'static str {
    let Some(name) = distro else {
        return "choose";
    };
    let Some(names) = listed else {
        return "choose";
    };
    let mut index = 0usize;
    while index < names.len() {
        if names[index].as_str() == name {
            if !test_failed && alive() {
                return "tools";
            }
            return "engine";
        }
        index += 1;
    }
    "choose"
}
