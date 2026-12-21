use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn forward_admit(queued: usize, len: usize, closed: bool) -> (result: Admit)
    ensures
        closed ==> result == Admit::Closed,
        !closed && len == 0 ==> result == Admit::Queue(queued),
        !closed && len > 0 && queued + len <= MAX_FORWARD_WRITE_BYTES ==> result == Admit::Queue((queued + len) as usize),
        !closed && len > 0 && queued + len > MAX_FORWARD_WRITE_BYTES ==> result == Admit::Overflow,
        len > 0 ==> match result {
            Admit::Queue(total) => total <= MAX_FORWARD_WRITE_BYTES,
            _ => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = forward_admit(0, 4 * 1024 * 1024, false);
    assert(r == Admit::Queue(4194304usize));
    let r = forward_admit(1, 4 * 1024 * 1024, false);
    assert(r == Admit::Overflow);
    let r = forward_admit(usize::MAX, 1, false);
    assert(r == Admit::Overflow);
    let r = forward_admit(1, usize::MAX, false);
    assert(r == Admit::Overflow);
    let r = forward_admit(usize::MAX, 0, false);
    assert(r == Admit::Queue(usize::MAX));
    let r = forward_admit(0, 1, true);
    assert(r == Admit::Closed);
    let r = forward_admit(64, 0, true);
    assert(r == Admit::Closed);
}

}
