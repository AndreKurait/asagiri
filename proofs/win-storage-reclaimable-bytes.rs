use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The bytes reported as reclaimable: unknown when either size is unknown,
/// otherwise the host allocation beyond the in-use bytes when that excess is
/// strictly more than the threshold, and zero for any smaller excess
/// (including in-use bytes at or above the host allocation).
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

fn reclaimable_bytes(disk_host: Option<u64>, disk_in_use: Option<u64>) -> (result: Option<u64>)
    ensures
        result == spec_reclaimable(disk_host, disk_in_use),
        disk_host is None ==> result is None,
        disk_in_use is None ==> result is None,
        (disk_host is Some && disk_in_use is Some) ==> result is Some,
        match (disk_host, disk_in_use) {
            (Some(host), Some(in_use)) => host as int - in_use as int > RECLAIM_THRESHOLD as int ==> result == Some((host - in_use) as u64),
            _ => true,
        },
        match (disk_host, disk_in_use) {
            (Some(host), Some(in_use)) => host as int - in_use as int <= RECLAIM_THRESHOLD as int ==> result == Some(0u64),
            _ => true,
        },
        match result { Some(r) => r == 0 || r > RECLAIM_THRESHOLD, None => true },
{
/* EXECUTABLE_BODY */
}

fn main() {
    assert((64u64 << 20u64) == 67108864u64) by (bit_vector);
    assert(RECLAIM_THRESHOLD == 67108864u64);
    let equal = reclaimable_bytes(Some(10_000_000_000), Some(10_000_000_000));
    assert(equal == Some(0u64));
    let at_threshold = reclaimable_bytes(Some(100 + 67108864), Some(100));
    assert(at_threshold == Some(0u64));
    let above = reclaimable_bytes(Some(100 + 67108864 + 1), Some(100));
    assert(above == Some(67108865u64));
    let in_use_larger = reclaimable_bytes(Some(100), Some(200));
    assert(in_use_larger == Some(0u64));
    let no_host = reclaimable_bytes(None, Some(100));
    assert(no_host == None::<u64>);
    let no_in_use = reclaimable_bytes(Some(100), None);
    assert(no_in_use == None::<u64>);
    let whole_disk = reclaimable_bytes(Some(u64::MAX), Some(0));
    assert(whole_disk == Some(u64::MAX));
}

}
