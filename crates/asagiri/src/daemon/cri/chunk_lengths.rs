//! How a Stream* list call cuts its list into messages (KEP-5825): the
//! number of items in each message, from each item's encoded size on the
//! wire. The Verus contract uses this body.

/// Items per message of the Stream* list calls.
pub(super) const STREAM_CHUNK: usize = 100;
/// Encoded bytes per message of the Stream* list calls (4 MiB).
pub(super) const STREAM_MAX_BYTES: usize = 4 * 1024 * 1024;

/// The item count of each message for items of `wire` encoded bytes each,
/// in order: a message ends when it holds `STREAM_CHUNK` items or the next
/// item would take it past `STREAM_MAX_BYTES`. Every message holds at least
/// one item (a single larger item gets one of its own); an empty list is no
/// message at all.
pub(super) fn chunk_lengths(wire: &[usize]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut count = 0usize;
    let mut bytes = 0usize;
    let mut index = 0usize;
    while index < wire.len() {
        if count > 0 && (count >= STREAM_CHUNK || bytes.saturating_add(wire[index]) > STREAM_MAX_BYTES) {
            out.push(count);
            count = 0;
            bytes = 0;
        }
        bytes = bytes.saturating_add(wire[index]);
        count += 1;
        index += 1;
    }
    if count > 0 {
        out.push(count);
    }
    out
}
