//! Which profile a container's processes run under, as Docker decides it:
//! on a host that does not confine containers, none, whatever the option
//! says. Otherwise `apparmor=unconfined` runs without one, `--privileged`
//! runs without one unless a profile is named, no option or a named
//! `asagiri-default` gets the default profile, another name gets that
//! profile if the kernel has it, and an invalid name is refused.

/// What the AppArmor entry of `--security-opt` asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Asked {
    /// No entry, or an empty name.
    Default,
    /// `apparmor=unconfined`.
    Unconfined,
    /// `apparmor=asagiri-default`.
    NamedDefault,
    /// Another valid profile name.
    Named,
    /// Not a valid profile name.
    Invalid,
}

/// The profile the container gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Profile {
    /// None: the processes run as before.
    Leave,
    /// `asagiri-default` (refused where it could not be loaded).
    Default,
    /// The named profile, if the kernel has one of that name (refused otherwise).
    NamedIfLoaded,
    /// Refused: the name is not a valid profile name.
    Invalid,
}

pub(super) fn profile_kind(asked: Asked, privileged: bool, confines: bool) -> Profile {
    if !confines {
        return Profile::Leave;
    }
    match asked {
        Asked::Unconfined => Profile::Leave,
        // `--privileged` runs unconfined unless a profile is named, as with Docker.
        Asked::Default if privileged => Profile::Leave,
        Asked::Default | Asked::NamedDefault => Profile::Default,
        Asked::Named => Profile::NamedIfLoaded,
        Asked::Invalid => Profile::Invalid,
    }
}
