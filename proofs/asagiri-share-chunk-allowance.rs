use vstd::prelude::*;

verus! {

fn chunk_allowance(credit: u32, max_chunk: usize, remaining: usize) -> (result: usize)
    ensures
        result <= credit,
        result <= max_chunk,
        result <= remaining,
        result == credit || result == max_chunk || result == remaining,
        credit > 0 && max_chunk > 0 && remaining > 0 ==> result > 0,
        result as u32 as usize == result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = chunk_allowance(0, 32768, 10);
    assert(r == 0);
    let r = chunk_allowance(5, 32768, 10);
    assert(r == 5);
    let r = chunk_allowance(u32::MAX, 32768, 100000);
    assert(r == 32768);
    let r = chunk_allowance(u32::MAX, 32768, 7);
    assert(r == 7);
    let r = chunk_allowance(1, 1, 1);
    assert(r == 1);
}

}
