//! Whether a port-forward stream's writer takes one more chunk: never after
//! it stopped; an empty chunk always, adding nothing; any other only while
//! the bytes it queues stay within MAX_FORWARD_WRITE_BYTES (saturating, so
//! no length wraps the count), and past that the writer is stopped.

/// Per-stream outbound write buffer cap for port-forward (4 MiB): large enough
/// for fast localhost bursts without false drops, bounded so a stalled backend
/// never grows memory without bound or blocks other SPDY streams.
pub(super) const MAX_FORWARD_WRITE_BYTES: usize = 4 * 1024 * 1024;

/// What the writer does with a chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Admit {
    /// It has stopped: the chunk is refused.
    Closed,
    /// The chunk would take it past its cap: it stops, refusing the chunk.
    Overflow,
    /// The chunk is queued (an empty one is not); the bytes queued after it.
    Queue(usize),
}

pub(super) fn forward_admit(queued: usize, len: usize, closed: bool) -> Admit {
    if closed {
        return Admit::Closed;
    }
    if len == 0 {
        return Admit::Queue(queued);
    }
    if queued.saturating_add(len) > MAX_FORWARD_WRITE_BYTES {
        return Admit::Overflow;
    }
    Admit::Queue(queued + len)
}
