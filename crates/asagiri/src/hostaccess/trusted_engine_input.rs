//! Whether an AppImage engine binary may be copied into `/usr/local/bin` by
//! the root-run installer: a regular file, writable by neither its group nor
//! other users, executable by its owner, and owned by the installing user
//! unless it sits on a verified read-only FUSE mount.

pub(super) fn trusted_engine_input(is_file: bool, mode: u32, uid: u32, euid: u32, readonly_fuse: bool) -> bool {
    is_file && mode & 0o022 == 0 && mode & 0o100 != 0 && (readonly_fuse || uid == euid)
}
