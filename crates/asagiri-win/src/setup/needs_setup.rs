//! Whether the window opens on setup (setup.rs's `needed`).

/// Setup is needed when it never finished, or its distro has gone from
/// WSL's list. A WSL that does not answer (`listed` gives None) is not a
/// missing one: the main window says why the engine is down. `listed` is
/// asked only for a finished setup with a distro.
pub(super) fn needs_setup(done: bool, distro: Option<&str>, listed: impl FnOnce() -> Option<Vec<String>>) -> bool {
    if !done {
        return true;
    }
    let Some(name) = distro else {
        return true;
    };
    let Some(names) = listed() else {
        return false;
    };
    let mut index = 0usize;
    while index < names.len() {
        if names[index].as_str() == name {
            return false;
        }
        index += 1;
    }
    true
}
