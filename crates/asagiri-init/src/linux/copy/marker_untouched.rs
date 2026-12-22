//! Whether the marker's attributes are those the agent gave it at start: a
//! regular file, empty, permission bits (setuid, setgid and sticky
//! included) exactly 0755 whatever the file-type bits, owned by root:root.
//! Proved for every input by proofs/init-copy-marker-untouched.rs.

pub(super) fn marker_untouched(is_file: bool, len: u64, mode: u32, uid: u32, gid: u32) -> bool {
    is_file && len == 0 && mode & 0o7777 == 0o755 && uid == 0 && gid == 0
}
