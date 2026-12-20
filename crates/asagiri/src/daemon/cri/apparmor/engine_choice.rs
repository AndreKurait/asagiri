//! Which `apparmor=` value the engine is asked for, as a decision over
//! what the container asks, the Localhost name's bytes, whether it is
//! privileged and what the host's AppArmor is. Building the strings and
//! asking the kernel whether a profile is loaded stay with the caller.

/// What the container's security context asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Asked {
    RuntimeDefault,
    Unconfined,
    Localhost,
}

/// The host's AppArmor, as `Host` says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HostKind {
    Absent,
    NoPermission,
    Loaded,
    Failed,
}

/// The engine's option, or why there is none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Choice {
    /// No option: the host confines nothing.
    Empty,
    /// `unconfined`.
    Unconfined,
    /// Asagiri's default profile.
    Default,
    /// The Localhost name, when the kernel has it loaded.
    NameIfLoaded,
    /// Refused: the Localhost name is empty, over 255 bytes, or holds a byte
    /// that is not printable ASCII (a space, a control byte, non-ASCII).
    BadName,
    /// Refused: a Localhost profile on a host that confines nothing.
    CannotApply,
    /// Refused: the default profile could not be loaded.
    DefaultFailed,
}

pub(super) fn engine_choice(asked: Asked, name: &[u8], privileged: bool, host: HostKind) -> Choice {
    let confines = matches!(host, HostKind::Loaded | HostKind::Failed);
    if matches!(asked, Asked::Localhost) {
        if name.is_empty() || name.len() > 255 {
            return Choice::BadName;
        }
        let mut index = 0usize;
        while index < name.len() {
            if !matches!(name[index], b'!'..=b'~') {
                return Choice::BadName;
            }
            index += 1;
        }
        if !confines {
            return Choice::CannotApply;
        }
    }
    if !confines {
        return Choice::Empty;
    }
    match asked {
        Asked::Unconfined => Choice::Unconfined,
        Asked::RuntimeDefault if privileged => Choice::Unconfined,
        Asked::RuntimeDefault if matches!(host, HostKind::Failed) => Choice::DefaultFailed,
        Asked::RuntimeDefault => Choice::Default,
        Asked::Localhost => Choice::NameIfLoaded,
    }
}
