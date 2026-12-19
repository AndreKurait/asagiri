use vstd::prelude::*;

verus! {

spec fn in_range(range: (u32, u32), fd: int) -> bool {
    range.0 as int <= fd <= range.1 as int
}

// Whether descriptor `fd` lies in one of the first `count` ranges.
spec fn closed(ranges: Seq<(u32, u32)>, count: int, fd: int) -> bool {
    (count > 0 && in_range(ranges[0], fd))
        || (count > 1 && in_range(ranges[1], fd))
        || (count > 2 && in_range(ranges[2], fd))
}

// The descriptors the pin child must close: `start` and above, except the two kept.
spec fn must_close(start: i32, keep_a: i32, keep_b: i32, fd: int) -> bool {
    fd >= start as int && fd != keep_a as int && fd != keep_b as int
}

fn gap_ranges(start: i32, keep_a: i32, keep_b: i32) -> (result: ([(u32, u32); 3], usize))
    ensures
        result.1 <= 3,
        forall|i: int| 0 <= i < result.1 ==> result.0@[i].0 <= result.0@[i].1,
        forall|i: int| 0 <= i && i + 1 < result.1 ==> result.0@[i].1 < result.0@[i + 1].0,
        forall|fd: int| 0 <= fd <= u32::MAX ==>
            (#[trigger] closed(result.0@, result.1 as int, fd) <==> must_close(start, keep_a, keep_b, fd)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // The pin child: stdio stays, the two pipe ends stay, all else closes,
    // including every descriptor above the higher pipe end.
    let (ranges, count) = gap_ranges(3, 7, 9);
    assert(!closed(ranges@, count as int, 2));
    assert(closed(ranges@, count as int, 3));
    assert(closed(ranges@, count as int, 6));
    assert(!closed(ranges@, count as int, 7));
    assert(closed(ranges@, count as int, 8));
    assert(!closed(ranges@, count as int, 9));
    assert(closed(ranges@, count as int, 10));
    assert(closed(ranges@, count as int, 65536));
    assert(closed(ranges@, count as int, u32::MAX as int));
    let (swapped, swapped_count) = gap_ranges(3, 9, 7);
    assert(closed(swapped@, swapped_count as int, 8));
    assert(!closed(swapped@, swapped_count as int, 9));
    assert(closed(swapped@, swapped_count as int, 10));
    // The same descriptor kept twice.
    let (same, same_count) = gap_ranges(0, 5, 5);
    assert(closed(same@, same_count as int, 0));
    assert(!closed(same@, same_count as int, 5));
    assert(closed(same@, same_count as int, 6));
    // Kept descriptors below `start` never pull a range below it.
    let (below, below_count) = gap_ranges(3, 0, 1);
    assert(!closed(below@, below_count as int, 2));
    assert(closed(below@, below_count as int, 3));
    // A negative start closes from zero.
    let (negative, negative_count) = gap_ranges(-5, 1, 2);
    assert(closed(negative@, negative_count as int, 0));
    assert(!closed(negative@, negative_count as int, 1));
    // The largest kept descriptor still leaves the top range.
    let (largest, largest_count) = gap_ranges(3, 4, i32::MAX);
    assert(!closed(largest@, largest_count as int, i32::MAX as int));
    assert(closed(largest@, largest_count as int, i32::MAX as int + 1));
}

}
