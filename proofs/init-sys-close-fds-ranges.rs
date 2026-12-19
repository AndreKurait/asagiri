use vstd::prelude::*;

verus! {

spec fn in_range(range: (u32, u32), fd: int) -> bool {
    range.0 as int <= fd <= range.1 as int
}

// Whether descriptor `fd` lies in one of the ranges handed to close_range(2).
spec fn closed(result: (Option<(u32, u32)>, (u32, u32)), fd: int) -> bool {
    in_range(result.1, fd) || match result.0 {
        Some(below) => in_range(below, fd),
        None => false,
    }
}

// The descriptors `close_fds_from` must close: from `min_fd` (at least 0) up, except `keep`.
spec fn must_close(min_fd: i32, keep: i32, fd: int) -> bool {
    fd >= (if min_fd < 0 { 0 } else { min_fd as int }) && fd != keep as int
}

fn close_fds_ranges(min_fd: i32, keep: i32) -> (result: (Option<(u32, u32)>, (u32, u32)))
    ensures
        result.1.0 <= result.1.1,
        result.1.1 == u32::MAX,
        match result.0 { Some(below) => below.0 <= below.1 && below.1 < result.1.0, None => true },
        forall|fd: int| 0 <= fd <= u32::MAX ==> (#[trigger] closed(result, fd) <==> must_close(min_fd, keep, fd)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // The keeper's child: stdio and the pipe end stay, everything else closes.
    let kept = close_fds_ranges(3, 7);
    assert(!closed(kept, 2));
    assert(closed(kept, 3));
    assert(closed(kept, 6));
    assert(!closed(kept, 7));
    assert(closed(kept, 8));
    assert(closed(kept, u32::MAX as int));
    // The layer child: nothing kept (-1).
    let none = close_fds_ranges(3, -1);
    assert(!closed(none, 2));
    assert(closed(none, 3));
    assert(closed(none, u32::MAX as int));
    // Keeping the first descriptor itself: no range below it.
    let at_start = close_fds_ranges(3, 3);
    assert(!closed(at_start, 3));
    assert(closed(at_start, 4));
    // A kept descriptor below the start changes nothing.
    let low = close_fds_ranges(3, 1);
    assert(!closed(low, 1));
    assert(!closed(low, 2));
    assert(closed(low, 3));
    // A negative start closes from zero, and still keeps a descriptor 0.
    let negative = close_fds_ranges(-5, 0);
    assert(!closed(negative, 0));
    assert(closed(negative, 1));
    let negative_none = close_fds_ranges(-5, -1);
    assert(closed(negative_none, 0));
    assert(closed(negative_none, u32::MAX as int));
    // The largest descriptor number kept: the range above it does not wrap.
    let largest = close_fds_ranges(0, i32::MAX);
    assert(!closed(largest, i32::MAX as int));
    assert(closed(largest, i32::MAX as int + 1));
    assert(closed(largest, 0));
}

}
