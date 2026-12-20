//! What asagiri-init's arguments ask for, from the first argument's bytes and
//! whether a second and a third follow: nothing, `--node`, `--scope-helper`,
//! or `--keeper` with a valid pod id, each alone. Anything else is refused,
//! each refusal saying which argument is wrong.

/// The outcome of reading the arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ArgMode {
    /// No arguments: the host agent, or init in the VM.
    Default,
    /// `--node`.
    Node,
    /// `--scope-helper`.
    ScopeHelper,
    /// `--keeper` and a valid pod id (the second argument).
    Keeper,
    /// The first argument is not one asagiri-init takes.
    UnknownFirst,
    /// An argument after a complete `--node` or `--scope-helper`.
    ExtraSecond,
    /// `--keeper` without a pod id.
    MissingPodId,
    /// An argument after `--keeper <pod id>`.
    ExtraThird,
    /// `--keeper` with a pod id that is not valid.
    BadPodId,
}

pub(super) fn arg_mode(first: Option<&[u8]>, has_second: bool, has_third: bool, valid_pod_id: bool) -> ArgMode {
    let word = match first {
        Some(word) => word,
        None => return ArgMode::Default,
    };
    if word == b"--node" {
        if has_second { ArgMode::ExtraSecond } else { ArgMode::Node }
    } else if word == b"--scope-helper" {
        if has_second { ArgMode::ExtraSecond } else { ArgMode::ScopeHelper }
    } else if word == b"--keeper" {
        if !has_second {
            ArgMode::MissingPodId
        } else if has_third {
            ArgMode::ExtraThird
        } else if valid_pod_id {
            ArgMode::Keeper
        } else {
            ArgMode::BadPodId
        }
    } else {
        ArgMode::UnknownFirst
    }
}
