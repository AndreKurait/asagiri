use vstd::prelude::*;

verus! {

// Whether descriptor n lies in one of the ranges.
spec fn covered(ranges: (Option<(u32, u32)>, (u32, u32)), n: u32) -> bool {
    (match ranges.0 {
        Some(below) => below.0 <= n <= below.1,
        None => false,
    }) || (ranges.1.0 <= n <= ranges.1.1)
}

// The descriptor `close_inherited` must leave open, if any beyond 0, 1, 2.
spec fn kept(keep: Option<i32>, n: u32) -> bool {
    match keep {
        Some(fd) => fd >= 3 && n as int == fd as int,
        None => false,
    }
}

fn inherited_ranges(keep: Option<i32>) -> (result: (Option<(u32, u32)>, (u32, u32)))
    ensures
        forall|n: u32| #[trigger] covered(result, n) == (n >= 3 && !kept(keep, n)),
        match result.0 {
            Some(below) => 3 <= below.0 <= below.1 && below.1 < result.1.0,
            None => true,
        },
        3 <= result.1.0 <= result.1.1,
        result.1.1 == u32::MAX,
        match keep {
            Some(fd) => fd >= 3 ==> result.1.0 as int == fd as int + 1
                && (fd > 3 ==> result.0 == Some((3u32, (fd - 1) as u32)))
                && (fd == 3 ==> result.0 == None::<(u32, u32)>),
            None => true,
        },
        match keep {
            Some(fd) => fd < 3 ==> result == (None::<(u32, u32)>, (3u32, u32::MAX)),
            None => result == (None::<(u32, u32)>, (3u32, u32::MAX)),
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let none = inherited_ranges(None);
    assert(none == (None::<(u32, u32)>, (3u32, u32::MAX)));
    let stderr = inherited_ranges(Some(2));
    assert(stderr == (None::<(u32, u32)>, (3u32, u32::MAX)));
    let negative = inherited_ranges(Some(i32::MIN));
    assert(negative == (None::<(u32, u32)>, (3u32, u32::MAX)));
    let three = inherited_ranges(Some(3));
    assert(three == (None::<(u32, u32)>, (4u32, u32::MAX)));
    let four = inherited_ranges(Some(4));
    assert(four == (Some((3u32, 3u32)), (5u32, u32::MAX)));
    let top = inherited_ranges(Some(i32::MAX));
    assert(top == (Some((3u32, 0x7fff_fffeu32)), (0x8000_0000u32, u32::MAX)));
}

}
