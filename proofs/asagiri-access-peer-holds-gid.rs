use vstd::prelude::*;

verus! {

fn peer_holds_gid(gid: u32, groups: &[u32], want_gid: u32) -> (result: bool)
    ensures
        result == (gid == want_gid || groups@.contains(want_gid)),
        groups@.len() == 0 ==> result == (gid == want_gid),
        gid == want_gid ==> result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let none: [u32; 0] = [];
    let r = peer_holds_gid(998, &none, 998);
    assert(r);
    let r = peer_holds_gid(1000, &none, 998);
    assert(!r);
    let groups: [u32; 3] = [4, 27, 998];
    assert(groups@[2] == 998u32);
    let r = peer_holds_gid(1000, &groups, 998);
    assert(r);
    let r = peer_holds_gid(1000, &groups, 4);
    assert(groups@[0] == 4u32);
    assert(r);
    let r = peer_holds_gid(1000, &groups, 999);
    assert(!groups@.contains(999u32));
    assert(!r);
    let r = peer_holds_gid(0, &groups, u32::MAX);
    assert(!r);
}

}
