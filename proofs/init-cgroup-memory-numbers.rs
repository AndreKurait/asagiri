use vstd::prelude::*;

verus! {

// A sum that stops at u64::MAX.
spec fn sat(x: int) -> int {
    if x > u64::MAX { u64::MAX as int } else { x }
}

// The kernel memory: the 5.18+ total, or the older counters added up.
spec fn kernel_used(kernel: u64, parts: [u64; 6]) -> int {
    if kernel != 0 {
        kernel as int
    } else {
        sat(parts@[0] + parts@[1] + parts@[2] + parts@[3] + parts@[4] + parts@[5])
    }
}

// File cache other than shmem (which held already counts), never below zero.
spec fn cache(shmem: u64, file: u64) -> int {
    if file >= shmem { file - shmem } else { 0 }
}

// The part of that cache to keep: the larger of active and mapped file pages, at most the cache.
spec fn working_cache(shmem: u64, file: u64, active_file: u64, file_mapped: u64) -> int {
    let hot: int = if active_file >= file_mapped { active_file as int } else { file_mapped as int };
    if hot <= cache(shmem, file) { hot } else { cache(shmem, file) }
}

fn memory_numbers(anon: u64, shmem: u64, kernel: u64, kernel_parts: [u64; 6], file: u64, active_file: u64, file_mapped: u64) -> (result: (u64, u64))
    ensures
        result.0 == sat(anon + shmem + kernel_used(kernel, kernel_parts)),
        result.1 == sat(result.0 + working_cache(shmem, file, active_file, file_mapped)),
        result.0 <= result.1,
        result.1 - result.0 <= cache(shmem, file),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // memory_tests: kernel total present, mapped pages larger than active ones.
    let r = memory_numbers(100, 50, 20, [0, 0, 0, 0, 0, 0], 1000, 200, 700);
    assert(r == (170u64, 870u64));
    // Shared-heavy: cache = 1000 - 800 bounds the 800 mapped pages.
    let r = memory_numbers(100, 800, 20, [0, 0, 0, 0, 0, 0], 1000, 200, 800);
    assert(r == (920u64, 1120u64));
    // Pre-5.18 kernel: the parts are summed; cold cache is left out.
    let r = memory_numbers(100, 20, 0, [4, 5, 0, 0, 0, 6], 10000, 0, 0);
    assert(r == (135u64, 135u64));
    // A total kernel counter wins over the parts.
    let r = memory_numbers(0, 0, 7, [1, 1, 1, 1, 1, 1], 0, 0, 0);
    assert(r == (7u64, 7u64));
    // Every part is added.
    let r = memory_numbers(0, 0, 0, [1, 2, 4, 8, 16, 32], 0, 0, 0);
    assert(r == (63u64, 63u64));
    // Empty memory.stat.
    let r = memory_numbers(0, 0, 0, [0, 0, 0, 0, 0, 0], 0, 0, 0);
    assert(r == (0u64, 0u64));
    // shmem larger than file: no cache to keep.
    let r = memory_numbers(0, 10, 0, [0, 0, 0, 0, 0, 0], 5, 5, 5);
    assert(r == (10u64, 10u64));
    // Active pages larger than mapped, within the cache.
    let r = memory_numbers(1, 0, 0, [0, 0, 0, 0, 0, 0], 50, 30, 10);
    assert(r == (1u64, 31u64));
    // Saturation everywhere.
    let r = memory_numbers(u64::MAX, u64::MAX, 0, [u64::MAX, u64::MAX, u64::MAX, u64::MAX, u64::MAX, u64::MAX], u64::MAX, u64::MAX, u64::MAX);
    assert(r == (u64::MAX, u64::MAX));
    let r = memory_numbers(u64::MAX - 1, 0, 0, [0, 0, 0, 0, 0, 0], 5, 5, 0);
    assert(r == ((u64::MAX - 1) as u64, u64::MAX));
}

}
