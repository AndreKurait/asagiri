//! What a CRI container's AppArmor fields ask for, read as containerd
//! reads them, over the bytes: the structured profile when it is set
//! (its type, already read from the number, and its `localhost_ref`),
//! else the deprecated string. A Localhost name is given as the offset
//! where it starts in the text it came from (after one `localhost/`).

/// A structured profile's type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Requested {
    RuntimeDefault,
    Unconfined,
    Localhost,
    /// A number that names no type.
    Unknown,
}

/// What the fields ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WantKind {
    RuntimeDefault,
    Unconfined,
    /// A loaded profile: its name starts at this offset of the
    /// `localhost_ref` (structured) or of the deprecated string.
    Localhost(usize),
    /// A deprecated string that is none of the known forms.
    UnknownLegacy,
    /// A `localhost_ref` with a RuntimeDefault or Unconfined type.
    RefWithoutLocalhost,
    /// A structured type number that names no type.
    UnknownType,
}

pub(super) fn want_kind(profile: Option<(Requested, &[u8])>, legacy: &[u8]) -> WantKind {
    let text = match profile {
        Some((_, localhost_ref)) => localhost_ref,
        None => legacy,
    };
    let prefixed = text.len() >= 10
        && text[0] == b'l'
        && text[1] == b'o'
        && text[2] == b'c'
        && text[3] == b'a'
        && text[4] == b'l'
        && text[5] == b'h'
        && text[6] == b'o'
        && text[7] == b's'
        && text[8] == b't'
        && text[9] == b'/';
    let runtime_default = legacy.len() == 15
        && legacy[0] == b'r'
        && legacy[1] == b'u'
        && legacy[2] == b'n'
        && legacy[3] == b't'
        && legacy[4] == b'i'
        && legacy[5] == b'm'
        && legacy[6] == b'e'
        && legacy[7] == b'/'
        && legacy[8] == b'd'
        && legacy[9] == b'e'
        && legacy[10] == b'f'
        && legacy[11] == b'a'
        && legacy[12] == b'u'
        && legacy[13] == b'l'
        && legacy[14] == b't';
    let docker_default = legacy.len() == 14
        && legacy[0] == b'd'
        && legacy[1] == b'o'
        && legacy[2] == b'c'
        && legacy[3] == b'k'
        && legacy[4] == b'e'
        && legacy[5] == b'r'
        && legacy[6] == b'/'
        && legacy[7] == b'd'
        && legacy[8] == b'e'
        && legacy[9] == b'f'
        && legacy[10] == b'a'
        && legacy[11] == b'u'
        && legacy[12] == b'l'
        && legacy[13] == b't';
    let unconfined = legacy.len() == 10
        && legacy[0] == b'u'
        && legacy[1] == b'n'
        && legacy[2] == b'c'
        && legacy[3] == b'o'
        && legacy[4] == b'n'
        && legacy[5] == b'f'
        && legacy[6] == b'i'
        && legacy[7] == b'n'
        && legacy[8] == b'e'
        && legacy[9] == b'd';
    match profile {
        Some((Requested::Localhost, _)) => WantKind::Localhost(if prefixed { 10 } else { 0 }),
        Some((Requested::Unknown, _)) => WantKind::UnknownType,
        Some((_, localhost_ref)) if !localhost_ref.is_empty() => WantKind::RefWithoutLocalhost,
        Some((Requested::RuntimeDefault, _)) => WantKind::RuntimeDefault,
        Some((_, _)) => WantKind::Unconfined,
        None if legacy.is_empty() || runtime_default || docker_default => WantKind::RuntimeDefault,
        None if unconfined => WantKind::Unconfined,
        None if prefixed => WantKind::Localhost(10),
        None => WantKind::UnknownLegacy,
    }
}
