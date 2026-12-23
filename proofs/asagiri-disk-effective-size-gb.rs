use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// A disk size `gib_bytes` (and so `size_bytes`) accepts: at least 1 GiB and at most
/// i64::MAX bytes.
spec fn valid(gb: u64) -> bool {
    1 <= gb && gb * 1_073_741_824 <= i64::MAX
}

spec fn max(a: int, b: int) -> int {
    if a >= b { a } else { b }
}

/// The size asked for: a valid ASAGIRI_DISK_GB, else a valid vm.json value,
/// else the default. An invalid environment value falls through to vm.json.
spec fn wanted(env_gb: Option<u64>, configured_gb: Option<u64>, default_gb: u64) -> int {
    match env_gb {
        Some(gb) if valid(gb) => gb as int,
        _ => match configured_gb {
            Some(gb) if valid(gb) => gb as int,
            _ => default_gb as int,
        },
    }
}

fn effective_size_gb(env_gb: Option<u64>, configured_gb: Option<u64>, current_gb: u64, default_gb: u64) -> (result: u64)
    ensures
        result == max(wanted(env_gb, configured_gb, default_gb), max(current_gb as int, default_gb as int)),
        result >= current_gb,
        result >= default_gb,
        result == current_gb || result == default_gb || result == wanted(env_gb, configured_gb, default_gb),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // The engine's default and floor of 64 GiB.
    let neither = effective_size_gb(None, None, 64, 64);
    assert(neither == 64);
    let small_disk = effective_size_gb(None, None, 32, 64);
    assert(small_disk == 64);
    let configured = effective_size_gb(None, Some(128), 64, 64);
    assert(configured == 128);
    let env_wins = effective_size_gb(Some(256), Some(128), 64, 64);
    assert(env_wins == 256);
    let never_shrinks = effective_size_gb(Some(64), Some(96), 128, 64);
    assert(never_shrinks == 128);
    // A zero or oversized environment value falls through to vm.json.
    let zero_env = effective_size_gb(Some(0), Some(128), 64, 64);
    assert(zero_env == 128);
    let largest = effective_size_gb(Some(8_589_934_591), Some(128), 64, 64);
    assert(largest == 8_589_934_591);
    let too_large = effective_size_gb(Some(8_589_934_592), Some(128), 64, 64);
    assert(too_large == 128);
    let both_invalid = effective_size_gb(Some(u64::MAX), Some(0), 64, 64);
    assert(both_invalid == 64);
    let huge_current = effective_size_gb(None, None, u64::MAX, 64);
    assert(huge_current == u64::MAX);
}

}
