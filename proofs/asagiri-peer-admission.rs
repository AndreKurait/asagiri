use vstd::prelude::*;
verus! {

/* EXECUTABLE_ITEMS */

// Who the rule lets in without asking the group database.
spec fn admitted_by_ids(me: u32, linux: bool, group: Option<u32>, uid: u32, gid: u32) -> bool {
    uid == me
        || (linux && uid == 0)
        || (linux && match group { Some(g) => gid == g, None => false })
}

fn admission(me: u32, linux: bool, group: Option<u32>, uid: u32, gid: u32) -> (result: Admission)
    ensures
        uid == me ==> result == Admission::Admit,
        (result == Admission::Admit) == admitted_by_ids(me, linux, group, uid, gid),
        !linux ==> (result == Admission::Admit) == (uid == me),
        !linux && uid != me ==> result == Admission::Refuse,
        linux && group is None ==> (result == Admission::Admit) == (uid == me || uid == 0),
        linux && group is None && uid != me && uid != 0 ==> result == Admission::Refuse,
        forall|g: u32| result == Admission::IfMember(g) ==> linux && group == Some(g) && uid != me && uid != 0 && gid != g,
        linux && uid != me && uid != 0 && (match group { Some(g) => gid != g, None => false })
            ==> result == Admission::IfMember(group->Some_0),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let own = admission(501, false, None, 501, 20);
    assert(own == Admission::Admit);
    let other = admission(501, false, None, 502, 20);
    assert(other == Admission::Refuse);
    let mac_root = admission(501, false, None, 0, 0);
    assert(mac_root == Admission::Refuse);
    let mac_gid = admission(501, false, Some(990), 1000, 990);
    assert(mac_gid == Admission::Refuse);
    let linux_root = admission(1000, true, None, 0, 0);
    assert(linux_root == Admission::Admit);
    let no_group = admission(1000, true, None, 1001, 1001);
    assert(no_group == Admission::Refuse);
    let by_gid = admission(0, true, Some(990), 1000, 990);
    assert(by_gid == Admission::Admit);
    let ask = admission(0, true, Some(990), 1001, 1001);
    assert(ask == Admission::IfMember(990));
    let max = admission(u32::MAX, true, Some(u32::MAX), u32::MAX, 0);
    assert(max == Admission::Admit);
}
}
