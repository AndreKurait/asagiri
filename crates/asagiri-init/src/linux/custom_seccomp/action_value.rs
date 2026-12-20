//! The kernel's return value for a profile's action and its errno. The
//! action name is matched by the caller; this decides the value and every
//! refusal, proved for every action and errno by
//! proofs/init-custom-seccomp-action-value.rs. The values are those of
//! `<linux/seccomp.h>`; a test checks them against libc.

/// `SECCOMP_RET_KILL_THREAD`.
pub(super) const RET_KILL: u32 = 0x0000_0000;
/// `SECCOMP_RET_KILL_PROCESS`.
pub(super) const RET_KILL_PROCESS: u32 = 0x8000_0000;
/// `SECCOMP_RET_TRAP`.
pub(super) const RET_TRAP: u32 = 0x0003_0000;
/// `SECCOMP_RET_ERRNO`; the errno goes in the low 16 bits.
pub(super) const RET_ERRNO: u32 = 0x0005_0000;
/// `SECCOMP_RET_TRACE`; the tracer's data goes in the low 16 bits.
pub(super) const RET_TRACE: u32 = 0x7ff0_0000;
/// `SECCOMP_RET_LOG`.
pub(super) const RET_LOG: u32 = 0x7ffc_0000;
/// `SECCOMP_RET_ALLOW`.
pub(super) const RET_ALLOW: u32 = 0x7fff_0000;

/// `EPERM`, the errno when a profile gives none, as in runc.
pub(super) const EPERM: u64 = 1;

/// From here on the kernel has no errno to return.
pub(super) const MAX_ERRNO: u64 = 4095;

/// A seccomp action, by the name a profile gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Act {
    KillThread,
    KillProcess,
    Trap,
    Errno,
    Trace,
    Log,
    Allow,
    Notify,
}

/// Why an action is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ActionError {
    /// The errno does not fit the 16 data bits of a return value.
    TooWide(u64),
    /// An errno action with no errno the kernel has.
    NotAnErrno(u64),
    /// It hands the syscall to a listener process, which the agent has no
    /// way to connect: refused rather than left to hang or to pass.
    NeedsListener,
    /// A name that is no action.
    Unknown,
}

pub(super) fn action_value(act: Option<Act>, errno: Option<u64>) -> Result<u32, ActionError> {
    let data = errno.unwrap_or(EPERM);
    if data > 0xffff {
        return Err(ActionError::TooWide(data));
    }
    // The kernel has no errno above 4095, and Docker takes none from there on.
    if matches!(act, Some(Act::Errno)) && data >= MAX_ERRNO {
        return Err(ActionError::NotAnErrno(data));
    }
    match act {
        Some(Act::KillThread) => Ok(RET_KILL),
        Some(Act::KillProcess) => Ok(RET_KILL_PROCESS),
        Some(Act::Trap) => Ok(RET_TRAP),
        Some(Act::Errno) => Ok(RET_ERRNO | data as u32),
        Some(Act::Trace) => Ok(RET_TRACE | data as u32),
        Some(Act::Log) => Ok(RET_LOG),
        Some(Act::Allow) => Ok(RET_ALLOW),
        Some(Act::Notify) => Err(ActionError::NeedsListener),
        None => Err(ActionError::Unknown),
    }
}
