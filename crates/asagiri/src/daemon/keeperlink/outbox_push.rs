//! Whether a keeper frame may enter the outbox (keeperlink.rs `OutboxState::push_whole`).
//! Proved for every input by proofs/asagiri-keeperlink-outbox-push.rs.

/// What `push_whole` does with a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OutboxPush {
    /// The link is closed: refuse with its close reason.
    Closed,
    /// The whole frame does not fit in the budget: refuse, append nothing.
    Full,
    /// Append the whole frame.
    Append,
}

/// A frame of `frame` bytes offered to an outbox holding `queued` bytes of
/// `budget`. The sum saturates, so no length can wrap into acceptance.
pub(super) fn outbox_push(closed: bool, queued: usize, frame: usize, budget: usize) -> OutboxPush {
    if closed {
        return OutboxPush::Closed;
    }
    if queued.saturating_add(frame) > budget {
        return OutboxPush::Full;
    }
    OutboxPush::Append
}
