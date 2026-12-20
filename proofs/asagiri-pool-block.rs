use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn block(pool: ([u8; 4], u8)) -> (result: u8)
    ensures
        result == 16 || result == 24,
        (result == 16) == (pool.1 <= 15),
        (result == 24) == (pool.1 >= 16),
        // A pool from /0 to /24 holds at least one network, and room's
        // 1 << (block - prefix) neither underflows nor shifts past 16.
        pool.1 <= 24 ==> pool.1 <= result && result - pool.1 <= 16,
        pool.1 <= 15 ==> result - pool.1 >= 1,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let d = block(([172, 16, 0, 0], 12));
    assert(d == 16);
    let b8 = block(([10, 0, 0, 0], 8));
    assert(b8 == 16);
    let b15 = block(([10, 200, 0, 0], 15));
    assert(b15 == 16);
    let b16 = block(([10, 200, 0, 0], 16));
    assert(b16 == 24);
    let b20 = block(([10, 200, 0, 0], 20));
    assert(b20 == 24);
    let b24 = block(([192, 168, 5, 0], 24));
    assert(b24 == 24);
    let b0 = block(([0, 0, 0, 0], 0));
    assert(b0 == 16);
    let far = block(([0, 0, 0, 0], 255));
    assert(far == 24);
}

}
