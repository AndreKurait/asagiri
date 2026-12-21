use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// `name` is one of `names`, compared exactly.
spec fn listed_in(names: Seq<String>, name: Seq<char>) -> bool {
    exists|k: int| 0 <= k < names.len() && (#[trigger] names[k])@ == name
}

/// The engine may be asked whether it answers: the distro is listed and its test passed.
spec fn call_requires_if_listed<F: FnOnce() -> bool>(name: Seq<char>, names: Seq<String>, test_failed: bool, alive: F) -> bool {
    listed_in(names, name) && !test_failed ==> call_requires(alive, ())
}

/// Setup's distro is in WSL's listing.
spec fn found(distro: Option<&str>, listed: Option<&[String]>) -> bool {
    distro is Some && listed is Some && listed_in(listed->0@, distro->0@)
}

fn ready_step_for(distro: Option<&str>, listed: Option<&[String]>, test_failed: bool, alive: impl FnOnce() -> bool) -> (result: &'static str)
    requires
        found(distro, listed) && !test_failed ==> call_requires(alive, ()),
    ensures
        !found(distro, listed) ==> result@ == "choose"@,
        distro is None ==> result@ == "choose"@,
        listed is None ==> result@ == "choose"@,
        found(distro, listed) && test_failed ==> result@ == "engine"@,
        found(distro, listed) && !test_failed ==> exists|up: bool| call_ensures(alive, (), up)
            && (if up { result@ == "tools"@ } else { result@ == "engine"@ }),
        result@ == "tools"@ || result@ == "engine"@ || result@ == "choose"@,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("tools");
        reveal_strlit("engine");
        reveal_strlit("choose");
        reveal_strlit("asagiri");
        reveal_strlit("Ubuntu");
    }
    let mut v: Vec<String> = Vec::new();
    v.push(String::from_str("Ubuntu"));
    v.push(String::from_str("asagiri"));
    let names = v.as_slice();
    assert(names@[1]@ == "asagiri"@);

    let unasked = || -> (r: bool) requires false { true };
    let r = ready_step_for(None, Some(names), false, unasked);
    assert(r@ == "choose"@);

    let unasked = || -> (r: bool) requires false { true };
    let r = ready_step_for(Some("asagiri"), None, false, unasked);
    assert(r@ == "choose"@);

    let up = || -> (r: bool) ensures r { true };
    let r = ready_step_for(Some("asagiri"), Some(names), false, up);
    assert(r@ == "tools"@);

    let down = || -> (r: bool) ensures !r { false };
    let r = ready_step_for(Some("asagiri"), Some(names), false, down);
    assert(r@ == "engine"@);

    let unasked = || -> (r: bool) requires false { true };
    let r = ready_step_for(Some("asagiri"), Some(names), true, unasked);
    assert(r@ == "engine"@);

    let mut w: Vec<String> = Vec::new();
    w.push(String::from_str("Ubuntu"));
    let only_ubuntu = w.as_slice();
    let unasked = || -> (r: bool) requires false { true };
    let r = ready_step_for(Some("asagiri"), Some(only_ubuntu), false, unasked);
    assert(!listed_in(only_ubuntu@, "asagiri"@)) by {
        assert(only_ubuntu@[0]@ =~= "Ubuntu"@);
        assert("Ubuntu"@[0] != "asagiri"@[0]);
    };
    assert(r@ == "choose"@);

    let empty: Vec<String> = Vec::new();
    let unasked = || -> (r: bool) requires false { true };
    let r = ready_step_for(Some("asagiri"), Some(empty.as_slice()), false, unasked);
    assert(r@ == "choose"@);

    let up = || -> (r: bool) ensures r { true };
    assert(names@[0]@ == "Ubuntu"@);
    let r = ready_step_for(Some("Ubuntu"), Some(names), false, up);
    assert(r@ == "tools"@);
}

}
