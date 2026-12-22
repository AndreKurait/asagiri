//! `HostConfig.MemorySwap` as Docker reports it: twice the memory limit
//! (saturating at `i64::MAX`) when only that was given, else what was given.
//! Proved for every input by proofs/asagiri-engine-memory-swap-reported.rs.

pub(super) fn memory_swap_reported(memory_max: u64, memory_swap: i64) -> i64 {
    if memory_max > 0 && memory_swap == 0 {
        if memory_max <= (i64::MAX / 2) as u64 { (memory_max * 2) as i64 } else { i64::MAX }
    } else {
        memory_swap
    }
}
