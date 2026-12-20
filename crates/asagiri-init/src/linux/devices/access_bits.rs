//! A device rule's permissions (`rwm`) as the filter's access bits, read
//! byte by byte: proved for every string by
//! proofs/init-devices-access-bits.rs.

/// Access bits in `bpf_cgroup_dev_ctx.access_type >> 16`.
pub const MKNOD: u32 = 1;
pub const READ: u32 = 2;
pub const WRITE: u32 = 4;

/// `rwm` as access bits.
pub fn access_bits(perms: &str) -> Option<u32> {
    let bytes = perms.as_bytes();
    let mut a = 0;
    let mut index = 0;
    while index < bytes.len() {
        a |= match bytes[index] {
            b'r' => READ,
            b'w' => WRITE,
            b'm' => MKNOD,
            _ => return None,
        };
        index += 1;
    }
    if a != 0 { Some(a) } else { None }
}
