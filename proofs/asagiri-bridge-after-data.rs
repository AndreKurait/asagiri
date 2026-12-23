use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// Whether an ACK is due after this frame.
spec fn due(done: usize, len: usize, broken: bool, credit: bool, every: usize) -> bool {
    credit && (done + len >= every || broken)
}

// The bytes an ACK value stands for (0 for no ACK).
spec fn acked(ack: Option<u32>) -> int {
    match ack {
        Some(n) => n as int,
        None => 0,
    }
}

// `done + len` cannot overflow: `done` is below ACK_EVERY (1 MiB) while
// acknowledging, and a frame is at most MAX_FRAME (1 MiB).
fn after_data(done: usize, len: usize, broken: bool, credit: bool, every: usize) -> (result: (usize, Option<u32>))
    requires
        done + len <= usize::MAX,
    ensures
        due(done, len, broken, credit, every) ==> result == (0usize, Some((done + len) as u32)),
        !due(done, len, broken, credit, every) ==> result == ((done + len) as usize, None::<u32>),
        !credit ==> result.1 is None,
        credit && every > 0 ==> result.0 < every,
        done + len <= u32::MAX ==> result.0 + acked(result.1) == done + len,
        credit && done < every && len <= every && every <= 0x8000_0000 ==> result.0 + acked(result.1) == done + len,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let every: usize = 1048576;
    let below = after_data(0, 65536, false, true, every);
    assert(below == (65536usize, None::<u32>));
    let just_below = after_data(every - 65537, 65536, false, true, every);
    assert(just_below == (1048575usize, None::<u32>));
    let exactly = after_data(every - 65536, 65536, false, true, every);
    assert(exactly == (0usize, Some(1048576u32)));
    let most = after_data(every - 1, every, false, true, every);
    assert(most == (0usize, Some(2097151u32)));
    let broken = after_data(3, 4, true, true, every);
    assert(broken == (0usize, Some(7u32)));
    let broken_empty = after_data(0, 0, true, true, every);
    assert(broken_empty == (0usize, Some(0u32)));
    let uncredited = after_data(every * 8, 65536, true, false, every);
    assert(uncredited == (8454144usize, None::<u32>));
    let uncredited_end = after_data(usize::MAX - 1, 1, false, false, every);
    assert(uncredited_end == (usize::MAX, None::<u32>));
}

}
