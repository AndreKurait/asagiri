use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */


spec fn is_leap(y: int) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

spec fn days_in_month(y: int, m: int) -> int {
    if m == 2 {
        if is_leap(y) { 29 } else { 28 }
    } else if m == 4 || m == 6 || m == 9 || m == 11 {
        30
    } else {
        31
    }
}

// Days in the months of a common year before month m.
spec fn days_before_month(m: int) -> int {
    if m == 1 { 0 } else if m == 2 { 31 } else if m == 3 { 59 } else if m == 4 { 90 }
    else if m == 5 { 120 } else if m == 6 { 151 } else if m == 7 { 181 } else if m == 8 { 212 }
    else if m == 9 { 243 } else if m == 10 { 273 } else if m == 11 { 304 } else { 334 }
}

// Leap years in [0, y) (negative for y < 0: minus the leap years in [y, 0)).
spec fn leap_years_before(y: int) -> int {
    (y + 3) / 4 - (y + 99) / 100 + (y + 399) / 400
}

// Days from 0000-01-01 to y-m-d in the proleptic Gregorian calendar.
spec fn day_number(y: int, m: int, d: int) -> int {
    365 * y + leap_years_before(y) + days_before_month(m) + (if m > 2 && is_leap(y) { 1int } else { 0int }) + d - 1
}

// Days since 1970-01-01 (day_number(1970, 1, 1) == 719528).
spec fn days_from_civil(y: int, m: int, d: int) -> int {
    day_number(y, m, d) - 719528
}

spec fn valid_date(y: int, m: int, d: int) -> bool {
    1 <= m <= 12 && 1 <= d <= days_in_month(y, m)
}

proof fn lemma_day_of_era(doe: int)
    requires 0 <= doe <= 146096,
    ensures ({
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        &&& 0 <= yoe <= 399
        &&& 0 <= doy <= 365
        &&& doy == 365 ==> is_leap(yoe + 1)
    }),
{
    let c = doe / 36524;
    let r = doe % 36524;
    let q = r / 1461;
    let s = r % 1461;
    assert(doe == 36524 * c + 1461 * q + s);
    assert(0 <= c <= 4);
    assert(0 <= q <= 24);
    if doe == 146096 {
    } else {
        assert(doe / 146096 == 0);
        assert(doe / 36524 == c);
        assert(doe / 1460 == 25 * c + q + (24 * c + q + s) / 1460) by {
            assert(doe == 1460 * (25 * c + q) + 24 * c + q + s);
        }
    }
}

proof fn lemma_day_of_year(doy: int)
    requires 0 <= doy <= 365,
    ensures ({
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        &&& 0 <= mp <= 11
        &&& 1 <= d
        &&& mp < 11 ==> d <= days_in_month(1, if mp < 10 { mp + 3 } else { mp - 9 })
        &&& mp == 11 ==> d <= 29 && (doy <= 364 ==> d <= 28)
    }),
{
}


// One more year adds one to the count of multiples of 4 (of 100, of 400) before it exactly
// when the year is such a multiple. Each step is spelled out: left to itself the solver's
// search over the three divisions ran out of its resource limit on one platform.
proof fn lemma_multiples_step_4(y: int)
    ensures (y + 4) / 4 - (y + 3) / 4 == if y % 4 == 0 { 1int } else { 0int },
{
    let q = y / 4;
    let r = y % 4;
    assert(y == 4 * q + r);
    lemma_shift_4(r, q + 1);
    assert(y + 4 == r + 4 * (q + 1));
    if r == 0 {
        lemma_shift_4(3, q);
        assert(y + 3 == 3 + 4 * q);
    } else {
        lemma_shift_4(r - 1, q + 1);
        assert(y + 3 == (r - 1) + 4 * (q + 1));
    }
}

proof fn lemma_multiples_step_100(y: int)
    ensures (y + 100) / 100 - (y + 99) / 100 == if y % 100 == 0 { 1int } else { 0int },
{
    let q = y / 100;
    let r = y % 100;
    assert(y == 100 * q + r);
    lemma_shift_100(r, q + 1);
    assert(y + 100 == r + 100 * (q + 1));
    if r == 0 {
        lemma_shift_100(99, q);
        assert(y + 99 == 99 + 100 * q);
    } else {
        lemma_shift_100(r - 1, q + 1);
        assert(y + 99 == (r - 1) + 100 * (q + 1));
    }
}

