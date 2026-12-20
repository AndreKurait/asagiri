//! A uid, gid or mode of a build step's mount, as the 32-bit number the guest
//! takes.
//!
//! `value` is the request's number (`None` when it is absent or not an
//! unsigned integer) and `default` stands in for an absent one. A number
//! that does not fit in 32 bits gives `None`, so the mount is refused instead
//! of wrapped (uid 4294967296 would otherwise become uid 0, root).

pub(super) fn mount_number(value: Option<u64>, default: u32) -> Option<u32> {
    match value {
        None => Some(default),
        Some(number) => {
            if number > u32::MAX as u64 {
                None
            } else {
                Some(number as u32)
            }
        }
    }
}
