//! What is wrong with an exec or attach request's stream flags, if
//! anything: it must ask for at least one stream, and a TTY has no
//! separate stderr.

/// Why stream flags are refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FlagProblem {
    /// None of stdin, stdout and stderr is set.
    NoStream,
    /// Both tty and stderr are set.
    TtyAndStderr,
}

pub(super) fn flags_problem(stdin: bool, stdout: bool, stderr: bool, tty: bool) -> Option<FlagProblem> {
    if !(stdin || stdout || stderr) {
        return Some(FlagProblem::NoStream);
    }
    if tty && stderr {
        return Some(FlagProblem::TtyAndStderr);
    }
    None
}
