use vstd::prelude::*;

verus! {

fn span_fits(start: usize, len: usize, mem_size: usize) -> (fits: bool)
    ensures
        fits == (start + len <= mem_size),
        fits ==> start <= mem_size && len <= mem_size,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let f = span_fits(0, 0, 0);
    assert(f);
    let f = span_fits(10, 6, 16);
    assert(f);
    let f = span_fits(10, 7, 16);
    assert(!f);
    let f = span_fits(17, 0, 16);
    assert(!f);
    let f = span_fits(usize::MAX, 1, usize::MAX);
    assert(!f);
    let f = span_fits(usize::MAX, 0, usize::MAX);
    assert(f);
    let f = span_fits(1, usize::MAX, usize::MAX);
    assert(!f);
}

}
