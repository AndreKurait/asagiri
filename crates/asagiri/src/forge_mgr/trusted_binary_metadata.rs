//! Whether the metadata of a standalone `asagiri-forge` binary allows
//! running it (forge_mgr.rs's `trusted_standalone_binary`). Proved for every
//! input by proofs/asagiri-forge-mgr-trusted-binary-metadata.rs.

/// `link_*` describe the path itself (`symlink_metadata`), the rest the file
/// it names (`metadata`); `euid` is this process's effective uid. A symlink
/// must be ours, or root's with `allow_root`; the file must be a regular
/// file with an execute bit, writable by neither group nor others, and ours,
/// or root's with `allow_root`.
pub(super) fn trusted_binary_metadata(link_is_symlink: bool, link_uid: u32, is_file: bool, mode: u32, uid: u32, euid: u32, allow_root: bool) -> bool {
    if link_is_symlink && link_uid != euid && !(allow_root && link_uid == 0) {
        return false;
    }
    is_file && (mode & 0o111) != 0 && (mode & 0o022) == 0 && (uid == euid || (allow_root && uid == 0))
}
