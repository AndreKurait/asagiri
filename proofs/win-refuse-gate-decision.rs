use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn gate_decision(stopped: bool, wake: bool, stop: bool) -> (result: GateDecision)
    ensures
        !stopped ==> result == GateDecision::Forward,
        stopped && wake ==> result == GateDecision::Wake,
        stopped && !wake && stop ==> result == GateDecision::AlreadyStopped,
        stopped && !wake && !stop ==> result == GateDecision::Refuse,
        result == GateDecision::Forward <==> !stopped,
        result == GateDecision::Wake <==> (stopped && wake),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let running = gate_decision(false, false, false);
    assert(running == GateDecision::Forward);
    let running_wake = gate_decision(false, true, false);
    assert(running_wake == GateDecision::Forward);
    let running_stop = gate_decision(false, false, true);
    assert(running_stop == GateDecision::Forward);
    let wake = gate_decision(true, true, false);
    assert(wake == GateDecision::Wake);
    let both = gate_decision(true, true, true);
    assert(both == GateDecision::Wake);
    let stop = gate_decision(true, false, true);
    assert(stop == GateDecision::AlreadyStopped);
    let other = gate_decision(true, false, false);
    assert(other == GateDecision::Refuse);
}

}
