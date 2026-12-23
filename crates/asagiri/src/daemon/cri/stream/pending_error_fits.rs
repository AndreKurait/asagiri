//! Whether a port-forward error stream may wait for its data stream: its
//! `requestid` must be short enough, and an id not already waiting needs a
//! free place, so a client that sends only error streams cannot grow the
//! connection's map without bound.

/// Error streams waiting for their data stream, at most, per connection:
/// two for each of the connection's `MAX_FORWARDS` streams (checked where
/// that constant is defined).
pub(super) const MAX_PENDING_ERRORS: usize = 256;

/// The longest port-forward `requestid` kept.
pub(super) const MAX_REQUEST_ID: usize = 64;

pub(super) fn pending_error_fits(rid_len: usize, known: bool, pending: usize) -> bool {
    rid_len <= MAX_REQUEST_ID && (known || pending < MAX_PENDING_ERRORS)
}
