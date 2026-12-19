use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn batch_forget_count(body_len: usize, count: u32) -> (result: usize)
    ensures
        result <= count,
        body_len < 8 ==> result == 0,
        body_len >= 8 ==> 8 + 16 * result <= body_len,
        result == count || body_len < 8 + 16 * (result + 1),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let none = batch_forget_count(0, 5);
    assert(none == 0);
    let header_only = batch_forget_count(8, u32::MAX);
    assert(header_only == 0);
    let one_short = batch_forget_count(23, 1);
    assert(one_short == 0);
    let exact = batch_forget_count(24, 1);
    assert(exact == 1);
    let declared_fewer = batch_forget_count(8 + 16 * 4, 3);
    assert(declared_fewer == 3);
    let declared_more = batch_forget_count(8 + 16 * 4 + 15, u32::MAX);
    assert(declared_more == 4);
    let zero = batch_forget_count(1024, 0);
    assert(zero == 0);
}

}
