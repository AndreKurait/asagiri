use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// A duration field as the probe loop uses it: the field itself when
/// positive, Docker's default when 0 or negative.
spec fn duration_ns(field: i64, default: int) -> int {
    if field > 0 { field as int } else { default }
}

fn effective_settings(interval: i64, timeout: i64, start_period: i64, start_interval: i64, retries: i64) -> (result: (u64, u64, u64, u64, u32))
    ensures
        result.0 as int == duration_ns(interval, 30_000_000_000),
        result.1 as int == duration_ns(timeout, 30_000_000_000),
        result.2 as int == duration_ns(start_period, 0),
        result.3 as int == duration_ns(start_interval, 5_000_000_000),
        retries <= 0 ==> result.4 == 3u32,
        0 < retries && retries <= u32::MAX as i64 ==> result.4 as int == retries as int,
        retries > u32::MAX as i64 ==> result.4 == u32::MAX,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let defaults = effective_settings(0, 0, 0, 0, 0);
    assert(defaults == (30_000_000_000u64, 30_000_000_000u64, 0u64, 5_000_000_000u64, 3u32));
    let negative = effective_settings(i64::MIN, -1, -1, i64::MIN, i64::MIN);
    assert(negative == (30_000_000_000u64, 30_000_000_000u64, 0u64, 5_000_000_000u64, 3u32));
    let smallest = effective_settings(1, 1, 1, 1, 1);
    assert(smallest == (1u64, 1u64, 1u64, 1u64, 1u32));
    let largest = effective_settings(i64::MAX, i64::MAX, i64::MAX, i64::MAX, i64::MAX);
    assert(largest == (0x7fff_ffff_ffff_ffffu64, 0x7fff_ffff_ffff_ffffu64, 0x7fff_ffff_ffff_ffffu64, 0x7fff_ffff_ffff_ffffu64, u32::MAX));
    let at_cap = effective_settings(1_000_000_000, 0, 10_000_000_000, 1_000_000_000, 0xffff_ffff);
    assert(at_cap == (1_000_000_000u64, 30_000_000_000u64, 10_000_000_000u64, 1_000_000_000u64, u32::MAX));
    let over_cap = effective_settings(0, 0, 0, 0, 0x1_0000_0000);
    assert(over_cap.4 == u32::MAX);
}

}
