//! Whether one `UsernsMap` entry, already read as u32 container id, host id
//! and length, is refused: an empty extent, or a container or host range
//! that would end past u32 (wrap).

pub(super) fn userns_range_invalid(c: u32, h: u32, l: u32) -> bool {
    l == 0 || c.checked_add(l).is_none() || h.checked_add(l).is_none()
}
