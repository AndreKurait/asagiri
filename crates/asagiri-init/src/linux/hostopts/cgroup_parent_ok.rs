//! Whether a `cgroup_parent` line's path may be used beneath
//! `/sys/fs/cgroup`: absolute, at most 512 bytes, no control byte (below
//! 0x20, or 0x7f), no `.` or `..` segment between slashes, and at least one
//! non-empty segment. `validate_cgroup_parent` then joins the non-empty
//! segments. Proved for every string by proofs/init-hostopts-cgroup-parent-ok.rs.

pub(super) fn cgroup_parent_ok(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    if bytes.is_empty() || bytes[0] != b'/' || bytes.len() > 512 {
        return false;
    }
    let mut has_segment = false;
    let mut index = 0;
    while index < bytes.len() {
        let b = bytes[index];
        if b < 0x20 || b == 0x7f {
            return false;
        }
        // A `.` or `..` segment starts here.
        if b == b'.'
            && (index == 0 || bytes[index - 1] == b'/')
            && (index + 1 == bytes.len()
                || bytes[index + 1] == b'/'
                || (bytes[index + 1] == b'.' && (index + 2 == bytes.len() || bytes[index + 2] == b'/')))
        {
            return false;
        }
        if b != b'/' {
            has_segment = true;
        }
        index += 1;
    }
    has_segment
}
