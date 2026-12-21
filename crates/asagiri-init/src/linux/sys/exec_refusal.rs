//! The exit code for a command execve would not run, and which of runc's
//! messages it gets (`exec_failure` words it). Refused before the start:
//! permission (a directory too) is 126, a missing command or a path through a
//! file 127. Failing in runc's exec after the start, 255: a file that is no
//! program, or one whose interpreter is missing. Under `--init` (tini), a
//! missing interpreter is 127 and the rest 126. Any other error is 127.
//!
//! The values are Linux's; `sys.rs` checks each against `libc` at compile time.

/// Linux `ENOENT`.
pub(super) const ENOENT: i32 = 2;
/// Linux `ENOEXEC`.
pub(super) const ENOEXEC: i32 = 8;
/// Linux `EACCES`.
pub(super) const EACCES: i32 = 13;
/// Linux `ENOTDIR`.
pub(super) const ENOTDIR: i32 = 20;
/// Linux `EISDIR`.
pub(super) const EISDIR: i32 = 21;

/// Which of runc's messages a refused command gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExecRefusal {
    /// `exec: "<exe>": is a directory: permission denied`
    DirDenied,
    /// `exec: "<exe>": permission denied`
    Denied,
    /// `exec: "<exe>": exec format error` (under `--init`)
    QuotedFormat,
    /// `exec <exe>: exec format error`
    Format,
    /// `exec <exe>: no such file or directory` (the file is there, its interpreter is not)
    InterpreterMissing,
    /// `exec: "<exe>": stat <exe>: no such file or directory`
    Missing,
    /// `exec: "<exe>": stat <exe>: not a directory`
    NotDir,
    /// `exec: "<exe>": <the error>`
    Other,
}

pub(super) fn exec_refusal(errno: Option<i32>, exists: bool, dir: bool, init: bool) -> (i32, ExecRefusal) {
    match errno {
        Some(EACCES) if dir => (126, ExecRefusal::DirDenied),
        Some(EISDIR) if dir => (126, ExecRefusal::DirDenied),
        Some(EACCES) => (126, ExecRefusal::Denied),
        Some(ENOEXEC) if init => (126, ExecRefusal::QuotedFormat),
        Some(ENOEXEC) => (255, ExecRefusal::Format),
        Some(ENOENT) if exists && init => (127, ExecRefusal::InterpreterMissing),
        Some(ENOENT) if exists => (255, ExecRefusal::InterpreterMissing),
        Some(ENOENT) => (127, ExecRefusal::Missing),
        Some(ENOTDIR) => (127, ExecRefusal::NotDir),
        _ => (127, ExecRefusal::Other),
    }
}
