use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn pending_error_fits(rid_len: usize, known: bool, pending: usize) -> (result: bool)
    ensures
        rid_len > 64 ==> !result,
        (rid_len <= 64 && known) ==> result,
        (rid_len <= 64 && !known) ==> (result <==> pending < 256),
        result ==> rid_len <= 64,
        (result && !known) ==> pending < 256,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let first = pending_error_fits(1, false, 0);
    assert(first);
    let last_place = pending_error_fits(64, false, 255);
    assert(last_place);
    let full = pending_error_fits(8, false, 256);
    assert(!full);
    let known_at_capacity = pending_error_fits(1, true, 256);
    assert(known_at_capacity);
    let known_beyond = pending_error_fits(64, true, usize::MAX);
    assert(known_beyond);
    let long_id = pending_error_fits(65, false, 0);
    assert(!long_id);
    let long_known = pending_error_fits(65, true, 0);
    assert(!long_known);
    let empty_id = pending_error_fits(0, false, 0);
    assert(empty_id);
    let far = pending_error_fits(usize::MAX, true, 0);
    assert(!far);
}

}
