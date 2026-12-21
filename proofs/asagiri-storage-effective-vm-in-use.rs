use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS:max */

/* EXECUTABLE_ITEMS:effective */

/// 512 MiB and 1 GiB as numbers.
spec fn mib512() -> int { 536870912 }
spec fn gib() -> int { 1073741824 }

spec fn sat(x: int) -> int { if x > u64::MAX as int { u64::MAX as int } else { x } }
spec fn sub0(a: int, b: int) -> int { if a > b { a - b } else { 0 } }
spec fn min(a: int, b: int) -> int { if a <= b { a } else { b } }

/// ext4's static metadata bound: nothing for an unknown (zero) capacity or a
/// file no longer than the filesystem; otherwise the tail beyond the
/// filesystem, capped at a sixteenth of the capacity plus 512 MiB.
spec fn spec_max(logical_len: u64, capacity: u64) -> int {
    if capacity == 0 || logical_len <= capacity {
        0
    } else {
        min(logical_len - capacity, sat(capacity as int / 16 + mib512()))
    }
}

/// The overhead added to the raw bytes: a recorded floor, lowered to the host
/// allocation beyond the raw bytes when that is known; without a record, the
/// ext4 bound (lowered the same way) once at least 1 GiB of files exists, and
/// nothing on a younger disk.
spec fn spec_overhead(disk_host: Option<u64>, logical_len: Option<u64>, raw: u64, capacity: Option<u64>, recorded_overhead: Option<u64>) -> int {
    let meta = match (logical_len, capacity) {
        (Some(len), Some(cap)) => spec_max(len, cap),
        _ => 0,
    };
    match recorded_overhead {
        Some(saved) => match disk_host {
            Some(host) => min(saved as int, sub0(host as int, raw as int)),
            None => saved as int,
        },
        None => if raw as int >= gib() {
            match disk_host {
                Some(host) => min(meta, sub0(host as int, raw as int)),
                None => meta,
            }
        } else {
            0
        },
    }
}

fn max_ext4_overhead(logical_len: u64, capacity: u64) -> (result: u64)
    ensures
        result as int == spec_max(logical_len, capacity),
        capacity == 0 ==> result == 0,
        logical_len <= capacity ==> result == 0,
        logical_len > capacity ==> result as int <= logical_len - capacity,
        result as int <= capacity as int / 16 + mib512(),
{
/* EXECUTABLE_BODY:max */
}

fn effective_vm_in_use(disk_host: Option<u64>, logical_len: Option<u64>, raw_in_use: Option<u64>, capacity: Option<u64>, recorded_overhead: Option<u64>, max_ext4_overhead: impl Fn(u64, u64) -> u64) -> (result: (Option<u64>, Option<u64>))
    requires
        forall|l: u64, c: u64| max_ext4_overhead.requires((l, c)),
        forall|l: u64, c: u64, r: u64| max_ext4_overhead.ensures((l, c), r) ==> r as int == spec_max(l, c),
    ensures
        // No guest measurement: nothing is known and nothing is recorded.
        raw_in_use is None ==> result == (None::<u64>, None::<u64>),
        // The in-use figure is the raw bytes plus the overhead, saturating.
        match raw_in_use {
            Some(raw) => result.0 == Some(sat(raw as int + spec_overhead(disk_host, logical_len, raw, capacity, recorded_overhead)) as u64),
            None => true,
        },
        // A new floor is reported exactly when a recorded one exists and the overhead fell below it.
        match raw_in_use {
            Some(raw) => result.1 == (match recorded_overhead {
                Some(saved) => if spec_overhead(disk_host, logical_len, raw, capacity, recorded_overhead) < saved as int {
                    Some(spec_overhead(disk_host, logical_len, raw, capacity, recorded_overhead) as u64)
                } else {
                    None::<u64>
                },
                None => None::<u64>,
            }),
            None => true,
        },
        // Never below the raw bytes.
        match (raw_in_use, result.0) {
            (Some(raw), Some(effective)) => raw <= effective,
            (Some(_), None) => false,
            (None, _) => true,
        },
        // A known host allocation at or above the raw bytes is never exceeded,
        // so the metadata never shows up as reclaimable space that is not there.
        match (disk_host, raw_in_use, result.0) {
            (Some(host), Some(raw), Some(effective)) => raw <= host ==> effective <= host,
            _ => true,
        },
        // Without a record, a disk under 1 GiB of files adds nothing, and an older
        // one adds at most the ext4 bound.
        match (raw_in_use, recorded_overhead, result.0) {
            (Some(raw), None, Some(effective)) => (raw as int) < gib() ==> effective == raw,
            _ => true,
        },
        match (raw_in_use, recorded_overhead, logical_len, capacity, result.0) {
            (Some(raw), None, Some(len), Some(cap), Some(effective)) => effective as int <= raw as int + spec_max(len, cap),
            _ => true,
        },
        // The recorded floor never grows: the in-use figure stays within raw plus it,
        // and a reported new floor is strictly lower.
        match (raw_in_use, recorded_overhead, result.0) {
            (Some(raw), Some(saved), Some(effective)) => effective as int <= raw as int + saved as int,
            _ => true,
        },
        match (recorded_overhead, result.1) {
            (Some(saved), Some(lowered)) => lowered < saved,
            (None, Some(_)) => false,
            _ => true,
        },
{
/* EXECUTABLE_BODY:effective */
}