proof fn lemma_multiples_step_400(y: int)
    ensures (y + 400) / 400 - (y + 399) / 400 == if y % 400 == 0 { 1int } else { 0int },
{
    let q = y / 400;
    let r = y % 400;
    assert(y == 400 * q + r);
    lemma_shift_400(r, q + 1);
    assert(y + 400 == r + 400 * (q + 1));
    if r == 0 {
        lemma_shift_400(399, q);
        assert(y + 399 == 399 + 400 * q);
    } else {
        lemma_shift_400(r - 1, q + 1);
        assert(y + 399 == (r - 1) + 400 * (q + 1));
    }
}

proof fn lemma_leap_count_step(y: int)
    ensures leap_years_before(y + 1) == leap_years_before(y) + if is_leap(y) { 1int } else { 0int },
{
    lemma_multiples_step_4(y);
    lemma_multiples_step_100(y);
    lemma_multiples_step_400(y);
    // A multiple of 400 is a multiple of 100, and a multiple of 100 is a multiple of 4.
    if y % 400 == 0 {
        lemma_shift_100(0, 4 * (y / 400));
        assert(y == 0 + 100 * (4 * (y / 400)));
    }
    if y % 100 == 0 {
        lemma_shift_4(0, 25 * (y / 100));
        assert(y == 0 + 4 * (25 * (y / 100)));
    }
    assert(leap_years_before(y + 1) == (y + 4) / 4 - (y + 100) / 100 + (y + 400) / 400);
}

proof fn lemma_shift_4(a: int, k: int)
    ensures (a + 4 * k) / 4 == a / 4 + k, (a + 4 * k) % 4 == a % 4,
{
    assert(a == 4 * (a / 4) + a % 4);
    assert(a + 4 * k == 4 * (a / 4 + k) + a % 4);
}

proof fn lemma_shift_100(a: int, k: int)
    ensures (a + 100 * k) / 100 == a / 100 + k, (a + 100 * k) % 100 == a % 100,
{
    assert(a == 100 * (a / 100) + a % 100);
    assert(a + 100 * k == 100 * (a / 100 + k) + a % 100);
}

proof fn lemma_shift_400(a: int, k: int)
    ensures (a + 400 * k) / 400 == a / 400 + k, (a + 400 * k) % 400 == a % 400,
{
    assert(a == 400 * (a / 400) + a % 400);
    assert(a + 400 * k == 400 * (a / 400 + k) + a % 400);
}

proof fn lemma_leap_count_era(x: int, era: int)
    ensures
        leap_years_before(x + 400 * era) == leap_years_before(x) + 97 * era,
        is_leap(x + 400 * era) == is_leap(x),
{
    lemma_shift_4(x + 3, 100 * era);
    lemma_shift_100(x + 99, 4 * era);
    lemma_shift_400(x + 399, era);
    lemma_shift_4(x, 100 * era);
    lemma_shift_100(x, 4 * era);
    lemma_shift_400(x, era);
    assert(x + 3 + 4 * (100 * era) == x + 400 * era + 3);
    assert(x + 99 + 100 * (4 * era) == x + 400 * era + 99);
    assert(x + 4 * (100 * era) == x + 400 * era);
    assert(x + 100 * (4 * era) == x + 400 * era);
}

proof fn lemma_leaps_in_era(yoe: int)
    requires 0 <= yoe <= 399,
    ensures leap_years_before(yoe + 1) == yoe / 4 - yoe / 100 + 1,
{
}

