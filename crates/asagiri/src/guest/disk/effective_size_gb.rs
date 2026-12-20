//! Choose the data disk size in GiB that Settings and status report.

/// The largest GiB count whose size in bytes fits the disk image (an `i64`
/// file length): `i64::MAX / 2^30`, the limit `gib_bytes` enforces.
const MAX_GB: u64 = 8_589_934_591;

/// `env_gb` is `ASAGIRI_DISK_GB` read as a number (None when unset or not a
/// number) and `configured_gb` is `vm.json`'s `disk_gb`. The first of them that
/// is a valid disk size wins, else `default_gb`; the result is never below
/// `current_gb` or `default_gb`.
pub(super) fn effective_size_gb(env_gb: Option<u64>, configured_gb: Option<u64>, current_gb: u64, default_gb: u64) -> u64 {
    let min_gb = std::cmp::max(current_gb, default_gb);
    let wanted = match (env_gb, configured_gb) {
        (Some(gb @ 1..=MAX_GB), _) => gb,
        (_, Some(gb @ 1..=MAX_GB)) => gb,
        _ => default_gb,
    };
    std::cmp::max(wanted, min_gb)
}
