use vstd::prelude::*;

verus! {

spec fn leap(y: int) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

spec fn month_len(y: int, m: int) -> int {
    if m == 2 {
        if leap(y) { 29 } else { 28 }
    } else if m == 4 || m == 6 || m == 9 || m == 11 {
        30
    } else {
        31
    }
}

// Howard Hinnant's days_from_civil: the days from 1970-01-01 to a date of
// the proleptic Gregorian calendar (March-based years of 400-year eras).
spec fn days_from_civil(y: int, m: int, d: int) -> int {
    let y1 = if m <= 2 { y - 1 } else { y };
    let era = y1 / 400;
    let yoe = y1 - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

// The 366th day of a March-based year of an era (its February 29) exists
// only when the calendar year it ends in is a leap year.
proof fn lemma_year_end(e: int)
    requires
        0 <= e < 146097,
    ensures
        ({
            let yoe = (e - e / 1460 + e / 36524 - e / 146096) / 365;
            let doy = e - (365 * yoe + yoe / 4 - yoe / 100);
            doy == 365 ==> leap(yoe + 1)
        }),
{
    let c = e / 36524;
    if e == 146096 {
    } else if c == 0 {
    } else if c == 1 {
    } else if c == 2 {
    } else {
    }
}

// The month and day of day doy of a March-based year: a month 1..=12 and a
// day within it, February 29 being the year's last day.
proof fn lemma_month_day(doy: int)
    requires
        0 <= doy <= 365,
    ensures
        ({
            let mp = (5 * doy + 2) / 153;
            let d = doy - (153 * mp + 2) / 5 + 1;
            let m = if mp < 10 { mp + 3 } else { mp - 9 };
            &&& 0 <= mp <= 11
            &&& 1 <= m <= 12
            &&& 1 <= d <= month_len(1, m) + if m == 2 { 1int } else { 0 }
            &&& (m == 2 && d == 29 ==> doy == 365)
        }),
{
}

fn civil(days: i64) -> (result: (i32, u8, u8))
    requires
        -1_000_000_000 <= days <= 1_000_000_000,
    ensures
        1 <= result.1 <= 12,
        1 <= result.2 <= month_len(result.0 as int, result.1 as int),
        days_from_civil(result.0 as int, result.1 as int, result.2 as int) == days,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let epoch = civil(0);
    assert(epoch == (1970i32, 1u8, 1u8));
    let leap_day = civil(11_016);
    assert(leap_day == (2000i32, 2u8, 29u8));
    let later = civil(20_750);
    assert(later == (2026i32, 10u8, 24u8));
    let before = civil(-1);
    assert(before == (1969i32, 12u8, 31u8));
}

}