// The March-based month and day of day `doy` of a March-based year, as the
// calendar month and day of year `y + 1` when it falls in January or February.
proof fn lemma_month_day(y: int, doy: int)
    requires
        0 <= doy <= 365,
        doy == 365 ==> is_leap(y + 1),
    ensures ({
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = if m <= 2 { y + 1 } else { y };
        &&& valid_date(year, m, d)
        &&& mp < 10 ==> days_before_month(m) + d - 1 == doy + 59
        &&& mp >= 10 ==> days_before_month(m) + d - 1 == doy - 306
    }),
{
    lemma_day_of_year(doy);
    let mp = (5 * doy + 2) / 153;
    if mp == 0 { assert((153 * mp + 2) / 5 == 0); }
    else if mp == 1 { assert((153 * mp + 2) / 5 == 31); }
    else if mp == 2 { assert((153 * mp + 2) / 5 == 61); }
    else if mp == 3 { assert((153 * mp + 2) / 5 == 92); }
    else if mp == 4 { assert((153 * mp + 2) / 5 == 122); }
    else if mp == 5 { assert((153 * mp + 2) / 5 == 153); }
    else if mp == 6 { assert((153 * mp + 2) / 5 == 184); }
    else if mp == 7 { assert((153 * mp + 2) / 5 == 214); }
    else if mp == 8 { assert((153 * mp + 2) / 5 == 245); }
    else if mp == 9 { assert((153 * mp + 2) / 5 == 275); }
    else if mp == 10 { assert((153 * mp + 2) / 5 == 306); }
    else { assert((153 * mp + 2) / 5 == 337); }
}

proof fn lemma_civil_parts(era: int, yoe: int, doy: int)
    requires
        0 <= yoe <= 399,
        0 <= doy <= 365,
        doy == 365 ==> is_leap(yoe + 1),
    ensures ({
        let y = yoe + era * 400;
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = if m <= 2 { y + 1 } else { y };
        &&& valid_date(year, m, d)
        &&& days_from_civil(year, m, d) == era * 146097 + (365 * yoe + yoe / 4 - yoe / 100 + doy) - 719468
    }),
{
    let y = yoe + era * 400;
    lemma_leap_count_era(yoe, era);
    lemma_leap_count_era(yoe + 1, era);
    assert(yoe + 1 + 400 * era == y + 1);
    assert(yoe + 400 * era == y);
    lemma_leap_count_step(yoe);
    lemma_leaps_in_era(yoe);
    lemma_month_day(y, doy);
    assert(365 * y == 146000 * era + 365 * yoe);
    assert(365 * (y + 1) == 146000 * era + 365 * yoe + 365);
}

proof fn lemma_civil(era: int, doe: int)
    requires 0 <= doe <= 146096,
    ensures ({
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = if m <= 2 { y + 1 } else { y };
        &&& valid_date(year, m, d)
        &&& days_from_civil(year, m, d) == era * 146097 + doe - 719468
    }),
{
    lemma_day_of_era(doe);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    lemma_civil_parts(era, yoe, doy);
}

// Within a year, the day number grows with the month and day.
proof fn lemma_within_year(y: int, m: int, d: int)
    requires valid_date(y, m, d),
    ensures
        day_number(y, 1, 1) <= day_number(y, m, d),
        day_number(y, m, d) < day_number(y, 1, 1) + 365 + if is_leap(y) { 1int } else { 0int },
{
}

proof fn lemma_same_year(y: int, m1: int, d1: int, m2: int, d2: int)
    requires
        valid_date(y, m1, d1),
        valid_date(y, m2, d2),
        day_number(y, m1, d1) == day_number(y, m2, d2),
    ensures m1 == m2, d1 == d2,
{
}

proof fn lemma_next_year(y: int)
    ensures day_number(y + 1, 1, 1) == day_number(y, 1, 1) + 365 + if is_leap(y) { 1int } else { 0int },
{
    lemma_leap_count_step(y);
}

proof fn lemma_years_apart(a: int, b: int)
    requires a < b,
    ensures day_number(a, 1, 1) + 365 + (if is_leap(a) { 1int } else { 0int }) <= day_number(b, 1, 1),
    decreases b - a,
{
    lemma_next_year(a);
    if a + 1 < b {
        lemma_years_apart(a + 1, b);
        lemma_next_year(a + 1);
    }
}

