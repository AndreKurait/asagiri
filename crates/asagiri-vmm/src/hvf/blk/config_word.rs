//! The value a guest reads from a virtio device's config space: up to eight
//! bytes from `offset`, little-endian, with bytes past the end reading as zero.

pub(crate) fn config_word(config: &[u8], offset: u64, size: usize) -> u64 {
    let off = offset as usize;
    if off >= config.len() {
        return 0;
    }
    let count = std::cmp::min(std::cmp::min(size, 8), config.len() - off);
    let mut val = 0u64;
    let mut i = 0;
    while i < count {
        val |= (config[off + i] as u64) << (i * 8);
        i += 1;
    }
    val
}
