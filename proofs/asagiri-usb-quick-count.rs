use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The count after a session: one more after a quick one (a first sighting
/// starts from nothing), 0 after a longer one; the device is let go once the
/// count reaches MAX_QUICK.
spec fn spec_count(prev: Option<u32>, quick: bool) -> int {
    if !quick { 0 } else { match prev { Some(p) => p + 1, None => 1 } }
}

fn quick_count(prev: Option<u32>, quick: bool) -> (result: Option<u32>)
    requires
        // The list only ever holds counts this function returned (all below MAX_QUICK).
        match prev { Some(p) => p < MAX_QUICK, None => true },
    ensures
        result == (if spec_count(prev, quick) >= MAX_QUICK { None::<u32> } else { Some(spec_count(prev, quick) as u32) }),
        !quick ==> result == Some(0u32),
        quick && prev is None ==> result == Some(1u32),
        match prev {
            Some(p) => quick ==> (p + 1 < MAX_QUICK ==> result == Some((p + 1) as u32)) && (p + 1 >= MAX_QUICK ==> result is None),
            None => true,
        },
        // What is kept stays below MAX_QUICK, so it is a valid count for the next session.
        match result { Some(c) => c < MAX_QUICK, None => true },
{
/* EXECUTABLE_BODY */
}

fn main() {
    // A long session first: waited for, from 0.
    let c0 = quick_count(None, false);
    assert(c0 == Some(0u32));
    // Four quick drops in a row are waited for, the fifth lets the device go.
    let c1 = quick_count(c0, true);
    assert(c1 == Some(1u32));
    let c2 = quick_count(c1, true);
    assert(c2 == Some(2u32));
    let c3 = quick_count(c2, true);
    assert(c3 == Some(3u32));
    let c4 = quick_count(c3, true);
    assert(c4 == Some(4u32));
    let c5 = quick_count(c4, true);
    assert(c5 == None::<u32>);
    // A longer session in between starts the count again.
    let reset = quick_count(Some(4), false);
    assert(reset == Some(0u32));
    // A first sighting after a quick session starts at 1.
    let first = quick_count(None, true);
    assert(first == Some(1u32));
}

}
