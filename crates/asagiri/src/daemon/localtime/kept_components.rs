//! The lexical walk behind localtime.rs's `join_confined`: which components
//! of a relative path survive `.` and `..`, and whether a `..` would climb
//! above the root. Proved for every input by
//! proofs/asagiri-localtime-kept-components.rs.

/// What one path component does to the walk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    /// A name: kept.
    Name,
    /// `..`: drops the last kept name.
    Parent,
    /// `.`, the root or a prefix: ignored.
    Skip,
}

/// The positions in `steps` of the names that are kept, in order, or None
/// when a `..` has no kept name left to drop (it would leave the root).
pub(super) fn kept_components(steps: &[Step]) -> Option<Vec<usize>> {
    let mut stack: Vec<usize> = Vec::new();
    let mut index = 0usize;
    while index < steps.len() {
        match steps[index] {
            Step::Name => stack.push(index),
            Step::Parent => {
                stack.pop()?;
            }
            Step::Skip => {}
        }
        index += 1;
    }
    Some(stack)
}
