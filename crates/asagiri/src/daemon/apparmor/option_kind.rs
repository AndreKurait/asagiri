//! What the value of an AppArmor `--security-opt` entry asks for, once
//! trimmed: empty is the default, `unconfined` is no profile, and a profile
//! name is at most 255 printable ASCII bytes (no spaces); anything else is
//! refused, as with Docker.

/// The value that runs a container without a profile.
#[allow(clippy::byte_char_slices)]
const UNCONFINED: [u8; 10] = [b'u', b'n', b'c', b'o', b'n', b'f', b'i', b'n', b'e', b'd'];

/// What the value asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OptionKind {
    /// Empty: the default.
    Default,
    /// `unconfined`.
    Unconfined,
    /// A profile name: the value itself.
    Named,
    /// Not a profile name.
    Invalid,
}

pub(super) fn option_kind(value: &[u8]) -> OptionKind {
    if value.is_empty() {
        return OptionKind::Default;
    }
    if value.len() > 255 {
        return OptionKind::Invalid;
    }
    // `unconfined` is printable too: it is told apart while the bytes are checked.
    let mut unconfined = value.len() == UNCONFINED.len();
    let mut index = 0usize;
    while index < value.len() {
        if !matches!(value[index], b'!'..=b'~') {
            return OptionKind::Invalid;
        }
        unconfined = unconfined && value[index] == UNCONFINED[index];
        index += 1;
    }
    if unconfined { OptionKind::Unconfined } else { OptionKind::Named }
}
