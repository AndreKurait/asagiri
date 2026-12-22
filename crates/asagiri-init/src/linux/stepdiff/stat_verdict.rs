//! What `Writer::same` decides from the stat fields once mode, owner,
//! device number and capabilities agree, in BuildKit's sameDirent order: a
//! directory is the same (its mtime never decides); otherwise a different
//! size or mtime second is a change; a nonzero nanosecond field on either
//! side decides by nanosecond equality alone; then a symlink needs its
//! target compared, an empty or non-regular file is the same, and a
//! regular file needs its content compared (a change when only metadata is
//! written). `below` and `upper` are (size, mtime seconds, mtime
//! nanoseconds) of the entry below and of the step's entry.

/// The stat fields' verdict on an entry and the one below it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    /// The same entry.
    Same,
    /// A changed entry.
    Changed,
    /// The same exactly when both symlink targets are.
    CompareLink,
    /// The same exactly when both contents are.
    CompareContent,
}

pub(super) fn stat_verdict(below: (u64, i64, i64), upper: (u64, i64, i64), is_dir: bool, is_link: bool, is_reg: bool, metadata_only: bool) -> Verdict {
    if is_dir {
        return Verdict::Same;
    }
    if below.0 != upper.0 || below.1 != upper.1 {
        return Verdict::Changed;
    }
    if below.2 != 0 || upper.2 != 0 {
        return if below.2 == upper.2 { Verdict::Same } else { Verdict::Changed };
    }
    if is_link {
        return Verdict::CompareLink;
    }
    if upper.0 == 0 || !is_reg {
        return Verdict::Same;
    }
    if metadata_only {
        return Verdict::Changed;
    }
    Verdict::CompareContent
}
