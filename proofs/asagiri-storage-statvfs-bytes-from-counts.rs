use vstd::prelude::*;

verus! {

/// The byte unit statvfs counts in: the fragment size, or the block size
/// when the fragment size is 0.
spec fn unit_of(frsize: u64, bsize: u64) -> int {
    if frsize > 0 { frsize as int } else { bsize as int }
}

/// Used blocks: total minus free, never below zero.
spec fn used_blocks(blocks: u64, bfree: u64) -> int {
    if bfree >= blocks { 0 } else { blocks - bfree }
}

/// A byte count as u64 reports it: saturated at u64::MAX.
spec fn saturated(x: int) -> int {
    if x > u64::MAX as int { u64::MAX as int } else { x }
}

/// What the function reports in use never exceeds what it reports as
/// capacity, for every input (both results equal these spec values).
proof fn lemma_in_use_within_capacity(blocks: u64, bfree: u64, frsize: u64, bsize: u64)
    ensures
        saturated(used_blocks(blocks, bfree) * unit_of(frsize, bsize)) <= saturated(blocks as int * unit_of(frsize, bsize)),
{
    let used = used_blocks(blocks, bfree);
    let unit = unit_of(frsize, bsize);
    assert(used * unit <= blocks as int * unit) by (nonlinear_arith)
        requires 0 <= used <= blocks as int, 0 <= unit;
}

fn statvfs_bytes_from_counts(blocks: u64, bfree: u64, frsize: u64, bsize: u64) -> (result: (u64, u64))
    ensures
        result.0 as int == saturated(used_blocks(blocks, bfree) * unit_of(frsize, bsize)),
        result.1 as int == saturated(blocks as int * unit_of(frsize, bsize)),
        bfree >= blocks ==> result.0 == 0,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // A 1 TiB disk in 4 KiB blocks with 4 GiB used: bfree, not bavail.
    let (in_use, capacity) = statvfs_bytes_from_counts(268435456, 268435456 - 1048576, 4096, 4096);
    assert(in_use == 4294967296u64);
    assert(capacity == 1099511627776u64);
    // A zero fragment size falls back to the block size.
    let fallback = statvfs_bytes_from_counts(1000, 750, 0, 4096);
    assert(fallback.0 == 250 * 4096 && fallback.1 == 1000 * 4096);
    // The fragment size wins over the block size.
    let fragments = statvfs_bytes_from_counts(1000, 750, 1024, 4096);
    assert(fragments.0 == 250 * 1024 && fragments.1 == 1000 * 1024);
    // More free than total (a racing count) is nothing in use.
    let over = statvfs_bytes_from_counts(10, 20, 4096, 4096);
    assert(over.0 == 0 && over.1 == 40960);
    // Products past u64::MAX saturate.
    let huge = statvfs_bytes_from_counts(u64::MAX, 0, 2, 2);
    assert(huge.0 == u64::MAX && huge.1 == u64::MAX);
    // A zero unit reports nothing.
    let zero = statvfs_bytes_from_counts(1000, 750, 0, 0);
    assert(zero.0 == 0 && zero.1 == 0);
}

}
