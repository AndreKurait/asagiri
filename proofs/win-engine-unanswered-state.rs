use vstd::prelude::*;

verus! {

fn unanswered_state(timed_out: bool, shown: bool) -> (result: Option<&'static str>)
    ensures
        timed_out && shown ==> result.is_none(),
        timed_out && !shown ==> result.is_some() && result.unwrap()@ == "booting"@,
        !timed_out ==> result.is_some() && result.unwrap()@ == "stopped"@,
        result.is_none() <==> (timed_out && shown),
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("booting");
        reveal_strlit("stopped");
    }
    let keep = unanswered_state(true, true);
    assert(keep.is_none());
    let booting = unanswered_state(true, false);
    assert(booting.is_some() && booting.unwrap()@ == "booting"@);
    let stopped = unanswered_state(false, true);
    assert(stopped.is_some() && stopped.unwrap()@ == "stopped"@);
    let stopped_first = unanswered_state(false, false);
    assert(stopped_first.is_some() && stopped_first.unwrap()@ == "stopped"@);
    assert("booting"@ != "stopped"@);
}

}
