use vstd::prelude::*;

verus! {

fn fits_budget(buf_len: usize, frame_len: usize, budget: usize) -> (result: bool)
    ensures
        budget < usize::MAX ==> (result <==> buf_len + frame_len <= budget),
        budget == usize::MAX ==> result,
        result && budget < usize::MAX ==> buf_len + frame_len <= budget,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = fits_budget(0, 0, 0);
    assert(r);
    let r = fits_budget(0, 262144, 262144);
    assert(r);
    let r = fits_budget(1, 262144, 262144);
    assert(!r);
    let r = fits_budget(262144, 0, 262144);
    assert(r);
    let r = fits_budget(262144, 1, 262144);
    assert(!r);
    let r = fits_budget(1, usize::MAX, 262144);
    assert(!r);
    let r = fits_budget(usize::MAX, usize::MAX, usize::MAX - 1);
    assert(!r);
    let r = fits_budget(usize::MAX, usize::MAX, usize::MAX);
    assert(r);
}

}
