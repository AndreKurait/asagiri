//! The IPv4 netmask of a prefix length from 0 to 32: its top `prefix` bits set.

pub(super) fn mask_from_prefix(prefix: u8) -> u32 {
    if prefix == 0 { 0 } else { u32::MAX << (32 - u32::from(prefix)) }
}
