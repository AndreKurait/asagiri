use vstd::prelude::*;

verus! {

// `len` rounded up to the next multiple of four.
spec fn padded(len: int) -> int {
    ((len + 3) / 4) * 4
}

fn frame_next(len: usize, off: usize, n: usize) -> (result: Option<usize>)
    requires
        n <= isize::MAX,
    ensures
        result.is_none() <==> (len < 16 || off as int + len as int > n as int),
        forall|next: usize| result == Some(next) ==> next as int == off as int + padded(len as int),
        forall|next: usize| result == Some(next) ==> off as int + 16 <= off as int + len as int <= n as int,
        forall|next: usize| result == Some(next) ==> off as int + 16 <= next as int <= n as int + 3,
        forall|next: usize| result == Some(next) ==> (off as int % 4 == 0 ==> next as int % 4 == 0),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let header_only = frame_next(16, 0, 16);
    assert(header_only == Some(16usize));
    let padded_step = frame_next(17, 0, 24);
    assert(padded_step == Some(20usize));
    let last_unpadded = frame_next(17, 4, 21);
    assert(last_unpadded == Some(24usize));
    let exact_end = frame_next(20, 8, 28);
    assert(exact_end == Some(28usize));
    let short = frame_next(15, 0, 64);
    assert(short == None::<usize>);
    let zero = frame_next(0, 0, 64);
    assert(zero == None::<usize>);
    let past = frame_next(21, 8, 28);
    assert(past == None::<usize>);
    let offset_past = frame_next(16, 30, 28);
    assert(offset_past == None::<usize>);
    let huge = frame_next(usize::MAX, 0, 64);
    assert(huge == None::<usize>);
    let top = frame_next(16, (isize::MAX - 16) as usize, isize::MAX as usize);
    assert(top == Some(isize::MAX as usize));
}

}
