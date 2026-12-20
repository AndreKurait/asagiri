//! What the stopped gate does with a connection's first request
//! (StoppedGate::inspect_request in refuse.rs, which clears the gate and its
//! marker on Wake). Proved for every input by proofs/win-refuse-gate-decision.rs.

/// Action the Windows pipe server should take for an incoming connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateDecision {
    /// Engine is not stopped: forward normally.
    Forward,
    /// Engine was stopped and the request is `POST /asagiri/wake` (or `/v*/asagiri/wake`):
    /// gate and marker are now cleared; forward the already-read request bytes.
    Wake,
    /// Engine is already stopped and the request is `POST /asagiri/stop`: reply
    /// HTTP 204 No Content immediately without spawning `wsl.exe`.
    AlreadyStopped,
    /// Engine is stopped and the request is not a wake: reply HTTP 503 with
    /// [`STOPPED`](super::STOPPED) without spawning `wsl.exe`.
    Refuse,
}

/// `wake` and `stop` say whether the request is `POST /asagiri/wake` or
/// `POST /asagiri/stop` (refuse.rs's is_wake_request and is_stop_request);
/// only a stopped gate looks at them, and wake is checked first.
pub(super) fn gate_decision(stopped: bool, wake: bool, stop: bool) -> GateDecision {
    if !stopped {
        return GateDecision::Forward;
    }
    if wake {
        GateDecision::Wake
    } else if stop {
        GateDecision::AlreadyStopped
    } else {
        GateDecision::Refuse
    }
}
