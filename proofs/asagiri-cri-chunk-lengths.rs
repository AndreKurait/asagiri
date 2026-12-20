use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The sum of the first `n` message lengths: where message `n` starts.
spec fn total(lens: Seq<usize>, n: int) -> int
    decreases n,
{
    if n <= 0 { 0 } else { total(lens, n - 1) + lens[n - 1] }
}

// The encoded bytes of items `from..to`.
spec fn weight(wire: Seq<usize>, from: int, to: int) -> int
    decreases to - from,
{
    if to <= from { 0 } else { weight(wire, from, to - 1) + wire[to - 1] }
}

// Message `j` is well formed: 1..=STREAM_CHUNK items, within the byte cap
// unless it is a single item.
spec fn fits(wire: Seq<usize>, lens: Seq<usize>, j: int) -> bool {
    &&& 0 < lens[j] <= STREAM_CHUNK
    &&& (lens[j] == 1 || weight(wire, total(lens, j), total(lens, j + 1)) <= STREAM_MAX_BYTES)
}

// Message `j` could not take the next item: the cut is greedy.
spec fn full(wire: Seq<usize>, lens: Seq<usize>, j: int) -> bool {
    lens[j] == STREAM_CHUNK || weight(wire, total(lens, j), total(lens, j + 1) + 1) > STREAM_MAX_BYTES
}

proof fn total_prefix(lens: Seq<usize>, more: usize, n: int)
    requires 0 <= n <= lens.len(),
    ensures total(lens.push(more), n) == total(lens, n),
    decreases n,
{
    if n > 0 {
        total_prefix(lens, more, n - 1);
    }
}

// Appending a message leaves the earlier ones as they were.
proof fn push_keeps(wire: Seq<usize>, lens: Seq<usize>, more: usize)
    ensures
        forall|j: int| 0 <= j < lens.len() ==> (#[trigger] fits(wire, lens.push(more), j) == fits(wire, lens, j)),
        forall|j: int| 0 <= j < lens.len() ==> (#[trigger] full(wire, lens.push(more), j) == full(wire, lens, j)),
        total(lens.push(more), lens.len() as int) == total(lens, lens.len() as int),
        total(lens.push(more), lens.len() + 1int) == total(lens, lens.len() as int) + more,
{
    assert forall|j: int| 0 <= j <= lens.len() implies total(lens.push(more), j) == total(lens, j) by {
        total_prefix(lens, more, j);
    }
    assert forall|j: int| 0 <= j < lens.len() implies lens.push(more)[j] == lens[j] by {}
    assert(lens.push(more)[lens.len() as int] == more);
}

// With positive lengths, a longer prefix never sums to less.
proof fn lengths_grow(lens: Seq<usize>, at: int, end: int)
    requires
        0 <= at <= end <= lens.len(),
        forall|j: int| 0 <= j < lens.len() ==> lens[j] > 0,
    ensures total(lens, at) <= total(lens, end),
    decreases end - at,
{
    if at < end {
        lengths_grow(lens, at, end - 1);
    }
}

proof fn weight_nonneg(wire: Seq<usize>, from: int, to: int)
    ensures weight(wire, from, to) >= 0,
    decreases to - from,
{
    if to > from {
        weight_nonneg(wire, from, to - 1);
    }
}

fn chunk_lengths(wire: &[usize]) -> (result: Vec<usize>)
    ensures
        total(result@, result@.len() as int) == wire@.len(),
        forall|j: int| 0 <= j < result@.len() ==> fits(wire@, result@, j),
        forall|j: int| 0 <= j < result@.len() - 1 ==> full(wire@, result@, j),
        wire@.len() == 0 ==> result@.len() == 0,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let empty: [usize; 0] = [];
    let r = chunk_lengths(&empty);
    assert(r@.len() == 0);
    let one = [usize::MAX];
    let r = chunk_lengths(&one);
    assert(total(r@, r@.len() as int) == 1);
    assert(fits(one@, r@, 0) || r@.len() == 0);
    // Exactly the byte cap, then one more byte: two messages.
    let edge = [4194304usize, 1];
    let r = chunk_lengths(&edge);
    proof {
        reveal_with_fuel(total, 4);
        reveal_with_fuel(weight, 3);
        assert(total(r@, r@.len() as int) == 2);
        if r@.len() == 1 {
            assert(fits(edge@, r@, 0));
            assert(r@[0] == 2);
            assert(weight(edge@, 0, 2) == 4194305);
            assert(false);
        }
        if r@.len() >= 3 {
            assert(fits(edge@, r@, 0) && fits(edge@, r@, 1) && fits(edge@, r@, 2));
            assert(total(r@, 3) >= 3);
            assert forall|j: int| 0 <= j < r@.len() implies r@[j] > 0 by {
                assert(fits(edge@, r@, j));
            }
            lengths_grow(r@, 3, r@.len() as int);
            assert(false);
        }
    }
    assert(r@.len() == 2);
}

}
