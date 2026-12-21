use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// `name` is one of `names`, compared exactly.
spec fn listed_in(names: Seq<String>, name: Seq<char>) -> bool {
    exists|k: int| 0 <= k < names.len() && (#[trigger] names[k])@ == name
}

fn needs_setup(done: bool, distro: Option<&str>, listed: impl FnOnce() -> Option<Vec<String>>) -> (result: bool)
    requires
        done && distro is Some ==> call_requires(listed, ()),
    ensures
        !done ==> result,
        distro is None ==> result,
        done && distro is Some ==> exists|answer: Option<Vec<String>>| call_ensures(listed, (), answer) && result == (match answer {
            Some(names) => !listed_in(names@, distro->0@),
            None => false,
        }),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let never = || -> (r: Option<Vec<String>>)
        requires false
    { None };
    let r = needs_setup(false, Some("asagiri"), never);
    assert(r);

    let never = || -> (r: Option<Vec<String>>)
        requires false
    { None };
    let r = needs_setup(true, None, never);
    assert(r);

    let silent = || -> (r: Option<Vec<String>>)
        ensures r is None
    { None };
    let r = needs_setup(true, Some("asagiri"), silent);
    assert(!r);

    let empty = || -> (r: Option<Vec<String>>)
        ensures r matches Some(v) && v@.len() == 0
    { Some(Vec::new()) };
    let r = needs_setup(true, Some("asagiri"), empty);
    assert(r);

    let named = || -> (r: Option<Vec<String>>)
        ensures r matches Some(v) && v@.len() == 2 && v@[1]@ == "asagiri"@
    {
        let mut v: Vec<String> = Vec::new();
        v.push(String::from_str("docker-desktop"));
        v.push(String::from_str("asagiri"));
        Some(v)
    };
    let r = needs_setup(true, Some("asagiri"), named);
    assert(!r);

    let other = || -> (r: Option<Vec<String>>)
        ensures r matches Some(v) && v@.len() == 1 && v@[0]@ == "Ubuntu"@
    {
        let mut v: Vec<String> = Vec::new();
        v.push(String::from_str("Ubuntu"));
        Some(v)
    };
    let r = needs_setup(true, Some("asagiri"), other);
    assert(r);
}

}
