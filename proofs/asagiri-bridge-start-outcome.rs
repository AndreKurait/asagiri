use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn start_outcome(asagiri_start: bool, success: bool, code: Option<i32>) -> (result: Option<StartOutcome>)
    ensures
        // asagiri-start succeeded: it saw the socket.
        asagiri_start && success ==> result == Some(StartOutcome::SocketCreated),
        // systemctl succeeded: the service is starting.
        !asagiri_start && success ==> result == Some(StartOutcome::Starting),
        // asagiri-start's exit 1 is tolerated as starting.
        asagiri_start && !success && code == Some(1i32) ==> result == Some(StartOutcome::Starting),
        // Every other exit is a failure: systemctl's exit 1 among them.
        !success && !(asagiri_start && code == Some(1i32)) ==> result == None::<StartOutcome>,
        // A success is never a failure, and only asagiri-start reports a socket.
        success ==> result != None::<StartOutcome>,
        result == Some(StartOutcome::SocketCreated) ==> asagiri_start && success,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r1 = start_outcome(true, true, Some(0));
    assert(r1 == Some(StartOutcome::SocketCreated));
    let r2 = start_outcome(true, false, Some(1));
    assert(r2 == Some(StartOutcome::Starting));
    let r3 = start_outcome(true, false, Some(2));
    assert(r3 == None::<StartOutcome>);
    let r4 = start_outcome(true, false, None);
    assert(r4 == None::<StartOutcome>);
    let r5 = start_outcome(false, true, Some(0));
    assert(r5 == Some(StartOutcome::Starting));
    let r6 = start_outcome(false, false, Some(1));
    assert(r6 == None::<StartOutcome>);
    let r7 = start_outcome(false, false, None);
    assert(r7 == None::<StartOutcome>);
}

}
