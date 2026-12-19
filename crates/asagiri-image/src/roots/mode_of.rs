//! Which roots `ASAGIRI_TLS_ROOTS` asks for, from its value alone.

/// Which roots to trust, from `ASAGIRI_TLS_ROOTS`. The variable is read when
/// the roots are built, not at startup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The system's store and the bundled set: the default.
    Merged,
    /// The bundled set only, as it was before the system store was read:
    /// `ASAGIRI_TLS_ROOTS=webpki`, for a system store that causes trouble.
    BundledOnly,
}

/// The mode `value` (the variable's value, None when unset) asks for. Every
/// value other than exactly `webpki` keeps the merged roots.
pub(super) fn mode_of(value: Option<&str>) -> Mode {
    match value {
        Some(v) => {
            if v == "webpki" {
                Mode::BundledOnly
            } else {
                Mode::Merged
            }
        }
        None => Mode::Merged,
    }
}
