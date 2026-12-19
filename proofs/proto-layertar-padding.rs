use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn padding(size: u64) -> (result: usize)
    ensures
        BLOCK == 512,
        result < 512,
        (size as int + result as int) % 512 == 0,
        result == 0 <==> size % 512 == 0,
        result as int == if size % 512 == 0 { 0int } else { 512 - size % 512 },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty = padding(0);
    assert(empty == 0usize);
    let one = padding(1);
    assert(one == 511usize);
    let short = padding(511);
    assert(short == 1usize);
    let block = padding(512);
    assert(block == 0usize);
    let next = padding(513);
    assert(next == 511usize);
    let max = padding(u64::MAX);
    assert(max == 1usize);
}

}
