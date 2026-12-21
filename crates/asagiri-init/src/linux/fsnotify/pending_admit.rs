//! What `Pending::add` does with one valid line while `queued` lines wait:
//! it is queued while fewer than `MAX_PENDING` wait; past that it is
//! dropped, and a dropped line naming the Mac's mount (it holds
//! `\t/mnt/mac`) arms the epoch expiry so no cached entry stays stale.
//! Proved for every count and line by proofs/init-fsnotify-pending-admit.rs.

/// Lines waiting to be raised; past this, new ones are dropped (a watcher
/// that missed a change in a storm hears of the next one).
pub(super) const MAX_PENDING: usize = 8192;

/// What happens to one line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Admit {
    /// Queued.
    Queue,
    /// Dropped; the guest's cached entries under `/mnt/mac` must expire.
    Expire,
    /// Dropped.
    Discard,
}

pub(super) fn pending_admit(queued: usize, line: &str) -> Admit {
    if queued < MAX_PENDING {
        return Admit::Queue;
    }
    let bytes = line.as_bytes();
    let mut index = 0;
    while index < bytes.len() && bytes.len() - index >= 9 {
        if bytes[index] == b'\t'
            && bytes[index + 1] == b'/'
            && bytes[index + 2] == b'm'
            && bytes[index + 3] == b'n'
            && bytes[index + 4] == b't'
            && bytes[index + 5] == b'/'
            && bytes[index + 6] == b'm'
            && bytes[index + 7] == b'a'
            && bytes[index + 8] == b'c'
        {
            return Admit::Expire;
        }
        index += 1;
    }
    Admit::Discard
}
