use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn gib() -> int {
    1073741824int
}

/// 256 times the compressed size, saturating at u64::MAX, then clamped to
/// [1 GiB, 64 GiB].
spec fn cap(compressed: u64) -> int {
    let scaled = if compressed as int * 256 > u64::MAX as int { u64::MAX as int } else { compressed as int * 256 };
    if scaled < gib() {
        gib()
    } else if scaled > 64 * gib() {
        64 * gib()
    } else {
        scaled
    }
}

proof fn cap_is_monotone(a: u64, b: u64)
    requires
        a <= b,
    ensures
        cap(a) <= cap(b),
{
    assert(a as int * 256 <= b as int * 256) by (nonlinear_arith)
        requires
            a <= b,
    ;
}

fn expansion_cap(compressed: u64) -> (result: u64)
    ensures
        result as int == cap(compressed),
        gib() <= result as int <= 64 * gib(),
        compressed as int <= 4194304 ==> result as int == gib(),
        compressed as int >= 268435456 ==> result as int == 64 * gib(),
        4194304 <= compressed as int <= 268435456 ==> result as int == compressed as int * 256,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r0 = expansion_cap(0);
    assert(r0 == 1073741824u64);
    // 4 MiB is exactly the floor; one byte more is above it.
    let r1 = expansion_cap(4194304);
    assert(r1 == 1073741824u64);
    let r2 = expansion_cap(4194305);
    assert(r2 == 1073742080u64);
    // 256 MiB is exactly the ceiling; one byte more stays there.
    let r3 = expansion_cap(268435455);
    assert(r3 == 68719476480u64);
    let r4 = expansion_cap(268435456);
    assert(r4 == 68719476736u64);
    let r5 = expansion_cap(268435457);
    assert(r5 == 68719476736u64);
    // Saturation instead of wrapping: 2^56 + 1 times 256 would wrap to 256.
    let r6 = expansion_cap(72057594037927937);
    assert(r6 == 68719476736u64);
    let r7 = expansion_cap(u64::MAX);
    assert(r7 == 68719476736u64);
    proof {
        cap_is_monotone(0, u64::MAX);
    }
}

}
