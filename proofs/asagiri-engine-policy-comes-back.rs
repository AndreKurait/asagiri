use vstd::prelude::*;

verus! {

fn policy_comes_back(policy: &str, stopped_by_user: bool, auto_remove: bool) -> (result: bool)
    ensures
        auto_remove ==> !result,
        !auto_remove && policy@ == "always"@ ==> result,
        !auto_remove && policy@ == "unless-stopped"@ ==> (result <==> !stopped_by_user),
        policy@ != "always"@ && policy@ != "unless-stopped"@ ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let always = policy_comes_back("always", true, false);
    assert(always);
    let always_rm = policy_comes_back("always", false, true);
    assert(!always_rm);
    let unless = policy_comes_back("unless-stopped", false, false);
    assert(unless);
    let unless_stopped = policy_comes_back("unless-stopped", true, false);
    assert(!unless_stopped);
    let no = policy_comes_back("no", false, false);
    assert(!no);
    let on_failure = policy_comes_back("on-failure", false, false);
    assert(!on_failure);
    let empty = policy_comes_back("", false, false);
    assert(!empty);
}

}
