//! The descriptor ranges `close_except_two` hands to close_range(2): every
//! descriptor number from `start` (at least 0) up to `u32::MAX` except
//! `keep_a` and `keep_b`, as at most three nonempty ranges in ascending
//! order. Computed in i64 so that no bound wraps.

pub(super) fn gap_ranges(start: i32, keep_a: i32, keep_b: i32) -> ([(u32, u32); 3], usize) {
    let (lo, hi) = if keep_a <= keep_b { (keep_a as i64, keep_b as i64) } else { (keep_b as i64, keep_a as i64) };
    let first = if start < 0 { 0 } else { start as i64 };
    let last = u32::MAX as i64;
    let mut ranges: [(u32, u32); 3] = [(0, 0); 3];
    let mut count = 0usize;
    // Below the lower kept descriptor.
    if first <= lo - 1 {
        ranges[count] = (first as u32, (lo - 1) as u32);
        count += 1;
    }
    // Between the two kept descriptors.
    let middle = if lo + 1 > first { lo + 1 } else { first };
    if middle <= hi - 1 {
        ranges[count] = (middle as u32, (hi - 1) as u32);
        count += 1;
    }
    // Above the higher kept descriptor, up to the largest descriptor number.
    let above = if hi + 1 > first { hi + 1 } else { first };
    if above <= last {
        ranges[count] = (above as u32, u32::MAX);
        count += 1;
    }
    (ranges, count)
}
