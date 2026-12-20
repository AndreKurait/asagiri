use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS:reclaimable */

/* EXECUTABLE_ITEMS:compact */

/// The bytes reported as reclaimable (as in win-storage-reclaimable-bytes).
spec fn spec_reclaimable(disk_host: Option<u64>, disk_in_use: Option<u64>) -> Option<u64> {
    match (disk_host, disk_in_use) {
        (Some(host), Some(in_use)) => if host as int - in_use as int > RECLAIM_THRESHOLD as int {
            Some((host - in_use) as u64)
        } else {
            Some(0u64)
        },
        _ => None,
    }
}

/// Compaction runs only on a non-sparse VHDX: with a known in-use size,
/// exactly when the post-fstrim allocation exceeds it by more than the
/// threshold; without one, exactly when fstrim did not shrink the file.
spec fn spec_compact(vhdx_sparse: bool, before: u64, mid: u64, effective_in_use: Option<u64>) -> bool {
    if vhdx_sparse {
        false
    } else {
        match effective_in_use {
            Some(in_use) => mid as int - in_use as int > RECLAIM_THRESHOLD as int,
            None => mid >= before,
        }
    }
}

fn reclaimable_bytes(disk_host: Option<u64>, disk_in_use: Option<u64>) -> (result: Option<u64>)
    ensures
        result == spec_reclaimable(disk_host, disk_in_use),
{
/* EXECUTABLE_BODY:reclaimable */
}

fn compact_wanted(vhdx_sparse: bool, before: u64, mid: u64, effective_in_use: Option<u64>, reclaimable_bytes: impl Fn(Option<u64>, Option<u64>) -> Option<u64>) -> (result: bool)
    requires
        forall|h: Option<u64>, u: Option<u64>| reclaimable_bytes.requires((h, u)),
        forall|h: Option<u64>, u: Option<u64>, r: Option<u64>| reclaimable_bytes.ensures((h, u), r) ==> r == spec_reclaimable(h, u),
    ensures
        result == spec_compact(vhdx_sparse, before, mid, effective_in_use),
        vhdx_sparse ==> !result,
        !vhdx_sparse && effective_in_use is None ==> result == (mid >= before),
        match effective_in_use {
            Some(in_use) => !vhdx_sparse ==> result == (mid as int - in_use as int > RECLAIM_THRESHOLD as int),
            None => true,
        },
{
/* EXECUTABLE_BODY:compact */
}

fn main() {
    assert((64u64 << 20u64) == 67108864u64) by (bit_vector);
    assert(RECLAIM_THRESHOLD == 67108864u64);
    let sparse = compact_wanted(true, 20_000_000_000, 20_000_000_000, Some(0), reclaimable_bytes);
    assert(!sparse);
    let at_threshold = compact_wanted(false, 0, 100 + 67108864, Some(100), reclaimable_bytes);
    assert(!at_threshold);
    let above = compact_wanted(false, 0, 100 + 67108864 + 1, Some(100), reclaimable_bytes);
    assert(above);
    let in_use_larger = compact_wanted(false, 0, 100, Some(200), reclaimable_bytes);
    assert(!in_use_larger);
    let unknown_shrunk = compact_wanted(false, 20_000_000_000, 12_000_000_000, None, reclaimable_bytes);
    assert(!unknown_shrunk);
    let unknown_same = compact_wanted(false, 20_000_000_000, 20_000_000_000, None, reclaimable_bytes);
    assert(unknown_same);
    let r = reclaimable_bytes(Some(100), None);
    assert(r == None::<u64>);
}

}
