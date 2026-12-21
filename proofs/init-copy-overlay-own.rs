use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

// "trusted.overlay."
spec fn overlay_prefix() -> Seq<u8> {
    seq![b't', b'r', b'u', b's', b't', b'e', b'd', b'.', b'o', b'v', b'e', b'r', b'l', b'a', b'y', b'.']
}

// "trusted.overlay.opaque"
spec fn opaque_name() -> Seq<u8> {
    overlay_prefix() + seq![b'o', b'p', b'a', b'q', b'u', b'e']
}

// Byte by byte: the first 16 bytes are "trusted.overlay." and the name is
// not exactly the 22 bytes of "trusted.overlay.opaque".
spec fn overlay_own_spec(name: Seq<u8>) -> bool {
    &&& name.len() >= 16
    &&& forall|k: int| 0 <= k < 16 ==> name[k] == overlay_prefix()[k]
    &&& !(name.len() == 22 && forall|k: int| 0 <= k < 22 ==> name[k] == opaque_name()[k])
}

// The same set, stated as Rust does: `name.starts_with(b"trusted.overlay.")
// && name != b"trusted.overlay.opaque"`.
spec fn starts_with_and_differs(name: Seq<u8>) -> bool {
    &&& name.len() >= 16
    &&& name.subrange(0, 16) == overlay_prefix()
    &&& name != opaque_name()
}

proof fn the_two_statements_agree(name: Seq<u8>)
    ensures overlay_own_spec(name) == starts_with_and_differs(name),
{
    assert(overlay_prefix().len() == 16);
    assert(opaque_name().len() == 22);
    if name.len() >= 16 {
        if forall|k: int| 0 <= k < 16 ==> name[k] == overlay_prefix()[k] {
            assert(name.subrange(0, 16) =~= overlay_prefix());
        }
        if name.subrange(0, 16) == overlay_prefix() {
            assert forall|k: int| 0 <= k < 16 implies name[k] == overlay_prefix()[k] by {
                assert(name.subrange(0, 16)[k] == name[k]);
            }
        }
        if name.len() == 22 && forall|k: int| 0 <= k < 22 ==> name[k] == opaque_name()[k] {
            assert(name =~= opaque_name());
        }
    }
}

fn overlay_own(name: &[u8]) -> (result: bool)
    ensures
        result == overlay_own_spec(name@),
        result ==> name@.len() >= 16,
        name@ == opaque_name() ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let n0: [u8; 24] = [b't', b'r', b'u', b's', b't', b'e', b'd', b'.', b'o', b'v', b'e', b'r', b'l', b'a', b'y', b'.', b'r', b'e', b'd', b'i', b'r', b'e', b'c', b't'];
    // 'trusted.overlay.redirect'
    let n1: [u8; 24] = [b't', b'r', b'u', b's', b't', b'e', b'd', b'.', b'o', b'v', b'e', b'r', b'l', b'a', b'y', b'.', b'm', b'e', b't', b'a', b'c', b'o', b'p', b'y'];
    // 'trusted.overlay.metacopy'
    let n2: [u8; 22] = [b't', b'r', b'u', b's', b't', b'e', b'd', b'.', b'o', b'v', b'e', b'r', b'l', b'a', b'y', b'.', b'o', b'r', b'i', b'g', b'i', b'n'];
    // 'trusted.overlay.origin'
    let n3: [u8; 16] = [b't', b'r', b'u', b's', b't', b'e', b'd', b'.', b'o', b'v', b'e', b'r', b'l', b'a', b'y', b'.'];
    // 'trusted.overlay.'
    let n4: [u8; 22] = [b't', b'r', b'u', b's', b't', b'e', b'd', b'.', b'o', b'v', b'e', b'r', b'l', b'a', b'y', b'.', b'o', b'p', b'a', b'q', b'u', b'e'];
    // 'trusted.overlay.opaque'
    let n5: [u8; 19] = [b's', b'e', b'c', b'u', b'r', b'i', b't', b'y', b'.', b'c', b'a', b'p', b'a', b'b', b'i', b'l', b'i', b't', b'y'];
    // 'security.capability'
    let n6: [u8; 21] = [b'u', b's', b'e', b'r', b'.', b'o', b'v', b'e', b'r', b'l', b'a', b'y', b'.', b'r', b'e', b'd', b'i', b'r', b'e', b'c', b't'];
    // 'user.overlay.redirect'
    let n7: [u8; 16] = [b't', b'r', b'u', b's', b't', b'e', b'd', b'.', b'o', b'v', b'e', b'r', b'l', b'a', b'y', b'x'];
    // 'trusted.overlayx'
    let n8: [u8; 0] = [];
    // ''
    let n9: [u8; 22] = [b't', b'r', b'u', b's', b't', b'e', b'd', b'.', b'o', b'v', b'e', b'r', b'l', b'a', b'y', b'.', b'o', b'p', b'a', b'q', b'u', b'E'];
    // 'trusted.overlay.opaquE'
    let n10: [u8; 23] = [b't', b'r', b'u', b's', b't', b'e', b'd', b'.', b'o', b'v', b'e', b'r', b'l', b'a', b'y', b'.', b'o', b'p', b'a', b'q', b'u', b'e', b'x'];
    // 'trusted.overlay.opaquex'
    let redirect = overlay_own(&n0);
    proof { assert(n0@.subrange(0, 16) =~= overlay_prefix()); }
    assert(redirect);
    let metacopy = overlay_own(&n1);
    proof { assert(n1@.subrange(0, 16) =~= overlay_prefix()); }
    assert(metacopy);
    let origin = overlay_own(&n2);
    proof { assert(n2@.subrange(0, 16) =~= overlay_prefix()); }
    assert(origin);
    let prefix_alone = overlay_own(&n3);
    proof { assert(n3@.subrange(0, 16) =~= overlay_prefix()); }
    assert(prefix_alone);
    let opaque = overlay_own(&n4);
    proof { assert(n4@ =~= opaque_name()); }
    assert(!opaque);
    let capability = overlay_own(&n5);
    proof { assert(n5@.subrange(0, 16)[0] != overlay_prefix()[0]); }
    assert(!capability);
    let user = overlay_own(&n6);
    proof { assert(n6@.subrange(0, 16)[0] != overlay_prefix()[0]); }
    assert(!user);
    let overlayx = overlay_own(&n7);
    proof { assert(n7@.subrange(0, 16)[15] != overlay_prefix()[15]); }
    assert(!overlayx);
    let empty = overlay_own(&n8);
    assert(!empty);
    let upper_e = overlay_own(&n9);
    proof {
        assert(n9@.subrange(0, 16) =~= overlay_prefix());
        assert(n9@[21] != opaque_name()[21]);
    }
    assert(upper_e);
    let longer = overlay_own(&n10);
    proof { assert(n10@.subrange(0, 16) =~= overlay_prefix()); }
    assert(longer);
}

}
