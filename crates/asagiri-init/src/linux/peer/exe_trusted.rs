//! Executable identity rule (m8) for `ctl.sock` peers: the peer's
//! `/proc/<pid>/exe` `(dev, ino)` must be the daemon recorded in the keeper
//! record, or an installed `asagiri` binary that is a regular file owned by
//! the keeper's euid and not writable by group or others. The caller reads
//! the metadata; this decides on what it read.

/// The metadata of one installed `asagiri` path that could be read.
#[derive(Clone, Copy)]
pub(super) struct ExeCandidate {
    pub is_file: bool,
    pub uid: u32,
    pub mode: u32,
    pub dev: u64,
    pub ino: u64,
}

pub(super) fn exe_trusted(exe_dev: u64, exe_ino: u64, daemon_dev: u64, daemon_ino: u64, want_uid: u32, candidates: &[ExeCandidate]) -> bool {
    // A record without a daemon identity, (0, 0), matches nobody.
    if exe_dev == daemon_dev && exe_ino == daemon_ino && (daemon_dev != 0 || daemon_ino != 0) {
        return true;
    }
    let mut index = 0;
    while index < candidates.len() {
        let candidate = candidates[index];
        // Must not be writable by group or others (m8).
        if candidate.is_file
            && candidate.uid == want_uid
            && candidate.mode & 0o022 == 0
            && candidate.dev == exe_dev
            && candidate.ino == exe_ino
        {
            return true;
        }
        index += 1;
    }
    false
}
