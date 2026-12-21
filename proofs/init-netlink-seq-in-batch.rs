use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// How far `to` is after `from`, counting upward and wrapping from u32::MAX to 0.
spec fn after(from: u32, to: u32) -> int {
    (to as int - from as int) % 0x1_0000_0000
}

fn seq_in_batch(first: u32, end_seq: u32, seq: u32) -> (result: bool)
    ensures
        result == (after(first, seq) < after(first, end_seq)),
        first == end_seq ==> !result,
        first <= end_seq ==> result == (first <= seq && seq < end_seq),
        first > end_seq ==> result == (first <= seq || seq < end_seq),
        result ==> seq != end_seq,
        first != end_seq && seq == first ==> result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let first = seq_in_batch(1, 4, 1);
    assert(first);
    let last = seq_in_batch(1, 4, 3);
    assert(last);
    let end = seq_in_batch(1, 4, 4);
    assert(!end);
    let before = seq_in_batch(1, 4, 0);
    assert(!before);
    let empty = seq_in_batch(5, 5, 5);
    assert(!empty);
    let wrapped_top = seq_in_batch(u32::MAX - 1, 2, u32::MAX);
    assert(wrapped_top);
    let wrapped_zero = seq_in_batch(u32::MAX - 1, 2, 0);
    assert(wrapped_zero);
    let wrapped_end = seq_in_batch(u32::MAX - 1, 2, 2);
    assert(!wrapped_end);
    let wrapped_gap = seq_in_batch(u32::MAX - 1, 2, 100);
    assert(!wrapped_gap);
    let ends_at_zero = seq_in_batch(u32::MAX, 0, u32::MAX);
    assert(ends_at_zero);
    let whole_range_but_one = seq_in_batch(0, u32::MAX, u32::MAX - 1);
    assert(whole_range_but_one);
}

}
