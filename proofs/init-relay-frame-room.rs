use vstd::prelude::*;

verus! {

fn frame_room(start: usize, max: usize) -> (result: usize)
    ensures
        max <= start + 4 ==> result == 0,
        max > start + 4 ==> result == max - start - 4,
        result > 0 ==> start + 4 + result == max,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = frame_room(0, 65536);
    assert(r == 65532);
    let r = frame_room(65531, 65536);
    assert(r == 1);
    let r = frame_room(65532, 65536);
    assert(r == 0);
    let r = frame_room(65536, 65536);
    assert(r == 0);
    let r = frame_room(70000, 65536);
    assert(r == 0);
    let r = frame_room(usize::MAX, usize::MAX);
    assert(r == 0);
    let r = frame_room(usize::MAX - 3, 4);
    assert(r == 0);
    let r = frame_room(0, 5);
    assert(r == 1);
}

}
