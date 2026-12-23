use vstd::prelude::*;

verus! {

spec fn reaches_containers(containers: Option<&str>) -> bool {
    match containers {
        Some(level) => level@ == "connect"@ || level@ == "manage"@,
        None => false,
    }
}

fn share_network_allowed_for(adds_share: bool, containers: Option<&str>) -> (allowed: bool)
    ensures
        allowed == (adds_share && reaches_containers(containers)),
        !adds_share ==> !allowed,
        containers.is_none() ==> !allowed,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof {
        reveal_strlit("connect");
        reveal_strlit("manage");
        reveal_strlit("read");
        reveal_strlit("Connect");
        reveal_strlit("");
    }
    let r = share_network_allowed_for(true, Some("connect"));
    assert(r);
    let r = share_network_allowed_for(true, Some("manage"));
    assert(r);
    let r = share_network_allowed_for(true, Some("read"));
    assert(!r);
    let r = share_network_allowed_for(true, Some("Connect"));
    assert(!r);
    let r = share_network_allowed_for(true, Some(""));
    assert(!r);
    let r = share_network_allowed_for(true, None);
    assert(!r);
    let r = share_network_allowed_for(false, Some("connect"));
    assert(!r);
    let r = share_network_allowed_for(false, Some("manage"));
    assert(!r);
    let r = share_network_allowed_for(false, None);
    assert(!r);
}

}
