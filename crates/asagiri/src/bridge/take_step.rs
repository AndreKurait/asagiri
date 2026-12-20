//! One look at a connection's credit by a sender with `n` more bytes:
//! `Window::take` waits on each `Wait` and stops at the others. Proved for
//! every state by proofs/asagiri-bridge-take-step.rs.

/// What a sender does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TakeStep {
    /// A whole window is unacknowledged: wait for an ACK or the close.
    Wait,
    /// The connection has closed: send nothing.
    Closed,
    /// Send: this many bytes are now unacknowledged.
    Granted(usize),
}

/// `used` bytes unacknowledged and the connection `closed` or not, with at
/// most `window` unacknowledged before a sender waits. A closed
/// connection never grants, waiting or not.
pub(super) fn take_step(used: usize, closed: bool, n: usize, window: usize) -> TakeStep {
    if closed {
        TakeStep::Closed
    } else if used >= window {
        TakeStep::Wait
    } else {
        TakeStep::Granted(used + n)
    }
}
