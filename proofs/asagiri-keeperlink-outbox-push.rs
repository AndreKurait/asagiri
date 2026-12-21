use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The queued bytes plus the frame, saturating at usize::MAX as production adds them.
spec fn after(queued: usize, frame: usize) -> int {
    if queued as int + frame as int > usize::MAX as int { usize::MAX as int } else { queued as int + frame as int }
}

fn outbox_push(closed: bool, queued: usize, frame: usize, budget: usize) -> (result: OutboxPush)
    ensures
        closed ==> result == OutboxPush::Closed,
        !closed && after(queued, frame) > budget as int ==> result == OutboxPush::Full,
        !closed && after(queued, frame) <= budget as int ==> result == OutboxPush::Append,
        budget < usize::MAX && !closed ==> (result == OutboxPush::Append <==> queued as int + frame as int <= budget as int),
        result == OutboxPush::Append ==> !closed && (queued as int + frame as int <= budget as int || budget == usize::MAX),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // A closed link refuses even an empty frame into an empty outbox.
    let r = outbox_push(true, 0, 0, 8192);
    assert(r == OutboxPush::Closed);
    // A frame that fills the budget exactly is taken.
    let r = outbox_push(false, 6144, 2048, 8192);
    assert(r == OutboxPush::Append);
    // One byte more is refused whole.
    let r = outbox_push(false, 6145, 2048, 8192);
    assert(r == OutboxPush::Full);
    // A zero budget takes only an empty frame.
    let r = outbox_push(false, 0, 0, 0);
    assert(r == OutboxPush::Append);
    let r = outbox_push(false, 0, 1, 0);
    assert(r == OutboxPush::Full);
    // The largest lengths do not wrap into acceptance below a usize::MAX budget;
    // a budget of usize::MAX takes everything (production budgets are 256 KiB).
    let r = outbox_push(false, usize::MAX, usize::MAX, usize::MAX - 1);
    assert(r == OutboxPush::Full);
    let r = outbox_push(false, usize::MAX, usize::MAX, usize::MAX);
    assert(r == OutboxPush::Append);
    let r = outbox_push(false, 1, usize::MAX, usize::MAX - 1);
    assert(r == OutboxPush::Full);
    let r = outbox_push(false, 0, usize::MAX, usize::MAX);
    assert(r == OutboxPush::Append);
}

}
