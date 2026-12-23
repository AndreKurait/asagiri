//! Whether an archive entry's declared size may be stored: on its own and
//! together with the entries before it, the header must stay within the
//! archive's byte limit, so a zip bomb is refused before its body is copied.

/// What the header check decides for one archive entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Admission {
    /// The entry alone declares more than the limit.
    EntryTooBig,
    /// The entries so far and this one together declare more than the limit.
    TotalTooBig,
    /// The entry fits; the declared bytes so far become this total.
    Admitted(u64),
}

/// The decision for an entry declaring `declared` bytes after entries that
/// declared `total` bytes, under a limit of `limit` bytes.
pub(super) fn entry_admission(declared: u64, total: u64, limit: u64) -> Admission {
    if declared > limit {
        return Admission::EntryTooBig;
    }
    match total.checked_add(declared) {
        Some(sum) if sum <= limit => Admission::Admitted(sum),
        _ => Admission::TotalTooBig,
    }
}
