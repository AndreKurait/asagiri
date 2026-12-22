use vstd::prelude::*;

verus! {

/// `peer` is `cg`, or `cg` followed by `/` and more.
spec fn covers(peer: Seq<u8>, cg: Seq<u8>) -> bool {
    peer == cg || (cg.len() < peer.len() && peer.subrange(0, cg.len() as int) == cg && peer[cg.len() as int] == b'/')
}

fn cgroup_covers(peer: &[u8], cg: &[u8]) -> (result: bool)
    ensures
        result == covers(peer@, cg@),
        peer@.len() < cg@.len() ==> !result,
        result && peer@.len() > cg@.len() ==> peer@[cg@.len() as int] == b'/',
{
/* EXECUTABLE_BODY */
}

fn main() {
    let ab = [b'/', b'a', b'/', b'b'];
    // Equal.
    let r = cgroup_covers(&ab, &ab);
    assert(r);
    // Below.
    let below = [b'/', b'a', b'/', b'b', b'/', b'c'];
    let r = cgroup_covers(&below, &ab);
    proof { assert(below@.subrange(0, 4) =~= ab@); }
    assert(r);
    // A sibling sharing the string prefix.
    let sibling = [b'/', b'a', b'/', b'b', b'2'];
    let r = cgroup_covers(&sibling, &ab);
    assert(!r);
    // A parent is not covered by its child.
    let parent = [b'/', b'a'];
    let r = cgroup_covers(&parent, &ab);
    assert(!r);
    // A different path of the same length.
    let other = [b'/', b'a', b'/', b'c'];
    let r = cgroup_covers(&other, &ab);
    proof { assert(other@[3] != ab@[3]); }
    assert(!r);
    // A trailing '/' after the registered path still counts as below.
    let slash = [b'/', b'a', b'/', b'b', b'/'];
    let r = cgroup_covers(&slash, &ab);
    proof { assert(slash@.subrange(0, 4) =~= ab@); }
    assert(r);
}

}
