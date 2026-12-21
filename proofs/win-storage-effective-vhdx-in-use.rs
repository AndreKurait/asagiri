use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn effective_vhdx_in_use(disk_host: Option<u64>, raw_in_use: Option<u64>, recorded_overhead: Option<u64>) -> (result: (Option<u64>, Option<u64>))
    ensures
        // No guest measurement: nothing is known.
        raw_in_use is None ==> result == (None::<u64>, None::<u64>),
        // No recorded floor: the raw bytes, nothing to record.
        match (raw_in_use, recorded_overhead) {
            (Some(raw), None) => result == (Some(raw), None::<u64>),
            _ => true,
        },
        // Host size unknown: raw plus the whole floor, saturating, never clamped.
        match (disk_host, raw_in_use, recorded_overhead) {
            (None, Some(raw), Some(saved)) => result == (Some(
                if raw as int + saved as int > u64::MAX as int { u64::MAX } else { (raw + saved) as u64 }), None::<u64>),
            _ => true,
        },
        // The host has room for raw plus the floor: exactly that, not clamped.
        match (disk_host, raw_in_use, recorded_overhead) {
            (Some(host), Some(raw), Some(saved)) => raw as int + saved as int <= host as int
                ==> result == (Some((raw + saved) as u64), None::<u64>),
            _ => true,
        },
        // The floor would pass the host size: the effective size is the host size
        // (no phantom reclaimable space) and the floor is lowered to host - raw.
        match (disk_host, raw_in_use, recorded_overhead) {
            (Some(host), Some(raw), Some(saved)) => raw <= host && (host as int) < raw as int + saved as int
                ==> result == (Some(host), Some((host - raw) as u64)),
            _ => true,
        },
        // Raw bytes beyond the host size: no floor is added, and a nonzero floor is lowered to zero.
        match (disk_host, raw_in_use, recorded_overhead) {
            (Some(host), Some(raw), Some(saved)) => host < raw
                ==> result == (Some(raw), if saved > 0 { Some(0u64) } else { None::<u64> }),
            _ => true,
        },
        // Never below the raw bytes, and a lowered floor is always strictly lower.
        match (raw_in_use, result.0) {
            (Some(raw), Some(effective)) => raw <= effective,
            (Some(_), None) => false,
            (None, _) => true,
        },
        match (recorded_overhead, result.1) {
            (Some(saved), Some(lowered)) => lowered < saved,
            (None, Some(_)) => false,
            _ => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let none = effective_vhdx_in_use(Some(20_000_000_000), None, Some(2_400_000_000));
    assert(none == (None::<u64>, None::<u64>));
    let first = effective_vhdx_in_use(Some(20_000_000_000), Some(15_000_000_000), None);
    assert(first == (Some(15_000_000_000u64), None::<u64>));
    let exact = effective_vhdx_in_use(Some(17_400_000_000), Some(15_000_000_000), Some(2_400_000_000));
    assert(exact == (Some(17_400_000_000u64), None::<u64>));
    let reused = effective_vhdx_in_use(Some(17_400_000_000), Some(16_000_000_000), Some(2_400_000_000));
    assert(reused == (Some(17_400_000_000u64), Some(1_400_000_000u64)));
    let beyond = effective_vhdx_in_use(Some(10), Some(20), Some(5));
    assert(beyond == (Some(20u64), Some(0u64)));
    let beyond_no_floor = effective_vhdx_in_use(Some(10), Some(20), Some(0));
    assert(beyond_no_floor == (Some(20u64), None::<u64>));
    let unknown_host = effective_vhdx_in_use(None, Some(u64::MAX - 1), Some(5));
    assert(unknown_host == (Some(u64::MAX), None::<u64>));
    let full = effective_vhdx_in_use(Some(u64::MAX), Some(u64::MAX), Some(u64::MAX));
    assert(full == (Some(u64::MAX), Some(0u64)));
}

}
