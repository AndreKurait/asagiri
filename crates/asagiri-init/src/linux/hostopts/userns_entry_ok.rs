//! Whether one `userns_uid` or `userns_gid` line, already read as ids, may
//! be added to a map that has `existing` lines: a non-empty extent whose
//! container and host ranges both end within u32 (no wrap), and room left
//! under the kernel's limit of lines in one uid_map or gid_map.

/// The kernel takes at most this many lines in one uid_map or gid_map.
const MAX_ID_MAP_LINES: usize = 340;

pub(super) fn userns_entry_ok(cid: u32, hid: u32, len: u32, existing: usize) -> bool {
    len != 0 && cid.checked_add(len).is_some() && hid.checked_add(len).is_some() && existing < MAX_ID_MAP_LINES
}
