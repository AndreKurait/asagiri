use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn inspect_shown(named: bool, unconfined: bool, privileged: bool, started: bool, confines: bool) -> (result: Shown)
    ensures
        named ==> result == Shown::Named,
        !named && unconfined ==> result == Shown::Unconfined,
        !named && !unconfined && started && confines && privileged ==> result == Shown::Unconfined,
        !named && !unconfined && started && confines && !privileged ==> result == Shown::Default,
        !named && !unconfined && !(started && confines) ==> result == Shown::Empty,
        (result == Shown::Empty) == (!named && !unconfined && !(started && confines)),
        result == Shown::Default ==> started && confines && !privileged,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let before_start = inspect_shown(false, false, false, false, true);
    assert(before_start == Shown::Empty);
    let started = inspect_shown(false, false, false, true, true);
    assert(started == Shown::Default);
    let privileged = inspect_shown(false, false, true, true, true);
    assert(privileged == Shown::Unconfined);
    let unconfined = inspect_shown(false, true, false, false, true);
    assert(unconfined == Shown::Unconfined);
    let named_anywhere = inspect_shown(true, false, true, false, false);
    assert(named_anywhere == Shown::Named);
    let not_confining = inspect_shown(false, false, false, true, false);
    assert(not_confining == Shown::Empty);
    let unconfined_not_confining = inspect_shown(false, true, false, true, false);
    assert(unconfined_not_confining == Shown::Unconfined);
}

}
