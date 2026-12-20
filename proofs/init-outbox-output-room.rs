use vstd::prelude::*;

verus! {

fn output_room(buf_len: usize, budget: usize, overhead: usize) -> (result: usize)
    ensures
        buf_len + overhead >= budget ==> result == 0,
        buf_len + overhead < budget ==> result == budget - buf_len - overhead,
        result > 0 <==> buf_len + overhead < budget,
        buf_len + overhead + result <= budget || result == 0,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = output_room(0, 262144, 24);
    assert(r == 262120);
    let r = output_room(262119, 262144, 24);
    assert(r == 1);
    let r = output_room(262120, 262144, 24);
    assert(r == 0);
    let r = output_room(262144, 262144, 0);
    assert(r == 0);
    let r = output_room(300000, 262144, 24);
    assert(r == 0);
    let r = output_room(0, usize::MAX, 0);
    assert(r == usize::MAX);
    let r = output_room(usize::MAX, usize::MAX, usize::MAX);
    assert(r == 0);
    let r = output_room(1, 4, usize::MAX);
    assert(r == 0);
}

}
