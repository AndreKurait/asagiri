//! What a container's inspect shows as `AppArmorProfile`, as Docker shows
//! it: the profile the option names, `unconfined` when the option says so;
//! else, once the container has started on a host that confines
//! containers, the one it got (`unconfined` for `--privileged`, the default
//! profile otherwise); else nothing.

/// What `AppArmorProfile` shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shown {
    /// The profile the option names.
    Named,
    /// `unconfined`.
    Unconfined,
    /// The default profile.
    Default,
    /// Nothing.
    Empty,
}

pub(super) fn inspect_shown(named: bool, unconfined: bool, privileged: bool, started: bool, confines: bool) -> Shown {
    if named {
        Shown::Named
    } else if unconfined {
        Shown::Unconfined
    } else if started && confines {
        if privileged { Shown::Unconfined } else { Shown::Default }
    } else {
        Shown::Empty
    }
}
