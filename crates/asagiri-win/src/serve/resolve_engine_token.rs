//! What an opened Program Files engine process resolves to, from its token
//! check. Proved for every token result by
//! proofs/win-serve-resolve-engine-token.rs.

#[derive(Debug, PartialEq, Eq)]
pub(super) enum ProcessInfo {
    /// Opened and inspected: an optional trusted engine under Program Files
    /// along with the process creation time when readable.
    Known { engine: Option<&'static str>, created: Option<u64> },
    /// Access denied: owner must be verified for this PID via SCM or WTS.
    Denied,
    /// Exited or a minimal kernel process with no executable path.
    Gone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TokenTrust {
    Trusted,
    Untrusted,
    Denied,
    Gone,
}

/// Resolves the token check result for an opened Program Files engine process.
/// When token access is denied, only a process verified as SYSTEM in Session 0
/// matches; non-SYSTEM processes are treated as untrusted rather than routed to
/// a filename-only fallback. `is_system_session0` is asked only then.
pub(super) fn resolve_engine_token(engine: &'static str, created: Option<u64>, trust: TokenTrust, is_system_session0: impl FnOnce() -> bool) -> ProcessInfo {
    match trust {
        TokenTrust::Trusted => ProcessInfo::Known { engine: Some(engine), created },
        TokenTrust::Untrusted => ProcessInfo::Known { engine: None, created },
        TokenTrust::Denied => ProcessInfo::Known { engine: if is_system_session0() { Some(engine) } else { None }, created },
        TokenTrust::Gone => ProcessInfo::Gone,
    }
}
