use vstd::prelude::*;

verus! {

/// The policy restarts the container: always and unless-stopped unless the
/// user stopped it; on-failure for a nonzero exit the user did not cause,
/// while fewer than max_retries restarts were made (0: no limit); no other.
spec fn wanted(policy: Seq<char>, max_retries: u32, restart_count: u32, code: i32, stopped_by_user: bool) -> bool {
    if policy == "always"@ || policy == "unless-stopped"@ {
        !stopped_by_user
    } else if policy == "on-failure"@ {
        code != 0 && !stopped_by_user && (max_retries == 0 || restart_count < max_retries)
    } else {
        false
    }
}

fn restart_next_count(policy: &str, max_retries: u32, restart_count: u32, code: i32, stopped_by_user: bool, auto_remove: bool, engine_stop: bool) -> (result: Option<u32>)
    ensures
        result is Some <==> wanted(policy@, max_retries, restart_count, code, stopped_by_user) && !auto_remove && !engine_stop,
        result is Some && restart_count < u32::MAX ==> result == Some((restart_count + 1) as u32),
        result is Some && restart_count == u32::MAX ==> result == Some(u32::MAX),
        auto_remove || engine_stop || stopped_by_user ==> result is None,
        policy@ == "on-failure"@ && max_retries > 0 && restart_count >= max_retries ==> result is None,
        policy@ == "on-failure"@ && code == 0 ==> result is None,
{
/* EXECUTABLE_BODY */
}

fn main() {
    proof { reveal_strlit("always"); reveal_strlit("unless-stopped"); reveal_strlit("on-failure"); reveal_strlit("no"); reveal_strlit(""); reveal_strlit("on-failur"); }
    let r = restart_next_count("always", 0, 0, 0, false, false, false);
    assert(r == Some(1u32));
    let r = restart_next_count("unless-stopped", 0, 7, 0, false, false, false);
    assert(r == Some(8u32));
    let r = restart_next_count("always", 0, u32::MAX, 1, false, false, false);
    assert(r == Some(u32::MAX));
    let r = restart_next_count("always", 0, 0, 1, true, false, false);
    assert(r == None::<u32>);
    let r = restart_next_count("always", 0, 0, 1, false, true, false);
    assert(r == None::<u32>);
    let r = restart_next_count("unless-stopped", 0, 0, 1, false, false, true);
    assert(r == None::<u32>);
    let r = restart_next_count("on-failure", 3, 2, 1, false, false, false);
    assert(r == Some(3u32));
    let r = restart_next_count("on-failure", 3, 3, 1, false, false, false);
    assert(r == None::<u32>);
    let r = restart_next_count("on-failure", 0, 1000, -1, false, false, false);
    assert(r == Some(1001u32));
    let r = restart_next_count("on-failure", 0, 0, 0, false, false, false);
    assert(r == None::<u32>);
    let r = restart_next_count("on-failure", 0, 0, 137, true, false, false);
    assert(r == None::<u32>);
    let r = restart_next_count("no", 0, 0, 1, false, false, false);
    assert(r == None::<u32>);
    let r = restart_next_count("", 0, 0, 1, false, false, false);
    assert(r == None::<u32>);
    let r = restart_next_count("on-failur", 0, 0, 1, false, false, false);
    assert(r == None::<u32>);
}

}
