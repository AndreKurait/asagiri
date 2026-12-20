use vstd::prelude::*;

verus! {

// A count of bytes that ends exactly at a 512-byte block boundary.
spec fn aligned(n: int) -> bool {
    n % 512 == 0
}

fn padding(size: u64) -> (result: usize)
    ensures
        result < 512,
        aligned(size as int + result as int),
        result == 0 <==> aligned(size as int),
        forall|r: int| 0 <= r < result ==> !aligned(#[trigger] (size as int + r)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let zero = padding(0);
    assert(zero == 0);
    let one = padding(1);
    assert(one == 511);
    let three = padding(3);
    assert(three == 509);
    let almost = padding(511);
    assert(almost == 1);
    let block = padding(512);
    assert(block == 0);
    let past = padding(513);
    assert(past == 511);
    let top = padding(u64::MAX);
    assert(top == 1);
}

}
