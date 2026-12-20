use vstd::prelude::*;

verus! {

/// `child` begins with all of `parent`.
spec fn starts_with(child: Seq<u8>, parent: Seq<u8>) -> bool {
    parent.len() <= child.len() && child.subrange(0, parent.len() as int) == parent
}

/// `parent` ends with `/`.
spec fn ends_with_slash(parent: Seq<u8>) -> bool {
    parent.len() > 0 && parent[parent.len() - 1] == 0x2fu8
}

/// `child` is `parent`, or `parent` then a `/` then more (`/` already
/// being `parent`'s last byte counts).
spec fn within(child: Seq<u8>, parent: Seq<u8>) -> bool {
    child == parent
        || (starts_with(child, parent) && ends_with_slash(parent))
        || (starts_with(child, parent) && child.len() > parent.len() && child[parent.len() as int] == 0x2fu8)
}

/* EXECUTABLE_ITEMS */

fn key_within(child: &[u8], parent: &[u8]) -> (result: bool)
    ensures
        result == within(child@, parent@),
        child@ == parent@ ==> result,
        !starts_with(child@, parent@) ==> (result <==> child@ == parent@),
        child@.len() < parent@.len() ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    // d:/asagiri/sub is inside d:/asagiri; d:/asagiri2 is not.
    let sub: [u8; 14] = [b'd', b':', b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'/', b's', b'u', b'b'];
    let two: [u8; 11] = [b'd', b':', b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i', b'2'];
    let top: [u8; 10] = [b'd', b':', b'/', b'a', b's', b'a', b'g', b'i', b'r', b'i'];
    let r = key_within(&sub, &top);
    assert(sub@.subrange(0, 10) =~= top@);
    assert(r);
    let r = key_within(&two, &top);
    assert(two@[10] != 0x2fu8);
    assert(!r);
    let r = key_within(&top, &top);
    assert(r);
    let r = key_within(&top, &sub);
    assert(!r);
    // A drive root c:/ holds c:/x and itself.
    let root: [u8; 3] = [b'c', b':', b'/'];
    let x: [u8; 4] = [b'c', b':', b'/', b'x'];
    let r = key_within(&x, &root);
    assert(x@.subrange(0, 3) =~= root@);
    assert(r);
    let r = key_within(&root, &root);
    assert(r);
    // Another drive is not inside.
    let other: [u8; 4] = [b'e', b':', b'/', b'x'];
    let r = key_within(&other, &root);
    assert(other@.subrange(0, 3)[0] != root@[0]);
    assert(!r);
    // The empty key holds exactly what starts with `/`.
    let empty: [u8; 0] = [];
    let rooted: [u8; 2] = [b'/', b'x'];
    let r = key_within(&rooted, &empty);
    assert(rooted@.subrange(0, 0) =~= empty@);
    assert(r);
    let r = key_within(&x, &empty);
    assert(!r);
    let r = key_within(&empty, &empty);
    assert(r);
}

}
