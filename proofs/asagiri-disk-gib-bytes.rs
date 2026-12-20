use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn gib_bytes(gb: u64) -> (result: Option<u64>)
    ensures
        GIB == 1_073_741_824,
        1 <= gb && gb * 1_073_741_824 <= i64::MAX ==> result == Some((gb * 1_073_741_824) as u64),
        gb == 0 || gb * 1_073_741_824 > i64::MAX ==> result == None::<u64>,
        // The largest accepted count is floor(i64::MAX / 2^30) = 2^33 - 1.
        result is Some <==> 1 <= gb <= 8_589_934_591,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let none = gib_bytes(0);
    assert(none == None::<u64>);
    let one = gib_bytes(1);
    assert(one == Some(1_073_741_824u64));
    let template = gib_bytes(64);
    assert(template == Some(68_719_476_736u64));
    let largest = gib_bytes(8_589_934_591);
    assert(largest == Some(9_223_372_035_781_033_984u64));
    let too_large = gib_bytes(8_589_934_592);
    assert(too_large == None::<u64>);
    let wraps = gib_bytes(17_179_869_184);
    assert(wraps == None::<u64>);
    let far = gib_bytes(u64::MAX);
    assert(far == None::<u64>);
}

}
