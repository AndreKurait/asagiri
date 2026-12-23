//! Days since 1970 as a proleptic Gregorian (year, month, day), for
//! certificate dates (Howard Hinnant's `civil_from_days`).

pub(super) fn civil(days: i64) -> (i32, u8, u8) {
    let z = days + 719_468;
    // `z.div_euclid(146_097)` by truncating division, which never overflows.
    let era = if z >= 0 { z / 146_097 } else { (z + 1) / 146_097 - 1 };
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    ((yoe + era * 400 + (m <= 2) as i64) as i32, m, d)
}
