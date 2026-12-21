use vstd::prelude::*;

verus! {

// Inside the window since the last written warning: counted, not written.
spec fn suppressed(elapsed_ns: Option<u128>, window_ns: u128) -> bool {
    match elapsed_ns {
        Some(elapsed) => elapsed < window_ns,
        None => false,
    }
}

fn throttle_step(elapsed_ns: Option<u128>, window_ns: u128, skipped: usize) -> (result: (Option<usize>, usize))
    ensures
        suppressed(elapsed_ns, window_ns) ==> result.0 == None::<usize>,
        suppressed(elapsed_ns, window_ns) && skipped < usize::MAX ==> result.1 == skipped + 1,
        suppressed(elapsed_ns, window_ns) && skipped == usize::MAX ==> result.1 == usize::MAX,
        !suppressed(elapsed_ns, window_ns) ==> result.0 == Some(skipped),
        !suppressed(elapsed_ns, window_ns) ==> result.1 == 0,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let first = throttle_step(None, 10, 0);
    assert(first == (Some(0usize), 0usize));
    let first_after_skips = throttle_step(None, 10, 7);
    assert(first_after_skips == (Some(7usize), 0usize));
    let inside = throttle_step(Some(9), 10, 1);
    assert(inside == (None::<usize>, 2usize));
    let at_window = throttle_step(Some(10), 10, 2);
    assert(at_window == (Some(2usize), 0usize));
    let long_after = throttle_step(Some(u128::MAX), 10, 3);
    assert(long_after == (Some(3usize), 0usize));
    let saturated = throttle_step(Some(0), 10, usize::MAX);
    assert(saturated == (None::<usize>, usize::MAX));
    let no_window = throttle_step(Some(0), 0, 4);
    assert(no_window == (Some(4usize), 0usize));
}

}
