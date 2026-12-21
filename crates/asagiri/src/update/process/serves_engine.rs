//! Whether the process the kernel describes for the engine socket's peer is
//! this user's Asagiri engine: the description is of that pid, the process
//! runs as this effective user, its start time is known (seconds not 0, so
//! later checks can bind to it), and its kernel name is one of the allowed
//! names exactly.

pub(super) fn serves_engine(observed_pid: i32, pid: i32, uid: u32, euid: u32, started: u64, name: &[u8], names: &[&[u8]]) -> bool {
    if observed_pid != pid || uid != euid || started == 0 {
        return false;
    }
    let mut index = 0usize;
    while index < names.len() {
        if names[index] == name {
            return true;
        }
        index += 1;
    }
    false
}
