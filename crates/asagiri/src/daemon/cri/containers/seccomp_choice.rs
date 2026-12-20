//! Which seccomp profile a CRI container gets, as a decision over its
//! fields' bytes: the structured profile when set (its type, already read
//! from the number, and its `localhost_ref`), else the deprecated path.
//! Localhost profiles are refused, never replaced by the default filter
//! or by Unconfined; a privileged container reads no profile.

/// A structured profile's type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SeccompType {
    RuntimeDefault,
    Unconfined,
    Localhost,
    /// A number that names no type.
    Unknown,
}

/// The profile, or why the request is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SeccompChoice {
    /// Asagiri's built-in filter.
    Default,
    /// Allow every call (only the host boundary stays).
    Unconfined,
    /// Refused: a Localhost profile, whose reference starts at this offset
    /// of the `localhost_ref` (structured) or of the deprecated path.
    RefuseLocalhost(usize),
    /// Refused: a `localhost_ref` with a type other than Localhost.
    RefuseRefMismatch,
    /// Refused: a structured type number that names no type.
    RefuseUnknownType,
    /// Refused: a deprecated path that is none of the known forms.
    RefuseUnknownPath,
}

pub(super) fn seccomp_choice(profile: Option<(SeccompType, &[u8])>, path: &[u8], privileged: bool) -> SeccompChoice {
    if privileged {
        return SeccompChoice::Default;
    }
    match profile {
        Some((kind, localhost_ref)) if !localhost_ref.is_empty() && !matches!(kind, SeccompType::Localhost) => SeccompChoice::RefuseRefMismatch,
        Some((SeccompType::RuntimeDefault, _)) => SeccompChoice::Default,
        Some((SeccompType::Unconfined, _)) => SeccompChoice::Unconfined,
        Some((SeccompType::Localhost, _)) => SeccompChoice::RefuseLocalhost(0),
        Some((SeccompType::Unknown, _)) => SeccompChoice::RefuseUnknownType,
        None => {
            let runtime_default = path.len() == 15
                && path[0] == b'r'
                && path[1] == b'u'
                && path[2] == b'n'
                && path[3] == b't'
                && path[4] == b'i'
                && path[5] == b'm'
                && path[6] == b'e'
                && path[7] == b'/'
                && path[8] == b'd'
                && path[9] == b'e'
                && path[10] == b'f'
                && path[11] == b'a'
                && path[12] == b'u'
                && path[13] == b'l'
                && path[14] == b't';
            let docker_default = path.len() == 14
                && path[0] == b'd'
                && path[1] == b'o'
                && path[2] == b'c'
                && path[3] == b'k'
                && path[4] == b'e'
                && path[5] == b'r'
                && path[6] == b'/'
                && path[7] == b'd'
                && path[8] == b'e'
                && path[9] == b'f'
                && path[10] == b'a'
                && path[11] == b'u'
                && path[12] == b'l'
                && path[13] == b't';
            let unconfined = path.len() == 10
                && path[0] == b'u'
                && path[1] == b'n'
                && path[2] == b'c'
                && path[3] == b'o'
                && path[4] == b'n'
                && path[5] == b'f'
                && path[6] == b'i'
                && path[7] == b'n'
                && path[8] == b'e'
                && path[9] == b'd';
            let localhost = path.len() >= 10
                && path[0] == b'l'
                && path[1] == b'o'
                && path[2] == b'c'
                && path[3] == b'a'
                && path[4] == b'l'
                && path[5] == b'h'
                && path[6] == b'o'
                && path[7] == b's'
                && path[8] == b't'
                && path[9] == b'/';
            if path.is_empty() || runtime_default || docker_default {
                SeccompChoice::Default
            } else if unconfined {
                SeccompChoice::Unconfined
            } else if localhost {
                SeccompChoice::RefuseLocalhost(10)
            } else {
                SeccompChoice::RefuseUnknownPath
            }
        }
    }
}