// Valid dates have distinct day numbers, so the result below is the only one.
proof fn lemma_unique(y1: int, m1: int, d1: int, y2: int, m2: int, d2: int)
    requires
        valid_date(y1, m1, d1),
        valid_date(y2, m2, d2),
        days_from_civil(y1, m1, d1) == days_from_civil(y2, m2, d2),
    ensures y1 == y2, m1 == m2, d1 == d2,
{
    lemma_within_year(y1, m1, d1);
    lemma_within_year(y2, m2, d2);
    if y1 < y2 {
        lemma_years_apart(y1, y2);
    } else if y2 < y1 {
        lemma_years_apart(y2, y1);
    } else {
        lemma_same_year(y1, m1, d1, m2, d2);
    }
}

// More solver budget than the default 10: a rejected variant of this body is searched for
// further failures, and that search ended within 7 to 10 on the CI platform, too close to the limit.
#[verifier::rlimit(50)]
fn civil_from_days(z: i64) -> (result: (i64, u32, u32))
    requires
        // The day numbers `secs.div_euclid(86_400)` gives for every i64 `secs`.
        -106_751_991_167_301 <= z <= 106_751_991_167_300,
    ensures
        valid_date(result.0 as int, result.1 as int, result.2 as int),
        days_from_civil(result.0 as int, result.1 as int, result.2 as int) == z as int,
        1 <= result.1 <= 12,
        1 <= result.2 <= 31,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let epoch = civil_from_days(0);
    proof {
        assert(valid_date(1970, 1, 1) && days_from_civil(1970, 1, 1) == 0) by (compute_only);
        lemma_unique(epoch.0 as int, epoch.1 as int, epoch.2 as int, 1970, 1, 1);
    }
    assert(epoch == (1970i64, 1u32, 1u32));
    let before = civil_from_days(-1);
    proof {
        assert(valid_date(1969, 12, 31) && days_from_civil(1969, 12, 31) == -1) by (compute_only);
        lemma_unique(before.0 as int, before.1 as int, before.2 as int, 1969, 12, 31);
    }
    assert(before == (1969i64, 12u32, 31u32));
    // 2024-02-29, a leap day.
    let leap = civil_from_days(19782);
    proof {
        assert(valid_date(2024, 2, 29) && days_from_civil(2024, 2, 29) == 19782) by (compute_only);
        lemma_unique(leap.0 as int, leap.1 as int, leap.2 as int, 2024, 2, 29);
    }
    assert(leap == (2024i64, 2u32, 29u32));
    // 2000-02-29 (a leap century) and 2100-03-01 (2100 is not leap).
    let century = civil_from_days(11016);
    proof {
        assert(valid_date(2000, 2, 29) && days_from_civil(2000, 2, 29) == 11016) by (compute_only);
        lemma_unique(century.0 as int, century.1 as int, century.2 as int, 2000, 2, 29);
    }
    assert(century == (2000i64, 2u32, 29u32));
    let not_leap = civil_from_days(47541);
    proof {
        assert(valid_date(2100, 3, 1) && days_from_civil(2100, 3, 1) == 47541) by (compute_only);
        lemma_unique(not_leap.0 as int, not_leap.1 as int, not_leap.2 as int, 2100, 3, 1);
    }
    assert(not_leap == (2100i64, 3u32, 1u32));
    // 0000-03-01, the start of Hinnant's era 0, and the last day of 9999.
    let era_start = civil_from_days(-719468);
    proof {
        assert(valid_date(0, 3, 1) && days_from_civil(0, 3, 1) == -719468) by (compute_only);
        lemma_unique(era_start.0 as int, era_start.1 as int, era_start.2 as int, 0, 3, 1);
    }
    assert(era_start == (0i64, 3u32, 1u32));
    let last = civil_from_days(2932896);
    proof {
        assert(valid_date(9999, 12, 31) && days_from_civil(9999, 12, 31) == 2932896) by (compute_only);
        lemma_unique(last.0 as int, last.1 as int, last.2 as int, 9999, 12, 31);
    }
    assert(last == (9999i64, 12u32, 31u32));
    // The extremes of i64 seconds.
    let low = civil_from_days(-106_751_991_167_301);
    let high = civil_from_days(106_751_991_167_300);
    assert(1 <= low.1 <= 12 && 1 <= high.1 <= 12);
}
}
