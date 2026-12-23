//! The checksum of a 512-byte tar header as tar-rs reckons it: the sum of
//! its bytes, with the eight bytes of the checksum field itself (148..156)
//! counted as spaces.

pub(super) fn checksum(h: &[u8; 512]) -> u64 {
    // The checksum field's eight bytes, as spaces.
    let mut sum: u64 = 8 * 32;
    let mut index = 0usize;
    while index < 512 {
        if index == 148 {
            index = 156;
        }
        sum += h[index] as u64;
        index += 1;
    }
    sum
}
