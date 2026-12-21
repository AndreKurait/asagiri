use vstd::prelude::*;

verus! {

fn size_out_of_range(size: i64, max: u64) -> (result: bool)
    ensures
        result == (size < 0 || size > max),
        !result ==> 0 <= size <= max,
        size < 0 ==> result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // MAX_BLOB, 1 << 40
    let max: u64 = 1099511627776;
    let r = size_out_of_range(0, max);
    assert(!r);
    let r = size_out_of_range(1099511627776, max);
    assert(!r);
    let r = size_out_of_range(1099511627777, max);
    assert(r);
    let r = size_out_of_range(-1, max);
    assert(r);
    let r = size_out_of_range(i64::MIN, max);
    assert(r);
    let r = size_out_of_range(i64::MAX, max);
    assert(r);
    // With the largest limit, only the sign test refuses.
    let r = size_out_of_range(-1, u64::MAX);
    assert(r);
    let r = size_out_of_range(i64::MAX, u64::MAX);
    assert(!r);
    let r = size_out_of_range(0, 0);
    assert(!r);
    let r = size_out_of_range(1, 0);
    assert(r);
}

}
