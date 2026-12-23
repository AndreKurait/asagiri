use vstd::prelude::*;

verus! {

// `len` rounded up to the next multiple of four.
spec fn padded(len: int) -> int {
    ((len + 3) / 4) * 4
}

fn attr_next(len: u16, remaining: usize) -> (result: Option<usize>)
    ensures
        result.is_none() <==> (len < 4 || len as int > remaining as int),
        forall|next: usize| result == Some(next) ==>
            next as int == if padded(len as int) <= remaining as int { padded(len as int) } else { remaining as int },
        forall|next: usize| result == Some(next) ==> 4 <= len as int <= next as int <= remaining as int,
        forall|next: usize| result == Some(next) ==> next as int % 4 == 0 || next == remaining,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let exact = attr_next(8, 8);
    assert(exact == Some(8usize));
    let padded_step = attr_next(5, 16);
    assert(padded_step == Some(8usize));
    let last_unpadded = attr_next(5, 6);
    assert(last_unpadded == Some(6usize));
    let header_only = attr_next(4, 4);
    assert(header_only == Some(4usize));
    let short = attr_next(3, 4);
    assert(short == None::<usize>);
    let past = attr_next(9, 5);
    assert(past == None::<usize>);
    let empty = attr_next(0, 0);
    assert(empty == None::<usize>);
    let largest = attr_next(u16::MAX, usize::MAX);
    assert(largest == Some(65536usize));
    let largest_last = attr_next(u16::MAX, 65535);
    assert(largest_last == Some(65535usize));
}

}
