use vstd::prelude::*;

verus! {

fn read_cap(max: u64, want: Option<u64>) -> (result: u64)
    ensures
        result <= max,
        want is None ==> result == max,
        forall|w: u64| want == Some(w) && w < max ==> result == w + 1,
        forall|w: u64| want == Some(w) && w >= max ==> result == max,
        forall|w: u64| want == Some(w) ==> result <= w + 1,
        forall|w: u64| want == Some(w) && w < max ==> result > w,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let none = read_cap(100, None);
    assert(none == 100);
    let under = read_cap(100, Some(10));
    assert(under == 11);
    let just_under = read_cap(100, Some(99));
    assert(just_under == 100);
    let equal = read_cap(100, Some(100));
    assert(equal == 100);
    let over = read_cap(100, Some(500));
    assert(over == 100);
    let empty = read_cap(100, Some(0));
    assert(empty == 1);
    let nothing = read_cap(0, Some(0));
    assert(nothing == 0);
    let top = read_cap(u64::MAX, Some(u64::MAX));
    assert(top == u64::MAX);
    let top_less = read_cap(u64::MAX, Some(u64::MAX - 1));
    assert(top_less == u64::MAX);
    let unbounded = read_cap(u64::MAX, None);
    assert(unbounded == u64::MAX);
}

}
