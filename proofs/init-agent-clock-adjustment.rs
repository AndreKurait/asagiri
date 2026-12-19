use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// How far apart the two clocks are, in nanoseconds.
spec fn drift(now_ns: u64, target_ns: u64) -> int {
    if now_ns >= target_ns { now_ns - target_ns } else { target_ns - now_ns }
}

// The slew size: whole microseconds of drift, at most half a second.
spec fn slew_us(now_ns: u64, target_ns: u64) -> int {
    if drift(now_ns, target_ns) / 1000 <= 500_000 { drift(now_ns, target_ns) / 1000 } else { 500_000 }
}

fn clock_adjustment(now_ns: u64, target_ns: u64) -> (result: ClockAdjust)
    ensures
        drift(now_ns, target_ns) <= 250_000_000 ==> result == ClockAdjust::None,
        drift(now_ns, target_ns) > 1_000_000_000 ==> result == ClockAdjust::Step,
        250_000_000 < drift(now_ns, target_ns) <= 1_000_000_000 && target_ns >= now_ns
            ==> result == ClockAdjust::Slew(slew_us(now_ns, target_ns) as i64),
        250_000_000 < drift(now_ns, target_ns) <= 1_000_000_000 && target_ns < now_ns
            ==> result == ClockAdjust::Slew(-slew_us(now_ns, target_ns) as i64),
        match result {
            ClockAdjust::Slew(us) => 250_000 <= us <= 500_000 || -500_000 <= us <= -250_000,
            _ => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let now: u64 = 1_792_800_000_000_000_000;
    let r1 = clock_adjustment(now, now);
    assert(r1 == ClockAdjust::None);
    let a2: u64 = now;
    let b2: u64 = now + 200_000_000;
    let r2 = clock_adjustment(a2, b2);
    assert(r2 == ClockAdjust::None);
    let a3: u64 = now + 200_000_000;
    let b3: u64 = now;
    let r3 = clock_adjustment(a3, b3);
    assert(r3 == ClockAdjust::None);
    let a4: u64 = now;
    let b4: u64 = now + 250_000_000;
    let r4 = clock_adjustment(a4, b4);
    assert(r4 == ClockAdjust::None);
    let a5: u64 = now;
    let b5: u64 = now + 250_001_000;
    let r5 = clock_adjustment(a5, b5);
    assert(r5 == ClockAdjust::Slew(250_001));
    let a6: u64 = now;
    let b6: u64 = now + 300_000_000;
    let r6 = clock_adjustment(a6, b6);
    assert(r6 == ClockAdjust::Slew(300_000));
    let a7: u64 = now + 300_000_000;
    let b7: u64 = now;
    let r7 = clock_adjustment(a7, b7);
    assert(r7 == ClockAdjust::Slew(-300_000i64));
    let a8: u64 = now;
    let b8: u64 = now + 500_000_999;
    let r8 = clock_adjustment(a8, b8);
    assert(r8 == ClockAdjust::Slew(500_000));
    let a9: u64 = now;
    let b9: u64 = now + 800_000_000;
    let r9 = clock_adjustment(a9, b9);
    assert(r9 == ClockAdjust::Slew(500_000));
    let a10: u64 = now + 800_000_000;
    let b10: u64 = now;
    let r10 = clock_adjustment(a10, b10);
    assert(r10 == ClockAdjust::Slew(-500_000i64));
    let a11: u64 = now;
    let b11: u64 = now + 1_000_000_000;
    let r11 = clock_adjustment(a11, b11);
    assert(r11 == ClockAdjust::Slew(500_000));
    let a12: u64 = now + 1_000_000_000;
    let b12: u64 = now;
    let r12 = clock_adjustment(a12, b12);
    assert(r12 == ClockAdjust::Slew(-500_000i64));
    let a13: u64 = now;
    let b13: u64 = now + 1_000_000_001;
    let r13 = clock_adjustment(a13, b13);
    assert(r13 == ClockAdjust::Step);
    let a14: u64 = now - 3_600_000_000_000;
    let b14: u64 = now;
    let r14 = clock_adjustment(a14, b14);
    assert(r14 == ClockAdjust::Step);
    let a15: u64 = now;
    let b15: u64 = now + 1_500_000_000;
    let r15 = clock_adjustment(a15, b15);
    assert(r15 == ClockAdjust::Step);
    let r16 = clock_adjustment(0, u64::MAX);
    assert(r16 == ClockAdjust::Step);
    let r17 = clock_adjustment(u64::MAX, 0);
    assert(r17 == ClockAdjust::Step);
}

}
