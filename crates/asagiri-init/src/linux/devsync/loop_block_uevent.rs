//! Whether a kernel `NETLINK_KOBJECT_UEVENT` datagram is a block event for a
//! loop device: read as NUL-separated fields (as `<[u8]>::split` on NUL reads
//! them), one field is exactly `SUBSYSTEM=block` and one is `DEVNAME=`
//! followed by a name `loop_name` accepts. The parent passes its byte-level
//! `is_loop_block_name`, which accepts only ASCII, so this is the same as
//! reading the name as UTF-8 first. Proved for every datagram by
//! proofs/init-devsync-is-loop-block-name.rs.

/// `SUBSYSTEM=block`, byte by byte.
#[allow(clippy::byte_char_slices)]
const SUBSYSTEM_BLOCK: [u8; 15] = [b'S', b'U', b'B', b'S', b'Y', b'S', b'T', b'E', b'M', b'=', b'b', b'l', b'o', b'c', b'k'];
/// `DEVNAME=`, byte by byte.
#[allow(clippy::byte_char_slices)]
const DEVNAME: [u8; 8] = [b'D', b'E', b'V', b'N', b'A', b'M', b'E', b'='];

pub(super) fn loop_block_uevent(packet: &[u8], loop_name: impl Fn(&[u8]) -> bool) -> bool {
    let mut is_block = false;
    let mut is_loop = false;
    let mut start = 0;
    loop {
        // The field from `start` to the next NUL or the end.
        let mut end = start;
        while end < packet.len() && packet[end] != 0 {
            end += 1;
        }
        let field = &packet[start..end];
        if field == SUBSYSTEM_BLOCK.as_slice() {
            is_block = true;
        } else if field.len() >= DEVNAME.len() {
            let head = &field[..DEVNAME.len()];
            if head == DEVNAME.as_slice() && loop_name(&field[DEVNAME.len()..]) {
                is_loop = true;
            }
        }
        if end == packet.len() {
            break;
        }
        start = end + 1;
    }
    is_block && is_loop
}
