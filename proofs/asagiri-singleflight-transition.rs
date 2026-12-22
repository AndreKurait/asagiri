use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// The state machine for every state (0 idle, 1 running, 2 a re-run asked
// for) and event: the state to swap in and the flag, or no change.
spec fn step(state: u8, event: Event) -> Option<(u8, bool)> {
    match event {
        Event::Enter => {
            if state == 0 {
                Some((1u8, true))
            } else if state == 1 {
                Some((2u8, false))
            } else {
                None
            }
        }
        Event::Finish => {
            if state == 2 {
                Some((1u8, true))
            } else if state == 1 {
                Some((0u8, false))
            } else {
                None
            }
        }
    }
}

// The state after the event (unchanged when nothing is swapped in).
spec fn after(state: u8, event: Event) -> u8 {
    match step(state, event) {
        Some((next, _)) => next,
        None => state,
    }
}

// Whether the event hands out a guard (Enter) or starts a re-run (Finish).
spec fn flag(state: u8, event: Event) -> bool {
    match step(state, event) {
        Some((_, f)) => f,
        None => false,
    }
}

// The state after `k` requests to enter.
spec fn entered(state: u8, k: nat) -> u8
    decreases k,
{
    if k == 0 {
        state
    } else {
        after(entered(state, (k - 1) as nat), Event::Enter)
    }
}

// Any number k >= 1 of requests while a query runs gives no guard to any of
// them and leaves exactly one re-run queued: the end of the run starts one
// more run, and the end of that one makes the flight idle.
proof fn requests_during_a_run_coalesce(k: nat)
    requires
        k >= 1,
    ensures
        entered(1u8, k) == 2u8,
        forall|j: nat| j <= k ==> !flag(#[trigger] entered(1u8, j), Event::Enter),
        step(entered(1u8, k), Event::Finish) == Some((1u8, true)),
        step(1u8, Event::Finish) == Some((0u8, false)),
    decreases k,
{
    assert(entered(1u8, 0) == 1u8);
    if k > 1 {
        requests_during_a_run_coalesce((k - 1) as nat);
        assert(entered(1u8, (k - 1) as nat) == 2u8);
    } else {
        assert(entered(1u8, (k - 1) as nat) == 1u8);
    }
    assert(entered(1u8, k) == after(entered(1u8, (k - 1) as nat), Event::Enter));
    assert forall|j: nat| j <= k implies !flag(#[trigger] entered(1u8, j), Event::Enter) by {
        if j == 0 {
            assert(entered(1u8, j) == 1u8);
        } else if j == k {
            assert(entered(1u8, j) == 2u8);
        } else {
            requests_during_a_run_coalesce(j);
            assert(entered(1u8, j) == 2u8);
        }
    }
}

fn transition(state: u8, event: Event) -> (result: Option<(u8, bool)>)
    ensures
        result == step(state, event),
        event == Event::Enter && state == 0 ==> result == Some((1u8, true)),
        event == Event::Enter && state == 1 ==> result == Some((2u8, false)),
        event == Event::Finish && state == 2 ==> result == Some((1u8, true)),
        event == Event::Finish && state == 1 ==> result == Some((0u8, false)),
        state > 2 ==> result == None::<(u8, bool)>,
        event == Event::Enter && state == 2 ==> result == None::<(u8, bool)>,
        event == Event::Finish && state == 0 ==> result == None::<(u8, bool)>,
        match result { Some((next, f)) => next <= 2 && next != state && (f ==> next == 1), None => true },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r0 = transition(0, Event::Enter);
    assert(r0 == Some((1u8, true)));
    let r1 = transition(1, Event::Enter);
    assert(r1 == Some((2u8, false)));
    let r2 = transition(2, Event::Enter);
    assert(r2 == None::<(u8, bool)>);
    let r3 = transition(3, Event::Enter);
    assert(r3 == None::<(u8, bool)>);
    let r4 = transition(255, Event::Enter);
    assert(r4 == None::<(u8, bool)>);
    let r5 = transition(2, Event::Finish);
    assert(r5 == Some((1u8, true)));
    let r6 = transition(1, Event::Finish);
    assert(r6 == Some((0u8, false)));
    let r7 = transition(0, Event::Finish);
    assert(r7 == None::<(u8, bool)>);
    let r8 = transition(255, Event::Finish);
    assert(r8 == None::<(u8, bool)>);
    proof {
        requests_during_a_run_coalesce(2);
    }
}

}
