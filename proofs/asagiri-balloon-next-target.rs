use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The target the samples ask for: the larger sample plus 256 MiB, at most
/// u64::MAX, kept within [min(256 MiB, ceiling), ceiling].
spec fn wanted(used: u64, working_set: u64, ceiling: u64) -> int {
    let larger = if used >= working_set { used as int } else { working_set as int };
    let padded = if larger + 268_435_456 > u64::MAX as int { u64::MAX as int } else { larger + 268_435_456 };
    let low = if ceiling as int <= 268_435_456 { ceiling as int } else { 268_435_456 };
    if padded < low { low } else if padded > ceiling as int { ceiling as int } else { padded }
}

/// One step of growth: 1 GiB more, saturating, but never above the ceiling.
spec fn grown(target: u64, ceiling: u64) -> int {
    let more = if target as int + 1_073_741_824 > u64::MAX as int { u64::MAX as int } else { target as int + 1_073_741_824 };
    if more < ceiling as int { more } else { ceiling as int }
}

/// What the sample proposes before shrink limits: under pressure at least
/// one step of growth.
spec fn proposed(target: u64, used: u64, working_set: u64, ceiling: u64, pressure: bool) -> int {
    let want = wanted(used, working_set, ceiling);
    if pressure && grown(target, ceiling) > want { grown(target, ceiling) } else { want }
}

/// A shrink goes at most 128 MiB below the target in one sample.
spec fn limited(target: u64, used: u64, working_set: u64, ceiling: u64, pressure: bool) -> int {
    let p = proposed(target, used, working_set, ceiling, pressure);
    let floor = if target as int >= 134_217_728 { target as int - 134_217_728 } else { 0 };
    if p < target as int && p < floor { floor } else { p }
}

spec fn distance(a: int, b: int) -> int {
    if a >= b { a - b } else { b - a }
}

fn next_target(target: u64, used: u64, working_set: u64, ceiling: u64, pressure: bool, quiet: bool) -> (result: (u64, Option<u64>, bool))
    ensures
        // The quiet period restarts exactly under pressure or when the samples want more.
        result.2 == (pressure || wanted(used, working_set, ceiling) > target as int),
        // A target above a (lowered) ceiling drops to the ceiling at once.
        target > ceiling ==> result.0 == ceiling && result.1 == Some(ceiling),
        // Within the ceiling, a shrink waits for the quiet period.
        target <= ceiling && quiet && proposed(target, used, working_set, ceiling, pressure) < target as int
            ==> result.0 == target && result.1 == None::<u64>,
        // Otherwise the target moves to the limited proposal when that is at least 64 MiB away.
        target <= ceiling && !(quiet && proposed(target, used, working_set, ceiling, pressure) < target as int)
            && distance(limited(target, used, working_set, ceiling, pressure), target as int) >= 67_108_864
            ==> result.0 as int == limited(target, used, working_set, ceiling, pressure) && result.1 == Some(result.0),
        target <= ceiling && !(quiet && proposed(target, used, working_set, ceiling, pressure) < target as int)
            && distance(limited(target, used, working_set, ceiling, pressure), target as int) < 67_108_864
            ==> result.0 == target && result.1 == None::<u64>,
        // Consequences a reader relies on.
        result.0 <= ceiling || (result.0 == target && result.1 == None::<u64>),
        target <= ceiling ==> result.0 <= ceiling,
        match result.1 { Some(next) => next == result.0, None => result.0 == target },
        target <= ceiling && result.1 is Some ==> distance(result.0 as int, target as int) >= 67_108_864,
        target <= ceiling && result.0 < target ==> !pressure && !quiet && !result.2 && target - result.0 <= 134_217_728,
        target <= ceiling && pressure ==> result.0 >= target,
        target <= ceiling && pressure && grown(target, ceiling) - target as int >= 67_108_864
            ==> result.0 as int >= grown(target, ceiling),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let mib: u64 = 1_048_576;
    let gib: u64 = 1_073_741_824;
    // Working set 2 GiB under an 8 GiB target: shrink by 128 MiB once quiet.
    let eight: u64 = 8 * gib;
    let step: u64 = eight - 128 * mib;
    let shrink = next_target(eight, 64 * mib, 2 * gib, eight, false, false);
    assert(shrink == (step, Some(step), false));
    let waits = next_target(eight, 64 * mib, 2 * gib, eight, false, true);
    assert(waits == (eight, None::<u64>, false));
    // The last step lands on the working set plus headroom.
    let settled: u64 = 2 * gib + 256 * mib;
    let lands = next_target(settled + 100 * mib, 0, 2 * gib, eight, false, false);
    assert(lands == (settled, Some(settled), false));
    // Less than 64 MiB away: no change; exactly 64 MiB: a change.
    let near: u64 = settled + 63 * mib;
    let small = next_target(near, 0, 2 * gib, eight, false, false);
    assert(small == (near, None::<u64>, false));
    let exact = next_target(settled + 64 * mib, 0, 2 * gib, eight, false, false);
    assert(exact == (settled, Some(settled), false));
    // Pressure grows by 1 GiB, even inside the quiet period, and restarts it.
    let two: u64 = 2 * gib;
    let grow = next_target(gib, 64 * mib, 64 * mib, eight, true, true);
    assert(grow == (two, Some(two), true));
    // Growth stops at the ceiling.
    let capped = next_target(gib, u64::MAX, u64::MAX, gib, true, false);
    assert(capped == (gib, None::<u64>, true));
    // A lowered ceiling is applied at once.
    let low: u64 = 32 * mib;
    let lowered = next_target(gib, 0, 0, low, false, true);
    assert(lowered == (low, Some(low), false));
    // A larger sample restarts the quiet period.
    let bigger: u64 = 3 * gib + 256 * mib;
    let more = next_target(gib, 3 * gib, 0, eight, false, true);
    assert(more == (bigger, Some(bigger), true));
    // Ceiling zero.
    let zero = next_target(0, u64::MAX, 0, 0, false, false);
    assert(zero == (0u64, None::<u64>, false));
    let all_max = next_target(u64::MAX, u64::MAX, u64::MAX, u64::MAX, true, true);
    assert(all_max == (u64::MAX, None::<u64>, true));
}

}
