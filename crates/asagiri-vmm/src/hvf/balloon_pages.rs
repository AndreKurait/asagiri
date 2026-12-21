//! How many 4 KiB pages the balloon asks the guest to give back so that it
//! keeps `target` of its `ram_bytes` (a target above the RAM keeps it all).

pub(super) fn balloon_pages(ram_bytes: u64, target: u64) -> u32 {
    let kept = std::cmp::min(target, ram_bytes);
    std::cmp::min((ram_bytes - kept) >> 12, u32::MAX as u64) as u32
}
