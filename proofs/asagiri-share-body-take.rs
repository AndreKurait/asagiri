// The runner inserts the production body of crates/asagiri/src/share/body_take.rs unchanged.
use vstd::prelude::*;

verus! {

fn body_take(rem: u64, len: usize) -> (result: (usize, u64))
    ensures
        result.0 == if rem <= len { rem as int } else { len as int },
        result.0 <= len,
        result.0 <= rem,
        result.0 + result.1 == rem,
        (result.1 == 0) == (rem <= len),
        (result.1 == 0 && result.0 < len) == (rem < len),
        result.1 > 0 ==> result.0 == len,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // The whole body in one slice, with a pipelined request behind it.
    let r = body_take(5, 12);
    assert(r.0 == 5 && r.1 == 0);
    // Exactly the rest of the body.
    let r = body_take(12, 12);
    assert(r.0 == 12 && r.1 == 0);
    // Part of the body.
    let r = body_take(100, 12);
    assert(r.0 == 12 && r.1 == 88);
    // Nothing left to forward.
    let r = body_take(0, 7);
    assert(r.0 == 0 && r.1 == 0);
    // An empty slice.
    let r = body_take(9, 0);
    assert(r.0 == 0 && r.1 == 9);
    // The largest Content-Length.
    let r = body_take(u64::MAX, 4096);
    assert(r.0 == 4096 && r.1 == u64::MAX - 4096);
}

}
