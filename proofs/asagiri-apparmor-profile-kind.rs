use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

fn profile_kind(asked: Asked, privileged: bool, confines: bool) -> (result: Profile)
    ensures
        !confines ==> result == Profile::Leave,
        (result == Profile::Leave) == (!confines || asked == Asked::Unconfined || (asked == Asked::Default && privileged)),
        (result == Profile::Default) == (confines && (asked == Asked::NamedDefault || (asked == Asked::Default && !privileged))),
        (result == Profile::NamedIfLoaded) == (confines && asked == Asked::Named),
        (result == Profile::Invalid) == (confines && asked == Asked::Invalid),
        confines && asked == Asked::NamedDefault ==> result == Profile::Default,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = profile_kind(Asked::Default, false, true);
    assert(r == Profile::Default);
    let r = profile_kind(Asked::Default, true, true);
    assert(r == Profile::Leave);
    let r = profile_kind(Asked::NamedDefault, true, true);
    assert(r == Profile::Default);
    let r = profile_kind(Asked::NamedDefault, false, true);
    assert(r == Profile::Default);
    let r = profile_kind(Asked::Unconfined, false, true);
    assert(r == Profile::Leave);
    let r = profile_kind(Asked::Named, true, true);
    assert(r == Profile::NamedIfLoaded);
    let r = profile_kind(Asked::Invalid, false, true);
    assert(r == Profile::Invalid);
    let r = profile_kind(Asked::Invalid, false, false);
    assert(r == Profile::Leave);
    let r = profile_kind(Asked::Named, false, false);
    assert(r == Profile::Leave);
    let r = profile_kind(Asked::Default, false, false);
    assert(r == Profile::Leave);
}

}
