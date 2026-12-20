use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn under_pressure(previous_refaults: Option<u64>, refaults: u64, previous_oom_kills: Option<u64>, oom_kills: u64, stall: u64) -> (result: bool)
    ensures
        // A full stall of at least 1% (100 hundredths) is pressure on its own.
        stall >= 100 ==> result,
        // Otherwise only counter growth since the previous sample counts:
        // 256 or more refaults, or any new OOM kill.
        result == (stall >= 100
            || (match previous_refaults { Some(previous) => refaults as int - previous as int >= 256, None => false })
            || (match previous_oom_kills { Some(previous) => oom_kills > previous, None => false })),
        // The first sample and counter resets never fake pressure.
        stall < 100 && previous_refaults is None && previous_oom_kills is None ==> !result,
        stall < 100 && (match previous_refaults { Some(previous) => refaults <= previous, None => true })
            && (match previous_oom_kills { Some(previous) => oom_kills <= previous, None => true }) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let first = under_pressure(None, 10_000, None, 5, 0);
    assert(!first);
    let reset = under_pressure(Some(10_000), 0, Some(5), 0, 99);
    assert(!reset);
    let stalled = under_pressure(None, 0, None, 0, 100);
    assert(stalled);
    let few = under_pressure(Some(100), 355, Some(0), 0, 0);
    assert(!few);
    let many = under_pressure(Some(100), 356, Some(0), 0, 0);
    assert(many);
    let killed = under_pressure(Some(400), 400, Some(0), 1, 0);
    assert(killed);
    let same_kills = under_pressure(Some(400), 400, Some(1), 1, 0);
    assert(!same_kills);
    let wide = under_pressure(Some(0), u64::MAX, None, u64::MAX, 0);
    assert(wide);
}

}
