//! Where the id of an `--ssh` spec ends, and whether the engine takes it:
//! the id is everything before the first `=` (all of the spec when there is
//! none); it must be nonempty, at most [`MAX_ID`] bytes, and hold no line
//! feed, carriage return or NUL byte.

/// The longest id the engine takes.
pub const MAX_ID: usize = 256;

/// The id of a spec, by the byte where it ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SpecId {
    /// The spec is empty or starts with `=`.
    Missing,
    /// The id ending here is too long or holds a forbidden byte.
    Invalid(usize),
    /// The id ending here may be used.
    Valid(usize),
}

pub(super) fn spec_id(spec: &[u8]) -> SpecId {
    let mut end = 0usize;
    while end < spec.len() && spec[end] != b'=' {
        end += 1;
    }
    if end == 0 {
        return SpecId::Missing;
    }
    if end > MAX_ID {
        return SpecId::Invalid(end);
    }
    let mut index = 0usize;
    while index < end {
        if matches!(spec[index], b'\n' | b'\r' | 0) {
            return SpecId::Invalid(end);
        }
        index += 1;
    }
    SpecId::Valid(end)
}
