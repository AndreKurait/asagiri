//! Whether a create or update must be refused for its swap limit, as Docker
//! refuses it: a positive `MemorySwap` without a memory limit, or below it.
//! 0 (not given) and -1 (unlimited) are always accepted. Proved for every
//! input by proofs/asagiri-engine-swap-limit-refused.rs.

pub(super) fn swap_limit_refused(memory_max: u64, memory_swap: i64) -> bool {
    memory_swap > 0 && (memory_max == 0 || (memory_swap as u64) < memory_max)
}
