use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// Callers pass at most one read buffer (64 KiB) with a 4 MiB window, so a
// grant cannot overflow.
fn take_step(used: usize, closed: bool, n: usize, window: usize) -> (result: TakeStep)
    requires
        n <= usize::MAX - window,
    ensures
        closed ==> result == TakeStep::Closed,
        !closed && used >= window ==> result == TakeStep::Wait,
        !closed && used < window ==> result == TakeStep::Granted((used + n) as usize),
        result matches TakeStep::Granted(total) ==> n <= total < window + n,
        result matches TakeStep::Granted(total) ==> total - n == used,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let window: usize = 4194304;
    let first = take_step(0, false, 65536, window);
    assert(first == TakeStep::Granted(65536));
    let last = take_step(window - 1, false, 65536, window);
    assert(last == TakeStep::Granted(4259839));
    let full = take_step(window, false, 65536, window);
    assert(full == TakeStep::Wait);
    let over = take_step(usize::MAX, false, 1, window);
    assert(over == TakeStep::Wait);
    let closed_full = take_step(window, true, 65536, window);
    assert(closed_full == TakeStep::Closed);
    let closed_empty = take_step(0, true, 0, window);
    assert(closed_empty == TakeStep::Closed);
    let none = take_step(0, false, 0, 0);
    assert(none == TakeStep::Wait);
    let biggest = take_step(0, false, usize::MAX - 1, 1);
    assert(biggest == TakeStep::Granted((usize::MAX - 1) as usize));
}

}
