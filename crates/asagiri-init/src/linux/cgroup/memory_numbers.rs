//! The arithmetic of a cgroup's memory reading: what it holds and cannot give
//! back, and the working set a balloon should preserve, from memory.stat's
//! counters (read by `memory_from`).
//!
//! Returns `(held, working_set)` in bytes. `kernel_parts` are `kernel_stack`,
//! `pagetables`, `percpu`, `sock`, `vmalloc` and `slab`, summed only when
//! the total `kernel` counter is absent (zero). Every sum saturates.

pub(super) fn memory_numbers(anon: u64, shmem: u64, kernel: u64, kernel_parts: [u64; 6], file: u64, active_file: u64, file_mapped: u64) -> (u64, u64) {
    // "kernel" sums the rest since 5.18; before that, add them up.
    let kernel = match kernel {
        0 => kernel_parts[0].saturating_add(kernel_parts[1]).saturating_add(kernel_parts[2])
            .saturating_add(kernel_parts[3]).saturating_add(kernel_parts[4]).saturating_add(kernel_parts[5]),
        k => k,
    };
    let held = anon.saturating_add(shmem).saturating_add(kernel);
    // file includes shmem, already in held. Active and mapped file pages
    // overlap, so reserve their maximum rather than adding both. Mapped
    // pages matter for databases even before they reach the active LRU.
    // Bound that reservation by non-shmem file cache to avoid counting the
    // full mapped/shmem totals twice. Cold, unmapped cache remains reclaimable.
    let cache = file.saturating_sub(shmem);
    let working_cache = std::cmp::min(std::cmp::max(active_file, file_mapped), cache);
    (held, held.saturating_add(working_cache))
}
