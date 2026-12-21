//! The host id a user-namespace map gives container id 0: that of the first
//! line that starts at container id 0 and maps at least one id, or `None`
//! when no line does (a zero-length line maps nothing and is passed over).

/// One Linux user-namespace UID or GID mapping (`<container_id> <host_id> <length>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdMap {
    pub container_id: u32,
    pub host_id: u32,
    pub length: u32,
}

pub(super) fn root_host(maps: &[IdMap]) -> Option<u32> {
    let mut index = 0;
    while index < maps.len() {
        let map = maps[index];
        if map.container_id == 0 && map.length > 0 {
            return Some(map.host_id);
        }
        index += 1;
    }
    None
}
