use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn since_for(last: u64) -> (result: u64)
    ensures
        last == 0 ==> result == u64::MAX,
        last != 0 ==> result == last,
        result != 0,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let fresh = since_for(0);
    assert(fresh == u64::MAX);
    let first = since_for(1);
    assert(first == 1);
    let resumed = since_for(12345);
    assert(resumed == 12345);
    let newest = since_for(u64::MAX - 1);
    assert(newest == u64::MAX - 1);
    let last = since_for(u64::MAX);
    assert(last == u64::MAX);
}

}
