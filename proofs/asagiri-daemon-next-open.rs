use vstd::prelude::*;

verus! {

fn next_open(open: usize, limit: usize) -> (result: Option<usize>)
    ensures
        open < limit ==> result == Some((open + 1) as usize),
        open >= limit ==> result == None::<usize>,
        match result {
            Some(n) => n <= limit && n == open + 1,
            None => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = next_open(0, 2);
    assert(r == Some(1usize));
    let r = next_open(1, 2);
    assert(r == Some(2usize));
    let r = next_open(2, 2);
    assert(r == None::<usize>);
    let r = next_open(3, 2);
    assert(r == None::<usize>);
    let r = next_open(0, 0);
    assert(r == None::<usize>);
    let r = next_open(usize::MAX - 1, usize::MAX);
    assert(r == Some(usize::MAX));
    let r = next_open(usize::MAX, usize::MAX);
    assert(r == None::<usize>);
}

}