fn main() {
    // max_ext4_overhead at its edges.
    let unknown = max_ext4_overhead(1 << 30, 0);
    assert(unknown == 0);
    let same = max_ext4_overhead(1 << 30, 1 << 30);
    assert(same == 0);
    let one = max_ext4_overhead(1_000_001, 1_000_000);
    assert(one == 1);
    // A 128 GiB file with 3.29 GB of ext4 metadata.
    let mature = max_ext4_overhead(137_438_953_472, 134_148_953_472);
    assert(mature == 3_290_000_000);
    // Online-grown and not yet resized: capped at 64 GiB / 16 + 512 MiB.
    let grown = max_ext4_overhead(274_877_906_944, 68_719_476_736);
    assert(grown == 4_831_838_208);
    let widest = max_ext4_overhead(u64::MAX, u64::MAX - 1);
    assert(widest == 1);

    let none = effective_vm_in_use(Some(104_000_000_000), Some(137_438_953_472), None, Some(134_148_953_472), Some(5), max_ext4_overhead);
    assert(none == (None::<u64>, None::<u64>));
    // Mature disk before the first reclaim: raw plus the ext4 bound.
    let before = effective_vm_in_use(Some(104_000_000_000), Some(137_438_953_472), Some(98_400_000_000), Some(134_148_953_472), None, max_ext4_overhead);
    assert(before == (Some(101_690_000_000u64), None::<u64>));
    // The bound is lowered to what the host allocated beyond the files.
    let host_low = effective_vm_in_use(Some(100_000_000_000), Some(137_438_953_472), Some(98_400_000_000), Some(134_148_953_472), None, max_ext4_overhead);
    assert(host_low == (Some(100_000_000_000u64), None::<u64>));
    // Exactly 1 GiB of files counts as mature, one byte less does not.
    let at_gib = effective_vm_in_use(None, Some(137_438_953_472), Some(1_073_741_824), Some(134_148_953_472), None, max_ext4_overhead);
    assert(at_gib == (Some(4_363_741_824u64), None::<u64>));
    let under_gib = effective_vm_in_use(None, Some(137_438_953_472), Some(1_073_741_823), Some(134_148_953_472), None, max_ext4_overhead);
    assert(under_gib == (Some(1_073_741_823u64), None::<u64>));
    // Fresh sparse disk.
    let fresh = effective_vm_in_use(Some(2_020_000_000), Some(137_438_953_472), Some(20_000_000), Some(134_148_953_472), None, max_ext4_overhead);
    assert(fresh == (Some(20_000_000u64), None::<u64>));
    // Mature disk with unknown sizes adds nothing.
    let no_sizes = effective_vm_in_use(Some(104_000_000_000), None, Some(98_400_000_000), Some(134_148_953_472), None, max_ext4_overhead);
    assert(no_sizes == (Some(98_400_000_000u64), None::<u64>));
    // Recorded floor that still fits, one that is lowered, and an unknown host.
    let recorded = effective_vm_in_use(Some(101_690_000_000), Some(137_438_953_472), Some(98_400_000_000), Some(134_148_953_472), Some(3_290_000_000), max_ext4_overhead);
    assert(recorded == (Some(101_690_000_000u64), None::<u64>));
    let reused = effective_vm_in_use(Some(101_690_000_000), Some(137_438_953_472), Some(99_400_000_000), Some(134_148_953_472), Some(3_290_000_000), max_ext4_overhead);
    assert(reused == (Some(101_690_000_000u64), Some(2_290_000_000u64)));
    let beyond = effective_vm_in_use(Some(10), None, Some(20), None, Some(5), max_ext4_overhead);
    assert(beyond == (Some(20u64), Some(0u64)));
    let no_host = effective_vm_in_use(None, None, Some(u64::MAX - 1), None, Some(5), max_ext4_overhead);
    assert(no_host == (Some(u64::MAX), None::<u64>));
}

}
