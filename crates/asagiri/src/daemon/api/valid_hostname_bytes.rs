//! A hostname as the guest writes it into `/etc/hostname` and `/etc/hosts`,
//! read over its bytes: nonempty, and no ASCII control character (0x00 to
//! 0x1f, or 0x7f), which would add a line or a field of its own.

pub(super) fn valid_hostname_bytes(name: &[u8]) -> bool {
    if name.is_empty() {
        return false;
    }
    let mut index = 0usize;
    while index < name.len() {
        if name[index] <= 0x1f || name[index] == 0x7f {
            return false;
        }
        index += 1;
    }
    true
}
