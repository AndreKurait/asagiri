use vstd::prelude::*;

verus! {

// path is dir itself, or dir followed by '/' and anything.
spec fn within(path: Seq<u8>, dir: Seq<u8>) -> bool {
    path == dir || (path.len() > dir.len() && path.subrange(0, dir.len() as int) == dir && path[dir.len() as int] == 0x2f)
}

fn path_within(path: &[u8], dir: &[u8]) -> (result: bool)
    ensures
        result == within(path@, dir@),
        path@ == dir@ ==> result,
        path@.len() < dir@.len() ==> !result,
        result && path@.len() > dir@.len() ==> path@[dir@.len() as int] == 0x2f,
        result ==> path@.subrange(0, dir@.len() as int) == dir@,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let users: [u8; 6] = [b'/', b'U', b's', b'e', b'r', b's'];
    let me: [u8; 9] = [b'/', b'U', b's', b'e', b'r', b's', b'/', b'm', b'e'];
    let users2: [u8; 7] = [b'/', b'U', b's', b'e', b'r', b's', b'2'];
    let usr: [u8; 4] = [b'/', b'U', b's', b'e'];
    let other: [u8; 6] = [b'/', b'U', b's', b'e', b'r', b'x'];
    let root: [u8; 1] = [b'/'];
    let empty: [u8; 0] = [];
    let r = path_within(&users, &users);
    assert(r);
    let r = path_within(&me, &users);
    assert(me@.subrange(0, 6) =~= users@);
    assert(r);
    let r = path_within(&users2, &users);
    assert(!r);
    let r = path_within(&usr, &users);
    assert(!r);
    let r = path_within(&users, &me);
    assert(!r);
    let r = path_within(&other, &users);
    assert(other@ != users@);
    assert(other@.subrange(0, 6)[5] != users@[5]);
    assert(!r);
    let r = path_within(&users, &root);
    assert(!r);
    let r = path_within(&root, &root);
    assert(r);
    let r = path_within(&root, &empty);
    assert(root@.subrange(0, 0) =~= empty@);
    assert(r);
    let r = path_within(&empty, &empty);
    assert(r);
}

}
