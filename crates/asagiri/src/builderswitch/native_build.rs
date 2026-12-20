//! What a trimmed `ASAGIRI_NATIVE_BUILD` value asks for: nothing when empty,
//! BuildKit for exactly `0`, `false` or `off` (case-sensitive), Forge for
//! anything else.

/// The builder an `ASAGIRI_NATIVE_BUILD` value chooses, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NativeBuild {
    Unset,
    Buildkit,
    Forge,
}

pub(super) fn native_build(trimmed: &str) -> NativeBuild {
    if trimmed.is_empty() {
        NativeBuild::Unset
    } else if trimmed == "0" || trimmed == "false" || trimmed == "off" {
        NativeBuild::Buildkit
    } else {
        NativeBuild::Forge
    }
}
