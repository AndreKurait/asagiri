use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The queue after one more script: the oldest is dropped when it is full.
spec fn after_push(queue: Seq<String>, js: String) -> Seq<String> {
    if queue.len() >= MAX_QUEUED { queue.drop_first().push(js) } else { queue.push(js) }
}

/// The newest MAX_QUEUED entries of s, in order.
spec fn newest(s: Seq<String>) -> Seq<String> {
    if s.len() <= MAX_QUEUED { s } else { s.subrange(s.len() - MAX_QUEUED, s.len() as int) }
}

/// The queue after each of `scripts` was queued in turn.
spec fn push_all(queue: Seq<String>, scripts: Seq<String>) -> Seq<String>
    decreases scripts.len(),
{
    if scripts.len() == 0 { queue } else { push_all(after_push(queue, scripts[0]), scripts.drop_first()) }
}

proof fn newest_of_newest(s: Seq<String>, t: Seq<String>)
    ensures newest(newest(s) + t) == newest(s + t),
{
    if s.len() > MAX_QUEUED {
        let n = MAX_QUEUED as int;
        let a = newest(s) + t;
        let b = s + t;
        if a.len() > n {
            assert(a.subrange(a.len() - n, a.len() as int) =~= b.subrange(b.len() - n, b.len() as int));
        } else {
            assert(a =~= b.subrange(b.len() - n, b.len() as int));
        }
    }
}

/// Queueing any number of scripts, one call each, onto a queue within the
/// bound leaves exactly the newest MAX_QUEUED of them all, oldest first.
proof fn push_all_keeps_the_newest(queue: Seq<String>, scripts: Seq<String>)
    requires queue.len() <= MAX_QUEUED,
    ensures push_all(queue, scripts) == newest(queue + scripts),
    decreases scripts.len(),
{
    if scripts.len() == 0 {
        assert(queue + scripts =~= queue);
    } else {
        let next = after_push(queue, scripts[0]);
        assert(next == newest(queue.push(scripts[0]))) by {
            if queue.len() >= MAX_QUEUED {
                assert(queue.drop_first().push(scripts[0]) =~= queue.push(scripts[0]).subrange(1, queue.len() + 1int));
            }
        }
        push_all_keeps_the_newest(next, scripts.drop_first());
        newest_of_newest(queue.push(scripts[0]), scripts.drop_first());
        assert(queue.push(scripts[0]) + scripts.drop_first() =~= queue + scripts);
    }
}

fn queue_or_pass(slot: &mut Option<std::collections::VecDeque<String>>, js: String) -> (result: Option<String>)
    ensures
        old(slot).is_none() ==> result == Some(js),
        old(slot).is_none() ==> final(slot).is_none(),
        old(slot).is_some() ==> result.is_none(),
        old(slot).is_some() ==> final(slot).is_some(),
        old(slot).is_some() ==> final(slot).unwrap()@ == after_push(old(slot).unwrap()@, js),
        old(slot).is_some() && old(slot).unwrap()@.len() <= MAX_QUEUED
            ==> final(slot).unwrap()@ == newest(old(slot).unwrap()@.push(js)),
        old(slot).is_some() && old(slot).unwrap()@.len() <= MAX_QUEUED
            ==> final(slot).unwrap()@.len() <= MAX_QUEUED,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let mut live: Option<std::collections::VecDeque<String>> = None;
    let passed = queue_or_pass(&mut live, String::new());
    assert(passed is Some);
    assert(live.is_none());
    let mut slot = Some(std::collections::VecDeque::new());
    let mut i = 0usize;
    while i < MAX_QUEUED + 5
        invariant
            0 <= i <= MAX_QUEUED + 5,
            slot.is_some(),
            slot.unwrap()@.len() == if i <= MAX_QUEUED { i } else { MAX_QUEUED },
        decreases MAX_QUEUED + 5 - i,
    {
        let held = queue_or_pass(&mut slot, String::new());
        assert(held.is_none());
        i += 1;
    }
    assert(slot.unwrap()@.len() == 64);
    let one_more = queue_or_pass(&mut slot, String::new());
    assert(one_more.is_none());
    assert(slot.unwrap()@.len() == 64);
}

}
